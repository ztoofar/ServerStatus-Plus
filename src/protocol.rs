use crate::hub::{ConnectError, IpFamily, SharedHub, Update};
use anyhow::{Context, Result, anyhow};
use futures_util::{SinkExt, StreamExt};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_util::codec::{Framed, LinesCodec};
use tracing::{debug, info, warn};

const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_LINE: usize = 64 * 1024;

const AUTH_PROMPT: &str = "Authentication required:";
const AUTH_FAILED: &str = "Authentication failed. Access denied.";
const AUTH_SUCCESS: &str = "Authentication successful. Access granted.";
const SINGLE_CONN_ONLY: &str = "Only one connection per user allowed.";

pub async fn run(listener: TcpListener, hub: SharedHub) {
    let addr = listener
        .local_addr()
        .map_or_else(|_| "<unknown>".to_string(), |addr| addr.to_string());
    info!(%addr, "tcp listening");

    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                let hub = hub.clone();
                tokio::spawn(async move {
                    if let Err(err) = handle(stream, peer, hub).await {
                        debug!(%peer, error = %err, "client disconnected");
                    }
                });
            }
            Err(err) => {
                warn!(error = %err, "tcp accept failed");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

async fn handle(stream: TcpStream, peer: SocketAddr, hub: SharedHub) -> Result<()> {
    let _ = stream.set_nodelay(true);
    let via = family(&peer);
    let mut framed = Framed::new(stream, LinesCodec::new_with_max_length(MAX_LINE));

    framed
        .send(AUTH_PROMPT.to_string())
        .await
        .context("send auth greeting")?;

    let line = timeout(AUTH_TIMEOUT, framed.next())
        .await
        .context("auth timeout")?
        .context("connection closed")??;

    let Some((username, password)) = line.split_once(':') else {
        let _ = framed.send(AUTH_FAILED.to_string()).await;
        warn!(%peer, "malformed authentication line");
        return Ok(());
    };

    let Some((index, id, username)) = hub.authenticate(username.trim(), password) else {
        let _ = framed.send(AUTH_FAILED.to_string()).await;
        warn!(%peer, "authentication failed");
        return Ok(());
    };

    match hub.connect(index, via) {
        Ok(()) => {}
        Err(ConnectError::AlreadyConnected) => {
            let _ = framed.send(SINGLE_CONN_ONLY.to_string()).await;
            return Ok(());
        }
        Err(ConnectError::Unknown) => return Err(anyhow!("unknown node")),
    }

    let result = async {
        framed.send(AUTH_SUCCESS.to_string()).await?;
        framed
            .send(format!("You are connecting via: {}", via.label()))
            .await?;
        info!(%peer, %username, via = via.as_str(), %id, "client connected");

        loop {
            let line = timeout(IDLE_TIMEOUT, framed.next())
                .await
                .context("idle timeout")?
                .context("connection closed")??;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            if let Some(payload) = line.strip_prefix("update ") {
                let payload = payload.trim();
                if payload.is_empty() {
                    continue;
                }
                match serde_json::from_str::<Update>(payload) {
                    Ok(update) => hub.update(index, &update),
                    Err(err) => warn!(%username, error = %err, "invalid update json"),
                }
            } else if line == "logout" {
                info!(%username, "client logout");
                return Ok(());
            } else if !line.starts_with("pong") {
                debug!(%username, command = %line, "unknown command");
            }
        }
    }
    .await;

    hub.disconnect(index);
    result
}

const fn family(peer: &SocketAddr) -> IpFamily {
    match peer.ip() {
        IpAddr::V4(_) => IpFamily::V4,
        IpAddr::V6(ip) if ip.to_ipv4_mapped().is_some() => IpFamily::V4,
        IpAddr::V6(_) => IpFamily::V6,
    }
}
