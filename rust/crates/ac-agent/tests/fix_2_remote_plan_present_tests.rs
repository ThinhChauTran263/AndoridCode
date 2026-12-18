//! FIX-2 (AUDIT-TABLES point 1): enter_plan_mode / exit_plan_mode / present on an SSH workspace must act on the remote host via WorkspaceFs, never on the local placeholder disk.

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
        b"fix-2-remote-plan-test-master-key",
    ));
    key_store
        .import_and_store("fix-2-plan", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "fix-2-plan".into(),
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

// FIX-2 (AUDIT-TABLES point 1, rule A3 of P2-03): `enter_plan_mode`, `exit_plan_mode` and `present`
// are `remote_safe = true`, so on an SSH workspace (no `LOCAL_FS`) they must act on the REMOTE host
// through `WorkspaceFs` and never touch the local placeholder disk. Runs against the REAL Docker
// `lscr.io/linuxserver/openssh-server`.
// Harness env: `ANDROIDCODE_TEST_SSH_PORT`, `ANDROIDCODE_TEST_SSH_KEY`, `ANDROIDCODE_TEST_SSH_REQUIRED=1`.

use serde_json::json;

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
        session_id: "sess-fix-2-plan".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-fix-2-plan".to_string(),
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

fn drain(rx: &mut broadcast::Receiver<AgentEvent>) -> Vec<AgentEvent> {
    let mut out = Vec::new();
    while let Ok(ev) = rx.try_recv() {
        out.push(ev);
    }
    out
}

fn plan_review_content(evs: &[AgentEvent]) -> Option<String> {
    evs.iter().find_map(|e| match e {
        AgentEvent::PlanReviewRequested { content, .. } => Some(content.clone()),
        _ => None,
    })
}

#[test]
fn plan_and_present_stay_remote_safe() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    for name in ["enter_plan_mode", "exit_plan_mode", "present"] {
        assert!(
            defs.iter().any(|d| d.name == name && d.remote_safe),
            "{name} must stay remote_safe once it is proven on the remote host"
        );
    }
}

#[tokio::test]
async fn live_remote_plan_mode_and_present_never_touch_the_local_disk() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-fix-2-plan-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(&ws("deliver/report.md")?, b"# report\n")
        .await
        .ctx("seed report.md")?;

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let (mut disp, mut agent_rx) = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");

    // 1. enter_plan_mode must not create `.androidcode/plans` on the local disk.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c1",
        "enter_plan_mode",
        r#"{"reason":"fix-2"}"#,
    )
    .await;
    assert!(!err, "enter_plan_mode failed: {out}");
    assert!(
        !local_ws.join(".androidcode").exists(),
        "enter_plan_mode must not create .androidcode on the local disk"
    );

    // 2. exit_plan_mode with an inline body writes the plan on the REMOTE host.
    let body = "# Remote plan\n1. step one\n";
    let args = json!({
        "plan_title": "Remote Plan",
        "plan_path": ".androidcode/plans/remote.md",
        "plan_content": body,
        "summary": "fix-2"
    })
    .to_string();
    let (err, out) = run(&mut disp, "t1", "c2", "exit_plan_mode", &args).await;
    assert!(!err, "exit_plan_mode with content failed: {out}");
    assert!(
        !local_ws.join(".androidcode").exists(),
        "exit_plan_mode must not write the plan on the local disk"
    );
    assert_eq!(
        remote_text(&sftp, ".androidcode/plans/remote.md")
            .await?
            .as_deref(),
        Some(body),
        "the plan must exist on the remote host"
    );
    let evs = drain(&mut agent_rx);
    assert_eq!(
        plan_review_content(&evs).as_deref(),
        Some(body),
        "PlanReviewRequested must carry the remote plan body"
    );

    // 3. exit_plan_mode with only a plan_path reads the plan back from the REMOTE host.
    let (err, out) = run(&mut disp, "t1", "c3", "enter_plan_mode", "{}").await;
    assert!(!err, "second enter_plan_mode failed: {out}");
    let args = json!({
        "plan_title": "Remote Plan",
        "plan_path": ".androidcode/plans/remote.md",
        "summary": "fix-2 readback"
    })
    .to_string();
    let (err, out) = run(&mut disp, "t1", "c4", "exit_plan_mode", &args).await;
    assert!(!err, "exit_plan_mode readback failed: {out}");
    let evs = drain(&mut agent_rx);
    assert_eq!(
        plan_review_content(&evs).as_deref(),
        Some(body),
        "PlanReviewRequested must carry the plan read from the remote host"
    );
    assert!(!local_ws.join(".androidcode").exists());

    // 4. present reports `exists` from the REMOTE host, not from the local placeholder.
    let args = json!({
        "title": "Remote deliverables",
        "deliverables": [
            {"path": "deliver/report.md", "label": "report"},
            {"path": "missing.txt", "label": "missing"}
        ]
    })
    .to_string();
    let (err, out) = run(&mut disp, "t1", "c5", "present", &args).await;
    assert!(!err, "present failed: {out}");
    let evs = drain(&mut agent_rx);
    let delivered = evs.iter().find_map(|e| match e {
        AgentEvent::DeliverablesPresented { deliverables, .. } => Some(deliverables.clone()),
        _ => None,
    });
    let delivered = delivered.ok_or_else(|| format!("no DeliverablesPresented event: {evs:?}"))?;
    assert_eq!(delivered.len(), 2, "{delivered:?}");
    assert_eq!(
        delivered[0].get("exists").and_then(|v| v.as_bool()),
        Some(true),
        "report.md exists on the remote host: {delivered:?}"
    );
    assert_eq!(
        delivered[1].get("exists").and_then(|v| v.as_bool()),
        Some(false),
        "missing.txt does not exist anywhere: {delivered:?}"
    );

    // 5. present still rejects a path that escapes the workspace (I-6).
    let (err, out) = run(
        &mut disp,
        "t1",
        "c6",
        "present",
        r#"{"title":"x","deliverables":[{"path":"../../etc/passwd"}]}"#,
    )
    .await;
    assert!(err, "present must reject an escaping path: {out}");

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
