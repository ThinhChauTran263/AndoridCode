//! P2-03 (Thiết kế §0.3 bước 2: `search.rs` → `git.rs`): on an SSH workspace (`RemoteSshBackend`,
//! no `Capabilities::LOCAL_FS`) the agent tools `grep` / `glob` / `list_dir` must run through
//! `WorkspaceFs` (`search_text` / `list`) and `git_status` / `git_diff` through
//! `WorkspaceFs::git_exec`, operating on the REMOTE tree and never on the local placeholder dir.
//! Runs against a REAL Docker `lscr.io/linuxserver/openssh-server`.
//! Harness env: `ANDROIDCODE_TEST_SSH_PORT`, `ANDROIDCODE_TEST_SSH_KEY`, `ANDROIDCODE_TEST_SSH_REQUIRED=1`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_agent::{ApprovalBroker, EventEmitter, MemoryStore, ToolDispatcher};
use ac_backend::{
    EncryptedSshKeyStore, ExecutionBackend, HostKeyPolicy, KnownHostsStore, RemoteSshBackend,
    SftpFs, SshAuth, SshConnectConfig, SshCore, WorkspaceFs, WsPath,
};
use ac_protocol::v1::SessionEvent;
use ac_sandbox::ApprovalPolicy;
use ac_storage::Storage;
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
use tempfile::TempDir;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

type TestResult<T = ()> = Result<T, String>;

trait Ctx<T> {
    fn ctx(self, what: &str) -> TestResult<T>;
}

impl<T, E: std::fmt::Debug> Ctx<T> for Result<T, E> {
    fn ctx(self, what: &str) -> TestResult<T> {
        self.map_err(|e| format!("{what}: {e:?}"))
    }
}

const REMOTE_TOOLS: [&str; 5] = ["grep", "glob", "list_dir", "git_status", "git_diff"];

async fn live_core(dir: &TempDir) -> TestResult<Option<SshCore>> {
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        if std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_ok() {
            return Err(
                "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
                    .into(),
            );
        }
        return Ok(None);
    };
    let port: u16 = port_str.parse().ctx("valid test ssh port")?;
    let host = std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let user = std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into());
    let key_path =
        PathBuf::from(std::env::var("ANDROIDCODE_TEST_SSH_KEY").ctx("ANDROIDCODE_TEST_SSH_KEY")?);

    let known_hosts =
        Arc::new(KnownHostsStore::open(dir.path().join("known_hosts")).ctx("known_hosts")?);
    let probed = SshCore::probe_host_key(&host, port, Duration::from_secs(10))
        .await
        .ctx("probe host key")?;
    known_hosts
        .pin_host_key(&host, port, &probed.key_type, &probed.fingerprint_sha256)
        .ctx("pin host key")?;

    let key_pem = std::fs::read_to_string(&key_path).ctx("read ephemeral test key")?;
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"p2-03-remote-tools-test-master-key",
    ));
    key_store
        .import_and_store("p2-03", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-03".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = SshCore::new(cfg);
    core.connect().await.ctx("connect to docker sshd")?;
    Ok(Some(core))
}

async fn sh(core: &SshCore, cmd: &str) -> TestResult<i32> {
    let out = core
        .exec(
            cmd,
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await
        .ctx("remote exec")?;
    Ok(out.exit_code)
}

fn ws(p: &str) -> TestResult<WsPath> {
    WsPath::parse(p).ctx("valid ws path")
}

fn make_dispatcher(
    dir: &TempDir,
    backend: Arc<dyn ExecutionBackend>,
) -> TestResult<ToolDispatcher> {
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(&local_ws).ctx("mkdir ws")?;
    let storage = Storage::open(&dir.path().join("db.sqlite")).ctx("open storage")?;
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-p2-03".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-p2-03".to_string(),
        local_ws,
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
    .ctx("dispatcher")?;
    // Approval is not under test here; auto-approve so the tool body actually runs.
    disp.full_access_mode = true;
    Ok(disp)
}

/// Each tool call is bounded so a hang fails the test with the offending tool instead of blocking.
async fn run(disp: &mut ToolDispatcher, call: &str, tool: &str, args: &str) -> (bool, String) {
    let fut = disp.execute_tool("t1", call, tool, args, CancellationToken::new());
    match tokio::time::timeout(Duration::from_secs(30), fut).await {
        Ok(r) => (r.is_error, r.content),
        // A timeout must never pass as an "expected error" (e.g. invalid-regex case) → hard fail.
        Err(_) => panic!("TIMEOUT after 30s: tool={tool} args={args}"),
    }
}

#[test]
fn remote_caps_expose_migrated_search_and_git_tools() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    for name in REMOTE_TOOLS {
        assert!(
            defs.iter().any(|d| d.name == name && d.remote_safe),
            "{name} must be remote_safe after P2-03"
        );
        assert!(ac_tools::is_remote_safe_tool(name), "{name}");
        assert!(
            ac_tools::check_tool_remote_safety(name, caps).is_ok(),
            "{name}"
        );
    }
}

#[tokio::test]
async fn live_remote_grep_glob_list_dir_and_git_run_on_remote_tree_not_local_disk() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-p2-03-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(&ws("src/main.rs")?, b"fn needle_alpha() {}\n")
        .await
        .ctx("seed src/main.rs")?;
    sftp.write_atomic(&ws("docs/readme.md")?, b"hello remote\n")
        .await
        .ctx("seed docs/readme.md")?;
    sftp.write_atomic(&ws("node_modules/dep/index.js")?, b"needle_alpha\n")
        .await
        .ctx("seed node_modules")?;

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");
    std::fs::write(
        local_ws.join("local_only.rs"),
        b"fn needle_alpha_local() {}\n",
    )
    .ctx("seed local placeholder")?;

    // grep → WorkspaceFs::search_text on the host; skip dirs honoured; no local hits.
    let (err, out) = run(&mut disp, "c1", "grep", r#"{"pattern":"needle_alpha"}"#).await;
    assert!(!err, "grep failed: {out}");
    assert!(out.contains("src/main.rs:1:fn needle_alpha() {}"), "{out}");
    assert!(
        !out.contains("local_only"),
        "grep searched the LOCAL disk: {out}"
    );
    assert!(
        !out.contains("node_modules"),
        "grep must skip node_modules: {out}"
    );
    let (err, out) = run(&mut disp, "c1b", "grep", r#"{"pattern":"("}"#).await;
    assert!(err, "invalid regex must be an error: {out}");

    // glob → remote listing + globset match.
    let (err, out) = run(&mut disp, "c2", "glob", r#"{"pattern":"**/*.rs"}"#).await;
    assert!(!err, "glob failed: {out}");
    assert!(out.lines().any(|l| l == "src/main.rs"), "{out}");
    assert!(
        !out.contains("local_only"),
        "glob listed the LOCAL disk: {out}"
    );
    let (err, out) = run(&mut disp, "c2b", "glob", r#"{"pattern":"**/*.zzz"}"#).await;
    assert!(!err, "{out}");
    assert!(out.contains("No matching files found."), "{out}");

    // list_dir → WorkspaceFs::list (dirs first, "name/" and "path (N B)").
    let (err, out) = run(&mut disp, "c3", "list_dir", "{}").await;
    assert!(!err, "list_dir failed: {out}");
    assert!(out.lines().any(|l| l == "src/"), "{out}");
    assert!(out.lines().any(|l| l == "docs/readme.md (13 B)"), "{out}");
    assert!(
        !out.contains("local_only"),
        "list_dir listed the LOCAL disk: {out}"
    );
    let (err, out) = run(&mut disp, "c3b", "list_dir", r#"{"path":"src"}"#).await;
    assert!(!err, "{out}");
    // Same as the local tool: entries are relative to the listed directory.
    assert!(out.lines().any(|l| l == "main.rs (21 B)"), "{out}");
    let (err, out) = run(&mut disp, "c3c", "list_dir", r#"{"path":"../etc"}"#).await;
    assert!(err, "`..` escape must be rejected (I-6): {out}");

    // git_status / git_diff → WorkspaceFs::git_exec on the host.
    let git = format!(
        "cd {root} && git init -q && git -c user.email=t@example.invalid -c user.name=t add src/main.rs \
         && git -c user.email=t@example.invalid -c user.name=t commit -q -m init"
    );
    assert_eq!(sh(&core, &git).await?, 0, "remote git init/commit");
    sftp.write_atomic(&ws("src/main.rs")?, b"fn needle_changed() {}\n")
        .await
        .ctx("modify src/main.rs")?;
    let (err, out) = run(&mut disp, "c4", "git_status", "{}").await;
    assert!(!err, "git_status failed: {out}");
    assert!(out.contains("branch: "), "{out}");
    assert!(out.lines().any(|l| l == ".M src/main.rs"), "{out}");
    assert!(!out.contains("Not a git repository"), "{out}");
    let (err, out) = run(&mut disp, "c5", "git_diff", r#"{"path":"src/main.rs"}"#).await;
    assert!(!err, "git_diff failed: {out}");
    assert!(out.contains("+fn needle_changed() {}"), "{out}");
    assert!(out.contains("-fn needle_alpha() {}"), "{out}");
    assert!(
        !local_ws.join(".git").exists(),
        "git must never run against the LOCAL placeholder dir"
    );

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
