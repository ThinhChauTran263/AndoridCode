//! P2-03 lát 5 (Thiết kế §0.3: `document.rs`): on an SSH workspace (`RemoteSshBackend`, no
//! `Capabilities::LOCAL_FS`) `open_document`, `search_document` and `read_image` must read the
//! REMOTE file through `WorkspaceFs`, never the same-named file in the local placeholder dir.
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
        b"p2-03-remote-document-test-master-key",
    ));
    key_store
        .import_and_store("p2-03-doc", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-03-doc".into(),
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
        session_id: "sess-p2-03-doc".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-p2-03-doc".to_string(),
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
fn remote_caps_expose_document_tools_but_not_lsp() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    for name in ["open_document", "search_document", "read_image"] {
        assert!(
            defs.iter().any(|d| d.name == name && d.remote_safe),
            "{name} must be remote_safe after P2-03 slice 5"
        );
        assert!(
            ac_tools::check_tool_remote_safety(name, caps).is_ok(),
            "{name}"
        );
    }
    // lsp needs an interactive stdio process; ExecutionBackend::spawn() has none yet (D-012).
    assert!(!ac_tools::is_remote_safe_tool("lsp"));
    assert!(ac_tools::check_tool_remote_safety("lsp", caps).is_err());
}

// Smallest valid PNG header + IHDR chunk prefix: enough for raster magic sniffing.
const PNG_BYTES: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";

#[tokio::test]
async fn live_remote_document_and_image_tools_read_remote_tree() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-p2-03-doc-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(
        &ws("docs/notes.md")?,
        b"# Remote heading\n\nREMOTE_MARKER lives on the host.\n",
    )
    .await
    .ctx("seed notes.md")?;
    sftp.write_atomic(&ws("img/dot.png")?, PNG_BYTES)
        .await
        .ctx("seed dot.png")?;

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    // Same-named decoys in the local placeholder must never be read.
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(local_ws.join("docs")).ctx("mkdir local docs")?;
    std::fs::write(
        local_ws.join("docs/notes.md"),
        b"# Local decoy\nLOCAL_DECOY\n",
    )
    .ctx("seed local decoy")?;

    let (err, out) = run(
        &mut disp,
        "t1",
        "c1",
        "open_document",
        r#"{"anchor":"docs/notes.md"}"#,
    )
    .await;
    assert!(!err, "open_document failed: {out}");
    assert!(out.contains("REMOTE_MARKER"), "{out}");
    assert!(!out.contains("LOCAL_DECOY"), "{out}");

    let (err, out) = run(
        &mut disp,
        "t1",
        "c2",
        "search_document",
        r#"{"path":"docs/notes.md","query":"remote_marker"}"#,
    )
    .await;
    assert!(!err, "search_document failed: {out}");
    assert!(out.contains("REMOTE_MARKER"), "{out}");

    let (err, out) = run(
        &mut disp,
        "t1",
        "c3",
        "read_image",
        r#"{"path":"img/dot.png"}"#,
    )
    .await;
    assert!(!err, "read_image failed: {out}");
    assert!(out.contains("image/png"), "{out}");

    // Missing remote file is reported as an error, even though nothing exists locally either.
    let (err, out) = run(
        &mut disp,
        "t1",
        "c4",
        "open_document",
        r#"{"anchor":"docs/missing.md"}"#,
    )
    .await;
    assert!(err, "missing remote doc must fail: {out}");

    // I-6: escaping paths are rejected by the WsPath resolver before touching the host.
    // (read_image with an outside path first asks for approval — pre-existing policy, same as on
    // a local workspace — and the jail rejects it afterwards; see D-012.)
    let (err, out) = run(
        &mut disp,
        "t1",
        "c5",
        "open_document",
        r#"{"anchor":"../outside.md"}"#,
    )
    .await;
    assert!(err, "escape must be rejected: {out}");
    assert!(out.contains("path error"), "{out}");
    let (err, out) = run(
        &mut disp,
        "t1",
        "c6",
        "search_document",
        r#"{"path":"../../etc/passwd","query":"root"}"#,
    )
    .await;
    assert!(err, "escape must be rejected: {out}");
    assert!(!out.contains("root:x:0:0"), "{out}");

    assert!(
        !local_ws.join("img").exists(),
        "remote image leaked locally"
    );
    assert_eq!(
        std::fs::read(local_ws.join("docs/notes.md")).ctx("read decoy")?,
        b"# Local decoy\nLOCAL_DECOY\n".to_vec(),
        "local decoy must be untouched"
    );
    assert!(remote_text(&sftp, "docs/notes.md")
        .await?
        .is_some_and(|t| t.contains("REMOTE_MARKER")));
    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
