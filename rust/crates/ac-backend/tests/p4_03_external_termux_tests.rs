//! P4-03: `ExternalTermuxBackend` over pure-Rust `SshCore` (Termux `sshd`, default `127.0.0.1:8022`)
//! plus the auxiliary `RUN_COMMAND` intent spec. Offline/unit half; the live Docker-sshd half is
//! `p4_03_termux_live_tests.rs`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ac_backend::termux::{
    termux_connect_config, termux_setup_command, TermuxRunCommand, RUN_COMMAND_ACTION,
    RUN_COMMAND_EXTRA_ARGUMENTS, RUN_COMMAND_EXTRA_BACKGROUND, RUN_COMMAND_EXTRA_PATH,
    RUN_COMMAND_EXTRA_WORKDIR, RUN_COMMAND_PERMISSION, RUN_COMMAND_SERVICE, TERMUX_DEFAULT_PREFIX,
    TERMUX_DEFAULT_PROJECTS_ROOT, TERMUX_PACKAGE, TERMUX_SSHD_DEFAULT_HOST,
    TERMUX_SSHD_DEFAULT_PORT,
};
use ac_backend::{
    BackendError, BackendErrorCode, BackendKind, Capabilities, CommandSpec, ExecutionBackend,
    ExternalTermuxBackend, HostKeyPolicy, KnownHostsStore, ProcessLimits, RuntimeBackendStatus,
    SshAuth, SshCore,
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

#[test]
fn defaults_target_termux_loopback_8022_with_strict_host_keys() -> TestResult {
    assert_eq!(TERMUX_SSHD_DEFAULT_HOST, "127.0.0.1");
    assert_eq!(TERMUX_SSHD_DEFAULT_PORT, 8022);
    assert!(TERMUX_DEFAULT_PROJECTS_ROOT.ends_with("/home/androidcode/projects"));
    let dir = TempDir::new()?;
    let kh = Arc::new(KnownHostsStore::new_empty(dir.path().join("kh")));
    let cfg = termux_connect_config(TERMUX_SSHD_DEFAULT_PORT, "termux", SshAuth::None, kh);
    assert_eq!(cfg.host, "127.0.0.1");
    assert_eq!(cfg.port, 8022);
    assert_eq!(cfg.host_key_policy, HostKeyPolicy::Strict);

    let core = SshCore::new(cfg);
    let backend = ExternalTermuxBackend::with_ssh_core(core, "projects/demo");
    assert_eq!(backend.kind(), BackendKind::ExternalTermux);
    assert!(backend.is_ssh_attached());
    assert!(backend.is_available());
    let caps = backend.capabilities();
    assert!(caps.contains(Capabilities::PERSISTENT_PTY | Capabilities::NATIVE_SPEED));
    assert!(!caps.contains(Capabilities::LOCAL_FS));
    assert!(!caps.contains(Capabilities::PLAY_ALLOWED));
    let cmd = backend.build_remote_command(&spec("node", &["-e", "console.log(1)"]));
    assert_eq!(cmd, "cd projects/demo && node -e 'console.log(1)'");
    Ok(())
}

#[tokio::test]
async fn unattached_backend_fails_closed_and_never_spawns_locally() -> TestResult {
    let dir = TempDir::new()?;
    let prefix = dir.path().join("usr");
    std::fs::create_dir_all(prefix.join("bin"))?;
    let backend = ExternalTermuxBackend::new(prefix, dir.path().join("home"));
    assert!(!backend.is_ssh_attached());
    let marker = dir.path().join("spawned-locally");
    let res = backend
        .exec_command(
            spec("sh", &["-c", &format!("touch '{}'", marker.display())]),
            CancellationToken::new(),
        )
        .await;
    assert!(matches!(
        res,
        Err(BackendError::Coded {
            code: BackendErrorCode::SetupRequired,
            ..
        })
    ));
    assert!(!marker.exists(), "must never fall back to a local spawn");
    match backend.status().await {
        RuntimeBackendStatus::NeedsSetup { steps } => {
            assert!(steps.iter().any(|s| s
                .command_hint
                .as_deref()
                .is_some_and(|h| h.contains("pkg install -y openssh tmux"))));
        }
        other => panic!("expected NeedsSetup, got {other:?}"),
    }
    Ok(())
}

#[test]
fn setup_command_and_run_command_spec_follow_appendix_c6() -> TestResult {
    let pubkey = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample androidcode";
    let cmd = termux_setup_command(pubkey)?;
    assert!(cmd.starts_with("pkg install -y openssh tmux && mkdir -p ~/.ssh"));
    assert!(cmd.contains(&format!("echo '{pubkey}' >> ~/.ssh/authorized_keys")));
    assert!(cmd.ends_with("chmod 600 ~/.ssh/authorized_keys && sshd"));
    for bad in [
        "",
        "ssh-rsa x'; rm -rf ~",
        "ssh-ed25519 AAA\nsshd",
        "not-a-key",
    ] {
        assert!(termux_setup_command(bad).is_err(), "must reject {bad:?}");
    }

    assert_eq!(TERMUX_PACKAGE, "com.termux");
    assert_eq!(RUN_COMMAND_PERMISSION, "com.termux.permission.RUN_COMMAND");
    assert_eq!(RUN_COMMAND_ACTION, "com.termux.RUN_COMMAND");
    assert_eq!(RUN_COMMAND_SERVICE, "com.termux.app.RunCommandService");
    assert_eq!(RUN_COMMAND_EXTRA_PATH, "com.termux.RUN_COMMAND_PATH");
    assert_eq!(
        RUN_COMMAND_EXTRA_ARGUMENTS,
        "com.termux.RUN_COMMAND_ARGUMENTS"
    );
    assert_eq!(RUN_COMMAND_EXTRA_WORKDIR, "com.termux.RUN_COMMAND_WORKDIR");
    assert_eq!(
        RUN_COMMAND_EXTRA_BACKGROUND,
        "com.termux.RUN_COMMAND_BACKGROUND"
    );

    let start = TermuxRunCommand::start_sshd(TERMUX_DEFAULT_PREFIX);
    assert_eq!(start.path, format!("{TERMUX_DEFAULT_PREFIX}/bin/sshd"));
    assert!(start.arguments.is_empty());
    assert!(start.background);
    let probe = TermuxRunCommand::version_probe(TERMUX_DEFAULT_PREFIX);
    assert_eq!(probe.path, format!("{TERMUX_DEFAULT_PREFIX}/bin/sh"));
    assert_eq!(probe.arguments[0], "-c");
    assert!(probe.arguments[1].contains("command -v sshd"));
    assert!(probe.background);
    Ok(())
}

#[tokio::test]
async fn status_reports_unreachable_when_termux_sshd_is_down() -> TestResult {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    drop(listener);
    let dir = TempDir::new()?;
    let kh = Arc::new(KnownHostsStore::new_empty(dir.path().join("kh")));
    let core = SshCore::new(termux_connect_config(port, "termux", SshAuth::None, kh));
    let backend = ExternalTermuxBackend::with_ssh_core(core, TERMUX_DEFAULT_PROJECTS_ROOT);
    match backend.status().await {
        RuntimeBackendStatus::Error { code, message } => {
            assert_eq!(code, BackendErrorCode::Unreachable);
            assert!(
                message.contains("RUN_COMMAND") || message.contains("sshd"),
                "{message}"
            );
        }
        other => panic!("expected Unreachable, got {other:?}"),
    }
    Ok(())
}
