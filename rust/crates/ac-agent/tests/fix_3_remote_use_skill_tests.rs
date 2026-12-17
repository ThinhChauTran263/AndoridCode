//! FIX-3 (AUDIT-TABLES point 3): use_skill on an SSH workspace must discover skills on the remote host via WorkspaceFs, never on the local placeholder disk.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_agent::{AgentEvent, ApprovalBroker, EventEmitter, MemoryStore, ToolDispatcher};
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
        b"fix-3-remote-skill-test-master-key",
    ));
    key_store
        .import_and_store("fix-3-skill", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "fix-3-skill".into(),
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
) -> TestResult<(ToolDispatcher, broadcast::Receiver<AgentEvent>)> {
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(&local_ws).ctx("mkdir ws")?;
    let storage = Storage::open(&dir.path().join("db.sqlite")).ctx("open storage")?;
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let (agent_tx, agent_rx) = broadcast::channel::<AgentEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-fix-3-skill".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-fix-3-skill".to_string(),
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

// FIX-3 (AUDIT-TABLES point 3, rule A3 of P2-03): `use_skill` is `remote_safe = true`, so on an SSH
// workspace (no `LOCAL_FS`) it must discover workspace skills on the REMOTE host through
// `WorkspaceFs` and must never scan the local placeholder directory. Built-in skills still work.
// Runs against the REAL Docker `lscr.io/linuxserver/openssh-server`.

#[test]
fn use_skill_stays_remote_safe() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    assert!(
        defs.iter().any(|d| d.name == "use_skill" && d.remote_safe),
        "use_skill must stay remote_safe once it is proven on the remote host"
    );
}

#[tokio::test]
async fn live_remote_use_skill_reads_the_host_and_ignores_the_local_placeholder() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-fix-3-skill-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(
        &ws(".androidcode/skills/remote-skill/SKILL.md")?,
        b"---\nname: remote-skill\ndescription: lives on the host\n---\nREMOTE_SKILL_MARKER\n",
    )
    .await
    .ctx("seed remote skill")?;

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let (mut disp, _agent_rx) = make_dispatcher(&dir, backend)?;

    // A decoy skill that exists only on the local placeholder disk.
    let local_skill = dir.path().join("ws/.androidcode/skills/local-skill");
    std::fs::create_dir_all(&local_skill).ctx("mkdir local skill")?;
    std::fs::write(
        local_skill.join("SKILL.md"),
        "---\nname: local-skill\ndescription: local decoy\n---\nLOCAL_SKILL_MARKER\n",
    )
    .ctx("write local skill")?;

    // 1. A skill that exists only on the host is found and its body returned.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c1",
        "use_skill",
        r#"{"name":"remote-skill"}"#,
    )
    .await;
    assert!(!err, "use_skill remote-skill failed: {out}");
    assert!(out.contains("REMOTE_SKILL_MARKER"), "{out}");

    // 2. A skill that exists only on the local placeholder disk must NOT be visible.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c2",
        "use_skill",
        r#"{"name":"local-skill"}"#,
    )
    .await;
    assert!(
        err,
        "use_skill must not read the local placeholder disk: {out}"
    );
    assert!(!out.contains("LOCAL_SKILL_MARKER"), "{out}");

    // 3. Bundled built-in skills keep working on a remote workspace.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c3",
        "use_skill",
        r#"{"name":"five-whys"}"#,
    )
    .await;
    assert!(!err, "built-in skill must still load: {out}");

    // 4. A missing skill is rejected cleanly.
    let (err, out) = run(&mut disp, "t1", "c4", "use_skill", r#"{"name":"nope"}"#).await;
    assert!(err, "missing skill must fail: {out}");

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
