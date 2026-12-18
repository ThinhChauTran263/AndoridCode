//! P1-12 integration tests for the 3 new runtime Agent/Bot tools:
//! - `preview(path?, network_blocked?)`: detects SPA vs Next.js/Nuxt SSR (suggesting backend tiers without crashing)
//! - `get_preview_errors(since_ms?, limit?)`: returns filtered, secret-redacted preview errors
//! - `runtime_status(cwd?)`: returns ProjectDetector kinds, active BackendKind, capabilities, and limits.

use std::sync::Arc;

use ac_agent::{ApprovalBroker, EventEmitter, MemoryStore, ToolDispatcher};
use ac_backend::{AndroidRuntimePaths, LocalPackBackend};
use ac_protocol::v1::SessionEvent;
use ac_sandbox::ApprovalPolicy;
use ac_storage::Storage;
use ac_tools::{
    builtin_tool_definitions, CheckpointStore, PreviewConsoleEntry, PreviewFeedbackStore,
};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

fn make_dispatcher(
    ws_dir: &std::path::Path,
    tmp: &TempDir,
) -> (ToolDispatcher, PreviewFeedbackStore) {
    let storage = Storage::open(&tmp.path().join("db.sqlite")).expect("open storage");
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-p1-12".to_string(),
        storage: storage.clone(),
        tx,
    };
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".to_string(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let backend = Arc::new(LocalPackBackend::new(paths));
    let cp = Arc::new(CheckpointStore::new(tmp.path().join("cp")));
    let preview_store = PreviewFeedbackStore::default();
    let disp = ToolDispatcher::new(
        "ws-p1-12".to_string(),
        ws_dir.to_path_buf(),
        Vec::new(),
        ApprovalPolicy::default(),
        backend,
        cp,
        ApprovalBroker::default(),
        preview_store.clone(),
        MemoryStore::new(Some(storage)),
        None,
        None,
        emitter,
    )
    .expect("dispatcher");
    (disp, preview_store)
}

#[tokio::test]
async fn agent_tools_preview_get_preview_errors_and_runtime_status_work_end_to_end() {
    let defs = builtin_tool_definitions();
    for name in ["preview", "get_preview_errors", "runtime_status"] {
        let def = defs
            .iter()
            .find(|d| d.name == name)
            .unwrap_or_else(|| panic!("missing builtin tool '{name}'"));
        assert!(def.remote_safe, "tool '{name}' must be remote_safe=true");
        assert!(
            def.concurrency_safe,
            "tool '{name}' must be concurrency_safe=true"
        );
    }

    // 1. React SPA workspace
    let tmp = TempDir::new().expect("tempdir");
    let spa_ws = tmp.path().join("react-spa");
    std::fs::create_dir_all(spa_ws.join("src")).expect("mkdir");
    std::fs::write(
        spa_ws.join("package.json"),
        r#"{"dependencies":{"react":"19.0.0","react-dom":"19.0.0"}}"#,
    )
    .expect("write pkg");
    std::fs::write(
        spa_ws.join("index.html"),
        r#"<!doctype html><html><body><div id="root"></div><script type="module" src="/src/main.tsx"></script></body></html>"#,
    )
    .expect("write html");
    std::fs::write(spa_ws.join("src/main.tsx"), "export const ok = true;").expect("write main");

    let (mut disp, preview_store) = make_dispatcher(&spa_ws, &tmp);

    let prev_out = disp
        .execute_tool("t1", "c1", "preview", "{}", CancellationToken::new())
        .await;
    assert!(
        !prev_out.is_error,
        "preview tool failed: {}",
        prev_out.content
    );
    let prev_json: Value = serde_json::from_str(&prev_out.content).expect("preview json");
    assert_eq!(prev_json["supported_in_tier0"], true);
    assert_eq!(prev_json["project_kind"], "web_spa");

    let status_out = disp
        .execute_tool("t1", "c2", "runtime_status", "{}", CancellationToken::new())
        .await;
    assert!(
        !status_out.is_error,
        "runtime_status failed: {}",
        status_out.content
    );
    let status_json: Value = serde_json::from_str(&status_out.content).expect("status json");
    assert_eq!(status_json["active_kind"], "web_spa");
    assert!(status_json["backend"].is_string());

    // Push two errors at different timestamps; query with since_ms filter and verify secret redaction.
    let secret = "sk-proj-agentSecretNeverExpose123456";
    preview_store.push(
        "ws-p1-12",
        PreviewConsoleEntry {
            level: "error".into(),
            message: "old error".into(),
            source_url: "src/App.tsx".into(),
            line_number: 2,
            timestamp_ms: 1_000,
        },
    );
    preview_store.push(
        "ws-p1-12",
        PreviewConsoleEntry {
            level: "error".into(),
            message: format!("new crash {secret}"),
            source_url: "src/App.tsx".into(),
            line_number: 14,
            timestamp_ms: 5_000,
        },
    );

    let errs_out = disp
        .execute_tool(
            "t1",
            "c3",
            "get_preview_errors",
            r#"{"since_ms":2000}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(
        !errs_out.is_error,
        "get_preview_errors failed: {}",
        errs_out.content
    );
    let errs_json: Value = serde_json::from_str(&errs_out.content).expect("errors json");
    assert_eq!(errs_json["count"], 1);
    assert!(
        !errs_out.content.contains(secret),
        "secret leaked in get_preview_errors"
    );

    // 2. Next.js SSR workspace -> preview returns UnsupportedProject with suggested tiers (no crash!)
    let tmp_next = TempDir::new().expect("tempdir next");
    let next_ws = tmp_next.path().join("nextjs-app");
    std::fs::create_dir_all(&next_ws).expect("mkdir next");
    std::fs::write(
        next_ws.join("package.json"),
        r#"{"dependencies":{"next":"15.1.0","react":"19.0.0"}}"#,
    )
    .expect("write next pkg");
    let (mut next_disp, _) = make_dispatcher(&next_ws, &tmp_next);
    let next_out = next_disp
        .execute_tool("t2", "c4", "preview", "{}", CancellationToken::new())
        .await;
    assert!(
        !next_out.is_error,
        "Next.js preview should return structured guidance, not crash"
    );
    let next_json: Value = serde_json::from_str(&next_out.content).expect("next json");
    assert_eq!(next_json["supported_in_tier0"], false);
    assert_eq!(next_json["error_code"], "UnsupportedProject");
    assert_eq!(next_json["project_kind"], "web_ssr");
    assert!(
        next_json["suggested_tiers"]
            .as_array()
            .map(|a| !a.is_empty())
            .unwrap_or(false),
        "must suggest alternate backends for Next.js"
    );
}
