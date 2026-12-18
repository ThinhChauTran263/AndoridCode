//! BUG-16 (RED first): stopping a PRoot command (timeout or cancel) must kill the whole process tree.
//! Measured on emulator-5554: proot ignores SIGTERM and a SIGKILL to proot alone orphans its children
//! (node/vite re-parented to init). A fake `libproot.so` reproduces that: it ignores TERM, starts a
//! long-running child and waits. After `exec_command` returns, the child must be gone.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::error::Error;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ac_backend::proot::{ProotLayout, ProotLinuxBackend, PROOT_SETUP_VERSION};
use ac_backend::{
    AndroidRuntimePaths, CommandSpec, DistributionFlavor, ExecutionBackend, ProcessLimits,
};
use tokio_util::sync::CancellationToken;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn paths_in(root: &Path) -> AndroidRuntimePaths {
    AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("lib"),
    }
}

fn shell() -> &'static str {
    if Path::new("/system/bin/sh").exists() {
        "/system/bin/sh"
    } else {
        "/bin/sh"
    }
}

fn write_setup_marker(layout: &ProotLayout) -> TestResult {
    let marker = layout.setup_marker();
    let parent = marker.parent().ok_or("setup marker has no parent")?;
    std::fs::create_dir_all(parent)?;
    std::fs::write(
        &marker,
        format!("{{\"setup_version\": {PROOT_SETUP_VERSION}}}"),
    )?;
    Ok(())
}

/// Installs a fake `libproot.so` that ignores SIGTERM, starts `sleep 300` in the background, records the
/// child PID in `pid_file` and waits; plus the setup marker so the backend is runnable.
fn backend_with_fake_proot(root: &Path, pid_file: &Path) -> TestResult<ProotLinuxBackend> {
    let paths = paths_in(root);
    let layout = ProotLayout::new(&paths);
    std::fs::create_dir_all(&paths.native_lib_dir)?;
    let script = format!(
        "#!{sh}\ntrap '' TERM\nsleep 300 &\necho $! > '{pid}'\nwait\n",
        sh = shell(),
        pid = pid_file.display()
    );
    std::fs::write(layout.libproot(), script)?;
    std::fs::set_permissions(layout.libproot(), std::fs::Permissions::from_mode(0o755))?;
    write_setup_marker(&layout)?;
    Ok(ProotLinuxBackend::new(paths, DistributionFlavor::Sideload))
}

fn spec(cwd: PathBuf, timeout: Duration) -> CommandSpec {
    CommandSpec {
        program: "/bin/sh".into(),
        args: vec!["-c".into(), "true".into()],
        cwd,
        extra_env: BTreeMap::new(),
        timeout,
        limits: ProcessLimits::default(),
    }
}

fn read_child_pid(pid_file: &Path, within: Duration) -> TestResult<i32> {
    let deadline = Instant::now() + within;
    while Instant::now() < deadline {
        if let Ok(s) = std::fs::read_to_string(pid_file) {
            if let Ok(pid) = s.trim().parse::<i32>() {
                return Ok(pid);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(format!(
        "fake proot never wrote its child pid to {}",
        pid_file.display()
    )
    .into())
}

/// Alive = the pid exists and is not a zombie.
fn is_alive(pid: i32) -> bool {
    // SAFETY: kill(pid, 0) only checks for existence/permission, it delivers no signal.
    let exists = unsafe { libc::kill(pid, 0) } == 0;
    if !exists {
        return false;
    }
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    !status
        .lines()
        .any(|l| l.starts_with("State:") && l.contains('Z'))
}

fn assert_dies(pid: i32, what: &str) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if !is_alive(pid) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Clean up before failing so the red run does not leave the orphan behind.
    // SAFETY: plain signal delivery to a pid this test created.
    unsafe { libc::kill(pid, libc::SIGKILL) };
    Err(
        format!("{what}: child pid {pid} of the PRoot command survived (orphaned process tree)")
            .into(),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn timeout_kills_the_whole_proot_process_tree() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let pid_file = tmp.path().join("child.pid");
    let backend = backend_with_fake_proot(tmp.path(), &pid_file)?;
    let out = backend
        .exec_command(
            spec(tmp.path().to_path_buf(), Duration::from_secs(2)),
            CancellationToken::new(),
        )
        .await?;
    assert!(out.timed_out, "expected a timeout, got {out:?}");
    let child = read_child_pid(&pid_file, Duration::from_secs(1))?;
    assert_dies(child, "timeout")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancel_kills_the_whole_proot_process_tree() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let pid_file = tmp.path().join("child.pid");
    let backend = backend_with_fake_proot(tmp.path(), &pid_file)?;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let pf = pid_file.clone();
    let canceller = tokio::spawn(async move {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !pf.exists() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        trigger.cancel();
    });
    let out = backend
        .exec_command(
            spec(tmp.path().to_path_buf(), Duration::from_secs(30)),
            cancel,
        )
        .await?;
    canceller.await?;
    assert!(out.cancelled, "expected a cancelled result, got {out:?}");
    let child = read_child_pid(&pid_file, Duration::from_secs(1))?;
    assert_dies(child, "cancel")
}

/// Real PRoot + real Debian rootfs through the production `exec_command` (run on the device as the app UID).
/// Needs `ANDROIDCODE_TEST_REAL_PROOT_LIBS` (dir with libproot.so, libproot-loader.so, libtalloc.so.2) and
/// `ANDROIDCODE_TEST_REAL_PROOT_ROOTFS` (extracted rootfs). Without them it prints SKIP and proves nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_proot_timeout_leaves_no_guest_process_behind() -> TestResult {
    let (Ok(libs), Ok(rootfs)) = (
        std::env::var("ANDROIDCODE_TEST_REAL_PROOT_LIBS"),
        std::env::var("ANDROIDCODE_TEST_REAL_PROOT_ROOTFS"),
    ) else {
        eprintln!(
            "SKIP real_proot: ANDROIDCODE_TEST_REAL_PROOT_LIBS/_ROOTFS not set (not evidence)"
        );
        return Ok(());
    };
    let tmp = tempfile::tempdir()?;
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: PathBuf::from(&libs),
    };
    let layout = ProotLayout::new(&paths);
    let link = layout.rootfs();
    std::fs::create_dir_all(link.parent().ok_or("rootfs path has no parent")?)?;
    std::os::unix::fs::symlink(&rootfs, &link)?;
    if !layout.setup_marker().exists() {
        write_setup_marker(&layout)?;
    }
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(&ws)?;
    let backend = ProotLinuxBackend::new(paths, DistributionFlavor::Sideload);
    let spec = CommandSpec {
        program: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            "sleep 300 & echo $! > /workspace/child.pid; wait".into(),
        ],
        cwd: ws.clone(),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(5),
        limits: ProcessLimits::default(),
    };
    let out = backend.exec_command(spec, CancellationToken::new()).await?;
    assert!(out.timed_out, "expected a timeout, got {out:?}");
    let child = read_child_pid(&ws.join("child.pid"), Duration::from_secs(2))?;
    eprintln!("real_proot: guest child pid {child}");
    assert_dies(child, "real proot timeout")
}
