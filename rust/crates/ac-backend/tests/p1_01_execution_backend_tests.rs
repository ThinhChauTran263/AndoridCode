#![allow(deprecated)]

use std::collections::BTreeMap;
use std::time::Duration;

use ac_backend::{
    AndroidRuntimePaths, AvfLinuxBackend, BackendError, BackendErrorCode, BackendKind,
    BackendRouter, Capabilities, ExecutionBackend, InstantBackend, KiriContainerConfig,
    LocalKiriBackend, LocalPackBackend, ProcTag, ResourceHints, RuntimeBackendStatus, SpawnRequest,
    WorkspaceRef, WsPath,
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

fn test_paths(base: &std::path::Path) -> AndroidRuntimePaths {
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: base.join("files"),
        cache_dir: base.join("cache"),
        native_lib_dir: base.join("native"),
    };
    let _ = paths.ensure_layout();
    paths
}

#[test]
fn backend_kind_supports_all_eight_variants_and_roundtrips() {
    let all = [
        (BackendKind::Instant, "instant"),
        (BackendKind::LocalPack, "local_pack"),
        (BackendKind::LocalKiri, "local_kiri"),
        (BackendKind::ExternalTermux, "external_termux"),
        (BackendKind::ProotLinux, "proot_linux"),
        (BackendKind::AvfLinux, "avf_linux"),
        (BackendKind::RemoteSsh, "remote_ssh"),
        (BackendKind::CloudSandbox, "cloud_sandbox"),
    ];
    for (kind, expected) in all {
        assert_eq!(kind.as_str(), expected);
        assert_eq!(BackendKind::parse(expected), kind);
    }
    assert_eq!(BackendKind::parse("proot"), BackendKind::ProotLinux);
    assert_eq!(BackendKind::parse("cloud"), BackendKind::CloudSandbox);
}

#[test]
fn capabilities_bitflags_and_error_codes_match_spec() {
    let caps = Capabilities::SPA_PREVIEW
        | Capabilities::PLAY_ALLOWED
        | Capabilities::OFFLINE
        | Capabilities::LOCAL_FS;
    assert!(caps.contains(Capabilities::PLAY_ALLOWED));
    assert!(!caps.contains(Capabilities::DOCKER));
    assert!(!caps.contains(Capabilities::GLIBC));

    let codes = [
        BackendErrorCode::NotAllowedInFlavor,
        BackendErrorCode::SetupRequired,
        BackendErrorCode::IntegrityFailed,
        BackendErrorCode::StorageLow,
        BackendErrorCode::KilledBySystem,
        BackendErrorCode::Unreachable,
        BackendErrorCode::HostKeyMismatch,
        BackendErrorCode::UnsupportedProject,
        BackendErrorCode::UnsupportedOnRemoteWorkspace,
    ];
    assert_eq!(codes.len(), 9);
}

#[tokio::test]
async fn local_kiri_is_always_unavailable_and_never_chosen_by_router() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let paths = test_paths(tmp.path());

    let kiri = LocalKiriBackend::new(KiriContainerConfig {
        enabled: true,
        ..KiriContainerConfig::default()
    });
    assert!(matches!(
        kiri.status().await,
        RuntimeBackendStatus::Unavailable { .. }
    ));
    assert!(kiri.capabilities().is_empty());

    let router = std::sync::Arc::new(BackendRouter::new(paths));
    router.set_local_kiri(Some(kiri));
    router.set_prefer_local_kiri_for_avf(true);
    router.set_use_local_kiri_for_local_pack(true);

    // I-10: router MUST reject LocalKiri directly and MUST NEVER redirect LocalPack or AvfLinux to LocalKiri
    assert!(matches!(
        router.resolve(BackendKind::LocalKiri),
        Err(BackendError::Unavailable(_))
    ));
    let lp = router
        .resolve(BackendKind::LocalPack)
        .unwrap_or_else(|e| panic!("local_pack: {e}"));
    assert_eq!(lp.kind(), BackendKind::LocalPack);

    router.set_avf_linux(AvfLinuxBackend::default());
    let avf = router
        .resolve(BackendKind::AvfLinux)
        .unwrap_or_else(|e| panic!("avf: {e}"));
    assert_eq!(avf.kind(), BackendKind::AvfLinux);

    let statuses = router.probe_all().await;
    let kiri_probe = statuses
        .iter()
        .find(|s| s.kind == BackendKind::LocalKiri)
        .unwrap_or_else(|| panic!("expected LocalKiri entry in probe_all"));
    assert!(!kiri_probe.available);
}

#[tokio::test]
async fn extended_execution_backend_methods_work_with_legacy_adapter() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let paths = test_paths(tmp.path());
    let ws_root = paths.projects_dir().join("demo");
    std::fs::create_dir_all(&ws_root).unwrap_or_else(|e| panic!("mkdir: {e}"));
    let ws = WorkspaceRef::new("ws_demo", ws_root.clone());

    let instant = InstantBackend::new(paths.clone());
    assert_eq!(instant.kind(), BackendKind::Instant);
    assert!(instant.capabilities().contains(Capabilities::PLAY_ALLOWED));
    assert!(instant.capabilities().contains(Capabilities::SPA_PREVIEW));
    assert!(matches!(
        instant.status().await,
        RuntimeBackendStatus::Ready
    ));

    let local_pack = LocalPackBackend::new(paths);
    assert!(!local_pack
        .capabilities()
        .contains(Capabilities::PLAY_ALLOWED));
    assert!(local_pack.capabilities().contains(Capabilities::LOCAL_FS));
    assert!(local_pack
        .capabilities()
        .contains(Capabilities::NATIVE_SPEED));

    // Legacy read_file / write_file still work seamlessly (I-9)
    let file_path = ws_root.join("hello.txt");
    local_pack
        .write_file(&file_path, b"hello legacy")
        .await
        .unwrap_or_else(|e| panic!("write_file: {e}"));
    let slice = local_pack
        .read_file(&file_path, None)
        .await
        .unwrap_or_else(|e| panic!("read_file: {e}"));
    assert_eq!(slice.content, "hello legacy");

    // New workspace_fs() reads the exact same file via WsPath
    let fs = local_pack.workspace_fs(&ws);
    let rel = WsPath::parse("hello.txt").unwrap_or_else(|e| panic!("wspath: {e}"));
    let bytes = fs
        .read(&rel)
        .await
        .unwrap_or_else(|e| panic!("fs.read: {e}"));
    assert_eq!(bytes, b"hello legacy");

    // New expose_port() returns loopback endpoint
    let ep = local_pack
        .expose_port(&ws, 5173)
        .await
        .unwrap_or_else(|e| panic!("expose_port: {e}"));
    assert_eq!(ep.host, "127.0.0.1");
    assert_eq!(ep.port, 5173);

    // New spawn() adapter runs a real host command
    let (prog, arg) = if cfg!(windows) {
        (
            "cmd".to_string(),
            vec!["/C".to_string(), "echo p1_01_ok".to_string()],
        )
    } else {
        (
            "sh".to_string(),
            vec!["-c".to_string(), "echo p1_01_ok".to_string()],
        )
    };
    let mut argv = vec![prog];
    argv.extend(arg);
    let handle = local_pack
        .spawn(SpawnRequest {
            workspace: ws.clone(),
            argv,
            cwd: WsPath::root(),
            env: BTreeMap::new(),
            tag: ProcTag::Agent,
            limits: ResourceHints {
                max_parallel_jobs: 2,
                node_heap_mb: 512,
                timeout: Duration::from_secs(10),
            },
            pty: None,
            cancel: CancellationToken::new(),
        })
        .await
        .unwrap_or_else(|e| panic!("spawn: {e}"));
    let out = handle.wait().await.unwrap_or_else(|e| panic!("wait: {e}"));
    assert_eq!(out.exit_code, 0);
    assert!(out.stdout.contains("p1_01_ok"));
}
