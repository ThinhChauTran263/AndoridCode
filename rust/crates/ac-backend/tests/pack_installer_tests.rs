//! The legacy `PackInstaller` (and its two install tests) were removed by BUG-8: the daemon now
//! installs through the journaled `AtomicPackInstaller`, covered by `p4_01_pack_installer_tests.rs`
//! and `ac-daemon/tests/bug_8_pack_wiring_tests.rs`. Only the unrelated env scrubber test remains.

use std::collections::BTreeMap;

use ac_backend::{AndroidRuntimePaths, ExecutionBackend, LocalPackBackend};
use tempfile::tempdir;

#[test]
fn env_scrubber_strips_secrets_and_injects_termux_exec_and_esbuild() {
    let tmp = tempdir().expect("tmp");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    paths.ensure_layout().expect("layout");

    // Simulate installed libtermux-exec-ld-preload.so and esbuild
    let lib_dir = paths.prefix_dir().join("lib");
    let bin_dir = paths.prefix_dir().join("bin");
    std::fs::create_dir_all(&lib_dir).expect("lib");
    std::fs::create_dir_all(&bin_dir).expect("bin");
    let preload = lib_dir.join("libtermux-exec-ld-preload.so");
    let esbuild = bin_dir.join("esbuild");
    std::fs::write(&preload, b"so").expect("preload");
    std::fs::write(&esbuild, b"bin").expect("esbuild");

    let backend = LocalPackBackend::new(paths);
    let mut extra = BTreeMap::new();
    extra.insert("ANTHROPIC_API_KEY".into(), "must-not-leak".into());
    extra.insert("GITHUB_TOKEN".into(), "must-not-leak".into());
    extra.insert("PORT".into(), "5173".into());

    let env = backend.build_child_env(&extra);
    assert!(!env.contains_key("ANTHROPIC_API_KEY"));
    assert!(!env.contains_key("GITHUB_TOKEN"));
    assert_eq!(env.get("PORT").map(String::as_str), Some("5173"));
    assert!(env
        .get("LD_PRELOAD")
        .expect("LD_PRELOAD")
        .contains("libtermux-exec-ld-preload.so"));
    assert!(env
        .get("ESBUILD_BINARY_PATH")
        .expect("ESBUILD_BINARY_PATH")
        .contains("esbuild"));

    let path_env = env.get("PATH").expect("PATH");
    assert!(!path_env.is_empty(), "PATH must not be empty");
    #[cfg(all(unix, not(target_os = "android")))]
    {
        assert!(
            path_env.contains(&bin_dir.to_string_lossy().into_owned()),
            "Linux/macOS host PATH must prepend prefix/bin: {path_env}"
        );
        assert!(
            path_env.contains("/usr/bin") || path_env.contains("/bin"),
            "Linux/macOS host PATH must retain host system directories: {path_env}"
        );
    }
}
