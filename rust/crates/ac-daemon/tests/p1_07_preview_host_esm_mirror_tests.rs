//! P1-07 integration tests: PreviewHost (dedicated loopback port), EsmMirror (index.sqlite,
//! content-addressable blobs, SHA-256 verification & corrupt-blob redownload, 3-CDN host allowlist,
//! import rewriting to /npm/, LRU quota with protected hashes, offline ESM_NOT_CACHED),
//! LockResolver (semver -> exact version in .androidcode/preview-lock.json via WorkspaceFs),
//! and /__ac/events WebSocket console/reload bridge.

use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use ac_backend::LocalFs;
use ac_daemon::events::{EventBus, RuntimeEventKind};
use ac_daemon::preview::{
    rewrite_esm_cdn_imports, validate_cdn_host, EsmMirror, EsmMirrorConfig, LockResolver,
    PreviewHost, PreviewHostConfig, PreviewLock, PublishedPreview, ALLOWED_CDN_HOSTS,
};
use futures::{SinkExt, StreamExt};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

/// Tiny mock HTTP server simulating esm.sh + npm registry for deterministic local tests.
async fn spawn_mock_cdn() -> (String, Arc<AtomicUsize>, CancellationToken) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock cdn");
    let port = listener.local_addr().expect("addr").port();
    let hits = Arc::new(AtomicUsize::new(0));
    let cancel = CancellationToken::new();

    let hits_bg = Arc::clone(&hits);
    let cancel_bg = cancel.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = cancel_bg.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((mut sock, _)) = accepted else { break };
                    let hits_req = Arc::clone(&hits_bg);
                    tokio::spawn(async move {
                        let mut buf = [0u8; 4096];
                        let n = sock.read(&mut buf).await.unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req
                            .lines()
                            .next()
                            .and_then(|l| l.split_whitespace().nth(1))
                            .unwrap_or("/");
                        hits_req.fetch_add(1, Ordering::SeqCst);

                        let (status, ct, body) = match path {
                            "/react@19.0.0" | "/react@19.0.0?dev&target=es2022" => (
                                "200 OK",
                                "application/javascript; charset=utf-8",
                                r#"import { h } from "https://esm.sh/v135/react-internal@19.0.0/es2022/react.mjs";
import * as sub from "/v135/shared.mjs";
export const version = "19.0.0";
export default { version, h, sub };"#.to_string(),
                            ),
                            "/big-a@1.0.0" => (
                                "200 OK",
                                "application/javascript; charset=utf-8",
                                format!("export const a = '{}';", "A".repeat(80)),
                            ),
                            "/big-b@1.0.0" => (
                                "200 OK",
                                "application/javascript; charset=utf-8",
                                format!("export const b = '{}';", "B".repeat(80)),
                            ),
                            "/big-c@1.0.0" => (
                                "200 OK",
                                "application/javascript; charset=utf-8",
                                format!("export const c = '{}';", "C".repeat(80)),
                            ),
                            "/registry/react" => (
                                "200 OK",
                                "application/json",
                                r#"{"name":"react","dist-tags":{"latest":"19.0.2"},"versions":{"18.3.1":{},"19.0.0":{},"19.0.2":{},"19.1.0-rc.1":{}}}"#.to_string(),
                            ),
                            "/registry/lucide-react" => (
                                "200 OK",
                                "application/json",
                                r#"{"name":"lucide-react","dist-tags":{"latest":"0.468.2"},"versions":{"0.467.0":{},"0.468.0":{},"0.468.2":{},"0.469.0":{}}}"#.to_string(),
                            ),
                            _ => ("404 Not Found", "text/plain", "not found".to_string()),
                        };

                        let resp = format!(
                            "HTTP/1.1 {status}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = sock.write_all(resp.as_bytes()).await;
                    });
                }
            }
        }
    });

    (format!("http://127.0.0.1:{port}"), hits, cancel)
}

#[test]
fn cdn_allowlist_and_import_rewriting_work() {
    for allowed in ALLOWED_CDN_HOSTS {
        assert!(validate_cdn_host(allowed), "expected {allowed} allowed");
    }
    assert!(!validate_cdn_host("evil.example.com"));
    assert!(!validate_cdn_host("169.254.169.254"));
    assert!(!validate_cdn_host("esm.sh.evil.com"));

    let src = r#"import x from "https://esm.sh/react@19.0.0?target=es2022";
export * from "/v135/foo.mjs";
import y from 'https://cdn.jsdelivr.net/npm/dayjs@1.11.13/+esm';"#;
    let rewritten = rewrite_esm_cdn_imports(src, "esm.sh");
    assert!(
        rewritten.contains(r#"from "/npm/react@19.0.0?target=es2022""#),
        "rewritten={rewritten}"
    );
    assert!(
        rewritten.contains(r#"from "/npm/v135/foo.mjs""#),
        "rewritten={rewritten}"
    );
    assert!(
        rewritten.contains(r#"from '/npm/@cdn/cdn.jsdelivr.net/npm/dayjs@1.11.13/+esm'"#),
        "rewritten={rewritten}"
    );
}

#[tokio::test]
async fn preview_host_esm_mirror_cache_integrity_offline_allowlist_lru_and_ws_events() {
    let dir = TempDir::new().expect("tempdir");
    let cache_dir = dir.path().join("npm-esm");
    let (mock_base, hits, cdn_cancel) = spawn_mock_cdn().await;

    let mirror = Arc::new(
        EsmMirror::open(EsmMirrorConfig {
            cache_dir: cache_dir.clone(),
            max_bytes: 500 * 1024 * 1024,
            request_timeout_secs: 15,
            max_concurrent_fetches: 6,
            test_upstream_base: Some(mock_base.clone()),
        })
        .expect("open mirror"),
    );

    let event_bus = Arc::new(EventBus::new(64));
    let host = PreviewHost::start(
        PreviewHostConfig {
            workspace_id: "ws-p1-07".to_string(),
            network_blocked: false,
            registry_base_override: Some(format!("{mock_base}/registry")),
        },
        Arc::clone(&mirror),
        Arc::clone(&event_bus),
    )
    .await
    .expect("start PreviewHost");

    // Publish a minimal HTML + bundle + static asset.
    let mut assets = BTreeMap::new();
    assets.insert(
        "abc123".to_string(),
        ("image/svg+xml".to_string(), b"<svg/>".to_vec()),
    );
    host.publish_bundle(PublishedPreview {
        index_html: r#"<!doctype html><html><head><script type="importmap">{"imports":{"react":"/npm/react@19.0.0"}}</script><script data-ac-shim="1">console.log('shim');</script></head><body><div id="root"></div><script type="module" src="/bundle/bundle.js"></script></body></html>"#.to_string(),
        bundle_js: "console.log('bundle');".to_string(),
        sourcemap_json: Some(r#"{"version":3,"sources":["src/App.tsx"],"mappings":""}"#.to_string()),
        extra_css: Some("body { color: red; }".to_string()),
        assets,
        css_only: false,
    });

    let client = reqwest::Client::new();
    let base = host.origin();

    // 1. GET / sets HttpOnly SameSite=Strict cookie + CSP with fresh per-load nonce matching HTML.
    let r1 = client.get(format!("{base}/")).send().await.expect("GET /");
    assert_eq!(r1.status(), 200);
    let csp1 = r1
        .headers()
        .get("content-security-policy")
        .expect("CSP header")
        .to_str()
        .expect("csp str")
        .to_string();
    let cookie = r1
        .headers()
        .get("set-cookie")
        .expect("Set-Cookie header")
        .to_str()
        .expect("cookie str")
        .to_string();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
    assert!(csp1.contains("script-src 'self' 'nonce-"));
    assert!(csp1.contains(&format!("ws://127.0.0.1:{}", host.port())));
    let html1 = r1.text().await.expect("html1");
    assert!(
        html1.contains("nonce=\""),
        "HTML must inject nonce on inline scripts"
    );

    let r2 = client
        .get(format!("{base}/"))
        .send()
        .await
        .expect("GET / #2");
    let csp2 = r2
        .headers()
        .get("content-security-policy")
        .expect("CSP2")
        .to_str()
        .expect("csp2 str")
        .to_string();
    assert_ne!(csp1, csp2, "CSP nonce must rotate on every page load");

    // 2. GET /bundle/bundle.js & /__ac/asset/abc123.
    let b_resp = client
        .get(format!("{base}/bundle/bundle.js"))
        .send()
        .await
        .expect("bundle.js");
    assert_eq!(b_resp.status(), 200);
    assert!(b_resp.text().await.expect("text").contains("bundle"));

    let a_resp = client
        .get(format!("{base}/__ac/asset/abc123"))
        .send()
        .await
        .expect("asset");
    assert_eq!(a_resp.status(), 200);
    assert_eq!(a_resp.text().await.expect("svg"), "<svg/>");

    // 3. EsmMirror: first fetch hits mock CDN and rewrites imports to /npm/...
    let m1 = client
        .get(format!("{base}/npm/react@19.0.0"))
        .send()
        .await
        .expect("npm #1");
    assert_eq!(m1.status(), 200);
    let body1 = m1.text().await.expect("body1");
    assert!(body1.contains(r#"from "/npm/v135/react-internal@19.0.0/es2022/react.mjs""#));
    assert!(body1.contains(r#"from "/npm/v135/shared.mjs""#));
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // Second fetch served from SQLite/blob cache (zero additional CDN hit).
    let m2 = client
        .get(format!("{base}/npm/react@19.0.0"))
        .send()
        .await
        .expect("npm #2");
    assert_eq!(m2.status(), 200);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // 4. Corrupt blob on disk -> EsmMirror detects SHA-256 mismatch, deletes & redownloads!
    let blobs_root = cache_dir.join("blobs");
    let mut corrupted = 0usize;
    for entry in std::fs::read_dir(&blobs_root).expect("blobs dir").flatten() {
        if entry.path().is_dir() {
            for blob in std::fs::read_dir(entry.path()).expect("sub").flatten() {
                let mut bytes = std::fs::read(blob.path()).expect("read blob");
                bytes[0] ^= 0xFF;
                std::fs::write(blob.path(), bytes).expect("corrupt blob");
                corrupted += 1;
            }
        }
    }
    assert_eq!(corrupted, 1);
    let m3 = client
        .get(format!("{base}/npm/react@19.0.0"))
        .send()
        .await
        .expect("npm #3");
    assert_eq!(m3.status(), 200);
    assert_eq!(m3.text().await.expect("body3"), body1);
    assert_eq!(
        hits.load(Ordering::SeqCst),
        2,
        "corrupt blob must trigger redownload from CDN"
    );

    // 5. Disallowed host rejected with 403 Forbidden.
    let bad_host = client
        .get(format!("{base}/npm/@cdn/evil.example.com/pkg.js"))
        .send()
        .await
        .expect("bad host");
    assert_eq!(bad_host.status(), 403);

    // 6. Lock resolver resolves semver ranges via mock registry and writes preview-lock.json via WorkspaceFs.
    let resolver = LockResolver::with_registry_base(format!("{mock_base}/registry"));
    let ws_dir = dir.path().join("ws");
    std::fs::create_dir_all(&ws_dir).expect("mkdir ws");
    let fs = LocalFs::new(ws_dir);
    let mut deps = BTreeMap::new();
    deps.insert("react".to_string(), "^19.0.0".to_string());
    deps.insert("lucide-react".to_string(), "~0.468.0".to_string());
    let lock: PreviewLock = resolver
        .resolve_and_save(&fs, &deps)
        .await
        .expect("resolve lock");
    assert_eq!(lock.packages["react"].version, "19.0.2");
    assert_eq!(lock.packages["lucide-react"].version, "0.468.2");
    let reloaded = PreviewLock::load_from_fs(&fs)
        .await
        .expect("load lock")
        .expect("lock present");
    assert_eq!(reloaded, lock);

    // 7. WebSocket /__ac/events rejects bad token and accepts valid token -> feeds EventBus + receives reload.
    let bad_stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", host.port()))
        .await
        .expect("tcp connect");
    let bad_ws = tokio_tungstenite::client_async(
        format!(
            "ws://127.0.0.1:{}/__ac/events?token=wrong-token",
            host.port()
        ),
        bad_stream,
    )
    .await;
    assert!(bad_ws.is_err(), "WS with wrong token must be rejected");

    let good_stream = tokio::net::TcpStream::connect(format!("127.0.0.1:{}", host.port()))
        .await
        .expect("tcp connect");
    let (mut ws_stream, _) = tokio_tungstenite::client_async(
        format!(
            "ws://127.0.0.1:{}/__ac/events?token={}",
            host.port(),
            host.token()
        ),
        good_stream,
    )
    .await
    .expect("valid WS connect");
    ws_stream
        .send(Message::Text(
            r#"{"type":"error","message":"Boom","file":"src/App.tsx","line":7,"col":3,"stack":"Boom@src/App.tsx:7:3"}"#
                .into(),
        ))
        .await
        .expect("send error");
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    let evs = event_bus.recent_for_agent("ws-p1-07", None);
    assert!(
        evs.iter()
            .any(|e| e.event_type == RuntimeEventKind::PreviewRuntimeError
                && e.message.contains("Boom")),
        "EventBus must receive preview error from WS shim"
    );

    // Trigger CSS-only hot update and verify WS client receives it.
    host.broadcast_css_update("app-css", "body { color: green; }");
    let pushed = tokio::time::timeout(std::time::Duration::from_secs(2), ws_stream.next())
        .await
        .expect("ws push timeout")
        .expect("ws frame")
        .expect("ws ok");
    let txt = pushed.into_text().expect("text frame");
    assert!(
        txt.contains("css-update") && txt.contains("green"),
        "pushed={txt}"
    );

    // 8. Offline mode: stop mock CDN -> cached react@19.0.0 still 200 OK; uncached -> 503 ESM_NOT_CACHED!
    cdn_cancel.cancel();
    tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    let offline_hit = client
        .get(format!("{base}/npm/react@19.0.0"))
        .send()
        .await
        .expect("offline hit");
    assert_eq!(offline_hit.status(), 200);
    let offline_miss = client
        .get(format!("{base}/npm/not-cached-pkg@1.0.0"))
        .send()
        .await
        .expect("offline miss");
    assert_eq!(offline_miss.status(), 503);
    let miss_body = offline_miss.text().await.expect("miss body");
    assert!(
        miss_body.contains("ESM_NOT_CACHED not-cached-pkg@1.0.0"),
        "expected ESM_NOT_CACHED message, got: {miss_body}"
    );

    // 9. DELETE /__ac/cache clears cache.
    let del = client
        .delete(format!("{base}/__ac/cache"))
        .header("authorization", format!("Bearer {}", host.token()))
        .send()
        .await
        .expect("delete cache");
    assert_eq!(del.status(), 200);
    assert_eq!(mirror.total_cached_bytes().expect("bytes"), 0);

    host.shutdown();
}

#[tokio::test]
async fn esm_mirror_lru_eviction_preserves_protected_workspace_lock_blobs() {
    let dir = TempDir::new().expect("tempdir");
    let (mock_base, _hits, cdn_cancel) = spawn_mock_cdn().await;

    // Tiny quota (~200 bytes) so caching 3 ~100-byte modules forces LRU eviction.
    let mirror = EsmMirror::open(EsmMirrorConfig {
        cache_dir: dir.path().join("lru-cache"),
        max_bytes: 220,
        request_timeout_secs: 15,
        max_concurrent_fetches: 6,
        test_upstream_base: Some(mock_base),
    })
    .expect("open mirror");

    let a = mirror.fetch_module("big-a@1.0.0", None).await.expect("a");
    let mut protected = HashSet::new();
    protected.insert(a.sha256.clone());
    mirror.set_protected_hashes(protected);

    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    let _b = mirror.fetch_module("big-b@1.0.0", None).await.expect("b");
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    let _c = mirror.fetch_module("big-c@1.0.0", None).await.expect("c");

    // Protected blob `big-a` must survive LRU eviction while unprotected `big-b` is evicted.
    assert!(
        mirror.has_cached_key("esm.sh/big-a@1.0.0").expect("has a"),
        "protected active-workspace blob must not be evicted"
    );
    assert!(
        !mirror.has_cached_key("esm.sh/big-b@1.0.0").expect("has b"),
        "oldest unprotected blob should be evicted under quota"
    );

    cdn_cancel.cancel();
}
