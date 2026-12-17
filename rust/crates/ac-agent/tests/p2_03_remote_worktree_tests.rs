//! P2-03 lát 7 (Thiết kế §0.3): on an SSH workspace (`RemoteSshBackend`, no `LOCAL_FS`)
//! `enter_worktree` / `exit_worktree` must create, enter, gate and remove the Git worktree ON THE
//! REMOTE HOST (git via the backend, `.worktreeinclude` via `WorkspaceFs`) and never touch the local
//! placeholder disk (I-5). Runs against a REAL Docker `lscr.io/linuxserver/openssh-server`.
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
        b"p2-03-remote-wt-test-master-key",
    ));
    key_store
        .import_and_store("p2-03-wt", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-03-wt".into(),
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

async fn remote_text(sftp: &SftpFs, p: &str) -> TestResult<Option<String>> {
    match sftp.read(&ws(p)?).await {
        Ok(b) => Ok(Some(String::from_utf8_lossy(&b).into_owned())),
        Err(ac_backend::FsError::NotFound(_)) => Ok(None),
        Err(e) => Err(format!("read {p}: {e:?}")),
    }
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
        session_id: "sess-p2-03-wt".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-p2-03-wt".to_string(),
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

async fn run(
    disp: &mut ToolDispatcher,
    turn: &str,
    call: &str,
    tool: &str,
    args: &str,
) -> (bool, String) {
    let fut = disp.execute_tool(turn, call, tool, args, CancellationToken::new());
    match tokio::time::timeout(Duration::from_secs(60), fut).await {
        Ok(r) => (r.is_error, r.content),
        Err(_) => panic!("TIMEOUT after 60s: tool={tool} args={args}"),
    }
}

#[test]
fn remote_caps_expose_worktree_tools() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    for tool in ["enter_worktree", "exit_worktree"] {
        assert!(
            defs.iter().any(|d| d.name == tool && d.remote_safe),
            "{tool} must be remote_safe after P2-03 slice 7"
        );
        assert!(ac_tools::check_tool_remote_safety(tool, caps).is_ok());
    }
}

#[tokio::test]
async fn live_remote_worktree_enter_exit_run_on_host() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-p2-03-wt-{nanos}");
    let wt = format!("{root}/.androidcode/worktrees/wt1");
    assert_eq!(sh(&core, &format!("mkdir -p {root}/src")).await?, 0);
    let seed = format!(
        "cd {root} && git init -q && echo 'fn main' > src/main.rs && echo '.env.local' > .worktreeinclude \
         && git add src/main.rs .worktreeinclude \
         && git -c user.email=t@example.invalid -c user.name=t commit -q -m init \
         && echo LOCAL_ONLY_VALUE > .env.local"
    );
    assert_eq!(sh(&core, &seed).await?, 0, "seed remote git repo");

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");

    // 1. enter_worktree creates the worktree on the HOST and copies the `.worktreeinclude` file.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c1",
        "enter_worktree",
        r#"{"name":"wt1","branch":"feat-wt1"}"#,
    )
    .await;
    assert!(!err, "enter_worktree failed: {out}");
    assert!(
        out.contains(".env.local"),
        "include file not reported: {out}"
    );
    assert_eq!(sh(&core, &format!("test -f {wt}/src/main.rs")).await?, 0);
    assert_eq!(
        sh(&core, &format!("test -f {wt}/.env.local")).await?,
        0,
        "the .worktreeinclude file must be copied on the host"
    );
    assert!(
        !local_ws.join(".androidcode").exists(),
        "enter_worktree must never touch the local placeholder disk (I-5)"
    );

    // 2. The remote shell and the file tools now run inside the worktree.
    let (err, out) = run(&mut disp, "t1", "c2", "shell_exec", r#"{"command":"pwd"}"#).await;
    assert!(!err, "shell_exec failed: {out}");
    assert!(out.contains(".androidcode/worktrees/wt1"), "{out}");
    let (err, out) = run(
        &mut disp,
        "t1",
        "c3",
        "read_file",
        r#"{"path":"src/main.rs"}"#,
    )
    .await;
    assert!(!err, "read_file inside worktree failed: {out}");
    assert!(out.contains("fn main"), "{out}");

    // 3. Entering the same name again reuses the existing worktree.
    let (err, out) = run(&mut disp, "t1", "c4", "enter_worktree", r#"{"name":"wt1"}"#).await;
    assert!(!err, "re-enter failed: {out}");
    assert!(out.contains("reused"), "{out}");

    // 4. Unsafe names are rejected before anything runs.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c5",
        "enter_worktree",
        r#"{"name":"../evil"}"#,
    )
    .await;
    assert!(err, "traversal name must be rejected: {out}");

    // 5. exit_worktree without `remove` restores the previous directory and keeps the worktree.
    let (err, out) = run(&mut disp, "t1", "c6", "exit_worktree", "{}").await;
    assert!(!err, "exit_worktree failed: {out}");
    let (err, out) = run(&mut disp, "t1", "c7", "shell_exec", r#"{"command":"pwd"}"#).await;
    assert!(!err, "{out}");
    assert!(!out.contains("worktrees"), "cwd must be restored: {out}");
    assert_eq!(sh(&core, &format!("test -d {wt}")).await?, 0);

    // 6. Removal is gated by the DIRTY state of the HOST worktree (the copied .env.local is an
    //    untracked file there): without `force` it is blocked and the directory stays.
    let (err, _) = run(&mut disp, "t1", "c8", "enter_worktree", r#"{"name":"wt1"}"#).await;
    assert!(!err);
    let (err, out) = run(&mut disp, "t1", "c9", "exit_worktree", r#"{"remove":true}"#).await;
    assert!(
        err,
        "dirty worktree removal must be blocked without force: {out}"
    );
    assert_eq!(
        sh(&core, &format!("test -d {wt}")).await?,
        0,
        "blocked removal must leave the host worktree in place"
    );

    // 7. With `force` the host worktree is removed.
    let (err, _) = run(
        &mut disp,
        "t1",
        "c10",
        "enter_worktree",
        r#"{"name":"wt1"}"#,
    )
    .await;
    assert!(!err);
    let (err, out) = run(
        &mut disp,
        "t1",
        "c11",
        "exit_worktree",
        r#"{"remove":true,"force":true}"#,
    )
    .await;
    assert!(!err, "forced removal failed: {out}");
    assert_eq!(
        sh(&core, &format!("test -d {wt}")).await?,
        1,
        "the host worktree must be gone"
    );

    // 8. Exiting with no active worktree is a clean error.
    let (err, out) = run(&mut disp, "t1", "c12", "exit_worktree", "{}").await;
    assert!(err, "{out}");
    assert!(out.contains("Not currently inside"), "{out}");

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
