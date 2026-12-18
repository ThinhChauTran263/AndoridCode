use ac_backend::{
    detect_t1_escalation_signature, AndroidRuntimePaths, BackendError, BackendErrorCode,
    BackendKind, BackendRouter, CompatStore, DistributionFlavor, LocalFs, ProjectKind,
    RouteDecision, RouteIntent, RouteRequest, RuntimeConfig, WorkspaceFs, WsPath,
};
use tempfile::TempDir;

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

#[tokio::test]
async fn runtime_toml_and_compat_json_roundtrip_and_scrub_secret_env_keys() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let fs = LocalFs::new(tmp.path().to_path_buf());

    let raw_toml = r#"
[runtime]
backend = "auto"
sync_mode = "remote-first"

[runtime.limits]
max_parallel_jobs = 2
node_heap_mb = 1024
command_timeout_s = 600

[runtime.preview]
auto_open_ports = true
ignore_ports = [9229, 9230]

[runtime.env]
VITE_API_URL = "http://127.0.0.1:8000"
OPENAI_API_KEY = "should_never_pass_through"
"#;
    fs.write_atomic(
        &WsPath::parse(".androidcode/runtime.toml").unwrap_or_else(|e| panic!("{e}")),
        raw_toml.as_bytes(),
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    let cfg = RuntimeConfig::load(&fs)
        .await
        .unwrap_or_else(|e| panic!("load runtime.toml: {e}"));
    assert_eq!(cfg.runtime.backend, "auto");
    assert_eq!(cfg.runtime.limits.max_parallel_jobs, 2);
    assert_eq!(cfg.runtime.limits.node_heap_mb, 1024);
    assert_eq!(cfg.runtime.preview.ignore_ports, vec![9229, 9230]);

    let env = cfg.build_limit_env();
    assert_eq!(env.get("CARGO_BUILD_JOBS").map(String::as_str), Some("2"));
    assert_eq!(env.get("MAKEFLAGS").map(String::as_str), Some("-j2"));
    assert_eq!(env.get("GOFLAGS").map(String::as_str), Some("-p=2"));
    assert_eq!(
        env.get("NODE_OPTIONS").map(String::as_str),
        Some("--max-old-space-size=1024")
    );
    assert_eq!(
        env.get("VITE_API_URL").map(String::as_str),
        Some("http://127.0.0.1:8000")
    );
    // Secret keys MUST NOT leak via runtime.toml [runtime.env] (I-4)
    assert!(!env.contains_key("OPENAI_API_KEY"));

    let mut compat = CompatStore::load(&fs).await;
    compat.record_escalation(
        "",
        BackendKind::ProotLinux,
        "Cannot find module '@rollup/rollup-android-arm64'",
    );
    compat
        .save(&fs)
        .await
        .unwrap_or_else(|e| panic!("save compat.json: {e}"));
    let reloaded = CompatStore::load(&fs).await;
    assert_eq!(
        reloaded.preferred_override_for_cwd(&WsPath::root()),
        Some(BackendKind::ProotLinux)
    );

    // Verify Design Doc §2.4 error signature detection
    assert!(detect_t1_escalation_signature(
        "Error: Cannot find module '@rollup/rollup-android-arm64'"
    )
    .is_some());
    assert!(detect_t1_escalation_signature("gyp ERR! build error").is_some());
    assert!(detect_t1_escalation_signature("missing /lib/ld-linux-aarch64.so.1").is_some());
    assert!(detect_t1_escalation_signature("SyntaxError: unexpected token").is_none());
}

#[tokio::test]
async fn router_selects_instant_for_web_spa_preview_in_both_flavors() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let paths = test_paths(tmp.path());
    let ws_root = paths.projects_dir().join("spa_app");
    std::fs::create_dir_all(&ws_root).unwrap_or_else(|e| panic!("{e}"));
    let fs = LocalFs::new(ws_root);
    fs.write_atomic(
        &WsPath::parse("index.html").unwrap_or_else(|e| panic!("{e}")),
        b"<div id='root'></div>",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    fs.write_atomic(
        &WsPath::parse("package.json").unwrap_or_else(|e| panic!("{e}")),
        br#"{"dependencies":{"react":"19.0.0"}}"#,
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    let router = BackendRouter::new(paths);
    for flavor in [DistributionFlavor::Sideload, DistributionFlavor::Play] {
        let decision = router
            .route(
                &fs,
                &RouteRequest {
                    cwd: WsPath::root(),
                    intent: RouteIntent::Preview,
                    flavor,
                },
            )
            .await
            .unwrap_or_else(|e| panic!("route({flavor:?}): {e}"));
        match decision {
            RouteDecision::Use {
                kind, project_kind, ..
            } => {
                assert_eq!(kind, BackendKind::Instant);
                assert_eq!(project_kind, ProjectKind::WebSpa);
            }
            other => panic!("expected Use(Instant) for {flavor:?}, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn router_rejects_non_play_override_and_blocks_local_kiri_in_runtime_toml() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let paths = test_paths(tmp.path());
    let ws_root = paths.projects_dir().join("override_app");
    std::fs::create_dir_all(&ws_root).unwrap_or_else(|e| panic!("{e}"));
    let fs = LocalFs::new(ws_root);

    // 1. Overriding backend = "local-pack" in Play flavor MUST return NotAllowedInFlavor (I-1)
    fs.write_atomic(
        &WsPath::parse(".androidcode/runtime.toml").unwrap_or_else(|e| panic!("{e}")),
        b"[runtime]\nbackend = \"local-pack\"\n",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    let router = BackendRouter::new(paths);
    let play_res = router
        .route(
            &fs,
            &RouteRequest {
                cwd: WsPath::root(),
                intent: RouteIntent::RunCommand {
                    argv: vec!["node".into(), "-v".into()],
                },
                flavor: DistributionFlavor::Play,
            },
        )
        .await;
    assert!(matches!(
        play_res,
        Err(BackendError::Coded {
            code: BackendErrorCode::NotAllowedInFlavor,
            ..
        })
    ));

    // 2. Overriding backend = "local_kiri" MUST be rejected in ALL flavors (I-10)
    fs.write_atomic(
        &WsPath::parse(".androidcode/runtime.toml").unwrap_or_else(|e| panic!("{e}")),
        b"[runtime]\nbackend = \"local_kiri\"\n",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    let kiri_res = router
        .route(
            &fs,
            &RouteRequest {
                cwd: WsPath::root(),
                intent: RouteIntent::RunCommand {
                    argv: vec!["ls".into()],
                },
                flavor: DistributionFlavor::Sideload,
            },
        )
        .await;
    assert!(matches!(kiri_res, Err(BackendError::Unavailable(_))));
}

#[tokio::test]
async fn router_suggests_setup_for_nextjs_in_play_flavor_never_instant_or_local_pack() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let paths = test_paths(tmp.path());
    let ws_root = paths.projects_dir().join("next_app");
    std::fs::create_dir_all(&ws_root).unwrap_or_else(|e| panic!("{e}"));
    let fs = LocalFs::new(ws_root);
    fs.write_atomic(
        &WsPath::parse("package.json").unwrap_or_else(|e| panic!("{e}")),
        br#"{"dependencies":{"react":"19.0.0","next":"15.1.0"}}"#,
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    let router = BackendRouter::new(paths);
    let decision = router
        .route(
            &fs,
            &RouteRequest {
                cwd: WsPath::root(),
                intent: RouteIntent::Preview,
                flavor: DistributionFlavor::Play,
            },
        )
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    match decision {
        RouteDecision::Suggest {
            kind, project_kind, ..
        } => {
            assert_eq!(project_kind, ProjectKind::WebSsr);
            assert_eq!(kind, BackendKind::AvfLinux);
        }
        RouteDecision::SuggestRemote { project_kind, .. } => {
            assert_eq!(project_kind, ProjectKind::WebSsr);
        }
        other => {
            panic!("expected Suggest(AvfLinux) or SuggestRemote for Next.js in Play, got {other:?}")
        }
    }
}
