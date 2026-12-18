//! P4-03 live half: `ExternalTermuxBackend` exec + SFTP workspace + hard `HostKeyMismatch` (I-8).
//!
//! Runs against a REAL Docker OpenSSH container that plays the role of Termux `sshd`
//! (port via `ANDROIDCODE_TEST_SSH_PORT`; production default stays 8022).
//! `ANDROIDCODE_TEST_SSH_REQUIRED=1` turns a missing harness into a hard failure.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_backend::termux::{termux_connect_config, TERMUX_SSHD_DEFAULT_HOST};
use ac_backend::{
    BackendError, BackendErrorCode, CommandSpec, EncryptedSshKeyStore, ExecutionBackend,
    ExternalTermuxBackend, KnownHostsStore, ProcessLimits, RuntimeBackendStatus, SshAuth, SshCore,
    WorkspaceRef, WsPath,
};
use tempfile::TempDir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
use tokio_util::sync::CancellationToken;

fn spec(program: &str, args: &[&str]) -> CommandSpec {
    CommandSpec {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: PathBuf::from("/ignored-local-cwd"),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(30),
        limits: ProcessLimits::default(),
    }
}

fn harness_port() -> TestResult<Option<u16>> {
    let Ok(port) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        assert!(
            std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_err(),
            "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
        );
        return Ok(None);
    };
    Ok(Some(port.parse()?))
}

fn key_auth(dir: &TempDir) -> TestResult<SshAuth> {
    let key_path = std::env::var("ANDROIDCODE_TEST_SSH_KEY")?;
    let pem = std::fs::read_to_string(key_path)?;
    let store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"p4-03-termux-test-master-key",
    ));
    store.import_and_store("p4-03", &pem, None)?;
    Ok(SshAuth::KeyStoreRef {
        store,
        key_id: "p4-03".into(),
    })
}

fn user() -> String {
    std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into())
}

/// TOFU-pins the Docker sshd host key, then builds a Termux-style `SshCore` on the harness port.
async fn live_core(dir: &TempDir, port: u16) -> TestResult<SshCore> {
    let kh = Arc::new(KnownHostsStore::open(dir.path().join("known_hosts"))?);
    let probed =
        SshCore::probe_host_key(TERMUX_SSHD_DEFAULT_HOST, port, Duration::from_secs(10)).await?;
    kh.pin_host_key(
        TERMUX_SSHD_DEFAULT_HOST,
        port,
        &probed.key_type,
        &probed.fingerprint_sha256,
    )?;
    Ok(SshCore::new(termux_connect_config(
        port,
        user(),
        key_auth(dir)?,
        kh,
    )))
}

fn unique_root() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("ac-p4-03-{nanos}")
}

#[tokio::test]
async fn live_exec_and_sftp_workspace_through_termux_role_sshd() -> TestResult {
    let Some(port) = harness_port()? else {
        return Ok(());
    };
    let dir = TempDir::new()?;
    let core = live_core(&dir, port).await?;
    let root = unique_root();
    let mk = core
        .exec(
            &format!("mkdir -p {root}"),
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await?;
    assert_eq!(mk.exit_code, 0);

    let backend = ExternalTermuxBackend::with_ssh_core(core.clone(), root.clone());
    assert_eq!(backend.status().await, RuntimeBackendStatus::Ready);
    let out = backend
        .exec_command(
            spec(
                "sh",
                &[
                    "-c",
                    "echo backend=$ANDROIDCODE_BACKEND; basename \"$(pwd)\"",
                ],
            ),
            CancellationToken::new(),
        )
        .await?;
    assert_eq!(out.exit_code, 0, "stderr: {}", out.stderr);
    assert!(
        out.stdout.contains("backend=external_termux"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains(&root), "{}", out.stdout);

    let fs = backend.workspace_fs(&WorkspaceRef::new("ws", PathBuf::from("/unused")));
    let p = WsPath::parse("src/hello.txt")?;
    fs.write_atomic(&p, b"hi termux\n").await?;
    assert_eq!(fs.read(&p).await?, b"hi termux\n");
    let cat = backend
        .exec_command(spec("cat", &["src/hello.txt"]), CancellationToken::new())
        .await?;
    assert_eq!(cat.stdout, "hi termux\n");

    let rm = core
        .exec(
            &format!("rm -rf {root}"),
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await?;
    assert_eq!(rm.exit_code, 0);
    core.disconnect().await;
    Ok(())
}

#[tokio::test]
async fn live_host_key_mismatch_hard_blocks_termux_backend() -> TestResult {
    let Some(port) = harness_port()? else {
        return Ok(());
    };
    let dir = TempDir::new()?;
    let kh = Arc::new(KnownHostsStore::open(dir.path().join("kh_bad"))?);
    kh.pin_host_key(
        TERMUX_SSHD_DEFAULT_HOST,
        port,
        "ssh-ed25519",
        "SHA256:TAMPERED_TERMUX_KEY",
    )?;
    let core = SshCore::new(termux_connect_config(port, user(), key_auth(&dir)?, kh));
    let backend = ExternalTermuxBackend::with_ssh_core(core, "ac-p4-03-never-created");
    let res = backend
        .exec_command(spec("true", &[]), CancellationToken::new())
        .await;
    assert!(
        matches!(
            res,
            Err(BackendError::Coded {
                code: BackendErrorCode::HostKeyMismatch,
                ..
            })
        ),
        "expected HostKeyMismatch, got {res:?}"
    );
    Ok(())
}
