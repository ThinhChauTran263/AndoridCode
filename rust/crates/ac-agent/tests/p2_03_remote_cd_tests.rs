//! P2-03 lát 6b (Thiết kế §0.3): on an SSH workspace (`RemoteSshBackend`, no `LOCAL_FS`) `cd` must
//! validate the directory on the REMOTE host through `WorkspaceFs::stat` and later relative paths
//! (file tools and the remote shell) must resolve against it. Runs against a REAL Docker
//! `lscr.io/linuxserver/openssh-server`.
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
        b"p2-03-remote-cd-test-master-key",
    ));
    key_store
        .import_and_store("p2-03-cd", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-03-cd".into(),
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
        session_id: "sess-p2-03-cd".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-p2-03-cd".to_string(),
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
fn remote_caps_expose_cd() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    assert!(
        defs.iter().any(|d| d.name == "cd" && d.remote_safe),
        "cd must be remote_safe after P2-03 slice 6b"
    );
    assert!(ac_tools::check_tool_remote_safety("cd", caps).is_ok());
}

#[tokio::test]
async fn live_remote_cd_validates_on_host_and_scopes_relative_paths() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-p2-03-cd-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(&ws("sub/deep/x.txt")?, b"REMOTE_DEEP\n")
        .await
        .ctx("seed x.txt")?;
    sftp.write_atomic(&ws("top.txt")?, b"top\n")
        .await
        .ctx("seed top.txt")?;

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");

    // 1. A directory that exists only on the host is accepted (the local placeholder has none).
    let (err, out) = run(&mut disp, "t1", "c1", "cd", r#"{"path":"sub"}"#).await;
    assert!(!err, "cd sub failed: {out}");
    assert!(
        !local_ws.join("sub").exists(),
        "cd must not touch the local disk"
    );

    // 2. Relative paths now resolve against the remote cwd.
    let (err, out) = run(&mut disp, "t1", "c2", "cd", r#"{"path":"deep"}"#).await;
    assert!(!err, "cd deep failed: {out}");
    let (err, out) = run(&mut disp, "t1", "c3", "read_file", r#"{"path":"x.txt"}"#).await;
    assert!(!err, "read_file after cd failed: {out}");
    assert!(out.contains("REMOTE_DEEP"), "{out}");

    // 3. The remote shell runs in the same directory.
    let (err, out) = run(&mut disp, "t1", "c4", "shell_exec", r#"{"command":"pwd"}"#).await;
    assert!(!err, "shell_exec failed: {out}");
    assert!(
        out.contains("sub/deep"),
        "shell must run in the remote cwd: {out}"
    );

    // 4. A file, a missing directory and a path without a directory are rejected cleanly.
    let (err, out) = run(&mut disp, "t1", "c5", "cd", r#"{"path":"x.txt"}"#).await;
    assert!(err, "cd into a file must fail: {out}");
    let (err, out) = run(&mut disp, "t1", "c6", "cd", r#"{"path":"nope"}"#).await;
    assert!(err, "cd into a missing dir must fail: {out}");

    // 5. Back up to the workspace root (".." that stays inside the workspace is allowed).
    let (err, out) = run(&mut disp, "t1", "c7", "cd", r#"{"path":"../.."}"#).await;
    assert!(!err, "cd ../.. failed: {out}");
    let (err, out) = run(&mut disp, "t1", "c8", "read_file", r#"{"path":"top.txt"}"#).await;
    assert!(!err, "read_file top.txt failed: {out}");
    assert!(out.contains("top"), "{out}");

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
