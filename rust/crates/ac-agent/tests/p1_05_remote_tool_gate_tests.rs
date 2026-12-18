//! P1-05 integration tests verifying that `ToolDispatcher` hides non-`remote_safe` tools
//! when the active `ExecutionBackend` lacks `Capabilities::LOCAL_FS`, and returns
//! `UnsupportedOnRemoteWorkspace` if invoked directly (single or batch).

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use ac_agent::{ApprovalBroker, EventEmitter, MemoryStore, ToolDispatcher};
use ac_backend::{
    BackendError, BackendKind, Capabilities, CommandOutput, CommandSpec, ExecutionBackend,
    FileSlice, LineRange, RuntimeBackendStatus,
};
use ac_protocol::v1::SessionEvent;
use ac_sandbox::ApprovalPolicy;
use ac_storage::Storage;
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
use async_trait::async_trait;
use tempfile::TempDir;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

struct RemoteOnlyBackend;

#[async_trait]
impl ExecutionBackend for RemoteOnlyBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::RemoteSsh
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::NODE
            | Capabilities::PYTHON
            | Capabilities::GLIBC
            | Capabilities::PLAY_ALLOWED
            | Capabilities::PERSISTENT_PTY
    }

    async fn status(&self) -> RuntimeBackendStatus {
        RuntimeBackendStatus::Ready
    }

    fn build_child_env(&self, extra: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        extra.clone()
    }

    async fn exec_command(
        &self,
        _spec: CommandSpec,
        _cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        Ok(CommandOutput {
            exit_code: 0,
            stdout: "remote-ok".to_string(),
            stderr: String::new(),
            timed_out: false,
            cancelled: false,
            suspected_phantom_kill: false,
        })
    }

    async fn read_file(
        &self,
        _path: &Path,
        _range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        Ok(FileSlice {
            content: "remote-file-contents".to_string(),
            total_lines: 1,
            sha256: "0".repeat(64),
        })
    }

    async fn write_file(&self, _path: &Path, _content: &[u8]) -> Result<(), BackendError> {
        Ok(())
    }
}

fn make_dispatcher(backend: Arc<dyn ExecutionBackend>) -> (TempDir, ToolDispatcher) {
    let dir = TempDir::new().expect("tempdir");
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(&ws).expect("mkdir ws");
    let storage = Storage::open(&dir.path().join("db.sqlite")).expect("open storage");
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-p1-05".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let disp = ToolDispatcher::new(
        "ws-p1-05".to_string(),
        ws,
        Vec::new(),
        ApprovalPolicy::default(),
        backend,
        cp,
        ApprovalBroker::default(),
        PreviewFeedbackStore::default(),
        MemoryStore::new(Some(storage)),
        None,
        None,
        emitter,
    )
    .expect("dispatcher");
    (dir, disp)
}

#[tokio::test]
async fn remote_backend_hides_non_remote_safe_tools_and_blocks_direct_and_batch_calls() {
    let (_dir, mut disp) = make_dispatcher(Arc::new(RemoteOnlyBackend));

    let schemas = disp.available_tool_schemas().await;
    let names: std::collections::HashSet<&str> = schemas.iter().map(|s| s.name.as_str()).collect();

    // Non-remote-safe tools must be hidden from LLM schemas on remote workspaces.
    // (P2-03 TEST_CHANGED: grep/glob/list_dir/git_status migrated to WorkspaceFs → now visible;
    // examples switched to tools still pending migration. See DECISIONS.md.
    // P2-03 lát 3 TEST_CHANGED: repo_map migrated to WorkspaceFs (D-010) → now visible; its role
    // as the local-only example is taken by `search_document`, also concurrency-safe.
    // P2-03 lát 5 TEST_CHANGED: open_document/search_document migrated to WorkspaceFs (D-012) →
    // now visible; the concurrency-safe local-only example is `lsp` (needs interactive stdio).)
    // P2-03 lát 6 TEST_CHANGED: apply_patch/multi_edit migrated to WorkspaceFs (D-013) → now
    // visible; hidden examples are the tools still local-only.
    // `cd` migrated too (D-013, slice 6b).
    // P2-03 lát 7 TEST_CHANGED: enter_worktree/exit_worktree migrated (D-017) → now visible.
    {
        let hidden = "lsp";
        assert!(
            !names.contains(hidden),
            "expected '{hidden}' to be hidden without Capabilities::LOCAL_FS"
        );
    }

    // Remote-safe tools stay exposed.
    for visible in [
        "read_file",
        "write_file",
        "shell_exec",
        "web_fetch",
        "grep",
        "glob",
        "list_dir",
        "git_status",
        "git_diff",
        "repo_map",
        "open_document",
        "search_document",
        "read_image",
        "apply_patch",
        "multi_edit",
        "cd",
    ] {
        assert!(
            names.contains(visible),
            "expected '{visible}' to remain visible on remote workspace"
        );
    }

    // Direct execute_tool invocation returns UnsupportedOnRemoteWorkspace naming the tool.
    let res = disp
        .execute_tool(
            "t1",
            "c1",
            "lsp",
            r#"{"operation":"diagnostics","path":"a.rs"}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(res.is_error, "direct local-only tool call must error");
    assert!(
        res.content.contains("UnsupportedOnRemoteWorkspace") && res.content.contains("lsp"),
        "unexpected error output: {}",
        res.content
    );

    // Batch concurrent read-only invocation also enforces the same guard.
    let batch = disp
        .execute_tool_batch(
            "t2",
            vec![
                (
                    "c2".to_string(),
                    "lsp".to_string(),
                    r#"{"operation":"hover","path":"a.rs","line":1,"character":1}"#.to_string(),
                ),
                (
                    "c3".to_string(),
                    "lsp".to_string(),
                    r#"{"operation":"diagnostics","path":"a.rs"}"#.to_string(),
                ),
            ],
            4,
            CancellationToken::new(),
        )
        .await;
    assert_eq!(batch.len(), 2);
    for (_, out) in &batch {
        assert!(out.is_error);
        assert!(
            out.content.contains("UnsupportedOnRemoteWorkspace"),
            "batch error output missing code: {}",
            out.content
        );
    }
}
