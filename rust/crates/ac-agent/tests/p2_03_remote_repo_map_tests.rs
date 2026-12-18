//! P2-03 lát 3 (Thiết kế §0.3: `repo_map.rs`): on an SSH workspace (`RemoteSshBackend`, no
//! `Capabilities::LOCAL_FS`) the `repo_map` tool must list and read source files through
//! `WorkspaceFs` (`list` / `read`) on the REMOTE tree and never scan the local placeholder dir.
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
        b"p2-03-remote-repo-map-test-master-key",
    ));
    key_store
        .import_and_store("p2-03-rm", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-03-rm".into(),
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
) -> TestResult<ToolDispatcher> {
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(&local_ws).ctx("mkdir ws")?;
    let storage = Storage::open(&dir.path().join("db.sqlite")).ctx("open storage")?;
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-p2-03-rm".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-p2-03-rm".to_string(),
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

async fn run(disp: &mut ToolDispatcher, call: &str, tool: &str, args: &str) -> (bool, String) {
    let fut = disp.execute_tool("t1", call, tool, args, CancellationToken::new());
    match tokio::time::timeout(Duration::from_secs(60), fut).await {
        Ok(r) => (r.is_error, r.content),
        Err(_) => panic!("TIMEOUT after 60s: tool={tool} args={args}"),
    }
}

#[test]
fn remote_caps_expose_repo_map() {
    let caps = ac_backend::Capabilities::empty();
    let defs = ac_tools::builtin_tool_definitions_for_caps(caps);
    assert!(
        defs.iter().any(|d| d.name == "repo_map" && d.remote_safe),
        "repo_map must be remote_safe after P2-03 slice 3"
    );
    assert!(ac_tools::is_remote_safe_tool("repo_map"));
    assert!(ac_tools::check_tool_remote_safety("repo_map", caps).is_ok());
}

/// The pure ranking/rendering core must give the same map for the same files no matter where
/// they were read from (local walk vs `WorkspaceFs`).
#[test]
fn repo_map_from_sources_matches_local_walk() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let lib = "pub fn shared_helper() {}\npub struct Widget;\n";
    let main = "fn main() { shared_helper(); let _w = Widget; }\n";
    std::fs::create_dir_all(dir.path().join("src")).ctx("mkdir")?;
    std::fs::write(dir.path().join("src/lib.rs"), lib).ctx("write lib")?;
    std::fs::write(dir.path().join("src/main.rs"), main).ctx("write main")?;
    let local = ac_tools::build_repo_map(dir.path(), 600, 20);
    let from_sources = ac_tools::build_repo_map_from_sources(
        vec![
            ("src/lib.rs".to_string(), lib.to_string()),
            ("src/main.rs".to_string(), main.to_string()),
        ],
        600,
        20,
    );
    assert_eq!(local.rendered, from_sources.rendered);
    assert_eq!(from_sources.files_scanned, 2);
    assert!(ac_tools::is_repo_map_candidate("src/lib.rs", 10));
    assert!(!ac_tools::is_repo_map_candidate("src/lib.rs", 0));
    assert!(!ac_tools::is_repo_map_candidate("README.md", 10));
    assert!(!ac_tools::is_repo_map_candidate("build/gen.rs", 10));
    assert!(!ac_tools::is_repo_map_candidate(
        "a/node_modules/x/index.js",
        10
    ));
    assert!(!ac_tools::is_repo_map_candidate(
        "src/huge.rs",
        10 * 1024 * 1024
    ));
    Ok(())
}

#[tokio::test]
async fn live_remote_repo_map_reads_remote_tree_not_local_disk() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-p2-03-rm-{nanos}");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    sftp.write_atomic(
        &ws("src/lib.rs")?,
        b"pub fn remote_alpha_symbol() {}\npub struct RemoteWidget;\n",
    )
    .await
    .ctx("seed src/lib.rs")?;
    sftp.write_atomic(
        &ws("src/util.rs")?,
        b"pub fn uses_it() { remote_alpha_symbol(); let _ = RemoteWidget; }\n",
    )
    .await
    .ctx("seed src/util.rs")?;
    sftp.write_atomic(&ws("web/app.ts")?, b"export function remoteTsEntry() {}\n")
        .await
        .ctx("seed web/app.ts")?;
    sftp.write_atomic(
        &ws("node_modules/dep/index.js")?,
        b"export function skipped_node_modules_sym() {}\n",
    )
    .await
    .ctx("seed node_modules")?;
    sftp.write_atomic(&ws("build/gen.rs")?, b"pub fn skipped_build_sym() {}\n")
        .await
        .ctx("seed build")?;
    sftp.write_atomic(&ws("docs/readme.md")?, b"# not source\n")
        .await
        .ctx("seed docs")?;

    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");
    std::fs::write(
        local_ws.join("local_only.rs"),
        b"pub fn local_only_symbol() {}\n",
    )
    .ctx("seed local placeholder")?;

    let (err, out) = run(&mut disp, "rm1", "repo_map", "{}").await;
    assert!(!err, "repo_map failed on remote workspace: {out}");
    assert!(out.contains("<repository_map>"), "{out}");
    assert!(out.contains("src/lib.rs:"), "{out}");
    assert!(out.contains("remote_alpha_symbol"), "{out}");
    assert!(out.contains("RemoteWidget"), "{out}");
    assert!(out.contains("web/app.ts:"), "{out}");
    assert!(out.contains("remoteTsEntry"), "{out}");
    assert!(
        !out.contains("local_only_symbol"),
        "repo_map scanned the LOCAL placeholder dir: {out}"
    );
    assert!(!out.contains("skipped_node_modules_sym"), "{out}");
    assert!(!out.contains("skipped_build_sym"), "{out}");
    assert!(!out.contains("readme"), "{out}");
    // Cross-file ranking still works: lib.rs (referenced from util.rs) ranks above util.rs.
    let lib_pos = out.find("src/lib.rs:").unwrap_or(usize::MAX);
    let util_pos = out.find("src/util.rs:").unwrap_or(usize::MAX);
    assert!(lib_pos < util_pos, "{out}");

    // The session-level map (frozen start context / `@repo` mention) uses the same remote path.
    let report = disp.workspace_repo_map(700, 32).await;
    assert!(
        report.rendered.contains("remote_alpha_symbol"),
        "{}",
        report.rendered
    );
    assert!(
        !report.rendered.contains("local_only_symbol"),
        "{}",
        report.rendered
    );

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
