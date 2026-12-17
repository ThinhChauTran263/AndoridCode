//! BUG-3: on an SSH workspace (`RemoteSshBackend`, no `Capabilities::LOCAL_FS`) the agent tools
//! `read_file` / `write_file` must operate on the REMOTE workspace through `WorkspaceFs` (SftpFs),
//! never on the local placeholder directory (I-5). Runs against a REAL Docker openssh-server.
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

async fn live_core(dir: &TempDir) -> Option<SshCore> {
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        assert!(
            std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_err(),
            "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
        );
        return None;
    };
    let port: u16 = port_str
        .parse()
        .unwrap_or_else(|e| panic!("valid test ssh port: {e:?}"));
    let host = std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let user = std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into());
    let key_path = PathBuf::from(
        std::env::var("ANDROIDCODE_TEST_SSH_KEY")
            .unwrap_or_else(|e| panic!("ANDROIDCODE_TEST_SSH_KEY: {e:?}")),
    );

    let known_hosts = Arc::new(
        KnownHostsStore::open(dir.path().join("known_hosts"))
            .unwrap_or_else(|e| panic!("known_hosts: {e:?}")),
    );
    let probed = SshCore::probe_host_key(&host, port, Duration::from_secs(10))
        .await
        .unwrap_or_else(|e| panic!("probe host key: {e:?}"));
    known_hosts
        .pin_host_key(&host, port, &probed.key_type, &probed.fingerprint_sha256)
        .unwrap_or_else(|e| panic!("pin host key: {e:?}"));

    let key_pem = std::fs::read_to_string(&key_path)
        .unwrap_or_else(|e| panic!("read ephemeral test key: {e:?}"));
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"bug-3-agent-tool-test-master-key",
    ));
    key_store
        .import_and_store("bug-3-agent", &key_pem, None)
        .unwrap_or_else(|e| panic!("import key: {e:?}"));

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "bug-3-agent".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = SshCore::new(cfg);
    core.connect()
        .await
        .unwrap_or_else(|e| panic!("connect to docker sshd: {e:?}"));
    Some(core)
}

async fn sh(core: &SshCore, cmd: &str) -> i32 {
    core.exec(
        cmd,
        &BTreeMap::new(),
        Duration::from_secs(30),
        CancellationToken::new(),
    )
    .await
    .unwrap_or_else(|e| panic!("remote exec: {e:?}"))
    .exit_code
}

fn ws(p: &str) -> WsPath {
    WsPath::parse(p).unwrap_or_else(|e| panic!("valid ws path: {e:?}"))
}

fn make_dispatcher(dir: &TempDir, backend: Arc<dyn ExecutionBackend>) -> ToolDispatcher {
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(&local_ws).unwrap_or_else(|e| panic!("mkdir ws: {e:?}"));
    let storage = Storage::open(&dir.path().join("db.sqlite"))
        .unwrap_or_else(|e| panic!("open storage: {e:?}"));
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-bug-3".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-bug-3".to_string(),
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
    .unwrap_or_else(|e| panic!("dispatcher: {e:?}"));
    // Approval is not under test here; auto-approve writes so the tool body actually runs.
    disp.full_access_mode = true;
    disp
}

#[tokio::test]
async fn live_remote_workspace_read_file_and_write_file_go_through_sftp_not_local_disk() {
    let dir = TempDir::new().unwrap_or_else(|e| panic!("tempdir: {e:?}"));
    let Some(core) = live_core(&dir).await else {
        return;
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-bug3-agent-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(&ws("a.txt"), b"REMOTE-CONTENT line1\nline2\n")
        .await
        .unwrap_or_else(|e| panic!("seed remote a.txt: {e:?}"));

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend);
    let local_ws = dir.path().join("ws");
    std::fs::write(local_ws.join("a.txt"), b"LOCAL-ONLY-CONTENT\n")
        .unwrap_or_else(|e| panic!("seed local a.txt: {e:?}"));

    // read_file must return REMOTE bytes.
    let r = disp
        .execute_tool(
            "t1",
            "c1",
            "read_file",
            r#"{"path":"a.txt"}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(!r.is_error, "read_file failed: {}", r.content);
    assert!(
        r.content.contains("REMOTE-CONTENT") && !r.content.contains("LOCAL-ONLY-CONTENT"),
        "read_file did not read the remote workspace: {}",
        r.content
    );
    assert!(r.content.contains("total_lines=2"), "{}", r.content);

    // Line range on remote.
    let r2 = disp
        .execute_tool(
            "t1",
            "c2",
            "read_file",
            r#"{"path":"a.txt","start_line":2,"limit_lines":1}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(!r2.is_error, "{}", r2.content);
    assert!(
        r2.content.contains("line2") && !r2.content.contains("REMOTE-CONTENT"),
        "{}",
        r2.content
    );

    // write_file of a NEW nested file lands on the remote host only.
    let w = disp
        .execute_tool(
            "t1",
            "c3",
            "write_file",
            r#"{"path":"sub/b.txt","content":"written-remote\n"}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(!w.is_error, "write_file failed: {}", w.content);
    assert_eq!(
        sftp.read(&ws("sub/b.txt"))
            .await
            .unwrap_or_else(|e| panic!("remote b.txt: {e:?}")),
        b"written-remote\n"
    );
    assert!(
        !local_ws.join("sub").join("b.txt").exists(),
        "write_file created a LOCAL file"
    );

    // Overwrite after read: stale-version guard must hash the REMOTE file, then write remote.
    let w2 = disp
        .execute_tool(
            "t1",
            "c4",
            "write_file",
            r#"{"path":"a.txt","content":"REMOTE-V2\n"}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(!w2.is_error, "overwrite failed: {}", w2.content);
    assert_eq!(
        sftp.read(&ws("a.txt"))
            .await
            .unwrap_or_else(|e| panic!("remote a.txt: {e:?}")),
        b"REMOTE-V2\n"
    );
    assert_eq!(
        std::fs::read(local_ws.join("a.txt")).unwrap_or_else(|e| panic!("local a.txt: {e:?}")),
        b"LOCAL-ONLY-CONTENT\n",
        "local placeholder file must stay untouched"
    );

    // External remote change after read must be detected as stale (remote hash, not local).
    let r3 = disp
        .execute_tool(
            "t1",
            "c5",
            "read_file",
            r#"{"path":"a.txt"}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(!r3.is_error, "{}", r3.content);
    sftp.write_atomic(&ws("a.txt"), b"CHANGED-EXTERNALLY\n")
        .await
        .unwrap_or_else(|e| panic!("external remote edit: {e:?}"));
    disp.strict_read_before_edit = true;
    let w3 = disp
        .execute_tool(
            "t1",
            "c6",
            "write_file",
            r#"{"path":"a.txt","content":"SHOULD-NOT-LAND\n"}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(w3.is_error, "stale remote write must be rejected");
    assert!(w3.content.contains("FS_STALE_VERSION"), "{}", w3.content);
    assert_eq!(
        sftp.read(&ws("a.txt"))
            .await
            .unwrap_or_else(|e| panic!("remote a.txt: {e:?}")),
        b"CHANGED-EXTERNALLY\n"
    );

    // Missing remote file -> clean error; path escape -> rejected.
    let miss = disp
        .execute_tool(
            "t1",
            "c7",
            "read_file",
            r#"{"path":"nope.txt"}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(miss.is_error);
    let esc = disp
        .execute_tool(
            "t1",
            "c8",
            "read_file",
            r#"{"path":"../../etc/passwd"}"#,
            CancellationToken::new(),
        )
        .await;
    assert!(
        esc.is_error,
        "path escape must be rejected: {}",
        esc.content
    );
    // Must not leak /etc/passwd content (passwd line format `root:x:0:0:`); the standard
    // error text "path escapes workspace root: ..." legitimately contains the bare token `root:`.
    assert!(!esc.content.contains("root:x:0:0"), "{}", esc.content);
    assert!(esc.content.contains("path error"), "{}", esc.content);

    let _ = sh(&core, &format!("rm -rf {root}")).await;
}
