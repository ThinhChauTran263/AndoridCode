use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ac_backend::{
    probe_backends, AndroidRuntimePaths, AvfLinuxBackend, BackendError, BackendKind,
    BackendProbeConfig, BackendRouter, CommandSpec, ExecutionBackend, ExternalTermuxBackend,
    KiriContainerConfig, LocalKiriBackend, ProcessLimits,
};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

/// Creates a real executable mock `kiri` script on the current platform (`.cmd` on Windows,
/// POSIX `#!/bin/sh` with `0755` permissions on Unix) that validates real `kiri run` invocations,
/// emits stdout + stderr, returns requested exit codes, and supports long sleeps for cancellation/timeout tests.
fn create_mock_kiri_executable(dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let script = dir.join("mock-kiri.cmd");
        let body = "\
@echo off
if \"%~1\"==\"--version\" (
  echo kiri 0.9.4-mock
  exit /b 0
)
echo KIRI_ARGV=%*
echo KIRI_BACKEND=%ANDROIDCODE_BACKEND%
echo KIRI_SAFE_ENV=%NODE_ENV%
echo KIRI_SECRET_LEAK=%ANTHROPIC_API_KEY%
echo KIRI_STDERR_LINE 1>&2
echo %* | findstr /C:\"fail-42\" >nul
if not errorlevel 1 exit /b 42
echo %* | findstr /C:\"sleep-sim\" >nul
if not errorlevel 1 (
  ping -n 4 127.0.0.1 >nul 2>&1
  exit /b 0
)
exit /b 0
";
        std::fs::write(&script, body).expect("write mock-kiri.cmd");
        script
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let script = dir.join("mock-kiri");
        let body = "\
#!/bin/sh
if [ \"$1\" = \"--version\" ]; then
  echo \"kiri 0.9.4-mock\"
  exit 0
fi
echo \"KIRI_ARGV=$*\"
echo \"KIRI_BACKEND=$ANDROIDCODE_BACKEND\"
echo \"KIRI_SAFE_ENV=$NODE_ENV\"
echo \"KIRI_SECRET_LEAK=$ANTHROPIC_API_KEY\"
echo \"KIRI_STDERR_LINE\" >&2
for a in \"$@\"; do
  if [ \"$a\" = \"fail-42\" ]; then
    exit 42
  fi
  if [ \"$a\" = \"sleep-sim\" ]; then
    sleep 15
    exit 0
  fi
done
exit 0
";
        std::fs::write(&script, body).expect("write mock-kiri");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))
            .expect("chmod mock-kiri");
        script
    }
}

fn make_test_paths(root: &Path) -> AndroidRuntimePaths {
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("lib"),
    };
    paths.ensure_layout().expect("ensure layout");
    paths
}

#[tokio::test]
async fn local_kiri_e2e_mock_wrapper_verifies_flags_stdout_stderr_and_exit_code() {
    let tmp = TempDir::new().expect("tempdir");
    let ws = tmp.path().join("workspace");
    std::fs::create_dir_all(&ws).expect("ws dir");
    let mock_kiri = create_mock_kiri_executable(tmp.path());

    let kiri_backend = LocalKiriBackend::new(KiriContainerConfig {
        enabled: true,
        binary_path: mock_kiri.to_string_lossy().into_owned(),
        image: "debian:bookworm-slim".into(),
        network_enabled: false,
        memory_limit_mb: Some(256),
    });
    assert_eq!(kiri_backend.kind(), BackendKind::LocalKiri);
    assert!(kiri_backend.is_available());

    let mut extra_env = BTreeMap::new();
    extra_env.insert("NODE_ENV".into(), "production".into());
    extra_env.insert("ANTHROPIC_API_KEY".into(), "should-never-leak".into());

    let spec = CommandSpec {
        program: "pytest".into(),
        args: vec!["-q".into(), "tests/unit".into()],
        cwd: ws.clone(),
        extra_env,
        timeout: Duration::from_secs(10),
        limits: ProcessLimits::default(),
    };
    let out = kiri_backend
        .exec_command(spec, CancellationToken::new())
        .await
        .expect("kiri exec ok");

    assert_eq!(out.exit_code, 0, "stderr={}", out.stderr);
    assert!(!out.timed_out);
    assert!(!out.cancelled);
    assert!(
        out.stdout.contains("run --rm -v"),
        "expected kiri run mount flags, got: {}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains(&format!("{}:/workspace", ws.to_string_lossy())),
        "expected workspace mount flag, got: {}",
        out.stdout
    );
    assert!(out.stdout.contains("-w /workspace"), "stdout={}", out.stdout);
    assert!(out.stdout.contains("--network=none"), "stdout={}", out.stdout);
    assert!(out.stdout.contains("--memory=256m"), "stdout={}", out.stdout);
    assert!(
        out.stdout.contains("debian:bookworm-slim pytest -q tests/unit"),
        "stdout={}",
        out.stdout
    );
    assert!(
        out.stdout.contains("KIRI_BACKEND=local_kiri"),
        "stdout={}",
        out.stdout
    );
    assert!(
        out.stdout.contains("KIRI_SAFE_ENV=production"),
        "stdout={}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("should-never-leak"),
        "secret env must be stripped, stdout={}",
        out.stdout
    );
    assert!(
        out.stderr.contains("KIRI_STDERR_LINE"),
        "expected stderr capture, got: {}",
        out.stderr
    );

    // Non-zero exit code propagation
    let fail_spec = CommandSpec {
        program: "fail-42".into(),
        args: Vec::new(),
        cwd: ws,
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(10),
        limits: ProcessLimits::default(),
    };
    let fail_out = kiri_backend
        .exec_command(fail_spec, CancellationToken::new())
        .await
        .expect("kiri non-zero exit ok");
    assert_eq!(fail_out.exit_code, 42);
    assert!(!fail_out.cancelled);
    assert!(!fail_out.timed_out);
}

#[tokio::test]
async fn local_kiri_e2e_cancellation_and_timeout() {
    let tmp = TempDir::new().expect("tempdir");
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(&ws).expect("ws dir");
    let mock_kiri = create_mock_kiri_executable(tmp.path());

    let kiri_backend = LocalKiriBackend::new(KiriContainerConfig {
        enabled: true,
        binary_path: mock_kiri.to_string_lossy().into_owned(),
        image: "node:22-slim".into(),
        network_enabled: true,
        memory_limit_mb: Some(512),
    });

    // 1. Pre-cancelled token returns immediately without spawning
    let pre_cancel = CancellationToken::new();
    pre_cancel.cancel();
    let pre_out = kiri_backend
        .exec_command(
            CommandSpec {
                program: "sleep-sim".into(),
                args: Vec::new(),
                cwd: ws.clone(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(10),
                limits: ProcessLimits::default(),
            },
            pre_cancel,
        )
        .await
        .expect("pre-cancel ok");
    assert!(pre_out.cancelled);
    assert_eq!(pre_out.exit_code, 130);

    // 2. Live cancellation interrupts a running mock kiri command promptly
    let cancel = CancellationToken::new();
    let cancel_trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        cancel_trigger.cancel();
    });
    let started = std::time::Instant::now();
    let cancel_out = kiri_backend
        .exec_command(
            CommandSpec {
                program: "sleep-sim".into(),
                args: Vec::new(),
                cwd: ws.clone(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(10),
                limits: ProcessLimits::default(),
            },
            cancel,
        )
        .await
        .expect("live cancel ok");
    assert!(cancel_out.cancelled);
    assert_eq!(cancel_out.exit_code, 130);
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "cancellation took too long: {:?}",
        started.elapsed()
    );

    // 3. Timeout enforces deadline cleanly
    let timeout_out = kiri_backend
        .exec_command(
            CommandSpec {
                program: "sleep-sim".into(),
                args: Vec::new(),
                cwd: ws,
                extra_env: BTreeMap::new(),
                timeout: Duration::from_millis(200),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await
        .expect("timeout ok");
    assert!(timeout_out.timed_out);
    assert_eq!(timeout_out.exit_code, 124);
}

#[tokio::test]
async fn local_kiri_missing_binary_fails_closed_as_unavailable() {
    let tmp = TempDir::new().expect("tempdir");
    let kiri = LocalKiriBackend::new(KiriContainerConfig {
        enabled: true,
        binary_path: tmp.path().join("does-not-exist-kiri").to_string_lossy().into(),
        ..KiriContainerConfig::default()
    });
    assert!(!kiri.is_available());

    let res = kiri
        .exec_command(
            CommandSpec {
                program: "echo".into(),
                args: vec!["hi".into()],
                cwd: tmp.path().to_path_buf(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(5),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await;
    assert!(matches!(res, Err(BackendError::Unavailable(_))));
}

#[tokio::test]
async fn probe_backends_detects_real_mock_kiri_live_avf_loopback_termux_and_local_pack() {
    let tmp = TempDir::new().expect("tempdir");
    let paths = make_test_paths(tmp.path());
    std::fs::create_dir_all(paths.prefix_dir().join("bin")).expect("local bin");
    let mock_kiri = create_mock_kiri_executable(tmp.path());

    // Live loopback listener simulating AVF Debian VM SSH
    let avf_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind avf");
    let avf_port = avf_listener.local_addr().expect("addr").port();

    // Valid External Termux prefix layout
    let termux_prefix = tmp.path().join("ext-termux-usr");
    std::fs::create_dir_all(termux_prefix.join("bin")).expect("termux bin");

    let cfg = BackendProbeConfig {
        paths: paths.clone(),
        kiri_binary: Some(mock_kiri.to_string_lossy().into_owned()),
        avf_host: "127.0.0.1".into(),
        avf_port,
        avf_probe_timeout: Duration::from_millis(250),
        external_termux_prefix: Some(termux_prefix),
        remote_ssh: None,
    };

    let statuses = probe_backends(&cfg).await;
    assert_eq!(statuses.len(), 5);

    let local_pack = statuses
        .iter()
        .find(|s| s.kind == BackendKind::LocalPack)
        .expect("LocalPack");
    assert!(local_pack.available);
    assert!(local_pack.kiri_supported);

    let local_kiri = statuses
        .iter()
        .find(|s| s.kind == BackendKind::LocalKiri)
        .expect("LocalKiri");
    assert!(local_kiri.available);
    assert!(local_kiri.kiri_supported);
    assert!(
        local_kiri.version_or_detail.contains("kiri 0.9.4-mock"),
        "detail={}",
        local_kiri.version_or_detail
    );

    let avf = statuses
        .iter()
        .find(|s| s.kind == BackendKind::AvfLinux)
        .expect("AvfLinux");
    assert!(avf.available);
    assert!(avf.kiri_supported);

    let termux = statuses
        .iter()
        .find(|s| s.kind == BackendKind::ExternalTermux)
        .expect("ExternalTermux");
    assert!(termux.available);
    assert!(!termux.kiri_supported);

    let ssh = statuses
        .iter()
        .find(|s| s.kind == BackendKind::RemoteSsh)
        .expect("RemoteSsh");
    assert!(!ssh.available);
    assert!(ssh.kiri_supported);
    assert!(!ssh.recommended_action.is_empty());

    // Drop AVF listener and verify unreachable probe reports available=false cleanly
    drop(avf_listener);
    let closed_cfg = BackendProbeConfig {
        avf_port: 1, // closed port
        external_termux_prefix: None,
        ..cfg
    };
    let closed_statuses = probe_backends(&closed_cfg).await;
    let avf_down = closed_statuses
        .iter()
        .find(|s| s.kind == BackendKind::AvfLinux)
        .expect("AvfLinux down");
    assert!(!avf_down.available);
    let termux_missing = closed_statuses
        .iter()
        .find(|s| s.kind == BackendKind::ExternalTermux)
        .expect("Termux missing");
    assert!(!termux_missing.available);
}

#[tokio::test]
async fn backend_router_routes_each_kind_and_fails_closed_when_unconfigured() {
    let tmp = TempDir::new().expect("tempdir");
    let paths = make_test_paths(tmp.path());
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(&ws).expect("ws");
    let mock_kiri = create_mock_kiri_executable(tmp.path());

    let router = std::sync::Arc::new(BackendRouter::new(paths));
    router.set_local_kiri(Some(LocalKiriBackend::new(KiriContainerConfig {
        enabled: true,
        binary_path: mock_kiri.to_string_lossy().into_owned(),
        image: "debian:bookworm-slim".into(),
        network_enabled: false,
        memory_limit_mb: Some(384),
    })));
    router.set_avf_linux(AvfLinuxBackend::default());

    assert_eq!(
        router.resolve(BackendKind::LocalPack).expect("lp").kind(),
        BackendKind::LocalPack
    );
    assert_eq!(
        router.resolve(BackendKind::LocalKiri).expect("lk").kind(),
        BackendKind::LocalKiri
    );
    assert_eq!(
        router.resolve(BackendKind::AvfLinux).expect("avf").kind(),
        BackendKind::AvfLinux
    );

    // Enabling prefer_local_kiri_for_avf routes AvfLinux workspaces through LocalKiriBackend
    router.set_prefer_local_kiri_for_avf(true);
    let avf_routed = router.routed_backend(BackendKind::AvfLinux);
    assert_eq!(avf_routed.kind(), BackendKind::LocalKiri);
    let out = avf_routed
        .exec_command(
            CommandSpec {
                program: "cargo".into(),
                args: vec!["--version".into()],
                cwd: ws.clone(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(10),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await
        .expect("routed kiri exec");
    assert_eq!(out.exit_code, 0);
    assert!(out.stdout.contains("--memory=384m"));
    assert!(out.stdout.contains("cargo --version"));

    // Unconfigured RemoteSsh and ExternalTermux fail closed (NEVER silently run on LocalPack)
    assert!(matches!(
        router.resolve(BackendKind::RemoteSsh),
        Err(BackendError::Unavailable(_))
    ));
    let ssh_routed = router.routed_backend(BackendKind::RemoteSsh);
    let ssh_err = ssh_routed
        .exec_command(
            CommandSpec {
                program: "echo".into(),
                args: vec!["hi".into()],
                cwd: ws.clone(),
                extra_env: BTreeMap::new(),
                timeout: Duration::from_secs(5),
                limits: ProcessLimits::default(),
            },
            CancellationToken::new(),
        )
        .await;
    assert!(matches!(ssh_err, Err(BackendError::Unavailable(_))));

    // Configuring ExternalTermux with valid bin/ immediately makes routed backend resolve
    let termux_dir = tmp.path().join("termux-usr");
    std::fs::create_dir_all(termux_dir.join("bin")).expect("bin");
    router.set_external_termux(Some(ExternalTermuxBackend::new(
        termux_dir,
        tmp.path().join("termux-home"),
    )));
    assert_eq!(
        router
            .resolve(BackendKind::ExternalTermux)
            .expect("termux")
            .kind(),
        BackendKind::ExternalTermux
    );
}
