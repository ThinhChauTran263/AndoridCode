//! FIX-5 (AUDIT-TABLES point 11): ralph verify on an SSH workspace must run in the remote cwd chosen with cd.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_agent::{AgentEvent, ApprovalBroker, EventEmitter, MemoryStore, ToolDispatcher};
use ac_backend::{
    EncryptedSshKeyStore, ExecutionBackend, HostKeyPolicy, KnownHostsStore, RemoteSshBackend,
    SshAuth, SshConnectConfig, SshCore,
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
        b"fix-5-remote-ralph-test-master-key",
    ));
    key_store
        .import_and_store("fix-5-ralph", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "fix-5-ralph".into(),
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
) -> TestResult<(ToolDispatcher, broadcast::Receiver<AgentEvent>)> {
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(&local_ws).ctx("mkdir ws")?;
    let storage = Storage::open(&dir.path().join("db.sqlite")).ctx("open storage")?;
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let (agent_tx, agent_rx) = broadcast::channel::<AgentEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-fix-5-ralph".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-fix-5-ralph".to_string(),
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
    .ctx("dispatcher")?
    .with_agent_events(agent_tx);
    // Approval is not under test here; auto-approve so the tool body actually runs.
    disp.full_access_mode = true;
    Ok((disp, agent_rx))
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

// FIX-5 (AUDIT-TABLES point 11, rule A3 of P2-03): `ralph` is `remote_safe = true`. Its `verify`
// action runs the verify commands through `ExecutionBackend`, but the SSH backend ignores
// `CommandSpec::cwd` and always starts at the workspace root. After `cd sub` the verify command
// must still run in `sub` on the REMOTE host, exactly like `shell_exec`.
// Runs against the REAL Docker `lscr.io/linuxserver/openssh-server`.

#[test]
fn ralph_stays_remote_safe() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    assert!(
        defs.iter().any(|d| d.name == "ralph" && d.remote_safe),
        "ralph must stay remote_safe once it is proven on the remote host"
    );
}

#[tokio::test]
async fn live_remote_ralph_verify_runs_in_the_remote_cwd() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-fix-5-ralph-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}/sub")).await?, 0);

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let (mut disp, _agent_rx) = make_dispatcher(&dir, backend)?;

    // 1. At the workspace root the verify command runs at the root (not inside `sub`).
    let start =
        r#"{"action":"start","objective":"fix-5","verify_commands":["pwd"],"max_iterations":5}"#;
    let (err, out) = run(&mut disp, "t1", "c1", "ralph", start).await;
    assert!(!err, "ralph start failed: {out}");
    let (err, out) = run(&mut disp, "t1", "c2", "ralph", r#"{"action":"verify"}"#).await;
    assert!(!err, "ralph verify at the root failed: {out}");
    assert!(
        out.contains(&root),
        "verify must run in the remote workspace: {out}"
    );
    assert!(
        !out.contains("/sub"),
        "verify at the root must not be inside sub: {out}"
    );

    // 2. After `cd sub` the verify command runs in `sub` on the host.
    let (err, out) = run(&mut disp, "t1", "c3", "cd", r#"{"path":"sub"}"#).await;
    assert!(!err, "cd sub failed: {out}");
    let (err, out) = run(&mut disp, "t1", "c4", "ralph", start).await;
    assert!(!err, "second ralph start failed: {out}");
    let (err, out) = run(&mut disp, "t1", "c5", "ralph", r#"{"action":"verify"}"#).await;
    assert!(!err, "ralph verify after cd failed: {out}");
    assert!(
        out.contains(&format!("{root}/sub")),
        "ralph verify must honour the remote cwd set by cd: {out}"
    );

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
