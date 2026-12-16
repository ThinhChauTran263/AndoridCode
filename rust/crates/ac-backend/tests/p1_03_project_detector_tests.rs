use ac_backend::{
    BackendKind, DistributionFlavor, LocalFs, ProjectDetector, ProjectKind, WorkspaceFs, WsPath,
};
use tempfile::TempDir;

async fn write_files(fs: &LocalFs, files: &[(&str, &str)]) {
    for (rel, body) in files {
        let p = WsPath::parse(rel).unwrap_or_else(|e| panic!("parse {rel}: {e}"));
        fs.write_atomic(&p, body.as_bytes())
            .await
            .unwrap_or_else(|e| panic!("write {rel}: {e}"));
    }
}

#[tokio::test]
async fn detects_all_thirteen_project_kinds_from_table_0_4() {
    let cases: &[(&str, &[(&str, &str)], ProjectKind)] = &[
        (
            "web_spa_react",
            &[
                (
                    "index.html",
                    "<html><body><div id='root'></div></body></html>",
                ),
                (
                    "package.json",
                    r#"{"dependencies":{"react":"^19.0.0","react-dom":"^19.0.0"}}"#,
                ),
            ],
            ProjectKind::WebSpa,
        ),
        (
            "web_spa_vite_vue",
            &[
                (
                    "index.html",
                    "<html><body><div id='app'></div></body></html>",
                ),
                ("vite.config.ts", "export default {}"),
                ("package.json", r#"{"dependencies":{"vue":"^3.5.0"}}"#),
            ],
            ProjectKind::WebSpa,
        ),
        (
            "web_ssr_nextjs",
            &[
                ("index.html", "<html></html>"),
                (
                    "package.json",
                    r#"{"dependencies":{"react":"^19.0.0","next":"^15.1.0"}}"#,
                ),
            ],
            ProjectKind::WebSsr,
        ),
        (
            "web_ssr_astro_server",
            &[
                ("astro.config.mjs", "export default { output: 'server' };"),
                ("package.json", r#"{"dependencies":{"astro":"^5.0.0"}}"#),
            ],
            ProjectKind::WebSsr,
        ),
        (
            "node_server_express",
            &[("package.json", r#"{"dependencies":{"express":"^4.21.0"}}"#)],
            ProjectKind::NodeServer,
        ),
        (
            "python_server_fastapi",
            &[("requirements.txt", "fastapi==0.115.0\nuvicorn==0.34.0\n")],
            ProjectKind::PythonServer,
        ),
        (
            "python_script",
            &[("analysis.py", "print('hello')\n")],
            ProjectKind::PythonScript,
        ),
        (
            "go_module",
            &[("go.mod", "module example.com/demo\n\ngo 1.23\n")],
            ProjectKind::Go,
        ),
        (
            "rust_crate",
            &[(
                "Cargo.toml",
                "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
            )],
            ProjectKind::Rust,
        ),
        (
            "php_composer",
            &[("composer.json", r#"{"name":"demo/app"}"#)],
            ProjectKind::Php,
        ),
        (
            "jvm_gradle",
            &[("build.gradle.kts", "plugins { id(\"java\") }\n")],
            ProjectKind::Jvm,
        ),
        (
            "mobile_android",
            &[(
                "build.gradle.kts",
                "plugins { id(\"com.android.application\") }\n",
            )],
            ProjectKind::MobileBuild,
        ),
        (
            "mobile_flutter",
            &[(
                "pubspec.yaml",
                "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n",
            )],
            ProjectKind::MobileBuild,
        ),
        (
            "container_dockerfile",
            &[("Dockerfile", "FROM debian:trixie-slim\nCMD [\"sh\"]\n")],
            ProjectKind::Container,
        ),
        (
            "static_site",
            &[("index.html", "<h1>Static Hello</h1>")],
            ProjectKind::StaticSite,
        ),
        (
            "unknown_empty",
            &[("README.md", "# Notes")],
            ProjectKind::Unknown,
        ),
    ];

    let detector = ProjectDetector::new();
    for (name, files, expected) in cases {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let fs = LocalFs::new(tmp.path().to_path_buf());
        write_files(&fs, files).await;

        let report = detector
            .detect(&fs)
            .await
            .unwrap_or_else(|e| panic!("detect {name}: {e}"));
        let root_kind = report.kind_for_cwd(&WsPath::root());
        assert_eq!(
            root_kind, *expected,
            "fixture '{name}' expected {expected:?}, got {root_kind:?} (report={report:?})"
        );
    }
}

#[tokio::test]
async fn monorepo_routes_by_subdirectory_and_invalidates_detect_cache_on_change() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let fs = LocalFs::new(tmp.path().to_path_buf());
    write_files(
        &fs,
        &[
            (
                "package.json",
                r#"{"private":true,"workspaces":["apps/*"]}"#,
            ),
            ("apps/web/index.html", "<div id='root'></div>"),
            (
                "apps/web/package.json",
                r#"{"dependencies":{"react":"19.0.0"}}"#,
            ),
            ("apps/api/requirements.txt", "fastapi==0.115.0\n"),
            ("services/worker/go.mod", "module worker\n\ngo 1.23\n"),
        ],
    )
    .await;

    let detector = ProjectDetector::new();
    let report = detector.detect(&fs).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(!report.from_cache);

    assert_eq!(
        report.kind_for_cwd(&WsPath::parse("apps/web").unwrap_or_else(|e| panic!("{e}"))),
        ProjectKind::WebSpa
    );
    assert_eq!(
        report.kind_for_cwd(&WsPath::parse("apps/web/src").unwrap_or_else(|e| panic!("{e}"))),
        ProjectKind::WebSpa
    );
    assert_eq!(
        report.kind_for_cwd(&WsPath::parse("apps/api").unwrap_or_else(|e| panic!("{e}"))),
        ProjectKind::PythonServer
    );
    assert_eq!(
        report.kind_for_cwd(&WsPath::parse("services/worker").unwrap_or_else(|e| panic!("{e}"))),
        ProjectKind::Go
    );

    // Second call with unchanged indicators MUST hit .androidcode/detect.json cache
    let cached = detector.detect(&fs).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(cached.from_cache);
    assert_eq!(cached.indicator_hash, report.indicator_hash);

    // Upgrading apps/web to Next.js MUST invalidate cache and change kind to WebSsr
    write_files(
        &fs,
        &[(
            "apps/web/package.json",
            r#"{"dependencies":{"react":"19.0.0","next":"15.1.0"}}"#,
        )],
    )
    .await;
    let updated = detector.detect(&fs).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(!updated.from_cache);
    assert_ne!(updated.indicator_hash, report.indicator_hash);
    assert_eq!(
        updated.kind_for_cwd(&WsPath::parse("apps/web").unwrap_or_else(|e| panic!("{e}"))),
        ProjectKind::WebSsr
    );
}

#[test]
fn preferred_tiers_respect_play_vs_sideload_matrix() {
    let spa_play = ProjectDetector::preferred_tiers(ProjectKind::WebSpa, DistributionFlavor::Play);
    assert_eq!(spa_play.first().copied(), Some(BackendKind::Instant));
    assert!(!spa_play.contains(&BackendKind::LocalPack));
    assert!(!spa_play.contains(&BackendKind::ProotLinux));

    let ssr_play = ProjectDetector::preferred_tiers(ProjectKind::WebSsr, DistributionFlavor::Play);
    assert!(!ssr_play.contains(&BackendKind::Instant));
    assert_eq!(ssr_play.first().copied(), Some(BackendKind::AvfLinux));

    let ssr_sideload =
        ProjectDetector::preferred_tiers(ProjectKind::WebSsr, DistributionFlavor::Sideload);
    assert_eq!(ssr_sideload.first().copied(), Some(BackendKind::LocalPack));
    assert!(ssr_sideload.contains(&BackendKind::ProotLinux));

    let mobile =
        ProjectDetector::preferred_tiers(ProjectKind::MobileBuild, DistributionFlavor::Sideload);
    assert_eq!(
        mobile,
        vec![BackendKind::RemoteSsh, BackendKind::CloudSandbox]
    );
}
