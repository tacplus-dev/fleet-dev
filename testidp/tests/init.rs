//! `testidp init` (#3): a run's provider config and the clients oauth is given, from the committed fixture
//! (realms.json) and fresh secrets.

use std::process::Command;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::SystemRandom;
use ring::signature::{self, EcdsaKeyPair, KeyPair};
use serde_json::Value;

const BASE: &str = "http://testidp.fleet-dev-test.svc:8080";
const REDIRECT: &str = "https://fleet.test/oauth/callback";

fn fixture() -> Vec<u8> {
    std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/realms.json")).unwrap()
}

fn rsa_pkcs8() -> Vec<u8> {
    let out = Command::new("openssl")
        .args(["genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:2048"])
        .output()
        .expect("openssl");
    pem::parse(out.stdout).unwrap().into_contents()
}

fn init() -> testidp::Init {
    testidp::init(&fixture(), BASE, REDIRECT).unwrap()
}

fn realm<'a>(v: &'a Value, name: &str) -> &'a Value {
    v["realms"].as_array().unwrap().iter().find(|r| r["name"] == name).unwrap()
}

#[test]
fn the_config_it_writes_is_one_the_provider_serves() {
    let out = init();
    let cfg: testidp::Config = serde_json::from_value(out.config.clone()).unwrap();
    assert_eq!(cfg.base_url, BASE);
    let _served = testidp::app(cfg, &rsa_pkcs8()).unwrap();
}

#[test]
fn every_client_may_redirect_to_the_fleet() {
    let out = init();
    for r in out.config["realms"].as_array().unwrap() {
        for c in r["clients"].as_array().unwrap() {
            assert_eq!(c["redirect_uris"], serde_json::json!([REDIRECT]), "{}", r["name"]);
        }
    }
}

#[test]
fn each_secret_is_fresh() {
    let (a, b) = (init(), init());
    let secret = |i: &testidp::Init| realm(&i.clients, "google")["client_secret"].as_str().unwrap().to_string();
    assert!(secret(&a).len() >= 32);
    assert_ne!(secret(&a), secret(&b));
    assert_eq!(realm(&a.config, "google")["clients"][0]["client_secret"], secret(&a).as_str());
}

#[test]
fn the_clients_say_how_oauth_reaches_and_trusts_each_realm() {
    let out = init();
    let google = realm(&out.clients, "google");
    assert_eq!(google["issuer"], format!("{BASE}/google"));
    assert_eq!(google["client_id"], "fleet-dev");
    assert!(google.get("issuer_template").is_none());

    let microsoft = realm(&out.clients, "microsoft");
    assert_eq!(microsoft["issuer"], format!("{BASE}/microsoft"));
    assert_eq!(microsoft["issuer_template"], format!("{BASE}/microsoft/{{tid}}/v2.0"));
}

#[test]
fn apples_client_gets_a_p8_key_whose_public_half_the_realm_holds() {
    let out = init();
    let apple = realm(&out.clients, "apple");
    assert!(apple.get("client_secret").is_none());
    assert_eq!(apple["apple"]["team_id"], "TESTTEAM01");
    assert_eq!(apple["apple"]["key_id"], "TESTKEY001");
    let p8 = pem::parse(apple["apple"]["p8_pem"].as_str().unwrap()).unwrap();
    assert_eq!(p8.tag(), "PRIVATE KEY");
    let key =
        EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, p8.contents(), &SystemRandom::new())
            .unwrap();
    let held = &realm(&out.config, "apple")["clients"][0]["apple"];
    let point = key.public_key().as_ref();
    assert_eq!(held["x"], URL_SAFE_NO_PAD.encode(&point[1..33]));
    assert_eq!(held["y"], URL_SAFE_NO_PAD.encode(&point[33..65]));
    assert!(held.get("p8_pem").is_none(), "the provider holds no private key of the client's");
}

#[test]
fn the_fixture_has_every_case_the_suite_signs_in_as() {
    let out = init();
    let users = |name: &str| -> Vec<String> {
        realm(&out.config, name)["users"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["username"].as_str().unwrap().to_string())
            .collect()
    };
    // ada at google and microsoft: one person, two sign-ins (merge); bo: beta by claim; una, max, cy and rae:
    // personal sign-ins no tenant claims; nomail: no email; gone: removed at the provider.
    for (realm, user) in [
        ("google", "ada@alpha.test"),
        ("google", "una@personal.test"),
        ("google", "gone@personal.test"),
        ("microsoft", "ada@alpha.test"),
        ("microsoft", "bo@beta.test"),
        ("microsoft", "nomail@beta.test"),
        ("microsoft", "max@personal.test"),
        ("apple", "cy@personal.test"),
        ("apple", "rae@personal.test"),
    ] {
        assert!(users(realm).contains(&user.to_string()), "{realm} {user}");
    }
}

#[test]
fn a_fixture_naming_a_secret_is_refused() {
    let mut f: Value = serde_json::from_slice(&fixture()).unwrap();
    f["realms"][0]["clients"][0]["client_secret"] = "committed".into();
    let err = testidp::init(f.to_string().as_bytes(), BASE, REDIRECT).expect_err("refused");
    assert!(err.contains("client_secret"), "{err}");
}

#[test]
fn init_preserves_existing_files_and_can_be_retried() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let dir = Command::new("mktemp").arg("-d").output().unwrap();
    assert!(dir.status.success());
    let dir = std::path::PathBuf::from(String::from_utf8(dir.stdout).unwrap().trim_end());
    let init = || {
        Command::new(env!("CARGO_BIN_EXE_testidp"))
            .args(["init", "--realms", concat!(env!("CARGO_MANIFEST_DIR"), "/realms.json")])
            .args(["--base-url", BASE, "--redirect-uri", REDIRECT, "--out"])
            .arg(&dir)
            .output()
            .unwrap()
    };
    let config = dir.join("config.json");
    let clients = dir.join("clients.json");
    fs::write(&clients, b"existing").unwrap();
    assert!(!init().status.success());
    assert_eq!(fs::read(&clients).unwrap(), b"existing");
    assert!(!config.exists());
    fs::remove_file(&clients).unwrap();

    fs::write(&config, b"existing").unwrap();
    assert!(!init().status.success());
    assert_eq!(fs::read(&config).unwrap(), b"existing");
    assert!(!clients.exists());
    fs::remove_file(&config).unwrap();

    assert!(init().status.success());
    for path in [config, clients] {
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    fs::remove_dir_all(dir).unwrap();
}
