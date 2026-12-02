use crate::config::{Config, Site};
use crate::hub::{Node, SharedHub, now_unix};
use async_stream::stream;
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{HeaderValue, Method, StatusCode, Uri, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::Stream;
use rust_embed::RustEmbed;
use serde::Serialize;
use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::MissedTickBehavior;

const DEFAULT_ANNOUNCEMENT: &str = "欢迎使用 ServerStatus-Plus";

#[derive(RustEmbed)]
#[folder = "web/"]
struct Assets;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub hub: SharedHub,
    index_html: Option<Bytes>,
}

impl AppState {
    #[must_use]
    pub fn new(cfg: Arc<Config>, hub: SharedHub) -> Self {
        let index_html =
            Assets::get("index.html").map(|file| Bytes::from(render_index(&cfg.site, &file.data)));
        Self {
            cfg,
            hub,
            index_html,
        }
    }
}

#[derive(Serialize)]
pub struct StatusResponse {
    pub site: Site,
    pub updated: i64,
    pub servers: Vec<Node>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    time: i64,
}

#[derive(Serialize)]
struct LegacyResponse {
    servers: Vec<LegacyServer>,
    updated: String,
}

#[derive(Serialize)]
#[serde(untagged)]
enum LegacyServer {
    Online {
        name: String,
        #[serde(rename = "type")]
        node_type: String,
        host: String,
        location: String,
        online4: bool,
        online6: bool,
        uptime: String,
        load: f64,
        network_rx: i64,
        network_tx: i64,
        network_in: i64,
        network_out: i64,
        cpu: i64,
        memory_total: i64,
        memory_used: i64,
        swap_total: i64,
        swap_used: i64,
        hdd_total: i64,
        hdd_used: i64,
        custom: String,
    },
    Offline {
        name: String,
        #[serde(rename = "type")]
        node_type: String,
        host: String,
        location: String,
        online4: bool,
        online6: bool,
    },
}

impl From<Node> for LegacyServer {
    fn from(node: Node) -> Self {
        if node.connected {
            Self::Online {
                name: node.name,
                node_type: node.node_type,
                host: node.host,
                location: node.location,
                online4: node.online4,
                online6: node.online6,
                uptime: format_uptime(node.uptime),
                load: node.load,
                network_rx: node.network_rx,
                network_tx: node.network_tx,
                network_in: node.network_in,
                network_out: node.network_out,
                cpu: node.cpu as i64,
                memory_total: node.memory_total,
                memory_used: node.memory_used,
                swap_total: node.swap_total,
                swap_used: node.swap_used,
                hdd_total: node.hdd_total,
                hdd_used: node.hdd_used,
                custom: node.custom,
            }
        } else {
            Self::Offline {
                name: node.name,
                node_type: node.node_type,
                host: node.host,
                location: node.location,
                online4: false,
                online6: false,
            }
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/status", get(status))
        .route("/api/server/{id}", get(server))
        .route("/api/events", get(events))
        .route("/api/health", get(health))
        .route("/healthz", get(health))
        .route("/json/stats.json", get(legacy))
        .fallback(static_handler)
        .with_state(state)
}

async fn status(State(state): State<AppState>) -> Json<StatusResponse> {
    Json(snapshot(&state))
}

async fn server(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.hub.find(&id) {
        Some(node) => Json(node).into_response(),
        None => (StatusCode::NOT_FOUND, "node not found").into_response(),
    }
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        time: now_unix(),
    })
}

async fn events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = stream! {
        let mut ticker = tokio::time::interval(Duration::from_secs(1));
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            yield Ok::<_, Infallible>(Event::default().data(snapshot_json(&state)));
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn snapshot(state: &AppState) -> StatusResponse {
    StatusResponse {
        site: state.cfg.site.clone(),
        updated: now_unix(),
        servers: state.hub.snapshot(),
    }
}

fn snapshot_json(state: &AppState) -> String {
    serde_json::to_string(&snapshot(state)).unwrap_or_else(|_| "{}".to_string())
}

async fn legacy(State(state): State<AppState>) -> Response {
    let servers = state
        .hub
        .snapshot()
        .into_iter()
        .map(LegacyServer::from)
        .collect();

    let mut response = Json(LegacyResponse {
        servers,
        updated: now_unix().to_string(),
    })
    .into_response();

    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache, must-revalidate"),
    );
    headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    headers.insert(header::EXPIRES, HeaderValue::from_static("0"));

    response
}

fn format_uptime(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let days = seconds / 86_400;
    if days > 0 {
        return format!("{days} 天");
    }
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

async fn static_handler(State(state): State<AppState>, method: Method, uri: Uri) -> Response {
    if method != Method::GET && method != Method::HEAD {
        let mut response = (StatusCode::METHOD_NOT_ALLOWED, "method not allowed").into_response();
        response
            .headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return response;
    }

    let Some(path) = sanitize_asset_path(uri.path()) else {
        return not_found();
    };
    if path == "api" || path.starts_with("api/") {
        return not_found();
    }

    let is_head = method == Method::HEAD;
    if path == "index.html" {
        return match &state.index_html {
            Some(data) => {
                asset_response(&path, data.len(), Body::from(data.clone()), is_head, true)
            }
            None => not_found(),
        };
    }

    let Some(file) = Assets::get(&path) else {
        return not_found();
    };
    let length = file.data.len();
    asset_response(&path, length, Body::from(file.data), is_head, false)
}

fn sanitize_asset_path(raw: &str) -> Option<String> {
    let path = raw.strip_prefix('/')?;
    if path.is_empty() {
        return Some("index.html".to_string());
    }
    if path.len() > 512 || path.contains('\\') || path.contains('\0') || path.contains('%') {
        return None;
    }

    let mut normalized = String::with_capacity(path.len());
    for (index, segment) in path.split('/').enumerate() {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.starts_with('.')
            || segment.chars().any(char::is_control)
        {
            return None;
        }
        if index > 0 {
            normalized.push('/');
        }
        normalized.push_str(segment);
    }
    Some(normalized)
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "not found").into_response()
}

fn render_index(site: &Site, data: &[u8]) -> Vec<u8> {
    let template = String::from_utf8_lossy(data);
    let title = html_escape(site.title.trim());
    let announcement = site.announcement.trim();
    let announcement = if announcement.is_empty() {
        DEFAULT_ANNOUNCEMENT
    } else {
        announcement
    };

    template
        .replace("{{SITE_TITLE}}", &title)
        .replace("{{SITE_ANNOUNCEMENT}}", &html_escape(announcement))
        .into_bytes()
}

fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn asset_response(
    path: &str,
    length: usize,
    body: Body,
    is_head: bool,
    is_index: bool,
) -> Response {
    let body = if is_head { Body::empty() } else { body };
    let mut response = Response::new(body);
    let headers = response.headers_mut();

    headers.insert(header::CONTENT_TYPE, content_type(path));
    headers.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&length.to_string())
            .unwrap_or_else(|_| HeaderValue::from_static("0")),
    );

    let cache = if is_index {
        "no-store, no-cache, must-revalidate"
    } else {
        "no-cache"
    };
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));

    response
}

fn content_type(path: &str) -> HeaderValue {
    let extension = path.rsplit('.').next().unwrap_or("");
    let value = match extension {
        "html" => "text/html; charset=utf-8".to_string(),
        "css" => "text/css; charset=utf-8".to_string(),
        "js" => "application/javascript; charset=utf-8".to_string(),
        "json" => "application/json; charset=utf-8".to_string(),
        "txt" => "text/plain; charset=utf-8".to_string(),
        "png" => "image/png".to_string(),
        "ico" => "image/x-icon".to_string(),
        _ => mime_guess::from_path(path)
            .first_or_octet_stream()
            .to_string(),
    };

    HeaderValue::from_str(&value)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_uptime_correctly() {
        assert_eq!(format_uptime(-10), "00:00:00");
        assert_eq!(format_uptime(0), "00:00:00");
        assert_eq!(format_uptime(3661), "01:01:01");
        assert_eq!(format_uptime(86_400), "1 天");
        assert_eq!(format_uptime(200_000), "2 天");
    }

    #[test]
    fn sanitizes_asset_paths() {
        assert_eq!(sanitize_asset_path("/"), Some("index.html".to_string()));
        assert_eq!(
            sanitize_asset_path("/css/light.css"),
            Some("css/light.css".to_string())
        );
        assert_eq!(sanitize_asset_path("/../Cargo.toml"), None);
        assert_eq!(sanitize_asset_path("/.gitignore"), None);
        assert_eq!(sanitize_asset_path("/json/.gitignore"), None);
        assert_eq!(sanitize_asset_path("/%2e%2e/Cargo.toml"), None);
        assert_eq!(sanitize_asset_path("relative/path"), None);
    }

    #[test]
    fn escapes_html_in_rendered_index() {
        let site = Site {
            title: "<Script> & \"Title\"".to_string(),
            announcement: String::new(),
        };
        let rendered = String::from_utf8(render_index(
            &site,
            b"<title>{{SITE_TITLE}}</title><p>{{SITE_ANNOUNCEMENT}}</p>",
        ))
        .expect("utf8");
        assert_eq!(
            rendered,
            "<title>&lt;Script&gt; &amp; &quot;Title&quot;</title><p>欢迎使用 ServerStatus-Plus</p>"
        );
    }
}
