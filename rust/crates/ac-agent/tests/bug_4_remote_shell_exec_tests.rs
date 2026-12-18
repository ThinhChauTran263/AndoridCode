//! BUG-4 (S0, I-5): on an SSH workspace (`RemoteSshBackend`, no `Capabilities::LOCAL_FS`) the agent
//! tool `shell_exec` must never start a LOCAL process or resolve `workdir` on the local disk:
//! - `run_in_background: true` must not run `sh -c`/`cmd /C` on the device (fail closed with
//!   `UnsupportedOnRemoteWorkspace` until jobs go through `ExecutionBackend::spawn`, or run remotely);
//! - `workdir` is a workspace-relative path checked on the REMOTE tree (WsPath, I-6);
//! - the shell is chosen by the backend (remote = POSIX `sh -c`), not by the host OS.
//!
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
        b"bug-4-remote-shell-exec-test-master-key",
    ));
    key_store
        .import_and_store("bug-4", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "bug-4".into(),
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

fn make_dispatcher(
    dir: &TempDir,
    backend: Arc<dyn ExecutionBackend>,
) -> TestResult<ToolDispatcher> {
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(&local_ws).ctx("mkdir ws")?;
    let storage = Storage::open(&dir.path().join("db.sqlite")).ctx("open storage")?;
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-bug-4".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-bug-4".to_string(),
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

/// Each tool call is bounded so a hang fails the test with the offending call instead of blocking.
async fn run(disp: &mut ToolDispatcher, call: &str, args: &str) -> (bool, String) {
    let fut = disp.execute_tool("t1", call, "shell_exec", args, CancellationToken::new());
    match tokio::time::timeout(Duration::from_secs(30), fut).await {
        Ok(r) => (r.is_error, r.content),
        Err(_) => panic!("TIMEOUT after 30s: shell_exec args={args}"),
    }
}

fn unique_root(tag: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("ac-bug-4-{tag}-{nanos}")
}

/// Cause 1: on a remote (Linux) workspace the foreground shell must be POSIX `sh -c`,
/// never chosen from the device OS (`cmd /C` on a Windows host).
#[tokio::test]
async fn live_remote_shell_exec_uses_posix_shell_on_remote_host() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let root = unique_root("shell");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;

    let (err, out) = run(&mut disp, "c1", r#"{"command":"echo sum=$((40+2))"}"#).await;
    let ok = !err && out.contains("sum=42");

    // Clean up the remote tree before asserting so a failure never leaks state.
    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    assert!(ok, "remote shell must be sh -c: {out}");
    Ok(())
}

/// Cause 2: `workdir` must be resolved and checked on the REMOTE tree (I-5),
/// and a `..` escape must be rejected fast (I-6), not parked on an approval.
#[tokio::test]
async fn live_remote_shell_exec_resolves_workdir_on_remote_tree() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let root = unique_root("workdir");
    assert_eq!(sh(&core, &format!("mkdir -p {root}/sub")).await?, 0);
    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");
    let mut failures: Vec<String> = Vec::new();

    // `sub` exists only remotely.
    let (err, out) = run(&mut disp, "c2", r#"{"command":"pwd","workdir":"sub"}"#).await;
    if err {
        failures.push(format!("remote workdir must be accepted: {out}"));
    } else if !out
        .lines()
        .any(|l| l.trim_end().ends_with(&format!("/{root}/sub")))
    {
        failures.push(format!("command must run in the remote workdir: {out}"));
    }

    let (err, out) = run(&mut disp, "c3", r#"{"command":"pwd","workdir":"../etc"}"#).await;
    if !err {
        failures.push(format!("`..` workdir escape must be rejected: {out}"));
    }

    // Exists in the local placeholder only -> must still be an error on a remote workspace.
    std::fs::create_dir_all(local_ws.join("local_only_dir")).ctx("mkdir local_only_dir")?;
    let (err, out) = run(
        &mut disp,
        "c4",
        r#"{"command":"pwd","workdir":"local_only_dir"}"#,
    )
    .await;
    if !err {
        failures.push(format!(
            "workdir must be checked on the remote tree, not the local disk: {out}"
        ));
    }

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    assert!(
        failures.is_empty(),
        "workdir failures:\n{}",
        failures.join("\n")
    );
    Ok(())
}

/// Cause 3: `run_in_background` must never start a LOCAL process (I-5).
/// Either it fails closed with `UnsupportedOnRemoteWorkspace`, or it runs on the remote host.
#[tokio::test]
async fn live_remote_shell_exec_background_never_runs_locally() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let root = unique_root("bg");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");
    let mut failures: Vec<String> = Vec::new();

    let (err, out) = run(
        &mut disp,
        "c5",
        r#"{"command":"echo bg > bg_marker.txt","run_in_background":true}"#,
    )
    .await;
    if err && !out.contains("UnsupportedOnRemoteWorkspace") {
        failures.push(format!("background refusal must be coded: {out}"));
    }
    let marker = WsPath::parse("bg_marker.txt").ctx("ws path")?;
    let mut remote_seen = false;
    let mut local_seen = false;
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        local_seen |= local_ws.join("bg_marker.txt").exists();
        remote_seen = sftp.stat(&marker).await.is_ok();
        if local_seen || remote_seen {
            break;
        }
    }
    if local_seen {
        failures.push(format!(
            "background shell_exec ran a LOCAL process in the placeholder dir (I-5): {out}"
        ));
    }
    if !err && !remote_seen {
        failures.push(format!(
            "accepted background job must run on the remote host: {out}"
        ));
    }

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    assert!(
        failures.is_empty(),
        "background failures:\n{}",
        failures.join("\n")
    );
    Ok(())
}
