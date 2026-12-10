//! The provider as oauth meets it (#3): discovery, the JWKS, the authorization-code flow with PKCE, each client
//! authentication a provider shape uses, and the ID token's signature and claims.

use std::process::Command;
use std::sync::OnceLock;

use axum::body::Body;
use axum::http::{header, Request, Response, StatusCode};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{self, EcdsaKeyPair, KeyPair};
use serde_json::{json, Value};
use tower::ServiceExt;

const BASE: &str = "http://testidp.test:8080";
const REDIRECT: &str = "https://fleet.test/oauth/callback";
const VERIFIER: &str = "dBjftJeZ4CVP-mJ0OuMBn2mqVEqXQmBUeyOefOThjGQ";

/// One RSA key for every test, made by openssl as the cluster job makes its own: PKCS#8 PEM.
fn rsa_pkcs8() -> &'static [u8] {
    static KEY: OnceLock<Vec<u8>> = OnceLock::new();
    KEY.get_or_init(|| {
        let out = Command::new("openssl")
            .args(["genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"])
            .output()
            .expect("the tests make their RSA key with openssl, which is not on PATH");
        assert!(out.status.success(), "openssl genpkey: {}", String::from_utf8_lossy(&out.stderr));
        let pem = pem::parse(out.stdout).unwrap();
        assert_eq!(pem.tag(), "PRIVATE KEY");
        pem.into_contents()
    })
}

/// Apple's client: a P-256 key whose public half the realm holds, as Apple holds a .p8 key's.
fn apple_key() -> &'static EcdsaKeyPair {
    static KEY: OnceLock<EcdsaKeyPair> = OnceLock::new();
    KEY.get_or_init(p256_key)
}

fn p256_key() -> EcdsaKeyPair {
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
    EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng).unwrap()
}

fn jwk_xy(key: &EcdsaKeyPair) -> (String, String) {
    let point = key.public_key().as_ref();
    (URL_SAFE_NO_PAD.encode(&point[1..33]), URL_SAFE_NO_PAD.encode(&point[33..65]))
}

fn config() -> Value {
    let (x, y) = jwk_xy(apple_key());
    json!({
        "base_url": BASE,
        "realms": [
            {
                "name": "google",
                "clients": [{"client_id": "fleet", "client_secret": "s3cret", "redirect_uris": [REDIRECT]}],
                "users": [
                    {"username": "ada@alpha.test", "claims": {
                        "sub": "1001", "email": "ada@alpha.test", "email_verified": true, "hd": "alpha.test",
                        "iss": "https://evil.test", "aud": "someone-else", "nonce": "forged", "exp": 1
                    }},
                    {"username": "una@personal.test", "claims": {
                        "sub": "1002", "email": "una@personal.test", "email_verified": false
                    }}
                ]
            },
            {
                "name": "microsoft",
                "jwks_alg": false,
                "tid_issuer": true,
                "clients": [{"client_id": "fleet", "client_secret": "s3cret", "redirect_uris": [REDIRECT]}],
                "users": [{"username": "bo@beta.test", "claims": {
                    "sub": "pairwise-bo", "oid": "00000000-0000-0000-0000-0000000000b0",
                    "tid": "6f1c2a4e-0b7d-4c1e-9a3f-2d5b8e7c0be7", "ver": "2.0",
                    "preferred_username": "bo@beta.test", "email": "bo@beta.test"
                }}]
            },
            {
                "name": "apple",
                "clients": [{
                    "client_id": "dev.tacplus.fleet",
                    "apple": {"team_id": "TEAM123456", "key_id": "KEY1234567", "x": x, "y": y},
                    "redirect_uris": [REDIRECT]
                }],
                "users": [{"username": "rae@personal.test", "claims": {
                    "sub": "000000.0123456789abcdef0123456789abcdef.0000",
                    "email": "k7q2xw9mzp@privaterelay.appleid.test", "email_verified": true,
                    "is_private_email": true, "real_user_status": 2
                }}]
            }
        ]
    })
}

fn app() -> axum::Router {
    let cfg: testidp::Config = serde_json::from_value(config()).unwrap();
    testidp::app(cfg, rsa_pkcs8()).unwrap()
}

async fn send(app: &axum::Router, req: Request<Body>) -> Response<Body> {
    app.clone().oneshot(req).await.unwrap()
}

async fn get(app: &axum::Router, uri: &str) -> Response<Body> {
    send(app, Request::get(uri).body(Body::empty()).unwrap()).await
}

async fn body_text(resp: Response<Body>) -> String {
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn body_json(resp: Response<Body>) -> Value {
    serde_json::from_str(&body_text(resp).await).unwrap()
}

fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()))
}

fn authorize_uri(realm: &str, client_id: &str, extra: &[(&str, &str)]) -> String {
    let ch = challenge(VERIFIER);
    let mut pairs = vec![
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", REDIRECT),
        ("scope", "openid email profile"),
        ("state", "st-1"),
        ("nonce", "n-1"),
        ("code_challenge", ch.as_str()),
        ("code_challenge_method", "S256"),
    ];
    pairs.extend_from_slice(extra);
    format!("/{realm}/authorize?{}", form(&pairs))
}

/// The query parameters of a redirect's Location.
fn location_params(resp: &Response<Body>) -> (String, Vec<(String, String)>) {
    let loc = resp.headers()[header::LOCATION].to_str().unwrap().to_string();
    let (base, query) = loc.split_once('?').unwrap_or((&loc, ""));
    (base.to_string(), parse_form(query))
}

fn parse_form(s: &str) -> Vec<(String, String)> {
    s.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (dec(k), dec(v))
        })
        .collect()
}

fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap()
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

async fn code_for(app: &axum::Router, realm: &str, client_id: &str, user: &str) -> String {
    let resp = get(app, &authorize_uri(realm, client_id, &[("login_hint", user)])).await;
    assert_eq!(resp.status(), StatusCode::FOUND);
    let (base, params) = location_params(&resp);
    assert_eq!(base, REDIRECT);
    assert_eq!(param(&params, "state"), Some("st-1"));
    param(&params, "code").expect("a code").to_string()
}

async fn token(app: &axum::Router, realm: &str, body: &[(&str, &str)], basic: Option<(&str, &str)>) -> Response<Body> {
    let mut req = Request::post(format!("/{realm}/token"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some((id, secret)) = basic {
        req = req.header(header::AUTHORIZATION, format!("Basic {}", STANDARD.encode(format!("{id}:{secret}"))));
    }
    send(app, req.body(Body::from(form(body))).unwrap()).await
}

async fn exchange(app: &axum::Router, realm: &str, code: &str) -> Response<Body> {
    token(
        app,
        realm,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", REDIRECT),
            ("client_id", "fleet"),
            ("client_secret", "s3cret"),
            ("code_verifier", VERIFIER),
        ],
        None,
    )
    .await
}

/// Verify an ID token against the realm's JWKS as a relying party would, and return its header and claims.
async fn verify(app: &axum::Router, realm: &str, id_token: &str) -> (Value, Value) {
    let jwks = body_json(get(app, &format!("/{realm}/jwks")).await).await;
    let parts: Vec<&str> = id_token.split('.').collect();
    assert_eq!(parts.len(), 3, "a compact JWS");
    let header: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    let key = jwks["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["kid"] == header["kid"])
        .expect("the token's kid is in the JWKS");
    let n = URL_SAFE_NO_PAD.decode(key["n"].as_str().unwrap()).unwrap();
    let e = URL_SAFE_NO_PAD.decode(key["e"].as_str().unwrap()).unwrap();
    let sig = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
    signature::RsaPublicKeyComponents { n, e }
        .verify(
            &signature::RSA_PKCS1_2048_8192_SHA256,
            format!("{}.{}", parts[0], parts[1]).as_bytes(),
            &sig,
        )
        .expect("the ID token verifies with the JWKS key");
    (header, claims)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

#[tokio::test]
async fn discovery_names_the_realms_endpoints() {
    let app = app();
    let resp = get(&app, "/google/.well-known/openid-configuration").await;
    assert_eq!(resp.status(), StatusCode::OK);
    let doc = body_json(resp).await;
    assert_eq!(doc["issuer"], format!("{BASE}/google"));
    assert_eq!(doc["authorization_endpoint"], format!("{BASE}/google/authorize"));
    assert_eq!(doc["token_endpoint"], format!("{BASE}/google/token"));
    assert_eq!(doc["jwks_uri"], format!("{BASE}/google/jwks"));
    assert_eq!(doc["id_token_signing_alg_values_supported"], json!(["RS256"]));
    assert_eq!(doc["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(doc["response_modes_supported"], json!(["query", "form_post"]));
}

#[tokio::test]
async fn a_tid_issuer_realm_discovers_microsofts_templated_issuer() {
    let app = app();
    let doc = body_json(get(&app, "/microsoft/.well-known/openid-configuration").await).await;
    assert_eq!(doc["issuer"], format!("{BASE}/microsoft/{{tenantid}}/v2.0"));
    assert_eq!(doc["jwks_uri"], format!("{BASE}/microsoft/jwks"));
}

#[test]
fn a_tid_issuer_realms_users_need_a_tid() {
    let mut cfg = config();
    cfg["realms"][1]["users"][0]["claims"].as_object_mut().unwrap().remove("tid");
    let cfg: testidp::Config = serde_json::from_value(cfg).unwrap();
    let err = testidp::app(cfg, rsa_pkcs8()).expect_err("refused");
    assert!(err.contains("tid"), "{err}");
}

#[tokio::test]
async fn an_unknown_realm_is_not_found() {
    let app = app();
    assert_eq!(get(&app, "/yahoo/.well-known/openid-configuration").await.status(), StatusCode::NOT_FOUND);
    assert_eq!(get(&app, "/yahoo/jwks").await.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_jwks_declares_alg_unless_the_realm_says_not_to() {
    let app = app();
    let google = body_json(get(&app, "/google/jwks").await).await;
    let key = &google["keys"][0];
    assert_eq!(key["kty"], "RSA");
    assert_eq!(key["use"], "sig");
    assert_eq!(key["alg"], "RS256");
    assert!(key["kid"].as_str().is_some_and(|k| !k.is_empty()));
    assert!(key.get("d").is_none(), "no private part");

    // Microsoft's shape: the key names no alg, so a relying party takes it from discovery.
    let microsoft = body_json(get(&app, "/microsoft/jwks").await).await;
    let key = &microsoft["keys"][0];
    assert_eq!(key["kty"], "RSA");
    assert!(key.get("alg").is_none(), "no alg in {key}");
}

#[tokio::test]
async fn the_code_flow_issues_a_signed_id_token_with_the_users_claims() {
    let app = app();
    let code = code_for(&app, "google", "fleet", "ada@alpha.test").await;
    let resp = exchange(&app, "google", &code).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()[header::CACHE_CONTROL], "no-store");
    let tok = body_json(resp).await;
    assert_eq!(tok["token_type"], "Bearer");
    assert!(tok["access_token"].as_str().is_some_and(|t| !t.is_empty()));
    let (hdr, claims) = verify(&app, "google", tok["id_token"].as_str().unwrap()).await;
    assert_eq!(hdr["alg"], "RS256");
    assert_eq!(hdr["typ"], "JWT");
    assert_eq!(claims["iss"], format!("{BASE}/google"));
    assert_eq!(claims["aud"], "fleet");
    assert_eq!(claims["azp"], "fleet");
    assert_eq!(claims["sub"], "1001");
    assert_eq!(claims["nonce"], "n-1");
    assert_eq!(claims["email"], "ada@alpha.test");
    assert_eq!(claims["email_verified"], true);
    assert_eq!(claims["hd"], "alpha.test");
    let (iat, exp) = (claims["iat"].as_i64().unwrap(), claims["exp"].as_i64().unwrap());
    assert!((iat - now()).abs() < 60, "iat {iat}");
    assert_eq!(exp - iat, 3600);
    assert_eq!(claims["auth_time"], claims["iat"]);
}

#[tokio::test]
async fn a_users_claims_do_not_replace_the_ones_the_provider_sets() {
    let app = app();
    let code = code_for(&app, "google", "fleet", "ada@alpha.test").await;
    let tok = body_json(exchange(&app, "google", &code).await).await;
    let (_, claims) = verify(&app, "google", tok["id_token"].as_str().unwrap()).await;
    assert_eq!(claims["iss"], format!("{BASE}/google"));
    assert_eq!(claims["aud"], "fleet");
    assert_eq!(claims["nonce"], "n-1");
    assert!(claims["exp"].as_i64().unwrap() > now());
}

#[tokio::test]
async fn a_microsoft_token_verifies_with_the_alg_from_discovery() {
    let app = app();
    let code = code_for(&app, "microsoft", "fleet", "bo@beta.test").await;
    let tok = body_json(exchange(&app, "microsoft", &code).await).await;
    let (hdr, claims) = verify(&app, "microsoft", tok["id_token"].as_str().unwrap()).await;
    assert_eq!(hdr["alg"], "RS256");
    assert_eq!(claims["tid"], "6f1c2a4e-0b7d-4c1e-9a3f-2d5b8e7c0be7");
    // Microsoft's issuer names the directory: oauth's issuer_template fills {tid} from the token to check it.
    assert_eq!(claims["iss"], format!("{BASE}/microsoft/6f1c2a4e-0b7d-4c1e-9a3f-2d5b8e7c0be7/v2.0"));
    assert_eq!(claims["ver"], "2.0");
    assert!(claims.get("email_verified").is_none());
}

#[tokio::test]
async fn http_basic_client_authentication() {
    let app = app();
    let code = code_for(&app, "google", "fleet", "una@personal.test").await;
    let resp = token(
        &app,
        "google",
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT),
            ("code_verifier", VERIFIER),
        ],
        Some(("fleet", "s3cret")),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let tok = body_json(resp).await;
    let (_, claims) = verify(&app, "google", tok["id_token"].as_str().unwrap()).await;
    assert_eq!(claims["sub"], "1002");
    assert_eq!(claims["email_verified"], false);
}

#[tokio::test]
async fn a_wrong_client_secret_is_refused() {
    let app = app();
    let code = code_for(&app, "google", "fleet", "ada@alpha.test").await;
    let resp = token(
        &app,
        "google",
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT),
            ("client_id", "fleet"),
            ("client_secret", "guess"),
            ("code_verifier", VERIFIER),
        ],
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(body_json(resp).await["error"], "invalid_client");
}

#[tokio::test]
async fn a_code_is_good_once() {
    let app = app();
    let code = code_for(&app, "google", "fleet", "ada@alpha.test").await;
    assert_eq!(exchange(&app, "google", &code).await.status(), StatusCode::OK);
    let again = exchange(&app, "google", &code).await;
    assert_eq!(again.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(again).await["error"], "invalid_grant");
}

#[tokio::test]
async fn a_code_is_good_only_in_its_realm() {
    let app = app();
    let code = code_for(&app, "google", "fleet", "ada@alpha.test").await;
    let resp = exchange(&app, "microsoft", &code).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(resp).await["error"], "invalid_grant");
}

#[tokio::test]
async fn the_code_verifier_must_match_the_challenge() {
    let app = app();
    let code = code_for(&app, "google", "fleet", "ada@alpha.test").await;
    let resp = token(
        &app,
        "google",
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT),
            ("client_id", "fleet"),
            ("client_secret", "s3cret"),
            ("code_verifier", "not-the-verifier-not-the-verifier-not-the-verifier"),
        ],
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(resp).await["error"], "invalid_grant");
}

#[tokio::test]
async fn the_token_requests_redirect_uri_must_be_the_authorize_ones() {
    let app = app();
    let code = code_for(&app, "google", "fleet", "ada@alpha.test").await;
    let resp = token(
        &app,
        "google",
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", "https://fleet.test/elsewhere"),
            ("client_id", "fleet"),
            ("client_secret", "s3cret"),
            ("code_verifier", VERIFIER),
        ],
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(resp).await["error"], "invalid_grant");
}

#[tokio::test]
async fn only_the_authorization_code_grant() {
    let app = app();
    let resp = token(
        &app,
        "google",
        &[("grant_type", "password"), ("client_id", "fleet"), ("client_secret", "s3cret")],
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(resp).await["error"], "unsupported_grant_type");
}

#[tokio::test]
async fn an_unregistered_redirect_uri_is_never_redirected_to() {
    let app = app();
    let uri = authorize_uri("google", "fleet", &[("login_hint", "ada@alpha.test")])
        .replace(&enc(REDIRECT), &enc("https://evil.test/cb"));
    let resp = get(&app, &uri).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert!(resp.headers().get(header::LOCATION).is_none());
}

#[tokio::test]
async fn an_unknown_client_is_never_redirected_to() {
    let app = app();
    let resp = get(&app, &authorize_uri("google", "nobody", &[("login_hint", "ada@alpha.test")])).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert!(resp.headers().get(header::LOCATION).is_none());
}

#[tokio::test]
async fn without_a_login_hint_the_login_page_lists_the_realms_users() {
    let app = app();
    let resp = get(&app, &authorize_uri("google", "fleet", &[])).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let page = body_text(resp).await;
    // Each user is a link to the same request with its login_hint: a test client follows the one it wants.
    for user in ["ada@alpha.test", "una@personal.test"] {
        assert!(page.contains(&format!("login_hint={}", enc(user))), "{user} in {page}");
    }
}

#[tokio::test]
async fn an_unknown_user_is_denied_back_to_the_client() {
    let app = app();
    let resp = get(&app, &authorize_uri("google", "fleet", &[("login_hint", "eve@nowhere.test")])).await;
    assert_eq!(resp.status(), StatusCode::FOUND);
    let (base, params) = location_params(&resp);
    assert_eq!(base, REDIRECT);
    assert_eq!(param(&params, "error"), Some("access_denied"));
    assert_eq!(param(&params, "state"), Some("st-1"));
    assert!(param(&params, "code").is_none());
}

#[tokio::test]
async fn pkce_plain_is_refused() {
    let app = app();
    let uri = authorize_uri("google", "fleet", &[("login_hint", "ada@alpha.test")])
        .replace("code_challenge_method=S256", "code_challenge_method=plain");
    let (_, params) = location_params(&get(&app, &uri).await);
    assert_eq!(param(&params, "error"), Some("invalid_request"));
}

#[tokio::test]
async fn form_post_answers_with_a_self_submitting_form() {
    let app = app();
    let resp = get(
        &app,
        &authorize_uri("google", "fleet", &[("login_hint", "ada@alpha.test"), ("response_mode", "form_post")]),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
    let page = body_text(resp).await;
    assert!(page.contains(&format!(r#"action="{REDIRECT}""#)), "{page}");
    assert!(page.contains(r#"method="post""#), "{page}");
    assert!(page.contains(r#"name="state" value="st-1""#), "{page}");
    assert!(page.contains(r#"name="code" value=""#), "{page}");
}

/// Apple's client secret: an ES256 JWT the client signs with its .p8 key (oauth's `apple.rs` mints it).
fn apple_secret(key: &EcdsaKeyPair, claims: Value) -> String {
    let header = json!({"alg": "ES256", "kid": "KEY1234567"});
    let signing_input = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(header.to_string()),
        URL_SAFE_NO_PAD.encode(claims.to_string())
    );
    let sig = key.sign(&SystemRandom::new(), signing_input.as_bytes()).unwrap();
    format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(sig.as_ref()))
}

fn apple_claims() -> Value {
    json!({
        "iss": "TEAM123456",
        "sub": "dev.tacplus.fleet",
        "aud": "https://appleid.apple.com",
        "iat": now(),
        "exp": now() + 600,
    })
}

async fn apple_exchange(app: &axum::Router, secret: &str) -> Response<Body> {
    let code = code_for(app, "apple", "dev.tacplus.fleet", "rae@personal.test").await;
    token(
        app,
        "apple",
        &[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", REDIRECT),
            ("client_id", "dev.tacplus.fleet"),
            ("client_secret", secret),
            ("code_verifier", VERIFIER),
        ],
        None,
    )
    .await
}

#[tokio::test]
async fn apple_takes_a_client_secret_jwt_signed_with_the_clients_key() {
    let app = app();
    let resp = apple_exchange(&app, &apple_secret(apple_key(), apple_claims())).await;
    assert_eq!(resp.status(), StatusCode::OK);
    let tok = body_json(resp).await;
    let (_, claims) = verify(&app, "apple", tok["id_token"].as_str().unwrap()).await;
    assert_eq!(claims["aud"], "dev.tacplus.fleet");
    assert_eq!(claims["is_private_email"], true);
    assert_eq!(claims["real_user_status"], 2);
}

#[tokio::test]
async fn apple_refuses_a_client_secret_it_cannot_trust() {
    let app = app();
    let mut cases = vec![
        ("another key", apple_secret(&p256_key(), apple_claims())),
        ("a static secret", "s3cret".to_string()),
    ];
    for (field, value) in [
        ("aud", json!("https://appleid.apple.test")),
        ("iss", json!("OTHERTEAM1")),
        ("sub", json!("another.client")),
        ("exp", json!(now() - 1)),
    ] {
        let mut claims = apple_claims();
        claims[field] = value;
        cases.push((field, apple_secret(apple_key(), claims)));
    }
    for (case, secret) in cases {
        let resp = apple_exchange(&app, &secret).await;
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{case}");
        assert_eq!(body_json(resp).await["error"], "invalid_client", "{case}");
    }
}

#[tokio::test]
async fn health() {
    let app = app();
    assert_eq!(get(&app, "/healthz").await.status(), StatusCode::OK);
}

#[test]
fn a_config_with_a_duplicate_realm_is_refused() {
    let mut cfg = config();
    let google = cfg["realms"][0].clone();
    cfg["realms"].as_array_mut().unwrap().push(google);
    let cfg: testidp::Config = serde_json::from_value(cfg).unwrap();
    let err = testidp::app(cfg, rsa_pkcs8()).expect_err("refused");
    assert!(err.contains("google"), "{err}");
}

#[test]
fn a_client_with_neither_a_secret_nor_an_apple_key_is_refused() {
    let mut cfg = config();
    cfg["realms"][0]["clients"][0].as_object_mut().unwrap().remove("client_secret");
    let cfg: testidp::Config = serde_json::from_value(cfg).unwrap();
    assert!(testidp::app(cfg, rsa_pkcs8()).is_err());
}

#[test]
fn a_client_with_a_blank_secret_is_refused() {
    for secret in ["", "  "] {
        let mut cfg = config();
        cfg["realms"][0]["clients"][0]["client_secret"] = json!(secret);
        let cfg = serde_json::from_value(cfg).unwrap();
        assert!(testidp::app(cfg, rsa_pkcs8()).is_err());
    }
}

#[test]
fn an_apple_client_cannot_also_set_a_static_secret() {
    let mut cfg = config();
    cfg["realms"][2]["clients"][0]["client_secret"] = json!("extra");
    let cfg = serde_json::from_value(cfg).unwrap();
    assert!(testidp::app(cfg, rsa_pkcs8()).is_err());
}

#[tokio::test]
async fn pkce_needs_both_the_challenge_and_its_method() {
    let app = app();
    let uri = authorize_uri("google", "fleet", &[("login_hint", "ada@alpha.test")]);
    for invalid in [
        uri.replace(&format!("&code_challenge={}", challenge(VERIFIER)), ""),
        uri.replace(&challenge(VERIFIER), "short"),
        uri.replace("&code_challenge_method=S256", ""),
    ] {
        let (_, params) = location_params(&get(&app, &invalid).await);
        assert_eq!(param(&params, "error"), Some("invalid_request"));
    }
}

#[tokio::test]
async fn a_verifier_requires_a_challenge_in_the_original_request() {
    let app = app();
    let uri = authorize_uri("google", "fleet", &[("login_hint", "ada@alpha.test")])
        .replace(&format!("&code_challenge={}&code_challenge_method=S256", challenge(VERIFIER)), "");
    let (_, params) = location_params(&get(&app, &uri).await);
    let code = param(&params, "code").unwrap();
    let resp = exchange(&app, "google", code).await;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_json(resp).await["error"], "invalid_grant");

    let (_, params) = location_params(&get(&app, &uri).await);
    let resp = token(
        &app,
        "google",
        &[
            ("grant_type", "authorization_code"),
            ("code", param(&params, "code").unwrap()),
            ("redirect_uri", REDIRECT),
            ("client_id", "fleet"),
            ("client_secret", "s3cret"),
        ],
        None,
    )
    .await;
    assert_eq!(resp.status(), StatusCode::OK);
}
