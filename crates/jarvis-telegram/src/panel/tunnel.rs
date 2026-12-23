// A public HTTPS address for the panel: Cloudflare Quick Tunnel, no account needed.
//
// The address is asked for once and kept in tunnel.json, so cloudflared brings the same one up
// every time. Cloudflare may retire it, usually after a long sleep, then a new one is requested.
// A fresh address appears in DNS with a delay, the button in Telegram has to wait for that.

use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;
use tokio::time::sleep;

use crate::config::{PanelState, Store};
use crate::pc::win::KillOnExit;

const NEW_TUNNEL: &str = "https://api.trycloudflare.com/tunnel";
const DNS: &str = "https://cloudflare-dns.com/dns-query";

// Cloudflare gives a limited number of addresses to one network
const RATE_LIMIT_PAUSE: Duration = Duration::from_secs(600);
// the address did not appear in DNS: a saved one is probably dead, a new one may just be slow
const SAVED_LIMIT: Duration = Duration::from_secs(600);
const NEW_LIMIT: Duration = Duration::from_secs(1800);
const DNS_UNREACHABLE: Duration = Duration::from_secs(15);

// no Debug: the secret must not get into logs
#[derive(Clone, Serialize, Deserialize)]
struct Tunnel {
    id: String,
    hostname: String,
    account_tag: String,
    secret: String,
}

enum Failure {
    RateLimited,
    // this address will not work any more
    Retired,
    Other(String),
}

impl<E: std::error::Error> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure::Other(e.to_string())
    }
}

// next to the program, or a copy that is already installed
fn cloudflared() -> Option<PathBuf> {
    let name = if cfg!(windows) { "cloudflared.exe" } else { "cloudflared" };
    let near = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join(name)));
    let installed = std::env::var_os("PATH").into_iter()
        .flat_map(|path| std::env::split_paths(&path).map(|dir| dir.join(name)).collect::<Vec<_>>());
    near.into_iter().chain(installed).find(|p| p.is_file())
}

pub async fn run(port: u16, store: &Store, address: &watch::Sender<String>) {
    let file = store.dir().join("tunnel.json");
    let mut delay = 5;

    loop {
        let Some(program) = cloudflared() else {
            store.set_panel(PanelState::NoCloudflared);
            sleep(Duration::from_secs(10)).await;
            continue;
        };

        store.set_panel(PanelState::Starting);
        let started = Instant::now();
        let result = connect(&program, port, &file, store, address).await;
        address.send_replace(String::new());
        store.set_panel(PanelState::Starting);

        if started.elapsed() > Duration::from_secs(600) {
            delay = 5;
        }
        let pause = match result {
            Failure::RateLimited => {
                warn!("Panel: Cloudflare limits new addresses for this network, waiting");
                store.set_panel(PanelState::RateLimited);
                RATE_LIMIT_PAUSE
            }
            Failure::Retired => {
                info!("Panel: the address is retired, asking for a new one");
                let _ = fs::remove_file(&file);
                Duration::from_secs(3)
            }
            Failure::Other(e) => {
                warn!("Panel: tunnel: {}", e);
                Duration::from_secs(delay)
            }
        };
        sleep(pause).await;
        delay = (delay * 2).min(120);
    }
}

// returns when the tunnel is down
async fn connect(program: &Path, port: u16, file: &Path, store: &Store, address: &watch::Sender<String>) -> Failure {
    let saved = fs::read_to_string(file).ok().and_then(|text| serde_json::from_str::<Tunnel>(&text).ok());
    let is_saved = saved.is_some();
    let tunnel = match saved {
        Some(tunnel) => tunnel,
        None => match request(file).await {
            Ok(tunnel) => tunnel,
            Err(e) => return e,
        },
    };

    let limit = if is_saved { SAVED_LIMIT } else { NEW_LIMIT };
    let online = async {
        if !wait_for_dns(&tunnel.hostname, limit).await {
            return Failure::Retired;
        }
        // the edge needs a little more time than DNS
        sleep(Duration::from_secs(5)).await;
        info!("Panel: online");
        address.send_replace(format!("https://{}", tunnel.hostname));
        store.set_panel(PanelState::Online);
        std::future::pending().await
    };

    let credentials = store.dir().join("tunnel_credentials.json");
    tokio::select! {
        failure = cloudflared_process(program, port, &tunnel, &credentials) => failure,
        failure = online => failure,
    }
}

async fn request(file: &Path) -> Result<Tunnel, Failure> {
    #[derive(Deserialize)]
    struct Answer {
        result: Tunnel,
    }

    let mut last = Failure::RateLimited;
    // limits on home IPv6 addresses are hit much more often, so IPv4 goes first
    for only_v4 in [true, false] {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            // the same request cloudflared makes itself
            .user_agent("cloudflared/2026")
            .local_address(only_v4.then_some(IpAddr::V4(Ipv4Addr::UNSPECIFIED)))
            .build()?;
        let response = match client.post(NEW_TUNNEL).header("Content-Type", "application/json").send().await {
            Ok(response) => response,
            Err(e) => {
                last = e.into();
                continue;
            }
        };
        if response.status().as_u16() == 429 {
            last = Failure::RateLimited;
            continue;
        }

        let answer: Answer = response.error_for_status()?.json().await?;
        fs::write(file, serde_json::to_string(&answer.result)?)?;
        return Ok(answer.result);
    }
    Err(last)
}

async fn cloudflared_process(program: &Path, port: u16, tunnel: &Tunnel, credentials: &Path) -> Failure {
    let secret = json!({"AccountTag": tunnel.account_tag, "TunnelSecret": tunnel.secret, "TunnelID": tunnel.id});
    if let Err(e) = fs::write(credentials, secret.to_string()) {
        return e.into();
    }

    let mut command = Command::new(program);
    command.args(["tunnel", "--no-autoupdate", "--credentials-file"]).arg(credentials)
        .args(["--url", &format!("http://127.0.0.1:{}", port), "run", &tunnel.id])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // no console window

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return e.into(),
    };
    let _job = KillOnExit::new(&child);

    // the log must be read to the end, otherwise the process stops on a full pipe
    let mut lines = BufReader::new(child.stderr.take().expect("stderr is piped")).split(b'\n');
    while let Ok(Some(line)) = lines.next_segment().await {
        if is_retired(&String::from_utf8_lossy(&line)) {
            return Failure::Retired;
        }
    }
    match child.wait().await {
        Ok(status) => Failure::Other(format!("cloudflared stopped: {}", status)),
        Err(e) => e.into(),
    }
}

fn is_retired(line: &str) -> bool {
    let line = line.to_lowercase();
    ["unauthorized", "tunnel not found", "invalid tunnel secret"].iter().any(|text| line.contains(text))
}

// false - the address never appeared
async fn wait_for_dns(host: &str, limit: Duration) -> bool {
    let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(10)).build() else { return true };
    let started = Instant::now();
    let mut dns_works = false;

    loop {
        match is_published(&client, host).await {
            Some(true) => return true,
            Some(false) => dns_works = true,
            None => {}
        }
        let waited = started.elapsed();
        // there is no way to check, so we hope for the best
        if !dns_works && waited > DNS_UNREACHABLE {
            return true;
        }
        if waited > limit {
            return false;
        }
        sleep(Duration::from_secs(if waited.as_secs() < 120 { 5 } else { 15 })).await;
    }
}

async fn is_published(client: &reqwest::Client, host: &str) -> Option<bool> {
    let answer: Value = client.get(format!("{}?name={}&type=A", DNS, host))
        .header("accept", "application/dns-json")
        .send().await.ok()?
        .json().await.ok()?;
    let found = answer["Answer"].as_array().is_some_and(|a| !a.is_empty());
    Some(answer["Status"] == 0 && found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_tunnel_is_noticed() {
        assert!(is_retired("ERR Register tunnel error error=\"Unauthorized: Tunnel not found\""));
        assert!(!is_retired("INF Registered tunnel connection connIndex=0"));
    }
}
