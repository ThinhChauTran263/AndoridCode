//! P3-04: Local-first + Sync (batched host SHA-256 diff, exclusions, `.conflict-<ts>` copies),
//! exercised against a REAL Docker sshd (same harness env as `p2_02_sftp_fs_tests.rs`).
//!
//! `ANDROIDCODE_TEST_SSH_REQUIRED=1` turns a missing harness into a hard failure (used for evidence).

use std::collections::BTreeMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_backend::sync::{sync_local_first, SshSha256Hasher, SYNC_MANIFEST_PATH};
use ac_backend::{
    EncryptedSshKeyStore, HostKeyPolicy, KnownHostsStore, LocalFs, SftpFs, SshAuth,
    SshConnectConfig, SshCore, WorkspaceFs, WsPath,
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

type TestResult = Result<(), Box<dyn Error>>;

fn ws(p: &str) -> Result<WsPath, Box<dyn Error>> {
    Ok(WsPath::parse(p)?)
}

fn wss(ps: &[&str]) -> Result<Vec<WsPath>, Box<dyn Error>> {
    ps.iter().map(|p| ws(p)).collect()
}

fn seed(root: &Path, rel: &str, body: &str) -> TestResult {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().ok_or("seed path has no parent")?)?;
    std::fs::write(path, body)?;
    Ok(())
}

async fn sh(core: &SshCore, cmd: &str) -> Result<i32, Box<dyn Error>> {
    let out = core
        .exec(
            cmd,
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await?;
    Ok(out.exit_code)
}

fn unique_root(tag: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("ac-p3-04-{tag}-{nanos}")
}

/// Connects to the Docker sshd with an AES-GCM key store + TOFU-pinned host key.
async fn live_core(dir: &TempDir) -> Result<Option<SshCore>, Box<dyn Error>> {
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        assert!(
            std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_err(),
            "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
        );
        return Ok(None);
    };
    let port: u16 = port_str.parse()?;
    let host = std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let user = std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into());
    let key_path = PathBuf::from(std::env::var("ANDROIDCODE_TEST_SSH_KEY")?);

    let known_hosts = Arc::new(KnownHostsStore::open(dir.path().join("known_hosts"))?);
    let probed = SshCore::probe_host_key(&host, port, Duration::from_secs(10)).await?;
    known_hosts.pin_host_key(&host, port, &probed.key_type, &probed.fingerprint_sha256)?;

    let key_pem = std::fs::read_to_string(&key_path)?;
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"p3-04-sync-test-master-key",
    ));
    key_store.import_and_store("p3-04", &key_pem, None)?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p3-04".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = SshCore::new(cfg);
    core.connect().await?;
    Ok(Some(core))
}

#[tokio::test]
async fn live_local_first_pushes_sha256_diff_and_skips_excluded_dirs() -> TestResult {
    let dir = TempDir::new()?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let root = unique_root("push");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let local_dir = TempDir::new()?;
    for (p, body) in [
        ("a.txt", "alpha\n"),
        ("old.txt", "old\n"),
        ("src/b.rs", "fn b() {}\n"),
        ("node_modules/x/index.js", "x"),
        ("pkg/node_modules/y.js", "y"),
        ("target/debug/t.o", "t"),
        (".venv/bin/py", "v"),
        ("dist/app.js", "d"),
        (".git/objects/ab/cdef", "o"),
    ] {
        seed(local_dir.path(), p, body)?;
    }
    let local = LocalFs::new(local_dir.path().to_path_buf());
    let host = SftpFs::new(core.clone(), root.clone());
    let hasher = SshSha256Hasher::new(core.clone(), root.clone());

    let r1 = sync_local_first(&local, &host, &hasher).await?;
    assert_eq!(r1.pushed, wss(&["a.txt", "old.txt", "src/b.rs"])?);
    assert!(r1.conflicts.is_empty() && r1.pulled.is_empty());
    for gone in [
        "node_modules",
        "pkg/node_modules",
        "target",
        ".venv",
        "dist",
        ".git",
        ".androidcode",
    ] {
        let code = sh(&core, &format!("test ! -e {root}/{gone}")).await?;
        assert_eq!(code, 0, "{gone} must not reach the host");
    }
    assert_eq!(host.read(&ws("a.txt")?).await?, b"alpha\n");
    assert!(local_dir.path().join(SYNC_MANIFEST_PATH).is_file());

    let r2 = sync_local_first(&local, &host, &hasher).await?;
    assert!(r2.pushed.is_empty() && r2.pulled.is_empty() && r2.conflicts.is_empty());
    assert_eq!(r2.unchanged, 3);
    assert_eq!(r2.host_hasher, "sha256sum");
    assert!(r2.host_hash_batches >= 1);

    // Same size, different bytes: only a hash diff can detect it.
    local.write_atomic(&ws("a.txt")?, b"ALPHA\n").await?;
    local.remove(&ws("old.txt")?, false).await?;
    let edit = format!("printf 'fn b2() {{}}\\n' > {root}/src/b.rs");
    assert_eq!(sh(&core, &edit).await?, 0);
    let r3 = sync_local_first(&local, &host, &hasher).await?;
    assert_eq!(r3.pushed, wss(&["a.txt"])?);
    assert_eq!(r3.pulled, wss(&["src/b.rs"])?);
    assert_eq!(r3.deleted_host, wss(&["old.txt"])?);
    assert_eq!(host.read(&ws("a.txt")?).await?, b"ALPHA\n");
    assert_eq!(local.read(&ws("src/b.rs")?).await?, b"fn b2() {}\n");
    assert_eq!(sh(&core, &format!("test ! -e {root}/old.txt")).await?, 0);

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}

#[tokio::test]
async fn live_conflict_keeps_host_and_saves_local_conflict_copy() -> TestResult {
    let dir = TempDir::new()?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let root = unique_root("conflict");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let local_dir = TempDir::new()?;
    seed(local_dir.path(), "a.txt", "base\n")?;
    seed(local_dir.path(), "keep.txt", "k\n")?;
    let local = LocalFs::new(local_dir.path().to_path_buf());
    let host = SftpFs::new(core.clone(), root.clone());
    let hasher = SshSha256Hasher::new(core.clone(), root.clone());
    sync_local_first(&local, &host, &hasher).await?;

    local.write_atomic(&ws("a.txt")?, b"local edit\n").await?;
    let host_edit = format!("printf 'host edit\\n' > {root}/a.txt");
    assert_eq!(sh(&core, &host_edit).await?, 0);

    let r = sync_local_first(&local, &host, &hasher).await?;
    assert!(
        r.pushed.is_empty(),
        "conflict must never overwrite the host"
    );
    assert_eq!(r.conflicts.len(), 1);
    let c = r.conflicts.first().ok_or("missing conflict")?;
    assert_eq!(c.path, ws("a.txt")?);
    assert!(!c.host_deleted);
    assert!(c.conflict_copy.as_str().starts_with("a.txt.conflict-"));
    let host_kept = format!("grep -qx 'host edit' {root}/a.txt");
    assert_eq!(sh(&core, &host_kept).await?, 0, "host bytes untouched");
    assert_eq!(local.read(&ws("a.txt")?).await?, b"host edit\n");
    assert_eq!(local.read(&c.conflict_copy).await?, b"local edit\n");

    let again = sync_local_first(&local, &host, &hasher).await?;
    assert!(again.pushed.is_empty() && again.conflicts.is_empty());
    let no_copy = format!("test -z \"$(ls -A {root} | grep conflict)\"");
    assert_eq!(sh(&core, &no_copy).await?, 0, "conflict copy stays local");
    assert_eq!(sh(&core, &host_kept).await?, 0, "host still wins");

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    Ok(())
}
