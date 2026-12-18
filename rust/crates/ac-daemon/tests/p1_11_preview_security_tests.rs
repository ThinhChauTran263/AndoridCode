//! P1-11 end-to-end daemon preview security tests:
//! - PreviewHost network_blocked mode shrinks CSP `connect-src` to `'self' ws://127.0.0.1:<port>`
//! - CoreDaemon starts PreviewHost on a port distinct from ws_bridge and blocks PreviewHost origin
//!   from authenticating against ws_bridge.

use ac_backend::AndroidRuntimePaths;
use ac_daemon::CoreDaemon;
use tempfile::TempDir;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::ORIGIN;

#[tokio::test]
async fn preview_host_is_port_isolated_csp_network_block_works_and_ws_bridge_rejects_preview_origin(
) {
    let dir = TempDir::new().expect("tempdir");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".to_string(),
        files_dir: dir.path().join("files"),
        cache_dir: dir.path().join("cache"),
        native_lib_dir: dir.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths).expect("daemon");

    let bridge = daemon.start_zcode_bridge().await.expect("start ws_bridge");
    let preview = daemon
        .ensure_preview_host("ws-sec")
        .await
        .expect("start PreviewHost");

    assert_ne!(
        bridge.port,
        preview.port(),
        "PreviewHost MUST bind a separate TCP port from ws_bridge"
    );

    // Enable network-blocked mode -> CSP connect-src must drop external https:/http://127.0.0.1:*.
    preview.set_network_blocked(true);
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("{}/", preview.origin()))
        .send()
        .await
        .expect("GET preview /");
    let csp = resp
        .headers()
        .get("content-security-policy")
        .expect("csp header")
        .to_str()
        .expect("str");
    assert!(
        csp.contains(&format!(
            "connect-src 'self' ws://127.0.0.1:{};",
            preview.port()
        )),
        "network-blocked CSP must restrict connect-src strictly: {csp}"
    );
    assert!(
        !csp.contains("https: wss:"),
        "blocked CSP must not allow https: wss:"
    );

    // Even if preview JS somehow tried to open ws_bridge with the real bridge token, Origin check blocks it.
    let sock = TcpStream::connect(format!("127.0.0.1:{}", bridge.port))
        .await
        .expect("tcp");
    let mut req = format!("ws://127.0.0.1:{}/?token={}", bridge.port, bridge.token)
        .into_client_request()
        .expect("req");
    req.headers_mut()
        .insert(ORIGIN, preview.origin().parse().expect("origin hdr"));
    let ws_res = tokio_tungstenite::client_async(req, sock).await;
    assert!(
        ws_res.is_err(),
        "ws_bridge must reject connections originating from PreviewHost"
    );

    bridge.stop();
    daemon.shutdown_sessions().await;
}
