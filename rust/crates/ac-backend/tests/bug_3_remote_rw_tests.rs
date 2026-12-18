//! BUG-3: `RemoteSshBackend::read_file` / `write_file` must never touch the LOCAL disk (I-5).
//! Exercised against a REAL Docker `lscr.io/linuxserver/openssh-server` (same harness env as
//! `p2_02_sftp_fs_tests.rs`). `ANDROIDCODE_TEST_SSH_REQUIRED=1` turns a missing harness into a failure.
//!
//! Errors are propagated with `?` (no `expect()`), so this file adds nothing to the
//! workspace `clippy::expect_used` set under `-D warnings`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_backend::{
    BackendError, BackendErrorCode, EncryptedSshKeyStore, ExecutionBackend, HostKeyPolicy,
    KnownHostsStore, RemoteSshBackend, SshAuth, SshConnectConfig, SshCore,
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

type TestResult<T = ()> = Result<T, String>;

trait Ctx<T> {
    fn ctx(self, what: &str) -> TestResult<T>;
}

impl<T, E: std::fmt::Display> Ctx<T> for Result<T, E> {
    fn ctx(self, what: &str) -> TestResult<T> {
        self.map_err(|e| format!("{what}: {e}"))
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
        b"bug-3-remote-rw-test-master-key",
    ));
    key_store
        .import_and_store("bug-3", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "bug-3".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = SshCore::new(cfg);
    core.connect().await.ctx("connect to docker sshd")?;
    Ok(Some(core))
}

fn is_unsupported_remote(err: &BackendError) -> bool {
    matches!(
        err,
        BackendError::Coded {
            code: BackendErrorCode::UnsupportedOnRemoteWorkspace,
            ..
        }
    )
}

#[tokio::test]
async fn live_remote_backend_legacy_read_write_never_touch_local_disk() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = format!("ac-bug3-legacy-{nanos}");
    let out = core
        .exec(
            &format!("mkdir -p {root}"),
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await
        .ctx("remote mkdir")?;
    assert_eq!(out.exit_code, 0);
    let backend = RemoteSshBackend::with_ssh_core(core.clone(), root.clone());

    let local = dir.path().join("local-only.txt");
    std::fs::write(&local, b"LOCAL-DISK-CONTENT\n").ctx("write local file")?;

    // Legacy read_file with a LOCAL canonical path must fail closed, not leak local bytes.
    let read = backend.read_file(&local, None).await;
    match read {
        Ok(slice) => panic!(
            "RemoteSshBackend::read_file read the LOCAL disk (content={:?})",
            slice.content
        ),
        Err(e) => assert!(is_unsupported_remote(&e), "unexpected error: {e}"),
    }

    // Legacy write_file must fail closed and leave the local file untouched.
    let write = backend.write_file(&local, b"OVERWRITTEN").await;
    match write {
        Ok(()) => panic!("RemoteSshBackend::write_file wrote to the LOCAL disk"),
        Err(e) => assert!(is_unsupported_remote(&e), "unexpected error: {e}"),
    }
    assert_eq!(
        std::fs::read(&local).ctx("re-read local")?,
        b"LOCAL-DISK-CONTENT\n"
    );
    let fresh = dir.path().join("never-created.txt");
    assert!(backend.write_file(&fresh, b"x").await.is_err());
    assert!(!fresh.exists(), "write_file created a LOCAL file");

    let _ = core
        .exec(
            &format!("rm -rf {root}"),
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await;
    Ok(())
}
