//! FIX-4 (AUDIT-TABLES point 3): delegate_subagent on an SSH workspace must discover custom subagent profiles on the remote host via WorkspaceFs, never on the local placeholder disk.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_agent::{
    ApprovalBroker, EventEmitter, ExploreSubagentConfig, LlmClient, MemoryStore, ToolDispatcher,
};
use ac_backend::{
    EncryptedSshKeyStore, ExecutionBackend, HostKeyPolicy, KnownHostsStore, RemoteSshBackend,
    SftpFs, SshAuth, SshConnectConfig, SshCore, WorkspaceFs, WsPath,
};
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::SessionEvent;
use ac_providers::{
    AuthStrategy, FinishReason, ProviderError, ProviderRequest, ProviderStreamItem,
};
use ac_sandbox::ApprovalPolicy;
use ac_storage::Storage;
use ac_tools::{CheckpointStore, PreviewFeedbackStore};

use tempfile::TempDir;
use tokio::sync::{broadcast, mpsc};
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
        b"fix-4-remote-subagent-test-master-key",
    ));
    key_store
        .import_and_store("fix-4-subagent", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "fix-4-subagent".into(),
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

// FIX-4 (AUDIT-TABLES point 3, rule A3 of P2-03): `delegate_subagent` is `remote_safe = true`, so on
// an SSH workspace (no `LOCAL_FS`) custom subagent profiles (`.androidcode/agents/*.md`) must be
// discovered on the REMOTE host through `WorkspaceFs`, never on the local placeholder directory.
// Runs against the REAL Docker `lscr.io/linuxserver/openssh-server`.

struct PromptLlm {
    system_prompts: Arc<Mutex<Vec<String>>>,
}

impl LlmClient for PromptLlm {
    fn spawn_stream(
        &self,
        req: ProviderRequest,
        _cancel: CancellationToken,
    ) -> mpsc::Receiver<Result<ProviderStreamItem, ProviderError>> {
        if let Ok(mut g) = self.system_prompts.lock() {
            g.push(req.system_prompt.clone());
        }
        let text = if req.system_prompt.contains("REMOTE_AGENT_MARKER") {
            "SUBAGENT_REMOTE_OK"
        } else {
            "SUBAGENT_OTHER_OK"
        };
        let (tx, rx) = mpsc::channel(8);
        let text = text.to_string();
        tokio::spawn(async move {
            let _ = tx.send(Ok(ProviderStreamItem::TextDelta(text))).await;
            let _ = tx
                .send(Ok(ProviderStreamItem::Done {
                    finish_reason: FinishReason::Stop,
                }))
                .await;
        });
        rx
    }
}

fn make_subagent_dispatcher(
    dir: &TempDir,
    backend: Arc<dyn ExecutionBackend>,
    llm: Arc<dyn LlmClient>,
) -> TestResult<ToolDispatcher> {
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(&local_ws).ctx("mkdir ws")?;
    let storage = Storage::open(&dir.path().join("db.sqlite")).ctx("open storage")?;
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-fix-4-subagent".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let cfg = ExploreSubagentConfig {
        preset_id: None,
        api_type: ZCodeApiType::AnthropicMessages,
        base_url: "http://127.0.0.1:1/v1".into(),
        model: "test-model".into(),
        auth: AuthStrategy::ApiKey {
            credential_ref: "ref".into(),
        },
        extra_headers: BTreeMap::new(),
        max_steps: 4,
    };
    let mut disp = ToolDispatcher::new(
        "ws-fix-4-subagent".to_string(),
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
    .with_subagent_runtime(llm, cfg);
    // Approval is not under test here; auto-approve so the tool body actually runs.
    disp.full_access_mode = true;
    Ok(disp)
}

#[test]
fn delegate_subagent_stays_remote_safe() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    assert!(
        defs.iter()
            .any(|d| d.name == "delegate_subagent" && d.remote_safe),
        "delegate_subagent must stay remote_safe once it is proven on the remote host"
    );
}

#[tokio::test]
async fn live_remote_delegate_subagent_reads_profiles_from_the_host() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-fix-4-subagent-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(
        &ws(".androidcode/agents/remote-inspector.md")?,
        b"---\nname: remote-inspector\ndescription: lives on the host\n---\nREMOTE_AGENT_MARKER inspect the host workspace\n",
    )
    .await
    .ctx("seed remote agent")?;

    let prompts = Arc::new(Mutex::new(Vec::<String>::new()));
    let llm: Arc<dyn LlmClient> = Arc::new(PromptLlm {
        system_prompts: Arc::clone(&prompts),
    });
    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_subagent_dispatcher(&dir, backend, llm)?;

    // A decoy profile that exists only on the local placeholder disk.
    let local_agents = dir.path().join("ws/.androidcode/agents");
    std::fs::create_dir_all(&local_agents).ctx("mkdir local agents")?;
    std::fs::write(
        local_agents.join("local-inspector.md"),
        "---\nname: local-inspector\ndescription: local decoy\n---\nLOCAL_AGENT_MARKER decoy\n",
    )
    .ctx("write local agent")?;

    // 1. A profile that exists only on the host is found and its prompt reaches the model.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c1",
        "delegate_subagent",
        r#"{"role":"remote-inspector","task":"look around"}"#,
    )
    .await;
    assert!(!err, "delegate to the host profile failed: {out}");
    assert!(out.contains("SUBAGENT_REMOTE_OK"), "{out}");

    // 2. A profile that exists only on the local placeholder disk must NOT be visible.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c2",
        "delegate_subagent",
        r#"{"role":"local-inspector","task":"look around"}"#,
    )
    .await;
    assert!(err, "the local placeholder profile must not be used: {out}");
    assert!(out.contains("Unknown subagent"), "{out}");
    let seen = prompts.lock().map(|g| g.clone()).unwrap_or_default();
    assert!(
        !seen.iter().any(|p| p.contains("LOCAL_AGENT_MARKER")),
        "the local decoy prompt must never reach the model"
    );

    // 3. Built-in profiles keep working on a remote workspace.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c3",
        "delegate_subagent",
        r#"{"role":"explore","task":"look around"}"#,
    )
    .await;
    assert!(!err, "built-in explore must still run: {out}");
    assert!(out.contains("SUBAGENT_OTHER_OK"), "{out}");

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
