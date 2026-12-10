//! Serve the test fleet's OIDC provider on loopback (#3). A cluster listener needs `--allow-non-loopback`.
//! The key is the RSA signing key, PKCS#8 PEM (`openssl genpkey -algorithm RSA`), made fresh for each run.
//!
//! `testidp init --realms <realms.json> --base-url <url> --redirect-uri <uri> --out <dir>`: write a run's
//! `config.json` (the provider's) and `clients.json` (oauth's side) into `dir`, with fresh secrets; both
//! mode 0600, and never over an existing file.

use std::io::Write;
use std::net::{SocketAddr, ToSocketAddrs};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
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
    let (mut config, mut key, mut listen) = (None, None, None);
    let mut allow_non_loopback = false;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--config" => config = Some(value()?),
            "--key" => key = Some(value()?),
            "--listen" => listen = Some(value()?),
            "--allow-non-loopback" => allow_non_loopback = true,
            _ => return Err(format!("unknown argument {arg}; usage: testidp --config <file> --key <file> [--listen <addr>] [--allow-non-loopback]")),
        }
    }
    let config = config.ok_or("--config is required")?;
    let key = key.ok_or("--key is required")?;
    let addresses = listen_addresses(listen.as_deref(), allow_non_loopback)?;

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
        let listener = tokio::net::TcpListener::bind(addresses.as_slice()).await.map_err(|e| format!("listen: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        eprintln!("testidp: passwordless test provider listening on {addr}, realms {}", realms.join(", "));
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

fn listen_addresses(listen: Option<&str>, allow_non_loopback: bool) -> Result<Vec<SocketAddr>, String> {
    let listen = listen.unwrap_or("127.0.0.1:8080");
    let addresses: Vec<_> = listen.to_socket_addrs().map_err(|e| format!("{listen}: {e}"))?.collect();
    if !allow_non_loopback && addresses.iter().any(|a| !a.ip().is_loopback()) {
        return Err("a passwordless test provider needs --allow-non-loopback to listen outside loopback".into());
    }
    Ok(addresses)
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
    let clients = out.join("clients.json");
    write_secret(&clients, &init.clients)?;
    if let Err(err) = write_secret(&out.join("config.json"), &init.config) {
        return Err(remove_created(&clients, err));
    }
    eprintln!("testidp: wrote config.json and clients.json in {}", out.display());
    Ok(())
}

fn write_secret(path: &Path, value: &serde_json::Value) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(&text).map_err(|e| remove_created(path, format!("{}: {e}", path.display())))
}

fn remove_created(path: &Path, err: String) -> String {
    match std::fs::remove_file(path) {
        Ok(()) => err,
        Err(e) => format!("{err}; removing {}: {e}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_listener_is_loopback() {
        assert_eq!(listen_addresses(None, false).unwrap(), ["127.0.0.1:8080".parse::<SocketAddr>().unwrap()]);
    }

    #[test]
    fn a_cluster_listener_needs_explicit_permission() {
        for addr in ["0.0.0.0:8080", "[::]:8080", "10.0.0.1:8080"] {
            assert!(listen_addresses(Some(addr), false).is_err());
            assert_eq!(listen_addresses(Some(addr), true).unwrap(), [addr.parse::<SocketAddr>().unwrap()]);
        }
        assert!(listen_addresses(Some("[::1]:8080"), false).is_ok());
    }
}
