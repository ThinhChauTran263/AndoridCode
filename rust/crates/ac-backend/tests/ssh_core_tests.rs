//! Comprehensive tests for P2-01 (`SshCore`, AES-256-GCM `EncryptedSshKeyStore`, TOFU `KnownHostsStore`,
//! hard-block `HostKeyMismatch`, `tmux` PTY attach, and real OpenSSH Docker integration).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ac_backend::{
    build_tmux_attach_command, generate_ed25519_keypair, BackendError, BackendErrorCode,
    CommandSpec, EncryptedSshKeyStore, ExecutionBackend, HostKeyPolicy, HostKeyVerification,
    KnownHostsStore, ProcessLimits, RemoteSshBackend, SshAuth, SshConnectConfig, SshCore,
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

#[test]
fn ed25519_keygen_and_aes256_gcm_keystore_roundtrip_and_tamper_detection() {
    let dir = TempDir::new().expect("tempdir");
    let store = EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"android-keystore-test-master-secret-v1",
    );

    let info = store
        .generate_and_store("keystore:ssh/pc-home", "androidcode-test")
        .expect("generate_and_store");
    assert!(info.public_key_openssh.starts_with("ssh-ed25519 "));
    assert!(info.fingerprint_sha256.starts_with("SHA256:"));
    assert!(store.has_key("pc-home"));
    assert_eq!(store.list_key_ids().expect("list"), vec!["pc-home"]);

    // On-disk encrypted blob must NOT contain plaintext OpenSSH header (I-4)
    let enc_bytes = std::fs::read(dir.path().join("secrets").join("ssh_pc-home.enc")).expect("enc");
    assert!(enc_bytes.starts_with(b"ACSK\x01"));
    assert!(!String::from_utf8_lossy(&enc_bytes).contains("BEGIN OPENSSH PRIVATE KEY"));

    // Debug output must redact master key (I-4)
    let dbg = format!("{store:?}");
    assert!(dbg.contains("[REDACTED]"));
    assert!(!dbg.contains("android-keystore-test-master-secret-v1"));

    // Decrypt with same master key succeeds and matches fingerprint
    let loaded = store.load_private_key("pc-home").expect("load");
    let loaded_fp = loaded
        .public_key()
        .fingerprint(russh::keys::ssh_key::HashAlg::Sha256)
        .to_string();
    assert_eq!(loaded_fp, info.fingerprint_sha256);

    // Decrypt with wrong master key fails with IntegrityFailed
    let wrong_store = EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"different-keystore-master-secret",
    );
    let err = wrong_store
        .load_private_key("pc-home")
        .expect_err("wrong master key must fail");
    assert!(matches!(
        err,
        BackendError::Coded {
            code: BackendErrorCode::IntegrityFailed,
            ..
        }
    ));

    // Tampered ciphertext fails with IntegrityFailed
    let mut tampered = enc_bytes.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0xFF;
    std::fs::write(dir.path().join("secrets").join("ssh_pc-home.enc"), tampered).expect("tamper");
    let tamper_err = store
        .load_private_key("pc-home")
        .expect_err("tampered blob must fail");
    assert!(matches!(
        tamper_err,
        BackendError::Coded {
            code: BackendErrorCode::IntegrityFailed,
            ..
        }
    ));
}

#[test]
fn known_hosts_tofu_and_host_key_mismatch_hard_block() {
    let dir = TempDir::new().expect("tempdir");
    let kh_path = dir.path().join("config").join("known_hosts");
    let kh = KnownHostsStore::open(kh_path.clone()).expect("open");

    // Strict rejects unknown host so UI can show TOFU confirmation dialog
    let v1 = kh
        .verify_or_record(
            "10.0.2.2",
            2222,
            "ssh-ed25519",
            "SHA256:AAAA1111",
            HostKeyPolicy::Strict,
        )
        .expect("verify");
    assert!(matches!(v1, HostKeyVerification::Unknown { .. }));

    // TOFU records first key atomically
    let v2 = kh
        .verify_or_record(
            "10.0.2.2",
            2222,
            "ssh-ed25519",
            "SHA256:AAAA1111",
            HostKeyPolicy::TrustOnFirstUse,
        )
        .expect("tofu");
    assert!(matches!(v2, HostKeyVerification::TrustedOnFirstUse { .. }));

    // Reload from disk and verify match
    let kh_reloaded = KnownHostsStore::open(kh_path).expect("reload");
    let v3 = kh_reloaded
        .verify_or_record(
            "10.0.2.2",
            2222,
            "ssh-ed25519",
            "SHA256:AAAA1111",
            HostKeyPolicy::Strict,
        )
        .expect("matched");
    assert_eq!(v3, HostKeyVerification::Matched);

    // Changed key ALWAYS returns Mismatch even under TrustOnFirstUse (I-8)
    let v4 = kh_reloaded
        .verify_or_record(
            "10.0.2.2",
            2222,
            "ssh-ed25519",
            "SHA256:EVIL9999",
            HostKeyPolicy::TrustOnFirstUse,
        )
        .expect("mismatch");
    assert!(matches!(
        v4,
        HostKeyVerification::Mismatch {
            expected_fingerprint,
            actual_fingerprint,
            ..
        } if expected_fingerprint == "SHA256:AAAA1111" && actual_fingerprint == "SHA256:EVIL9999"
    ));

    // pin_host_key also refuses silent overwrite on mismatch (I-8)
    let pin_err = kh_reloaded
        .pin_host_key("10.0.2.2", 2222, "ssh-ed25519", "SHA256:EVIL9999")
        .expect_err("must block mismatch");
    assert!(matches!(
        pin_err,
        BackendError::Coded {
            code: BackendErrorCode::HostKeyMismatch,
            ..
        }
    ));
}

#[test]
fn ssh_auth_debug_redacts_secrets_and_tmux_attach_escapes_safely() {
    let generated = generate_ed25519_keypair("dbg-test").expect("keygen");
    let auth_key = SshAuth::PrivateKey(Arc::new(generated.private_key));
    assert_eq!(format!("{auth_key:?}"), "SshAuth::PrivateKey([REDACTED])");

    let auth_pw = SshAuth::Password("super-secret-password-123".to_string().into());
    let dbg_pw = format!("{auth_pw:?}");
    assert!(dbg_pw.contains("[REDACTED]"));
    assert!(!dbg_pw.contains("super-secret-password-123"));

    let cmd = build_tmux_attach_command("ws;rm -rf /", Some("/home/dev/my project"));
    assert!(cmd.contains("tmux new-session -A -s ws_rm_-rf__"));
    assert!(cmd.contains("cd '/home/dev/my project'"));
}

#[tokio::test]
async fn live_openssh_docker_e2e_exec_tofu_mismatch_pty_and_remote_backend() {
    // Runs automatically when harness provides live Docker openssh-server env vars
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        return;
    };
    let port: u16 = port_str.parse().expect("valid test ssh port");
    let host = std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let user = std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into());
    let key_path =
        PathBuf::from(std::env::var("ANDROIDCODE_TEST_SSH_KEY").expect("ANDROIDCODE_TEST_SSH_KEY"));

    let dir = TempDir::new().expect("tempdir");
    let kh_path = dir.path().join("known_hosts");
    let known_hosts = Arc::new(KnownHostsStore::open(kh_path).expect("kh"));

    // 1. Probe host key fingerprint (for TOFU UI dialog)
    let probed = SshCore::probe_host_key(&host, port, Duration::from_secs(10))
        .await
        .expect("probe host key");
    assert!(probed.fingerprint_sha256.starts_with("SHA256:"));

    // 2. Import key into AES-256-GCM EncryptedSshKeyStore
    let key_pem = std::fs::read_to_string(&key_path).expect("read ephemeral test key");
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"docker-e2e-test-master-key",
    ));
    key_store
        .import_and_store("docker-e2e", &key_pem, None)
        .expect("import key into AES-GCM store");

    // 3. Strict mode rejects before TOFU pin
    let strict_cfg = SshConnectConfig::new(
        host.clone(),
        port,
        user.clone(),
        SshAuth::KeyStoreRef {
            store: Arc::clone(&key_store),
            key_id: "docker-e2e".into(),
        },
        Arc::clone(&known_hosts),
    )
    .with_policy(HostKeyPolicy::Strict);
    let strict_core = SshCore::new(strict_cfg);
    let strict_err = strict_core
        .connect()
        .await
        .expect_err("strict must reject unpinned host");
    assert!(matches!(
        strict_err,
        BackendError::Coded {
            code: BackendErrorCode::SetupRequired,
            ..
        }
    ));

    // 4. Pin probed fingerprint -> connect & execute multiplexed commands + RemoteSshBackend
    known_hosts
        .pin_host_key(&host, port, &probed.key_type, &probed.fingerprint_sha256)
        .expect("pin");
    strict_core.connect().await.expect("connect after TOFU pin");
    assert!(strict_core.is_connected().await);

    let mut env = BTreeMap::new();
    env.insert("AC_TEST_VAR".into(), "hello_russh".into());
    let out1 = strict_core
        .exec(
            "printf '%s:%s' \"$(whoami)\" \"$AC_TEST_VAR\"",
            &env,
            Duration::from_secs(15),
            CancellationToken::new(),
        )
        .await
        .expect("exec 1");
    assert_eq!(out1.exit_code, 0, "stderr={}", out1.stderr);
    assert_eq!(out1.stdout.trim(), format!("{user}:hello_russh"));

    // Multiplexed second exec reuses same session and returns non-zero exit code accurately
    let out2 = strict_core
        .exec(
            "echo err_msg >&2; exit 7",
            &BTreeMap::new(),
            Duration::from_secs(15),
            CancellationToken::new(),
        )
        .await
        .expect("exec 2");
    assert_eq!(out2.exit_code, 7);
    assert!(out2.stderr.contains("err_msg"));

    // RemoteSshBackend executes via pure-Rust SshCore (NO Command::new("ssh"))
    let backend = RemoteSshBackend::with_ssh_core(strict_core.clone(), "/tmp");
    let be_out = backend
        .exec_command(
            CommandSpec {
                program: "uname".into(),
                args: vec!["-s".into()],
                cwd: PathBuf::from("/tmp"),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(15),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await
        .expect("RemoteSshBackend exec");
    assert_eq!(be_out.exit_code, 0);
    assert_eq!(be_out.stdout.trim(), "Linux");

    // 5. Open SFTP subsystem over the same multiplexed connection
    let sftp = strict_core.open_sftp().await.expect("open sftp");
    let canon = sftp.canonicalize("/tmp").await.expect("sftp canonicalize");
    assert_eq!(canon, "/tmp");
    sftp.close().await.expect("close sftp");

    // 6. Open interactive PTY over the same connection
    let mut pty = strict_core
        .open_pty(80, 24, Some("ac_test_sess"), Some("/tmp"))
        .await
        .expect("open pty");
    pty.resize(100, 30).await.expect("resize pty");
    pty.write(b"echo PTY_OK_TOKEN; exit\n")
        .await
        .expect("write pty");
    let mut pty_buf = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(500), pty.next_msg()).await {
            Ok(Some(russh::ChannelMsg::Data { data })) => {
                pty_buf.push_str(&String::from_utf8_lossy(&data));
                if pty_buf.contains("PTY_OK_TOKEN") {
                    break;
                }
            }
            Ok(Some(russh::ChannelMsg::Close)) | Ok(None) => break,
            _ => {}
        }
    }
    assert!(
        pty_buf.contains("PTY_OK_TOKEN"),
        "expected PTY output, got: {pty_buf}"
    );
    let _ = pty.close().await;

    // 7. Reconnect after disconnect works transparently
    strict_core.disconnect().await;
    assert!(!strict_core.is_connected().await);
    strict_core
        .reconnect_with_backoff(CancellationToken::new())
        .await
        .expect("reconnect");
    assert!(strict_core.is_connected().await);
    strict_core.disconnect().await;

    // 8. HostKeyMismatch hard-blocks connection (I-8)
    let mismatch_kh = Arc::new(KnownHostsStore::open(dir.path().join("mismatch_kh")).expect("kh"));
    mismatch_kh
        .pin_host_key(&host, port, "ssh-ed25519", "SHA256:TAMPERED_EXPECTED_KEY")
        .expect("pin fake");
    let mismatch_core = SshCore::new(
        SshConnectConfig::new(
            host,
            port,
            user,
            SshAuth::KeyStoreRef {
                store: key_store,
                key_id: "docker-e2e".into(),
            },
            mismatch_kh,
        )
        .with_policy(HostKeyPolicy::TrustOnFirstUse),
    );
    let mismatch_err = mismatch_core
        .connect()
        .await
        .expect_err("HostKeyMismatch must hard-block even under TOFU policy");
    assert!(matches!(
        mismatch_err,
        BackendError::Coded {
            code: BackendErrorCode::HostKeyMismatch,
            ..
        }
    ));
}
