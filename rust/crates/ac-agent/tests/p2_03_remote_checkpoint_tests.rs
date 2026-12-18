//! P2-03 lát 4 (Thiết kế §0.3: `checkpoint.rs`): on an SSH workspace (`RemoteSshBackend`, no
//! `Capabilities::LOCAL_FS`) checkpoint snapshot / diff / rollback / single-file restore and the
//! `revert_stage` / `revert_redo` tools must operate on the REMOTE tree through `WorkspaceFs`, and
//! never on the local placeholder dir. Blobs/manifests stay in the app-private CheckpointStore.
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
        b"p2-03-remote-checkpoint-test-master-key",
    ));
    key_store
        .import_and_store("p2-03-cp", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-03-cp".into(),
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
        session_id: "sess-p2-03-cp".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-p2-03-cp".to_string(),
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
fn remote_caps_expose_revert_tools() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    for name in ["revert_stage", "revert_redo"] {
        assert!(
            defs.iter().any(|d| d.name == name && d.remote_safe),
            "{name} must be remote_safe after P2-03 slice 4"
        );
        assert!(ac_tools::is_remote_safe_tool(name), "{name}");
        assert!(
            ac_tools::check_tool_remote_safety(name, caps).is_ok(),
            "{name}"
        );
    }
}

#[tokio::test]
async fn live_remote_checkpoint_snapshot_diff_rollback_and_revert_use_remote_tree() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-p2-03-cp-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(&ws("a.txt")?, b"v1\n")
        .await
        .ctx("seed a.txt")?;
    sftp.write_atomic(&ws("src/keep.rs")?, b"fn keep() {}\n")
        .await
        .ctx("seed keep.rs")?;
    sftp.write_atomic(&ws("node_modules/dep/x.js")?, b"skip\n")
        .await
        .ctx("seed node_modules")?;

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");
    std::fs::write(local_ws.join("local_only.txt"), b"local\n").ctx("seed local placeholder")?;

    // 1. Snapshot captures the REMOTE tree (skip dirs excluded), not the local placeholder.
    let cp1 = disp.checkpoint_snapshot("t-before").await.ctx("snapshot")?;
    let keys: Vec<&str> = cp1.files.keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["a.txt", "src/keep.rs"], "{keys:?}");

    // 2. Diff sees remote edits / additions / deletions.
    sftp.write_atomic(&ws("a.txt")?, b"v2\n")
        .await
        .ctx("edit")?;
    sftp.write_atomic(&ws("new.txt")?, b"added\n")
        .await
        .ctx("add")?;
    sftp.remove(&ws("src/keep.rs")?, false)
        .await
        .ctx("delete")?;
    let diff = disp.checkpoint_diff(&cp1.checkpoint_id).await.ctx("diff")?;
    let mut stats: Vec<(String, String)> = diff
        .files
        .iter()
        .map(|f| (f.relative_path.clone(), f.status.clone()))
        .collect();
    stats.sort();
    assert_eq!(
        stats,
        vec![
            ("a.txt".to_string(), "M".to_string()),
            ("new.txt".to_string(), "A".to_string()),
            ("src/keep.rs".to_string(), "D".to_string()),
        ]
    );
    assert!(diff.unified_diff.contains("+v2"), "{}", diff.unified_diff);

    // 3. Rollback restores the remote tree exactly.
    let n = disp
        .checkpoint_rollback(&cp1.checkpoint_id)
        .await
        .ctx("rollback")?;
    assert_eq!(n, 3, "removed new.txt + rewrote a.txt + restored keep.rs");
    assert_eq!(remote_text(&sftp, "a.txt").await?.as_deref(), Some("v1\n"));
    assert_eq!(remote_text(&sftp, "new.txt").await?, None);
    assert_eq!(
        remote_text(&sftp, "src/keep.rs").await?.as_deref(),
        Some("fn keep() {}\n")
    );
    assert_eq!(
        remote_text(&sftp, "node_modules/dep/x.js")
            .await?
            .as_deref(),
        Some("skip\n"),
        "rollback must not touch excluded dirs"
    );

    // 4. Turn checkpoint: first mutating tool snapshots the remote tree; finalize diffs it.
    let (err, out) = run(
        &mut disp,
        "turn-1",
        "w1",
        "write_file",
        r#"{"path":"a.txt","content":"v3\n"}"#,
    )
    .await;
    assert!(!err, "write_file failed: {out}");
    assert_eq!(remote_text(&sftp, "a.txt").await?.as_deref(), Some("v3\n"));
    let turn_cp = disp
        .finalize_turn_checkpoint("turn-1")
        .await
        .ok_or("turn checkpoint missing")?;
    let turn_diff = disp.checkpoint_diff(&turn_cp).await.ctx("turn diff")?;
    assert_eq!(turn_diff.files.len(), 1, "{:?}", turn_diff.files);
    assert_eq!(turn_diff.files[0].relative_path, "a.txt");
    assert_eq!(turn_diff.files[0].status, "M");

    // 5. revert_stage restores a.txt on the host from the turn snapshot; revert_redo re-applies.
    disp.record_revert_entry("msg-u1".into(), "user", None, Vec::new());
    disp.record_revert_entry(
        "msg-a1".into(),
        "assistant",
        Some(turn_cp.clone()),
        vec!["a.txt".to_string()],
    );
    let (err, out) = run(
        &mut disp,
        "turn-2",
        "r1",
        "revert_stage",
        r#"{"message_id":"msg-u1"}"#,
    )
    .await;
    assert!(!err, "revert_stage failed: {out}");
    assert_eq!(
        remote_text(&sftp, "a.txt").await?.as_deref(),
        Some("v1\n"),
        "revert_stage must restore the remote file: {out}"
    );
    let (err, out) = run(&mut disp, "turn-2", "r2", "revert_redo", "{}").await;
    assert!(!err, "revert_redo failed: {out}");
    assert_eq!(
        remote_text(&sftp, "a.txt").await?.as_deref(),
        Some("v3\n"),
        "revert_redo must re-apply the remote file: {out}"
    );

    // 6. Local placeholder never touched; no file of the remote tree leaked onto the device.
    // `.androidcode/` is app-internal metadata created by ToolDispatcher::new (spill,
    // economizer state, microskills: allowlist group (b)), not workspace content.
    let mut local: Vec<String> = std::fs::read_dir(&local_ws)
        .ctx("read local ws")?
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n != ".androidcode")
        .collect();
    local.sort();
    assert_eq!(local, vec!["local_only.txt".to_string()], "{local:?}");
    assert_eq!(
        std::fs::read(local_ws.join("local_only.txt")).ctx("read local_only")?,
        b"local\n".to_vec(),
        "local placeholder content must be untouched"
    );
    let mut stack = vec![local_ws.clone()];
    let mut leaked = Vec::new();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ctx("walk local ws")? {
            let e = e.ctx("dir entry")?;
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if ["a.txt", "new.txt", "keep.rs", "x.js"].contains(&name.as_str()) {
                leaked.push(p.display().to_string());
            }
        }
    }
    assert!(leaked.is_empty(), "remote tree leaked locally: {leaked:?}");

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}

/// I-6: a single-file restore with an escaping path is rejected before touching the host.
#[tokio::test]
async fn live_remote_restore_file_rejects_escape() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-p2-03-cp-esc-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(&ws("a.txt")?, b"v1\n")
        .await
        .ctx("seed")?;
    let store = CheckpointStore::new(dir.path().join("cp"));
    let cp = store.create_snapshot_fs(&sftp, "t").await.ctx("snapshot")?;
    let err = match store
        .restore_file_fs(&cp.checkpoint_id, "../outside.txt", &sftp)
        .await
    {
        Err(e) => e,
        Ok(_) => return Err("escape must be rejected".to_string()),
    };
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "{err}");
    assert_eq!(
        sh(&core, &format!("test ! -e {root}/../outside.txt")).await?,
        0
    );
    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
