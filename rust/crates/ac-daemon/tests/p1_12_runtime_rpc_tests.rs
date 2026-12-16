//! P1-12 RPC bridge integration test verifying `androidcode-extensions`:
//! - `runtime.status`
//! - `runtime.snapshotWorkspace`
//! - `runtime.publishPreview` (serves live HTML+JS on dedicated PreviewHost)
//! - `runtime.getPreviewErrors`

use ac_backend::AndroidRuntimePaths;
use ac_daemon::events::{EventSeverity, RuntimeEvent, RuntimeEventKind};
use ac_daemon::CoreDaemon;
use ac_storage::WorkspaceRecord;
use ac_zcode_bridge::{ChannelRouter, RpcValue};
use chrono::Utc;
use serde_json::json;
use tempfile::TempDir;

#[tokio::test]
async fn androidcode_extensions_runtime_rpc_publishes_and_serves_live_preview() {
    let dir = TempDir::new().expect("tempdir");
    let ws_root = dir.path().join("ws-spa");
    std::fs::create_dir_all(ws_root.join("src")).expect("mkdir");
    std::fs::write(
        ws_root.join("package.json"),
        r#"{"dependencies":{"react":"19.0.0","react-dom":"19.0.0"}}"#,
    )
    .expect("pkg");
    std::fs::write(
        ws_root.join("index.html"),
        r#"<!doctype html><html><body><div id="root"></div><script type="module" src="/src/main.tsx"></script></body></html>"#,
    )
    .expect("html");
    std::fs::write(ws_root.join("src/main.tsx"), "export const v = 1;").expect("main");

    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".to_string(),
        files_dir: dir.path().join("files"),
        cache_dir: dir.path().join("cache"),
        native_lib_dir: dir.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths).expect("daemon");
    let now = Utc::now().timestamp_millis();
    daemon
        .storage
        .create_workspace(&WorkspaceRecord {
            id: "ws-rpc-12".to_string(),
            name: "ws-spa".to_string(),
            root_path: ws_root.to_string_lossy().to_string(),
            backend_kind: "local_pack".to_string(),
            created_at_ms: now,
            last_opened_at_ms: now,
        })
        .expect("create ws");

    let ws_path_str = ws_root.to_string_lossy().to_string();
    let router = ChannelRouter::new(daemon.clone());

    // 1. runtime.status
    let status_val = router
        .call(
            "androidcode-extensions",
            "runtime.status",
            vec![RpcValue::from_json(json!({
                "workspacePath": ws_path_str,
                "startPreview": true
            }))],
        )
        .await
        .expect("runtime.status");
    let status_json = status_val.into_json();
    assert_eq!(status_json["activeKind"], "web_spa");
    assert!(status_json["previewHost"]["port"].as_u64().unwrap_or(0) > 0);

    // 2. runtime.snapshotWorkspace
    let snap_val = router
        .call(
            "androidcode-extensions",
            "runtime.snapshotWorkspace",
            vec![RpcValue::from_json(json!({ "workspacePath": ws_path_str }))],
        )
        .await
        .expect("snapshot");
    let snap_json = snap_val.into_json();
    assert!(snap_json["files"]["package.json"].is_string());
    assert!(snap_json["files"]["src/main.tsx"].is_string());

    // 3. runtime.publishPreview -> GET from returned origin returns live HTML with CSP nonce!
    let pub_val = router
        .call(
            "androidcode-extensions",
            "runtime.publishPreview",
            vec![RpcValue::from_json(json!({
                "workspacePath": ws_path_str,
                "indexHtml": "<!doctype html><html><head><script type=\"importmap\">{\"imports\":{}}</script></head><body>OK_RPC_PREVIEW</body></html>",
                "bundleJs": "console.log('rpc-ok');",
                "cssOnly": false
            }))],
        )
        .await
        .expect("publishPreview");
    let pub_json = pub_val.into_json();
    let preview_url = pub_json["url"].as_str().expect("preview url");
    let body = reqwest::get(preview_url)
        .await
        .expect("GET preview")
        .text()
        .await
        .expect("text");
    assert!(body.contains("OK_RPC_PREVIEW"));
    assert!(body.contains("nonce=\""));

    // 4. runtime.getPreviewErrors
    daemon.event_bus.publish(RuntimeEvent::new(
        RuntimeEventKind::PreviewRuntimeError,
        "ws-rpc-12",
        "instant",
        EventSeverity::Error,
        "ReferenceError: x is not defined",
    ));
    let errs_val = router
        .call(
            "androidcode-extensions",
            "runtime.getPreviewErrors",
            vec![RpcValue::from_json(json!({ "workspacePath": ws_path_str }))],
        )
        .await
        .expect("getPreviewErrors");
    let errs_json = errs_val.into_json();
    assert_eq!(errs_json["events"].as_array().map(|a| a.len()), Some(1));

    daemon.shutdown_sessions().await;
}
