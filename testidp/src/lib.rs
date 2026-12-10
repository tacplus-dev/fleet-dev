//! The test fleet's OIDC provider (#3): realms that sign people in the way Google, Microsoft and Apple do,
//! for the end-to-end suite, inside the ephemeral cluster.
//!
//! Each realm is a provider of its own, at `<base_url>/<realm>`: discovery, a JWKS, the authorization-code
//! flow with PKCE (S256), and RS256 ID tokens carrying the claims its users are configured with. There is
//! no password: the login page lists the realm's users, and `login_hint` picks one, so a test signs in as
//! whom it names. It is a test provider and nothing else; tacplus is not an identity provider (tacplus-dev
//! roadmap, Not doing).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{self, RsaKeyPair};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// An ID token's lifetime, as Google, Microsoft and Apple issue theirs.
const ID_TOKEN_LIFETIME: i64 = 3600;
/// How long an authorization code may wait for its exchange.
const CODE_LIFETIME: Duration = Duration::from_secs(120);
/// The `aud` of Apple's client-secret JWT.
const APPLE_AUDIENCE: &str = "https://appleid.apple.com";

/// The provider's configuration: a JSON file the cluster job writes for each run.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where the fleet reaches the provider (`http://testidp.<namespace>.svc:8080`): each realm's issuer is
    /// `<base_url>/<realm>`.
    pub base_url: String,
    pub realms: Vec<RealmConfig>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RealmConfig {
    pub name: String,
    /// Whether the JWKS key declares its `alg`. Microsoft's does not: a relying party takes the alg from
    /// discovery's `id_token_signing_alg_values_supported`.
    #[serde(default = "yes")]
    pub jwks_alg: bool,
    /// Microsoft's issuer: one per directory, `<base_url>/<realm>/<tid>/v2.0` in each token (its user's
    /// `tid`), and discovery's `issuer` the template `<base_url>/<realm>/{tenantid}/v2.0`, as the `common`
    /// endpoint answers. A relying party checks it with an issuer template (oauth's `issuer_template`).
    #[serde(default)]
    pub tid_issuer: bool,
    pub clients: Vec<ClientConfig>,
    pub users: Vec<UserConfig>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientConfig {
    pub client_id: String,
    /// A static secret, sent in the token request's body or as HTTP Basic.
    #[serde(default)]
    pub client_secret: Option<String>,
    /// Apple's client authentication: the client secret is an ES256 JWT signed with the client's key.
    #[serde(default)]
    pub apple: Option<AppleClientConfig>,
    /// The exact redirect URIs the client may name.
    pub redirect_uris: Vec<String>,
}

/// The public half of an Apple client's .p8 key (a P-256 JWK's `x` and `y`) and the team it belongs to.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppleClientConfig {
    pub team_id: String,
    pub key_id: String,
    pub x: String,
    pub y: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct UserConfig {
    /// The name a test signs in as (`login_hint`).
    pub username: String,
    /// The user's claims, `sub` among them, as the realm's provider would put them in an ID token. The
    /// provider's own (`iss`, `aud`, `azp`, `iat`, `exp`, `auth_time`, `nonce`) always win.
    pub claims: Map<String, Value>,
}

struct Realm {
    name: String,
    jwks_alg: bool,
    tid_issuer: bool,
    clients: HashMap<String, Client>,
    users: Vec<(String, Map<String, Value>)>,
}

struct Client {
    secret: Option<String>,
    apple: Option<AppleClient>,
    redirect_uris: HashSet<String>,
}

struct AppleClient {
    team_id: String,
    key_id: String,
    /// The uncompressed P-256 point, `04 || x || y`.
    point: Vec<u8>,
}

/// A code waiting for its exchange.
struct Grant {
    realm: String,
    client_id: String,
    redirect_uri: String,
    code_challenge: Option<String>,
    nonce: Option<String>,
    claims: Map<String, Value>,
    issued: Instant,
}

struct Idp {
    base_url: String,
    realms: HashMap<String, Realm>,
    key: RsaKeyPair,
    kid: String,
    n: String,
    e: String,
    codes: Mutex<HashMap<String, Grant>>,
    rng: SystemRandom,
}

/// The provider's routes, signing with the RSA key `signing_key` (PKCS#8 DER).
pub fn app(config: Config, signing_key: &[u8]) -> Result<Router, String> {
    let key = RsaKeyPair::from_pkcs8(signing_key).map_err(|e| format!("the signing key: {e}"))?;
    let public = signature::RsaPublicKeyComponents::<Vec<u8>>::from(key.public());
    let thumb = ring::digest::digest(&ring::digest::SHA256, &[public.n.as_slice(), &public.e].concat());
    let kid = URL_SAFE_NO_PAD.encode(&thumb.as_ref()[..12]);

    let mut realms = HashMap::new();
    for r in config.realms {
        let realm = realm(r)?;
        if realms.contains_key(&realm.name) {
            return Err(format!("realm {} is configured twice", realm.name));
        }
        realms.insert(realm.name.clone(), realm);
    }

    let idp = Idp {
        base_url: config.base_url.trim_end_matches('/').to_string(),
        realms,
        key,
        kid,
        n: URL_SAFE_NO_PAD.encode(&public.n),
        e: URL_SAFE_NO_PAD.encode(&public.e),
        codes: Mutex::new(HashMap::new()),
        rng: SystemRandom::new(),
    };
    Ok(Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/{realm}/.well-known/openid-configuration", get(discovery))
        .route("/{realm}/jwks", get(jwks))
        .route("/{realm}/authorize", get(authorize))
        .route("/{realm}/token", post(token))
        .with_state(Arc::new(idp)))
}

fn realm(r: RealmConfig) -> Result<Realm, String> {
    let mut clients = HashMap::new();
    for c in r.clients {
        if c.client_secret.as_ref().is_some_and(|s| s.trim().is_empty()) {
            return Err(format!("realm {}: client {} has a blank client_secret", r.name, c.client_id));
        }
        if c.client_secret.is_some() && c.apple.is_some() {
            return Err(format!("realm {}: client {} has both a client_secret and an apple key", r.name, c.client_id));
        }
        let apple = match c.apple {
            None => None,
            Some(a) => {
                let x = URL_SAFE_NO_PAD.decode(&a.x).map_err(|e| format!("{}: apple x: {e}", c.client_id))?;
                let y = URL_SAFE_NO_PAD.decode(&a.y).map_err(|e| format!("{}: apple y: {e}", c.client_id))?;
                if x.len() != 32 || y.len() != 32 {
                    return Err(format!("{}: apple x and y are a P-256 point's, 32 bytes each", c.client_id));
                }
                Some(AppleClient { team_id: a.team_id, key_id: a.key_id, point: [&[4u8][..], &x, &y].concat() })
            }
        };
        if c.client_secret.is_none() && apple.is_none() {
            return Err(format!("realm {}: client {} has neither a client_secret nor an apple key", r.name, c.client_id));
        }
        let client = Client { secret: c.client_secret, apple, redirect_uris: c.redirect_uris.into_iter().collect() };
        if clients.insert(c.client_id.clone(), client).is_some() {
            return Err(format!("realm {}: client {} is configured twice", r.name, c.client_id));
        }
    }
    let mut seen = HashSet::new();
    for u in &r.users {
        if !seen.insert(&u.username) {
            return Err(format!("realm {}: user {} is configured twice", r.name, u.username));
        }
        if !u.claims.get("sub").is_some_and(|s| s.as_str().is_some_and(|s| !s.is_empty())) {
            return Err(format!("realm {}: user {} has no sub", r.name, u.username));
        }
        if r.tid_issuer && !u.claims.get("tid").is_some_and(|t| t.is_string()) {
            return Err(format!("realm {}: user {} has no tid, which its issuer names", r.name, u.username));
        }
    }
    Ok(Realm {
        jwks_alg: r.jwks_alg,
        tid_issuer: r.tid_issuer,
        clients,
        users: r.users.into_iter().map(|u| (u.username, u.claims)).collect(),
        name: r.name,
    })
}

impl Idp {
    fn realm(&self, name: &str) -> Result<&Realm, Response> {
        self.realms.get(name).ok_or_else(|| (StatusCode::NOT_FOUND, "no such realm").into_response())
    }

    fn issuer(&self, realm: &str) -> String {
        format!("{}/{}", self.base_url, realm)
    }

    fn random(&self) -> String {
        let mut b = [0u8; 32];
        self.rng.fill(&mut b).expect("the system RNG");
        URL_SAFE_NO_PAD.encode(b)
    }

    fn sign(&self, claims: &Value) -> String {
        let header = json!({"alg": "RS256", "kid": self.kid, "typ": "JWT"});
        let input = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let mut sig = vec![0u8; self.key.public().modulus_len()];
        self.key
            .sign(&signature::RSA_PKCS1_SHA256, &self.rng, input.as_bytes(), &mut sig)
            .expect("RS256 signing");
        format!("{input}.{}", URL_SAFE_NO_PAD.encode(sig))
    }
}

type Shared = State<Arc<Idp>>;

async fn discovery(State(idp): Shared, Path(realm): Path<String>) -> Response {
    let tid_issuer = match idp.realm(&realm) {
        Ok(r) => r.tid_issuer,
        Err(r) => return r,
    };
    let iss = idp.issuer(&realm);
    Json(json!({
        "issuer": if tid_issuer { format!("{iss}/{{tenantid}}/v2.0") } else { iss.clone() },
        "authorization_endpoint": format!("{iss}/authorize"),
        "token_endpoint": format!("{iss}/token"),
        "jwks_uri": format!("{iss}/jwks"),
        "response_types_supported": ["code"],
        "response_modes_supported": ["query", "form_post"],
        "grant_types_supported": ["authorization_code"],
        "subject_types_supported": ["public", "pairwise"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "token_endpoint_auth_methods_supported": ["client_secret_post", "client_secret_basic"],
        "code_challenge_methods_supported": ["S256"],
        "scopes_supported": ["openid", "email", "profile"],
    }))
    .into_response()
}

async fn jwks(State(idp): Shared, Path(realm): Path<String>) -> Response {
    let realm = match idp.realm(&realm) {
        Ok(r) => r,
        Err(r) => return r,
    };
    let mut key = json!({"kty": "RSA", "use": "sig", "kid": idp.kid, "n": idp.n, "e": idp.e});
    if realm.jwks_alg {
        key["alg"] = json!("RS256");
    }
    Json(json!({"keys": [key]})).into_response()
}

#[derive(Deserialize)]
struct AuthorizeParams {
    response_type: Option<String>,
    client_id: Option<String>,
    redirect_uri: Option<String>,
    state: Option<String>,
    nonce: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    login_hint: Option<String>,
    response_mode: Option<String>,
}

async fn authorize(
    State(idp): Shared,
    Path(realm_name): Path<String>,
    Query(p): Query<AuthorizeParams>,
    raw: axum::extract::RawQuery,
) -> Response {
    let realm = match idp.realm(&realm_name) {
        Ok(r) => r,
        Err(r) => return r,
    };
    // Until the client and its redirect URI check out, an error is shown here and never redirected.
    let client_id = p.client_id.unwrap_or_default();
    let Some(client) = realm.clients.get(&client_id) else {
        return (StatusCode::BAD_REQUEST, "unknown client_id").into_response();
    };
    let redirect_uri = p.redirect_uri.unwrap_or_default();
    if !client.redirect_uris.contains(&redirect_uri) {
        return (StatusCode::BAD_REQUEST, "redirect_uri is not one the client registered").into_response();
    }
    let back = Back { redirect_uri: redirect_uri.clone(), state: p.state, form_post: p.response_mode.as_deref() == Some("form_post") };

    if p.response_type.as_deref() != Some("code") {
        return back.error("unsupported_response_type", "only the code flow");
    }
    if let Some(mode) = p.response_mode.as_deref() {
        if mode != "query" && mode != "form_post" {
            return back.error("invalid_request", "response_mode is query or form_post");
        }
    }
    let code_challenge = match (p.code_challenge, p.code_challenge_method.as_deref()) {
        (None, None) => None,
        (None, Some(_)) => return back.error("invalid_request", "code_challenge is required with its method"),
        (Some(c), Some("S256")) => {
            if c.len() != 43 || URL_SAFE_NO_PAD.decode(&c).is_err() {
                return back.error("invalid_request", "code_challenge must be a base64url SHA-256 digest");
            }
            Some(c)
        }
        (Some(_), _) => return back.error("invalid_request", "code_challenge_method must be S256"),
    };

    let Some(login_hint) = p.login_hint else {
        return login_page(realm, &raw.0.unwrap_or_default());
    };
    let Some((_, claims)) = realm.users.iter().find(|(u, _)| *u == login_hint) else {
        return back.error("access_denied", "no such user in this realm");
    };

    let code = idp.random();
    let grant = Grant {
        realm: realm.name.clone(),
        client_id,
        redirect_uri,
        code_challenge,
        nonce: p.nonce,
        claims: claims.clone(),
        issued: Instant::now(),
    };
    let mut codes = idp.codes.lock().unwrap();
    codes.retain(|_, g| g.issued.elapsed() < CODE_LIFETIME);
    codes.insert(code.clone(), grant);
    drop(codes);
    back.answer(&[("code", &code)])
}

/// Where an authorization request's answer goes, and how.
struct Back {
    redirect_uri: String,
    state: Option<String>,
    form_post: bool,
}

impl Back {
    fn error(&self, error: &str, description: &str) -> Response {
        self.answer(&[("error", error), ("error_description", description)])
    }

    fn answer(&self, params: &[(&str, &str)]) -> Response {
        let mut all: Vec<(&str, &str)> = params.to_vec();
        if let Some(state) = &self.state {
            all.push(("state", state));
        }
        if self.form_post {
            let inputs: String = all
                .iter()
                .map(|(k, v)| format!(r#"<input type="hidden" name="{}" value="{}">"#, html(k), html(v)))
                .collect();
            return Html(format!(
                r#"<!doctype html><html><body onload="document.forms[0].submit()"><form method="post" action="{}">{inputs}<noscript><button>Continue</button></noscript></form></body></html>"#,
                html(&self.redirect_uri)
            ))
            .into_response();
        }
        let sep = if self.redirect_uri.contains('?') { '&' } else { '?' };
        let query: Vec<String> = all.iter().map(|(k, v)| format!("{}={}", url(k), url(v))).collect();
        // 302, as the providers answer, where axum's Redirect would say 303.
        let location = format!("{}{sep}{}", self.redirect_uri, query.join("&"));
        (StatusCode::FOUND, [(header::LOCATION, location)]).into_response()
    }
}

/// No password: each of the realm's users is a link to this same request with its `login_hint`.
fn login_page(realm: &Realm, query: &str) -> Response {
    let items: String = realm
        .users
        .iter()
        .map(|(u, _)| {
            let href = format!("/{}/authorize?{query}&login_hint={}", url(&realm.name), url(u));
            format!(r#"<li><a href="{}">{}</a></li>"#, html(&href), html(u))
        })
        .collect();
    Html(format!(
        "<!doctype html><html><body><h1>Test IdP: {}</h1><p>Sign in as:</p><ul>{items}</ul></body></html>",
        html(&realm.name)
    ))
    .into_response()
}

#[derive(Deserialize)]
struct TokenParams {
    grant_type: Option<String>,
    code: Option<String>,
    redirect_uri: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
    code_verifier: Option<String>,
}

fn token_error(status: StatusCode, error: &str, description: &str) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store")], Json(json!({"error": error, "error_description": description})))
        .into_response()
}

async fn token(State(idp): Shared, Path(realm_name): Path<String>, headers: HeaderMap, Form(p): Form<TokenParams>) -> Response {
    let realm = match idp.realm(&realm_name) {
        Ok(r) => r,
        Err(r) => return r,
    };
    let (client_id, secret) = match basic(&headers) {
        Some(pair) => pair,
        None => (p.client_id.unwrap_or_default(), p.client_secret.unwrap_or_default()),
    };
    let Some(client) = realm.clients.get(&client_id) else {
        return token_error(StatusCode::UNAUTHORIZED, "invalid_client", "unknown client");
    };
    if !client_authenticates(client, &client_id, &secret) {
        return token_error(StatusCode::UNAUTHORIZED, "invalid_client", "client authentication failed");
    }
    if p.grant_type.as_deref() != Some("authorization_code") {
        return token_error(StatusCode::BAD_REQUEST, "unsupported_grant_type", "only authorization_code");
    }

    // A code is spent by its first exchange, whatever the outcome.
    let grant = idp.codes.lock().unwrap().remove(&p.code.unwrap_or_default());
    let Some(grant) = grant.filter(|g| g.issued.elapsed() < CODE_LIFETIME) else {
        return token_error(StatusCode::BAD_REQUEST, "invalid_grant", "unknown, spent or expired code");
    };
    if grant.realm != realm.name || grant.client_id != client_id {
        return token_error(StatusCode::BAD_REQUEST, "invalid_grant", "the code was issued to another client");
    }
    if p.redirect_uri.as_deref() != Some(grant.redirect_uri.as_str()) {
        return token_error(StatusCode::BAD_REQUEST, "invalid_grant", "redirect_uri differs from the authorization request's");
    }
    if let Some(challenge) = &grant.code_challenge {
        let Some(verifier) = p.code_verifier.filter(|v| {
            (43..=128).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b))
        }) else {
            return token_error(StatusCode::BAD_REQUEST, "invalid_grant", "a valid code_verifier is required");
        };
        let computed = URL_SAFE_NO_PAD.encode(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()));
        if !same(&computed, challenge) {
            return token_error(StatusCode::BAD_REQUEST, "invalid_grant", "code_verifier does not match the challenge");
        }
    } else if p.code_verifier.is_some() {
        return token_error(StatusCode::BAD_REQUEST, "invalid_grant", "the authorization request had no challenge");
    }

    let now = unix_now();
    let mut claims = grant.claims;
    let mut iss = idp.issuer(&realm.name);
    if realm.tid_issuer {
        iss = format!("{iss}/{}/v2.0", claims["tid"].as_str().unwrap_or_default());
    }
    for (k, v) in [
        ("iss", json!(iss)),
        ("aud", json!(client_id)),
        ("azp", json!(client_id)),
        ("iat", json!(now)),
        ("exp", json!(now + ID_TOKEN_LIFETIME)),
        ("auth_time", json!(now)),
    ] {
        claims.insert(k.to_string(), v);
    }
    claims.remove("nonce");
    if let Some(nonce) = grant.nonce {
        claims.insert("nonce".to_string(), json!(nonce));
    }
    let id_token = idp.sign(&Value::Object(claims));
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "access_token": idp.random(),
            "token_type": "Bearer",
            "expires_in": ID_TOKEN_LIFETIME,
            "scope": "openid email profile",
            "id_token": id_token,
        })),
    )
        .into_response()
}

fn basic(headers: &HeaderMap) -> Option<(String, String)> {
    let v = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let b64 = v.strip_prefix("Basic ")?;
    let decoded = String::from_utf8(STANDARD.decode(b64).ok()?).ok()?;
    let (id, secret) = decoded.split_once(':')?;
    Some((id.to_string(), secret.to_string()))
}

fn client_authenticates(client: &Client, client_id: &str, secret: &str) -> bool {
    if let Some(apple) = &client.apple {
        return apple_secret_ok(apple, client_id, secret);
    }
    match &client.secret {
        Some(s) => same(s, secret),
        None => false,
    }
}

/// Apple's client secret: an ES256 JWT from the client's team (`iss`), for the client (`sub`), to Apple
/// (`aud`), signed with the key the realm holds the public half of, and not expired.
fn apple_secret_ok(apple: &AppleClient, client_id: &str, jwt: &str) -> bool {
    let parts: Vec<&str> = jwt.split('.').collect();
    if parts.len() != 3 {
        return false;
    }
    let decode = |s: &str| URL_SAFE_NO_PAD.decode(s).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let (Some(header), Some(claims), Ok(sig)) = (decode(parts[0]), decode(parts[1]), URL_SAFE_NO_PAD.decode(parts[2])) else {
        return false;
    };
    if header["alg"] != "ES256" || header["kid"] != apple.key_id.as_str() {
        return false;
    }
    let key = signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, &apple.point);
    if key.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).is_err() {
        return false;
    }
    claims["iss"] == apple.team_id.as_str()
        && claims["sub"] == client_id
        && claims["aud"] == APPLE_AUDIENCE
        && claims["exp"].as_i64().is_some_and(|exp| exp > unix_now())
}

/// Equal, compared in time independent of where they differ: their SHA-256 digests, byte by byte.
fn same(a: &str, b: &str) -> bool {
    let digest = |s: &str| ring::digest::digest(&ring::digest::SHA256, s.as_bytes());
    let (a, b) = (digest(a), digest(b));
    a.as_ref().iter().zip(b.as_ref()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn url(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// The committed fixture `testidp init` reads (realms.json): the realms, their clients with no secret, and
/// their users.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    realms: Vec<FixtureRealm>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureRealm {
    name: String,
    #[serde(default = "yes")]
    jwks_alg: bool,
    #[serde(default)]
    tid_issuer: bool,
    clients: Vec<FixtureClient>,
    users: Vec<UserConfig>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureClient {
    client_id: String,
    #[serde(default)]
    apple: Option<FixtureApple>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureApple {
    team_id: String,
    key_id: String,
}

/// What `testidp init` writes for a run.
#[derive(Debug)]
pub struct Init {
    /// The provider's config (`Config`), with each client's fresh secret or its Apple key's public half.
    pub config: Value,
    /// What the fleet's oauth is given, a realm each: `name`, `issuer` (where discovery is), `issuer_template`
    /// (a `tid_issuer` realm's), `client_id`, and `client_secret` or `apple` (`team_id`, `key_id`, and the
    /// client's .p8 key as `p8_pem`).
    pub clients: Value,
}

/// A run's provider config and the clients oauth is given: the fixture's realms and users, each client a
/// fresh secret (or, for an Apple client, a fresh P-256 key), every client allowed to redirect to
/// `redirect_uri`. A fixture names no secret: they are made here, for one run.
pub fn init(fixture: &[u8], base_url: &str, redirect_uri: &str) -> Result<Init, String> {
    let fixture: Fixture = serde_json::from_slice(fixture).map_err(|e| format!("the fixture: {e}"))?;
    let base_url = base_url.trim_end_matches('/');
    let rng = SystemRandom::new();
    let (mut realms, mut clients) = (Vec::new(), Vec::new());
    for r in fixture.realms {
        let issuer = format!("{base_url}/{}", r.name);
        let mut realm_clients = Vec::new();
        for c in r.clients {
            let mut config = json!({"client_id": c.client_id, "redirect_uris": [redirect_uri]});
            let mut given = json!({"name": r.name, "issuer": issuer, "client_id": c.client_id});
            if r.tid_issuer {
                given["issuer_template"] = json!(format!("{issuer}/{{tid}}/v2.0"));
            }
            match c.apple {
                Some(a) => {
                    let pkcs8 = signature::EcdsaKeyPair::generate_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
                        .map_err(|_| "generating an Apple client key".to_string())?;
                    let key = signature::EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
                        .map_err(|_| "reading the Apple client key".to_string())?;
                    let point = signature::KeyPair::public_key(&key).as_ref();
                    config["apple"] = json!({
                        "team_id": a.team_id, "key_id": a.key_id,
                        "x": URL_SAFE_NO_PAD.encode(&point[1..33]), "y": URL_SAFE_NO_PAD.encode(&point[33..65]),
                    });
                    let p8 = pem::encode(&pem::Pem::new("PRIVATE KEY", pkcs8.as_ref().to_vec()));
                    given["apple"] = json!({"team_id": a.team_id, "key_id": a.key_id, "p8_pem": p8});
                }
                None => {
                    let mut b = [0u8; 32];
                    rng.fill(&mut b).map_err(|_| "the system RNG".to_string())?;
                    let secret = URL_SAFE_NO_PAD.encode(b);
                    config["client_secret"] = json!(secret);
                    given["client_secret"] = json!(secret);
                }
            }
            realm_clients.push(config);
            clients.push(given);
        }
        realms.push(json!({
            "name": r.name, "jwks_alg": r.jwks_alg, "tid_issuer": r.tid_issuer,
            "clients": realm_clients, "users": r.users,
        }));
    }
    Ok(Init { config: json!({"base_url": base_url, "realms": realms}), clients: json!({"realms": clients}) })
}
