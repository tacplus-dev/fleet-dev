//! `testidp --config <config.json> --key <key.pem> [--listen <addr>]`: serve the test fleet's OIDC provider.
//! The key is the RSA signing key, PKCS#8 PEM (`openssl genpkey -algorithm RSA`), made fresh for each run.
//!
//! `testidp init --realms <realms.json> --base-url <url> --redirect-uri <uri> --out <dir>`: write a run's
//! `config.json` (the provider's) and `clients.json` (oauth's side) into `dir`, with fresh secrets; both
//! mode 0600, and never over an existing file.

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("testidp: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1).peekable();
    if args.peek().map(String::as_str) == Some("init") {
        args.next();
        return init(args);
    }
    let (mut config, mut key, mut listen) = (None, None, "0.0.0.0:8080".to_string());
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--config" => config = Some(value()?),
            "--key" => key = Some(value()?),
            "--listen" => listen = value()?,
            _ => return Err(format!("unknown argument {arg}; usage: testidp --config <file> --key <file> [--listen <addr>]")),
        }
    }
    let config = config.ok_or("--config is required")?;
    let key = key.ok_or("--key is required")?;

    let cfg: testidp::Config = serde_json::from_slice(&std::fs::read(&config).map_err(|e| format!("{config}: {e}"))?)
        .map_err(|e| format!("{config}: {e}"))?;
    let pem = pem::parse(std::fs::read(&key).map_err(|e| format!("{key}: {e}"))?).map_err(|e| format!("{key}: {e}"))?;
    if pem.tag() != "PRIVATE KEY" {
        return Err(format!("{key}: a PKCS#8 PRIVATE KEY, not {}", pem.tag()));
    }
    let realms: Vec<String> = cfg.realms.iter().map(|r| r.name.clone()).collect();
    let app = testidp::app(cfg, pem.contents())?;

    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let listener = tokio::net::TcpListener::bind(&listen).await.map_err(|e| format!("{listen}: {e}"))?;
        eprintln!("testidp: listening on {listen}, realms {}", realms.join(", "));
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM");
                tokio::select! {
                    _ = term.recv() => {}
                    _ = tokio::signal::ctrl_c() => {}
                }
            })
            .await
            .map_err(|e| e.to_string())
    })
}

fn init(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let (mut realms, mut base_url, mut redirect_uri, mut out) = (None, None, None, None);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--realms" => realms = Some(value()?),
            "--base-url" => base_url = Some(value()?),
            "--redirect-uri" => redirect_uri = Some(value()?),
            "--out" => out = Some(value()?),
            _ => {
                return Err(format!(
                    "unknown argument {arg}; usage: testidp init --realms <file> --base-url <url> --redirect-uri <uri> --out <dir>"
                ))
            }
        }
    }
    let realms = realms.ok_or("--realms is required")?;
    let base_url = base_url.ok_or("--base-url is required")?;
    let redirect_uri = redirect_uri.ok_or("--redirect-uri is required")?;
    let out = std::path::PathBuf::from(out.ok_or("--out is required")?);

    let fixture = std::fs::read(&realms).map_err(|e| format!("{realms}: {e}"))?;
    let init = testidp::init(&fixture, &base_url, &redirect_uri)?;
    for (name, value) in [("config.json", &init.config), ("clients.json", &init.clients)] {
        let path = out.join(name);
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    eprintln!("testidp: wrote config.json and clients.json in {}", out.display());
    Ok(())
}
