//! P2-06 (RED first): `ProotLinuxBackend`, PRoot launch argv (Design C.1), fake-proc, `ac-setup-debian.sh`,
//! `ac-install` (SHA-256), sideload-only 16KB jniLibs (I-1, I-3).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ac_backend::proot::{
    ac_install_recipe, ac_install_script, verify_sha256, write_fake_proc, ProotLayout,
    ProotLinuxBackend, AC_INSTALL_TOOLS, AC_SETUP_DEBIAN_SH, FAKE_PROC_FILES, PROOT_KERNEL_RELEASE,
};
use ac_backend::{
    AndroidRuntimePaths, BackendError, BackendErrorCode, BackendKind, BackendRouter, Capabilities,
    CommandSpec, DistributionFlavor, ExecutionBackend, ProcessLimits, RuntimeBackendStatus,
};
use tokio_util::sync::CancellationToken;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn paths_in(root: &Path) -> AndroidRuntimePaths {
    AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("lib"),
    }
}

fn spec(program: &str, args: &[&str], cwd: &Path) -> CommandSpec {
    CommandSpec {
        program: program.into(),
        args: args.iter().map(|s| s.to_string()).collect(),
        cwd: cwd.to_path_buf(),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(10),
        limits: ProcessLimits::default(),
    }
}

#[test]
fn launch_argv_matches_design_c1_flags_and_binds() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let layout = ProotLayout::new(&paths_in(tmp.path()));
    let ws = tmp.path().join("ws");
    let launch = layout.launch(&ws, "node", &["-v".to_string()], &BTreeMap::new(), false);

    assert_eq!(launch.program, tmp.path().join("lib").join("libproot.so"));
    for flag in ["--kill-on-exit", "--link2symlink", "--sysvipc", "-0", "-L"] {
        assert!(launch.args.iter().any(|a| a == flag), "missing {flag}");
    }
    assert!(launch
        .args
        .contains(&format!("--kernel-release={PROOT_KERNEL_RELEASE}")));
    assert_eq!(PROOT_KERNEL_RELEASE, "6.1.0-androidcode");

    let joined = launch.args.join("\u{1f}");
    for guest in [
        "/proc/loadavg",
        "/proc/stat",
        "/proc/uptime",
        "/proc/version",
        "/proc/vmstat",
        ":/workspace",
        ":/dev/shm",
        "/dev/urandom:/dev/random",
    ] {
        assert!(joined.contains(guest), "missing bind for {guest}");
    }
    let w = launch.args.iter().position(|a| a == "-w").ok_or("-w")?;
    assert_eq!(launch.args[w + 1], "/workspace");
    let r = launch.args.iter().position(|a| a == "-r").ok_or("-r")?;
    assert!(launch.args[r + 1].ends_with("rootfs"));
    assert!(launch.args[r + 1].contains("debian-trixie"));

    // Guest command is `/usr/bin/env -i HOME=/root ... node -v`.
    let e = launch
        .args
        .iter()
        .position(|a| a == "/usr/bin/env")
        .ok_or("env")?;
    assert_eq!(launch.args[e + 1], "-i");
    assert!(launch.args.contains(&"HOME=/root".to_string()));
    assert!(launch.args.contains(&"USER=root".to_string()));
    assert!(launch.args.contains(&"TMPDIR=/tmp".to_string()));
    assert_eq!(launch.args[launch.args.len() - 2], "node");
    assert_eq!(launch.args[launch.args.len() - 1], "-v");
    Ok(())
}

#[test]
fn launch_env_points_loader_tmp_and_ld_library_path_at_native_lib_dir() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let layout = ProotLayout::new(&paths_in(tmp.path()));
    let launch = layout.launch(tmp.path(), "true", &[], &BTreeMap::new(), false);
    let lib = tmp.path().join("lib");
    assert_eq!(
        launch.env.get("PROOT_LOADER").map(String::as_str),
        Some(lib.join("libproot-loader.so").to_string_lossy().as_ref())
    );
    assert_eq!(
        launch.env.get("LD_LIBRARY_PATH").map(String::as_str),
        Some(lib.to_string_lossy().as_ref())
    );
    assert!(launch.env["PROOT_TMP_DIR"].ends_with("tmp"));
    assert!(!launch.env.contains_key("PROOT_NO_SECCOMP"));
    Ok(())
}

#[test]
fn no_seccomp_fallback_sets_env_and_secrets_never_forwarded() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let layout = ProotLayout::new(&paths_in(tmp.path()));
    let mut extra = BTreeMap::new();
    extra.insert("PORT".to_string(), "5173".to_string());
    extra.insert("API_TOKEN".to_string(), "super-secret".to_string());
    let launch = layout.launch(tmp.path(), "true", &[], &extra, true);
    assert_eq!(
        launch.env.get("PROOT_NO_SECCOMP").map(String::as_str),
        Some("1")
    );
    assert!(launch.args.contains(&"PORT=5173".to_string()));
    assert!(!launch.args.iter().any(|a| a.contains("super-secret")));
    assert!(!launch.env.values().any(|v| v.contains("super-secret")));
    Ok(())
}

#[test]
fn fake_proc_writes_all_five_files() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("fake-proc");
    write_fake_proc(&dir)?;
    assert_eq!(
        FAKE_PROC_FILES,
        &["loadavg", "stat", "uptime", "version", "vmstat"]
    );
    for name in FAKE_PROC_FILES {
        let body = std::fs::read_to_string(dir.join(name))?;
        assert!(!body.trim().is_empty(), "{name} empty");
    }
    let version = std::fs::read_to_string(dir.join("version"))?;
    assert!(version.contains(PROOT_KERNEL_RELEASE));
    // Idempotent re-write.
    write_fake_proc(&dir)?;
    Ok(())
}

#[test]
fn setup_script_has_design_c2_steps() {
    let s = AC_SETUP_DEBIAN_SH;
    assert!(s.starts_with("#!") || s.contains("set -euo pipefail"));
    assert!(s.contains("set -euo pipefail"));
    assert!(s.contains("/etc/resolv.conf"));
    assert!(s.contains("APT::Sandbox::User \"root\";"));
    assert!(s.contains("path-exclude /usr/share/doc/*"));
    assert!(s.contains("path-exclude /usr/share/man/*"));
    assert!(s.contains("--no-install-recommends"));
    assert!(s.contains("ca-certificates"));
    assert!(s.contains("\"setup_version\": 3"));
    assert!(s.contains("/etc/androidcode-setup.json"));
}

#[test]
fn ac_install_has_every_design_tool_with_checksum_discipline() -> TestResult {
    for tool in [
        "node", "python", "go", "rust", "java", "php", "postgres", "redis", "bun",
    ] {
        assert!(AC_INSTALL_TOOLS.contains(&tool), "{tool} missing");
        let recipe = ac_install_recipe(tool).ok_or_else(|| format!("no recipe {tool}"))?;
        assert_eq!(recipe.tool, tool);
    }
    assert!(ac_install_recipe("cobol").is_none());
    // Tarball recipes must be checksum-verified; apt recipes rely on apt signatures.
    for tool in ["node", "go", "bun"] {
        let r = ac_install_recipe(tool).ok_or_else(|| format!("no recipe {tool}"))?;
        assert!(r.verifies_sha256, "{tool} must verify SHA-256");
    }
    let script = ac_install_script();
    assert!(script.contains("sha256sum"));
    assert!(script.contains("SHASUMS256.txt"));
    assert!(script.contains("linux-arm64"));
    assert!(script.contains("exit 1"));
    assert!(script.contains("/opt/node-22"));
    Ok(())
}

#[test]
fn verify_sha256_accepts_match_and_rejects_mismatch_with_integrity_failed() -> TestResult {
    let data = b"androidcode";
    let good = {
        use sha2::Digest;
        hex::encode(sha2::Sha256::digest(data))
    };
    verify_sha256(data, &good)?;
    verify_sha256(data, &good.to_uppercase())?;
    let Err(err) = verify_sha256(data, &"0".repeat(64)) else {
        return Err("expected IntegrityFailed for a mismatched digest".into());
    };
    assert!(matches!(
        err,
        BackendError::Coded {
            code: BackendErrorCode::IntegrityFailed,
            ..
        }
    ));
    Ok(())
}

#[tokio::test]
async fn status_needs_setup_until_libproot_and_rootfs_exist() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let paths = paths_in(tmp.path());
    let backend = ProotLinuxBackend::new(paths.clone(), DistributionFlavor::Sideload);
    assert_eq!(backend.kind(), BackendKind::ProotLinux);
    assert!(matches!(
        backend.status().await,
        RuntimeBackendStatus::NeedsSetup { .. }
    ));

    let layout = ProotLayout::new(&paths);
    std::fs::create_dir_all(&paths.native_lib_dir)?;
    std::fs::write(layout.libproot(), b"x")?;
    std::fs::create_dir_all(layout.rootfs())?;
    // rootfs present but setup marker missing -> still NeedsSetup (ac-setup-debian.sh not run).
    assert!(matches!(
        backend.status().await,
        RuntimeBackendStatus::NeedsSetup { .. }
    ));
    std::fs::create_dir_all(layout.rootfs().join("etc"))?;
    std::fs::write(
        layout.rootfs().join("etc/androidcode-setup.json"),
        br#"{"setup_version": 3}"#,
    )?;
    assert_eq!(backend.status().await, RuntimeBackendStatus::Ready);
    Ok(())
}

#[tokio::test]
async fn play_flavor_fails_closed_and_is_never_play_allowed() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let backend = ProotLinuxBackend::new(paths_in(tmp.path()), DistributionFlavor::Play);
    assert!(!backend.capabilities().contains(Capabilities::PLAY_ALLOWED));
    assert!(matches!(
        backend.status().await,
        RuntimeBackendStatus::Error {
            code: BackendErrorCode::NotAllowedInFlavor,
            ..
        }
    ));
    let Err(err) = backend
        .exec_command(spec("true", &[], tmp.path()), CancellationToken::new())
        .await
    else {
        return Err("expected NotAllowedInFlavor for play flavor exec".into());
    };
    assert!(matches!(
        err,
        BackendError::Coded {
            code: BackendErrorCode::NotAllowedInFlavor,
            ..
        }
    ));
    Ok(())
}

#[tokio::test]
async fn exec_without_setup_reports_setup_required_and_never_runs_on_host() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let backend = ProotLinuxBackend::new(paths_in(tmp.path()), DistributionFlavor::Sideload);
    let Err(err) = backend
        .exec_command(spec("echo", &["hi"], tmp.path()), CancellationToken::new())
        .await
    else {
        return Err("expected SetupRequired for exec without setup".into());
    };
    assert!(matches!(
        err,
        BackendError::Coded {
            code: BackendErrorCode::SetupRequired,
            ..
        }
    ));
    Ok(())
}

#[test]
fn capabilities_are_glibc_apt_node_python_local_fs_without_play() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let caps =
        ProotLinuxBackend::new(paths_in(tmp.path()), DistributionFlavor::Sideload).capabilities();
    for c in [
        Capabilities::GLIBC,
        Capabilities::APT,
        Capabilities::NODE,
        Capabilities::PYTHON,
        Capabilities::LOCAL_FS,
        Capabilities::OFFLINE,
    ] {
        assert!(caps.contains(c), "{c:?}");
    }
    assert!(!caps.contains(Capabilities::PLAY_ALLOWED));
    Ok(())
}

#[test]
fn router_resolves_proot_only_after_it_is_configured() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let paths = paths_in(tmp.path());
    let router = BackendRouter::new(paths.clone());
    assert!(router.resolve(BackendKind::ProotLinux).is_err());
    router.set_proot_linux(Some(ProotLinuxBackend::new(
        paths,
        DistributionFlavor::Sideload,
    )));
    let b = router.resolve(BackendKind::ProotLinux)?;
    assert_eq!(b.kind(), BackendKind::ProotLinux);
    router.set_proot_linux(None);
    assert!(router.resolve(BackendKind::ProotLinux).is_err());
    let _: Arc<dyn ExecutionBackend> = b;
    Ok(())
}

// ---- I-1 / I-3: sideload-only jniLibs, 16KB aligned ----

fn repo_root() -> TestResult<PathBuf> {
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()?)
}

const PROOT_LIBS: &[&str] = &["libproot.so", "libproot-loader.so", "libtalloc.so"];

/// Minimum `p_align` across PT_LOAD segments of an ELF64 little-endian file.
fn min_load_align(bytes: &[u8]) -> TestResult<u64> {
    assert_eq!(&bytes[..4], b"\x7fELF");
    assert_eq!(bytes[4], 2, "ELF64 expected");
    let u16le = |o: usize| -> TestResult<usize> {
        Ok(u16::from_le_bytes(bytes[o..o + 2].try_into()?) as usize)
    };
    let u32le =
        |o: usize| -> TestResult<u32> { Ok(u32::from_le_bytes(bytes[o..o + 4].try_into()?)) };
    let u64le =
        |o: usize| -> TestResult<u64> { Ok(u64::from_le_bytes(bytes[o..o + 8].try_into()?)) };
    let phoff = u64le(0x20)? as usize;
    let phentsize = u16le(0x36)?;
    let phnum = u16le(0x38)?;
    let mut min = u64::MAX;
    for i in 0..phnum {
        let o = phoff + i * phentsize;
        if u32le(o)? == 1 {
            min = min.min(u64le(o + 0x30)?);
        }
    }
    Ok(min)
}

#[test]
fn sideload_jnilibs_present_for_both_abis_and_16kb_aligned() -> TestResult {
    let root = repo_root()?.join("android/app/src/sideload/jniLibs");
    for abi in ["arm64-v8a", "x86_64"] {
        for lib in PROOT_LIBS {
            let p = root.join(abi).join(lib);
            let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            assert!(
                min_load_align(&bytes)? >= 0x4000,
                "{} PT_LOAD align < 16KB",
                p.display()
            );
        }
    }
    Ok(())
}

#[test]
fn play_and_main_never_contain_proot_or_talloc_libs() -> TestResult {
    let src = repo_root()?.join("android/app/src");
    for flavor in ["main", "play", "playDebug", "playRelease"] {
        let base = src.join(flavor);
        if !base.exists() {
            continue;
        }
        let mut stack = vec![base];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir)?.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    let name = p
                        .file_name()
                        .ok_or("entry without file name")?
                        .to_string_lossy()
                        .to_lowercase();
                    assert!(
                        !(name.starts_with("libproot") || name.starts_with("libtalloc")),
                        "I-1 violated: {}",
                        p.display()
                    );
                }
            }
        }
    }
    Ok(())
}
