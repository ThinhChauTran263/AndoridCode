//! P1-11 security isolation tests:
//! - ws_bridge accepts Authorization: Bearer <token> and ?token=<token> for app origin
//! - ws_bridge rejects invalid/missing token (401)
//! - ws_bridge rejects ANY request with preview Origin (`http://127.0.0.1:<port>`, `null`, or
//!   explicitly blocked origin) even when a valid token is supplied (403).

use std::sync::Arc;

use ac_zcode_bridge::{BridgeServerConfig, NoopLocalBackend, ZCodeBridgeServer};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::{AUTHORIZATION, ORIGIN};

#[tokio::test]
async fn ws_bridge_rejects_preview_origin_even_with_valid_token_and_supports_bearer_auth() {
    let handle = ZCodeBridgeServer::start_with_config(
        Arc::new(NoopLocalBackend),
        BridgeServerConfig::default(),
    )
    .await
    .expect("start bridge");
    handle.block_preview_origin("http://localhost:45999");

    // 1. Missing/wrong token -> rejected.
    let s1 = TcpStream::connect(format!("127.0.0.1:{}", handle.port))
        .await
        .expect("tcp");
    let r1 = tokio_tungstenite::client_async(
        format!("ws://127.0.0.1:{}/?token=bad-token", handle.port),
        s1,
    )
    .await;
    assert!(r1.is_err(), "wrong token must be rejected");

    // 2. Valid token via Authorization: Bearer with Android app WebViewAssetLoader Origin -> ACCEPTED.
    let s2 = TcpStream::connect(format!("127.0.0.1:{}", handle.port))
        .await
        .expect("tcp");
    let mut req2 = format!("ws://127.0.0.1:{}/", handle.port)
        .into_client_request()
        .expect("req");
    req2.headers_mut().insert(
        AUTHORIZATION,
        format!("Bearer {}", handle.token).parse().expect("hdr"),
    );
    req2.headers_mut().insert(
        ORIGIN,
        "https://appassets.androidplatform.net"
            .parse()
            .expect("hdr"),
    );
    let r2 = tokio_tungstenite::client_async(req2, s2).await;
    assert!(
        r2.is_ok(),
        "appassets origin + Bearer token must succeed: {:?}",
        r2.err()
    );

    // 3. Valid token WITH PreviewHost loopback Origin (http://127.0.0.1:45123) -> REJECTED!
    let s3 = TcpStream::connect(format!("127.0.0.1:{}", handle.port))
        .await
        .expect("tcp");
    let mut req3 = format!("ws://127.0.0.1:{}/?token={}", handle.port, handle.token)
        .into_client_request()
        .expect("req");
    req3.headers_mut()
        .insert(ORIGIN, "http://127.0.0.1:45123".parse().expect("hdr"));
    let r3 = tokio_tungstenite::client_async(req3, s3).await;
    assert!(
        r3.is_err(),
        "PreviewHost origin must be rejected even with valid token"
    );

    // 4. Valid token WITH Origin: null (sandboxed iframe) -> REJECTED!
    let s4 = TcpStream::connect(format!("127.0.0.1:{}", handle.port))
        .await
        .expect("tcp");
    let mut req4 = format!("ws://127.0.0.1:{}/?token={}", handle.port, handle.token)
        .into_client_request()
        .expect("req");
    req4.headers_mut()
        .insert(ORIGIN, "null".parse().expect("hdr"));
    let r4 = tokio_tungstenite::client_async(req4, s4).await;
    assert!(r4.is_err(), "null origin must be rejected");

    // 5. Valid token WITH explicitly blocked origin -> REJECTED!
    let s5 = TcpStream::connect(format!("127.0.0.1:{}", handle.port))
        .await
        .expect("tcp");
    let mut req5 = format!("ws://127.0.0.1:{}/?token={}", handle.port, handle.token)
        .into_client_request()
        .expect("req");
    req5.headers_mut()
        .insert(ORIGIN, "http://localhost:45999".parse().expect("hdr"));
    let r5 = tokio_tungstenite::client_async(req5, s5).await;
    assert!(
        r5.is_err(),
        "explicitly blocked preview origin must be rejected"
    );

    handle.stop();
}
