//! Dedicated loopback `PreviewHost` on its own TCP port (`127.0.0.1:0` — Design Doc §1.2, §1.6, §1.8).
//!
//! Serves ALL preview resources from a single isolated origin distinct from `ws_bridge`:
//! - `GET /` & `GET /index.html` (fresh per-load CSP `nonce` + `HttpOnly; SameSite=Strict` cookie)
//! - `GET /bundle/*` (`bundle.js`, `bundle.js.map`, `styles.css`)
//! - `GET /__ac/asset/<hash>` (static workspace assets)
//! - `GET /npm/<spec>` (`EsmMirror` cache-first CDN proxy)
//! - `GET /__ac/lock/resolve?pkg=<name>&range=<semver>`
//! - `POST /__ac/cache/prefetch`
//! - `DELETE /__ac/cache`
//! - `GET /__ac/events?token=<token>` (WebSocket console bridge & reload/CSS-hot-swap push)

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

use crate::events::EventBus;
use crate::preview::esm_mirror::{EsmMirror, EsmMirrorError};
use crate::preview::events::{ingest_preview_client_event, PreviewServerPush};
use crate::preview::lock::LockResolver;

const MAX_HTTP_HEADER_BYTES: usize = 32 * 1024;
const HTTP_READ_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct PreviewHostConfig {
    pub workspace_id: String,
    pub network_blocked: bool,
    pub registry_base_override: Option<String>,
}

impl PreviewHostConfig {
    pub fn new(workspace_id: impl Into<String>) -> Self {
        Self {
            workspace_id: workspace_id.into(),
            network_blocked: false,
            registry_base_override: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PublishedPreview {
    pub index_html: String,
    pub bundle_js: String,
    pub sourcemap_json: Option<String>,
    pub extra_css: Option<String>,
    /// asset hash -> (content_type, bytes)
    pub assets: BTreeMap<String, (String, Vec<u8>)>,
    pub css_only: bool,
}

/// Generates a 256-bit cryptographically unguessable hex token / CSP nonce.
pub fn generate_random_hex_token() -> String {
    let mut h = Sha256::new();
    h.update(uuid::Uuid::new_v4().as_bytes());
    h.update(uuid::Uuid::now_v7().as_bytes());
    h.update(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos().to_le_bytes())
            .unwrap_or([0u8; 16]),
    );
    hex::encode(h.finalize())
}

/// Builds the exact Design Doc §1.8 HTTP `Content-Security-Policy` header.
pub fn build_preview_csp(preview_port: u16, nonce: &str, network_blocked: bool) -> String {
    let connect_src = if network_blocked {
        format!("'self' ws://127.0.0.1:{preview_port}")
    } else {
        format!("'self' ws://127.0.0.1:{preview_port} http://127.0.0.1:* https: wss:")
    };
    format!(
        "default-src 'self'; script-src 'self' 'nonce-{nonce}'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; font-src 'self' data: https:; worker-src 'self' blob:; connect-src {connect_src}; frame-src 'none'; object-src 'none'; base-uri 'self'"
    )
}

/// Injects `nonce="<nonce>"` into `<script type="importmap">` and `<script data-ac-shim=...>`
/// (as well as replacing any `{{AC_NONCE}}` placeholder) so inline preview scripts pass CSP.
pub fn inject_nonce_into_html(html: &str, nonce: &str) -> String {
    let mut out = html.replace("{{AC_NONCE}}", nonce);
    out = out.replace(
        "<script type=\"importmap\">",
        &format!("<script type=\"importmap\" nonce=\"{nonce}\">"),
    );
    out = out.replace(
        "<script data-ac-shim=\"1\">",
        &format!("<script data-ac-shim=\"1\" nonce=\"{nonce}\">"),
    );
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

struct HostInner {
    port: u16,
    token: String,
    workspace_id: RwLock<String>,
    network_blocked: RwLock<bool>,
    published: RwLock<PublishedPreview>,
    mirror: Arc<EsmMirror>,
    event_bus: Arc<EventBus>,
    lock_resolver: LockResolver,
    push_tx: broadcast::Sender<String>,
}

pub struct PreviewHost {
    inner: Arc<HostInner>,
    shutdown: CancellationToken,
}

impl PreviewHost {
    pub async fn start(
        cfg: PreviewHostConfig,
        mirror: Arc<EsmMirror>,
        event_bus: Arc<EventBus>,
    ) -> anyhow::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let port = listener.local_addr()?.port();
        let token = generate_random_hex_token();
        let (push_tx, _) = broadcast::channel::<String>(64);
        let lock_resolver = match cfg.registry_base_override {
            Some(base) => LockResolver::with_registry_base(base),
            None => LockResolver::default(),
        };

        let inner = Arc::new(HostInner {
            port,
            token,
            workspace_id: RwLock::new(cfg.workspace_id),
            network_blocked: RwLock::new(cfg.network_blocked),
            published: RwLock::new(PublishedPreview::default()),
            mirror,
            event_bus,
            lock_resolver,
            push_tx,
        });
        let shutdown = CancellationToken::new();

        let accept_inner = Arc::clone(&inner);
        let accept_cancel = shutdown.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = accept_cancel.cancelled() => break,
                    res = listener.accept() => {
                        let Ok((stream, _peer)) = res else { break };
                        let conn_inner = Arc::clone(&accept_inner);
                        let conn_cancel = accept_cancel.child_token();
                        tokio::spawn(async move {
                            let _ = handle_preview_connection(stream, conn_inner, conn_cancel).await;
                        });
                    }
                }
            }
        });

        Ok(Self { inner, shutdown })
    }

    pub fn port(&self) -> u16 {
        self.inner.port
    }

    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.inner.port)
    }

    pub fn token(&self) -> &str {
        &self.inner.token
    }

    pub fn set_network_blocked(&self, blocked: bool) {
        if let Ok(mut guard) = self.inner.network_blocked.write() {
            *guard = blocked;
        }
    }

    pub fn set_workspace_id(&self, workspace_id: impl Into<String>) {
        if let Ok(mut guard) = self.inner.workspace_id.write() {
            *guard = workspace_id.into();
        }
    }

    pub fn publish_bundle(&self, preview: PublishedPreview) {
        let css_only = preview.css_only;
        let extra_css = preview.extra_css.clone();
        if let Ok(mut guard) = self.inner.published.write() {
            *guard = preview;
        }
        if css_only {
            if let Some(css) = extra_css {
                self.broadcast_css_update("ac-preview-styles", &css);
                return;
            }
        }
        self.broadcast_reload();
    }

    pub fn broadcast_reload(&self) {
        if let Ok(text) = serde_json::to_string(&PreviewServerPush::Reload) {
            let _ = self.inner.push_tx.send(text);
        }
    }

    pub fn broadcast_css_update(&self, id: &str, css: &str) {
        let msg = PreviewServerPush::CssUpdate {
            id: id.to_string(),
            css: css.to_string(),
        };
        if let Ok(text) = serde_json::to_string(&msg) {
            let _ = self.inner.push_tx.send(text);
        }
    }

    pub fn shutdown(&self) {
        self.shutdown.cancel();
    }
}

impl Drop for PreviewHost {
    fn drop(&mut self) {
        self.shutdown.cancel();
    }
}

async fn handle_preview_connection(
    mut stream: TcpStream,
    inner: Arc<HostInner>,
    cancel: CancellationToken,
) -> anyhow::Result<()> {
    let mut peek = [0u8; 64];
    let n = tokio::time::timeout(HTTP_READ_TIMEOUT, stream.peek(&mut peek)).await??;
    let head = std::str::from_utf8(&peek[..n]).unwrap_or("");
    if head.starts_with("GET /__ac/events") {
        return handle_events_ws(stream, inner, cancel).await;
    }

    let raw_req = read_http_request(&mut stream).await?;
    let Some(ParsedHttpRequest {
        method,
        target,
        headers,
        body,
    }) = parse_http_request(&raw_req)
    else {
        write_http_response(
            &mut stream,
            400,
            "Bad Request",
            "text/plain; charset=utf-8",
            &[],
            b"bad request",
        )
        .await?;
        return Ok(());
    };

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (target.as_str(), None),
    };

    match (method.as_str(), path) {
        ("GET", "/") | ("GET", "/index.html") => {
            let html_template = inner
                .published
                .read()
                .map(|p| p.index_html.clone())
                .unwrap_or_default();
            let nonce = generate_random_hex_token();
            let blocked = inner.network_blocked.read().map(|b| *b).unwrap_or(false);
            let csp = build_preview_csp(inner.port, &nonce, blocked);
            let rendered = inject_nonce_into_html(&html_template, &nonce);
            let cookie = format!(
                "ac_preview_token={}; HttpOnly; SameSite=Strict; Path=/",
                inner.token
            );
            let extra_headers = [
                ("Content-Security-Policy", csp.as_str()),
                ("Set-Cookie", cookie.as_str()),
                ("Cache-Control", "no-store"),
                ("X-Content-Type-Options", "nosniff"),
            ];
            write_http_response(
                &mut stream,
                200,
                "OK",
                "text/html; charset=utf-8",
                &extra_headers,
                rendered.as_bytes(),
            )
            .await?;
        }
        ("GET", "/favicon.ico") => {
            write_http_response(&mut stream, 204, "No Content", "image/x-icon", &[], &[]).await?;
        }
        ("GET", p) if p.starts_with("/bundle/") => {
            let name = &p["/bundle/".len()..];
            let published = inner
                .published
                .read()
                .map(|g| g.clone())
                .unwrap_or_default();
            match name {
                "bundle.js" => {
                    write_http_response(
                        &mut stream,
                        200,
                        "OK",
                        "application/javascript; charset=utf-8",
                        &[
                            ("Cache-Control", "no-store"),
                            ("X-Content-Type-Options", "nosniff"),
                        ],
                        published.bundle_js.as_bytes(),
                    )
                    .await?;
                }
                "bundle.js.map" => {
                    if let Some(map) = published.sourcemap_json {
                        write_http_response(
                            &mut stream,
                            200,
                            "OK",
                            "application/json; charset=utf-8",
                            &[("Cache-Control", "no-store")],
                            map.as_bytes(),
                        )
                        .await?;
                    } else {
                        write_http_response(
                            &mut stream,
                            404,
                            "Not Found",
                            "text/plain",
                            &[],
                            b"no map",
                        )
                        .await?;
                    }
                }
                "styles.css" => {
                    let css = published.extra_css.unwrap_or_default();
                    write_http_response(
                        &mut stream,
                        200,
                        "OK",
                        "text/css; charset=utf-8",
                        &[("Cache-Control", "no-store")],
                        css.as_bytes(),
                    )
                    .await?;
                }
                _ => {
                    write_http_response(
                        &mut stream,
                        404,
                        "Not Found",
                        "text/plain",
                        &[],
                        b"not found",
                    )
                    .await?;
                }
            }
        }
        ("GET", p) if p.starts_with("/__ac/asset/") => {
            let hash = &p["/__ac/asset/".len()..];
            let asset = inner
                .published
                .read()
                .ok()
                .and_then(|g| g.assets.get(hash).cloned());
            match asset {
                Some((ct, data)) => {
                    write_http_response(
                        &mut stream,
                        200,
                        "OK",
                        &ct,
                        &[("Cache-Control", "public, max-age=3600")],
                        &data,
                    )
                    .await?;
                }
                None => {
                    write_http_response(
                        &mut stream,
                        404,
                        "Not Found",
                        "text/plain",
                        &[],
                        b"asset not found",
                    )
                    .await?;
                }
            }
        }
        ("GET", p) if p.starts_with("/npm/") => {
            let spec = &p["/npm/".len()..];
            match inner.mirror.fetch_module(spec, query).await {
                Ok(res) => {
                    let cache_hdr = if res.from_cache { "HIT" } else { "MISS" };
                    write_http_response(
                        &mut stream,
                        200,
                        "OK",
                        &res.content_type,
                        &[
                            ("X-AC-Cache", cache_hdr),
                            ("Cache-Control", "public, max-age=31536000, immutable"),
                            ("X-Content-Type-Options", "nosniff"),
                        ],
                        &res.bytes,
                    )
                    .await?;
                }
                Err(EsmMirrorError::DisallowedHost(msg)) => {
                    write_http_response(
                        &mut stream,
                        403,
                        "Forbidden",
                        "text/plain; charset=utf-8",
                        &[],
                        msg.as_bytes(),
                    )
                    .await?;
                }
                Err(EsmMirrorError::OfflineNotCached(spec_str)) => {
                    let body = format!("ESM_NOT_CACHED {spec_str}");
                    write_http_response(
                        &mut stream,
                        503,
                        "Service Unavailable",
                        "text/plain; charset=utf-8",
                        &[],
                        body.as_bytes(),
                    )
                    .await?;
                }
                Err(EsmMirrorError::InvalidSpec(s)) => {
                    write_http_response(
                        &mut stream,
                        400,
                        "Bad Request",
                        "text/plain; charset=utf-8",
                        &[],
                        s.as_bytes(),
                    )
                    .await?;
                }
                Err(err) => {
                    let msg = err.to_string();
                    write_http_response(
                        &mut stream,
                        502,
                        "Bad Gateway",
                        "text/plain; charset=utf-8",
                        &[],
                        msg.as_bytes(),
                    )
                    .await?;
                }
            }
        }
        ("GET", "/__ac/lock/resolve") => {
            if !is_authorized(&headers, query, &inner.token) {
                write_http_response(
                    &mut stream,
                    401,
                    "Unauthorized",
                    "text/plain",
                    &[],
                    b"unauthorized",
                )
                .await?;
                return Ok(());
            }
            let pkg = query
                .and_then(|q| query_param(q, "pkg"))
                .unwrap_or_default();
            let range = query
                .and_then(|q| query_param(q, "range"))
                .unwrap_or_else(|| "latest".to_string());
            match inner.lock_resolver.resolve_package(&pkg, &range).await {
                Ok(version) => {
                    let payload = serde_json::json!({ "pkg": pkg, "version": version }).to_string();
                    write_http_response(
                        &mut stream,
                        200,
                        "OK",
                        "application/json; charset=utf-8",
                        &[],
                        payload.as_bytes(),
                    )
                    .await?;
                }
                Err(err) => {
                    write_http_response(
                        &mut stream,
                        502,
                        "Bad Gateway",
                        "text/plain",
                        &[],
                        err.as_bytes(),
                    )
                    .await?;
                }
            }
        }
        ("POST", "/__ac/cache/prefetch") => {
            if !is_authorized(&headers, query, &inner.token) {
                write_http_response(
                    &mut stream,
                    401,
                    "Unauthorized",
                    "text/plain",
                    &[],
                    b"unauthorized",
                )
                .await?;
                return Ok(());
            }
            let specs: Vec<String> = serde_json::from_slice::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("specs").cloned())
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default();
            let mirror = Arc::clone(&inner.mirror);
            tokio::spawn(async move {
                for spec in specs {
                    let (p, q) = match spec.split_once('?') {
                        Some((a, b)) => (a, Some(b)),
                        None => (spec.as_str(), None),
                    };
                    let _ = mirror.fetch_module(p, q).await;
                }
            });
            write_http_response(
                &mut stream,
                202,
                "Accepted",
                "application/json; charset=utf-8",
                &[],
                br#"{"queued":true}"#,
            )
            .await?;
        }
        ("DELETE", "/__ac/cache") => {
            if !is_authorized(&headers, query, &inner.token) {
                write_http_response(
                    &mut stream,
                    401,
                    "Unauthorized",
                    "text/plain",
                    &[],
                    b"unauthorized",
                )
                .await?;
                return Ok(());
            }
            match inner.mirror.clear_cache() {
                Ok(()) => {
                    write_http_response(
                        &mut stream,
                        200,
                        "OK",
                        "application/json; charset=utf-8",
                        &[],
                        br#"{"cleared":true}"#,
                    )
                    .await?;
                }
                Err(err) => {
                    let msg = err.to_string();
                    write_http_response(
                        &mut stream,
                        500,
                        "Internal Server Error",
                        "text/plain",
                        &[],
                        msg.as_bytes(),
                    )
                    .await?;
                }
            }
        }
        _ => {
            write_http_response(
                &mut stream,
                404,
                "Not Found",
                "text/plain",
                &[],
                b"not found",
            )
            .await?;
        }
    }

    Ok(())
}

async fn handle_events_ws(
    stream: TcpStream,
    inner: Arc<HostInner>,
    cancel: CancellationToken,
) -> anyhow::Result<()> {
    let expected = inner.token.clone();
    let ws_stream = tokio_tungstenite::accept_hdr_async(
        stream,
        move |req: &Request, response: Response| -> Result<Response, ErrorResponse> {
            let query_tok = req.uri().query().and_then(|q| query_param(q, "token"));
            let cookie_tok = req
                .headers()
                .get("cookie")
                .and_then(|v| v.to_str().ok())
                .and_then(extract_preview_cookie);
            let provided = query_tok.or(cookie_tok);
            match provided {
                Some(ref tok) if constant_time_eq(tok.as_bytes(), expected.as_bytes()) => {
                    Ok(response)
                }
                _ => {
                    let mut err = ErrorResponse::new(Some("Unauthorized".to_string()));
                    *err.status_mut() = StatusCode::UNAUTHORIZED;
                    Err(err)
                }
            }
        },
    )
    .await?;

    let (mut sink, mut rx) = ws_stream.split();
    let mut push_rx = inner.push_tx.subscribe();

    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                let _ = sink.close().await;
                break;
            }
            pushed = push_rx.recv() => {
                match pushed {
                    Ok(payload) => {
                        if sink.send(Message::Text(payload.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            incoming = rx.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        let ws_id = inner
                            .workspace_id
                            .read()
                            .map(|g| g.clone())
                            .unwrap_or_else(|_| "unknown".to_string());
                        let _ = ingest_preview_client_event(&inner.event_bus, &ws_id, text.as_str());
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
        }
    }
    Ok(())
}

fn is_authorized(headers: &BTreeMap<String, String>, query: Option<&str>, expected: &str) -> bool {
    if let Some(auth) = headers.get("authorization") {
        if let Some(tok) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            if constant_time_eq(tok.trim().as_bytes(), expected.as_bytes()) {
                return true;
            }
        }
    }
    if let Some(q) = query {
        if let Some(tok) = query_param(q, "token") {
            if constant_time_eq(tok.as_bytes(), expected.as_bytes()) {
                return true;
            }
        }
    }
    if let Some(cookie) = headers.get("cookie") {
        if let Some(tok) = extract_preview_cookie(cookie) {
            if constant_time_eq(tok.as_bytes(), expected.as_bytes()) {
                return true;
            }
        }
    }
    false
}

fn extract_preview_cookie(cookie_header: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some(val) = trimmed.strip_prefix("ac_preview_token=") {
            return Some(val.trim().to_string());
        }
    }
    None
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn read_http_request(stream: &mut TcpStream) -> anyhow::Result<Vec<u8>> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let n = tokio::time::timeout(HTTP_READ_TIMEOUT, stream.read(&mut chunk)).await??;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if header_end.is_none() {
            if let Some(pos) = find_header_end(&buf) {
                header_end = Some(pos);
                let head_str = String::from_utf8_lossy(&buf[..pos]);
                for line in head_str.lines().skip(1) {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_length =
                                v.trim().parse::<usize>().unwrap_or(0).min(1024 * 1024);
                        }
                    }
                }
            } else if buf.len() > MAX_HTTP_HEADER_BYTES {
                anyhow::bail!("HTTP headers exceeded limit");
            }
        }
        if let Some(end) = header_end {
            if buf.len() >= end + content_length {
                break;
            }
        }
    }
    Ok(buf)
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

struct ParsedHttpRequest {
    method: String,
    target: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn parse_http_request(raw: &[u8]) -> Option<ParsedHttpRequest> {
    let end = find_header_end(raw)?;
    let head = std::str::from_utf8(&raw[..end - 4]).ok()?;
    let mut lines = head.lines();
    let req_line = lines.next()?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let body = raw[end..].to_vec();
    Some(ParsedHttpRequest {
        method,
        target,
        headers,
        body,
    })
}

async fn write_http_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> anyhow::Result<()> {
    let mut header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        header.push_str(&format!("{k}: {v}\r\n"));
    }
    header.push_str("\r\n");
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await?;
    Ok(())
}
