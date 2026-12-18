//! C14 / P4-04 daemon wiring (RED first): a real failing T1 command run through the daemon's routed
//! workspace backend becomes a pending proposal, listed/confirmed/dismissed via the `escalation.*` RPCs of
//! the `androidcode-extensions` channel. Confirming writes `.androidcode/compat.json` (and only then).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ac_backend::{
    AndroidRuntimePaths, CommandSpec, CompatStore, DistributionFlavor, LocalFs, ProcessLimits,
};
use ac_daemon::CoreDaemon;
use ac_storage::WorkspaceRecord;
use ac_zcode_bridge::{ChannelRouter, RpcValue};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

const CHANNEL: &str = "androidcode-extensions";
const WS_ID: &str = "ws-c14";

fn new_daemon(tmp: &TempDir) -> Arc<CoreDaemon> {
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    CoreDaemon::new(paths).unwrap()
}

fn add_workspace(daemon: &CoreDaemon, root: &Path) {
    daemon
        .storage
        .create_workspace(&WorkspaceRecord {
            id: WS_ID.into(),
            name: "c14".into(),
            root_path: root.display().to_string(),
            backend_kind: "local_pack".into(),
            created_at_ms: 1,
            last_opened_at_ms: 1,
        })
        .unwrap();
}

fn failing_spec(dir: &Path, stderr_line: &str) -> CommandSpec {
    std::fs::create_dir_all(dir).unwrap();
    let (program, args) = if cfg!(windows) {
        std::fs::write(
            dir.join("t.cmd"),
            format!("@echo {stderr_line} 1>&2\r\n@exit /b 1\r\n"),
        )
        .unwrap();
        ("cmd", vec!["/C".to_string(), "t.cmd".to_string()])
    } else {
        std::fs::write(
            dir.join("t.sh"),
            format!("echo '{stderr_line}' 1>&2\nexit 1\n"),
        )
        .unwrap();
        ("sh", vec!["t.sh".to_string()])
    };
    CommandSpec {
        program: program.into(),
        args,
        cwd: dir.to_path_buf(),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(20),
        limits: ProcessLimits::default(),
    }
}

async fn rpc(router: &ChannelRouter, method: &str, param: Value) -> Result<Value, String> {
    router
        .call(CHANNEL, method, vec![RpcValue::from_json(param)])
        .await
        .map(RpcValue::into_json)
        .map_err(|e| e.payload.message.clone())
}

#[tokio::test]
async fn failing_command_becomes_a_proposal_and_confirm_writes_compat_json() {
    let tmp = TempDir::new().unwrap();
    let daemon = new_daemon(&tmp);
    daemon
        .backend_router
        .set_distribution_flavor(DistributionFlavor::Sideload);
    let root = tmp.path().join("ws");
    std::fs::create_dir_all(&root).unwrap();
    add_workspace(&daemon, &root);
    let router = ChannelRouter::new(daemon.clone());

    let (_ws, backend) = daemon.resolve_workspace_backend(WS_ID).unwrap();
    let out = backend
        .exec_command(
            failing_spec(&root.join("apps").join("web"), "Illegal instruction"),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(out.exit_code, 1);

    let listed = rpc(&router, "escalation.list", json!({})).await.unwrap();
    let items = listed["pending"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{listed}");
    assert_eq!(items[0]["workspaceId"], WS_ID);
    assert_eq!(items[0]["cwd"], "apps/web");
    assert_eq!(items[0]["to"], "proot_linux");
    assert_eq!(items[0]["signature"], "Illegal instruction");
    assert!(items[0]["prompt"].as_str().unwrap().contains("Debian"));
    assert!(
        !root.join(".androidcode/compat.json").exists(),
        "a proposal must not write anything"
    );

    let done = rpc(
        &router,
        "escalation.confirm",
        json!({ "workspaceId": WS_ID, "cwd": "apps/web" }),
    )
    .await
    .unwrap();
    assert_eq!(done["confirmed"], true);
    let store = CompatStore::load(&LocalFs::new(root.clone())).await;
    assert_eq!(store.escalations.len(), 1);
    assert_eq!(store.escalations[0].reason_signature, "Illegal instruction");
    let after = rpc(&router, "escalation.list", json!({})).await.unwrap();
    assert!(after["pending"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn dismiss_and_unknown_confirm_never_write() {
    let tmp = TempDir::new().unwrap();
    let daemon = new_daemon(&tmp);
    daemon
        .backend_router
        .set_distribution_flavor(DistributionFlavor::Sideload);
    let root = tmp.path().join("ws");
    std::fs::create_dir_all(&root).unwrap();
    add_workspace(&daemon, &root);
    let router = ChannelRouter::new(daemon.clone());
    let (_ws, backend) = daemon.resolve_workspace_backend(WS_ID).unwrap();
    backend
        .exec_command(
            failing_spec(&root, "gyp ERR! stack"),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    let err = rpc(
        &router,
        "escalation.confirm",
        json!({ "workspaceId": WS_ID, "cwd": "apps/never-proposed" }),
    )
    .await
    .unwrap_err();
    assert!(err.contains("no pending escalation"), "{err}");

    let dismissed = rpc(
        &router,
        "escalation.dismiss",
        json!({ "workspaceId": WS_ID, "cwd": "" }),
    )
    .await
    .unwrap();
    assert_eq!(dismissed["dismissed"], true);
    assert!(!root.join(".androidcode/compat.json").exists());

    let unknown = rpc(
        &router,
        "escalation.confirm",
        json!({ "workspaceId": "nope", "cwd": "" }),
    )
    .await
    .unwrap_err();
    assert!(unknown.contains("unknown workspace"), "{unknown}");
}

#[tokio::test]
async fn play_daemon_never_lists_proposals() {
    let tmp = TempDir::new().unwrap();
    let daemon = new_daemon(&tmp);
    let root = tmp.path().join("ws");
    std::fs::create_dir_all(&root).unwrap();
    add_workspace(&daemon, &root);
    let router = ChannelRouter::new(daemon.clone());
    let (_ws, backend) = daemon.resolve_workspace_backend(WS_ID).unwrap();
    backend
        .exec_command(
            failing_spec(&root, "Illegal instruction"),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let listed = rpc(&router, "escalation.list", json!({})).await.unwrap();
    assert!(listed["pending"].as_array().unwrap().is_empty(), "{listed}");
}
