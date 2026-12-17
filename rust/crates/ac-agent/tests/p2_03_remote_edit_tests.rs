//! P2-03 lát 6 (Thiết kế §0.3): on an SSH workspace (`RemoteSshBackend`, no `Capabilities::LOCAL_FS`)
//! `apply_patch` (search/replace + unified add/update/delete/move) and `multi_edit` must read and
//! write the REMOTE tree through `WorkspaceFs`, never the same-named file in the local placeholder.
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
        b"p2-03-remote-edit-test-master-key",
    ));
    key_store
        .import_and_store("p2-03-edit", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-03-edit".into(),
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
        session_id: "sess-p2-03-edit".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-p2-03-edit".to_string(),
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
fn remote_caps_expose_edit_tools() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    for name in ["apply_patch", "multi_edit"] {
        assert!(
            defs.iter().any(|d| d.name == name && d.remote_safe),
            "{name} must be remote_safe after P2-03 slice 6"
        );
        assert!(
            ac_tools::check_tool_remote_safety(name, caps).is_ok(),
            "{name}"
        );
    }
}

#[tokio::test]
async fn live_remote_apply_patch_and_multi_edit_write_remote_tree() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-p2-03-edit-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    for (p, c) in [
        ("a.txt", "one\ntwo\nthree\n"),
        ("b.txt", "alpha\nbeta\n"),
        ("gone.txt", "bye\n"),
    ] {
        sftp.write_atomic(&ws(p)?, c.as_bytes()).await.ctx("seed")?;
    }

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");
    std::fs::write(local_ws.join("a.txt"), b"LOCAL_DECOY\n").ctx("seed decoy")?;

    // The agent must observe a file before mutating it (fs observation guard).
    for (i, p) in ["a.txt", "b.txt", "gone.txt"].iter().enumerate() {
        let (err, out) = run(
            &mut disp,
            "t1",
            &format!("r{i}"),
            "read_file",
            &format!(r#"{{"path":"{p}"}}"#),
        )
        .await;
        assert!(!err, "read_file {p} failed: {out}");
    }

    // 1. apply_patch search/replace edits the REMOTE a.txt.
    let (err, out) = run(
        &mut disp,
        "t1",
        "e1",
        "apply_patch",
        r#"{"path":"a.txt","search":"two","replace":"TWO"}"#,
    )
    .await;
    assert!(!err, "apply_patch failed: {out}");
    assert_eq!(
        remote_text(&sftp, "a.txt").await?.as_deref(),
        Some("one\nTWO\nthree\n")
    );

    // 2. multi_edit edits the REMOTE b.txt atomically.
    let (err, out) = run(
        &mut disp,
        "t1",
        "e2",
        "multi_edit",
        r#"{"path":"b.txt","edits":[{"search":"alpha","replace":"A"},{"search":"beta","replace":"B"}]}"#,
    )
    .await;
    assert!(!err, "multi_edit failed: {out}");
    assert_eq!(
        remote_text(&sftp, "b.txt").await?.as_deref(),
        Some("A\nB\n")
    );
    // A failing edit leaves the remote file unchanged.
    let (err, _) = run(
        &mut disp,
        "t1",
        "e3",
        "multi_edit",
        r#"{"path":"b.txt","edits":[{"search":"A","replace":"X"},{"search":"NOPE","replace":"Y"}]}"#,
    )
    .await;
    assert!(err, "multi_edit with a missing search must fail");
    assert_eq!(
        remote_text(&sftp, "b.txt").await?.as_deref(),
        Some("A\nB\n")
    );

    // 3. Unified patch: update + add + delete + move, all on the remote tree.
    let patch = r#"{"patch":"*** Begin Patch\n*** Update File: a.txt\n@@\n one\n-TWO\n+two2\n three\n*** Add File: new/c.txt\n+hello\n*** Delete File: gone.txt\n*** Update File: b.txt\n*** Move to: moved/b2.txt\n@@\n A\n-B\n+BB\n*** End Patch"}"#;
    let (err, out) = run(&mut disp, "t1", "e4", "apply_patch", patch).await;
    assert!(!err, "unified apply_patch failed: {out}");
    assert_eq!(
        remote_text(&sftp, "a.txt").await?.as_deref(),
        Some("one\ntwo2\nthree\n")
    );
    assert_eq!(
        remote_text(&sftp, "new/c.txt").await?.as_deref(),
        Some("hello\n")
    );
    assert_eq!(remote_text(&sftp, "gone.txt").await?, None);
    assert_eq!(remote_text(&sftp, "b.txt").await?, None);
    assert_eq!(
        remote_text(&sftp, "moved/b2.txt").await?.as_deref(),
        Some("A\nBB\n")
    );

    // 4. Failures stay clean and leave the host unchanged. (A `../` path inside a patch first
    // asks for approval, as on a local workspace, then WsPath/jail reject it; see D-013.)
    let (err, out) = run(
        &mut disp,
        "t1",
        "e5",
        "apply_patch",
        r#"{"patch":"*** Begin Patch\n*** Delete File: missing.txt\n*** End Patch"}"#,
    )
    .await;
    assert!(err, "deleting a missing remote file must fail: {out}");
    assert!(out.contains("does not exist"), "{out}");
    let (err, out) = run(
        &mut disp,
        "t1",
        "e6",
        "apply_patch",
        r#"{"patch":"*** Begin Patch\n*** Update File: a.txt\n@@\n-NOT PRESENT\n+x\n*** End Patch"}"#,
    )
    .await;
    assert!(err, "a non-matching hunk must fail: {out}");
    assert_eq!(
        remote_text(&sftp, "a.txt").await?.as_deref(),
        Some("one\ntwo2\nthree\n")
    );

    // 5. The local placeholder was never touched and nothing leaked onto the device.
    assert_eq!(
        std::fs::read(local_ws.join("a.txt")).ctx("read decoy")?,
        b"LOCAL_DECOY\n".to_vec()
    );
    assert!(!local_ws.join("new").exists(), "remote add leaked locally");
    assert!(
        !local_ws.join("moved").exists(),
        "remote move leaked locally"
    );

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
