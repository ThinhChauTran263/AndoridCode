//! P4-04 (RED first): T1 `LocalPack` -> T2A `ProotLinux` escalation proposal by stderr signature (Design 0.5 / 2.4).
//! The proposal has no side effect; only an explicit confirmation writes `.androidcode/compat.json`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use ac_backend::escalation::{confirm_escalation, propose_escalation, EscalationProposal};
use ac_backend::{
    AndroidRuntimePaths, BackendKind, BackendRouter, CommandOutput, CompatStore,
    DistributionFlavor, LocalFs, RouteDecision, RouteIntent, RouteRequest, WorkspaceFs, WsPath,
    T1_ESCALATION_SIGNATURES,
};

fn failed(stderr: &str) -> CommandOutput {
    CommandOutput {
        exit_code: 1,
        stdout: String::new(),
        stderr: stderr.to_string(),
        timed_out: false,
        cancelled: false,
        suspected_phantom_kill: false,
    }
}

fn cwd(raw: &str) -> WsPath {
    WsPath::parse(raw).unwrap()
}

fn sideload_proposal(stderr: &str, dir: &str) -> Option<EscalationProposal> {
    propose_escalation(
        DistributionFlavor::Sideload,
        BackendKind::LocalPack,
        &cwd(dir),
        &failed(stderr),
    )
}

#[test]
fn every_design_2_4_signature_proposes_proot_linux() {
    assert_eq!(
        T1_ESCALATION_SIGNATURES.len(),
        6,
        "Design 2.4 lists six signatures"
    );
    for sig in T1_ESCALATION_SIGNATURES {
        let stderr = format!("npm error\n{sig}\n    at Object.<anonymous>");
        let p = sideload_proposal(&stderr, "apps/web")
            .unwrap_or_else(|| panic!("no proposal for signature {sig}"));
        assert_eq!(p.from, BackendKind::LocalPack);
        assert_eq!(p.to, BackendKind::ProotLinux);
        assert_eq!(p.signature, *sig);
        assert_eq!(p.cwd.as_str(), "apps/web");
        assert!(
            p.prompt.contains("Debian"),
            "prompt must ask to rerun in Debian: {}",
            p.prompt
        );
    }
}

#[test]
fn no_proposal_without_a_known_signature_or_failure() {
    assert!(sideload_proposal("SyntaxError: unexpected token", "").is_none());
    assert!(sideload_proposal("", "").is_none());

    let mut ok = failed("Illegal instruction");
    ok.exit_code = 0;
    assert!(propose_escalation(
        DistributionFlavor::Sideload,
        BackendKind::LocalPack,
        &cwd(""),
        &ok
    )
    .is_none());

    let mut cancelled = failed("Illegal instruction");
    cancelled.cancelled = true;
    assert!(propose_escalation(
        DistributionFlavor::Sideload,
        BackendKind::LocalPack,
        &cwd(""),
        &cancelled
    )
    .is_none());
}

#[test]
fn only_a_t1_failure_escalates() {
    for kind in [
        BackendKind::ProotLinux,
        BackendKind::RemoteSsh,
        BackendKind::AvfLinux,
        BackendKind::Instant,
        BackendKind::ExternalTermux,
    ] {
        assert!(
            propose_escalation(
                DistributionFlavor::Sideload,
                kind,
                &cwd(""),
                &failed("Illegal instruction")
            )
            .is_none(),
            "{kind:?} must not escalate to T2A"
        );
    }
}

#[test]
fn play_flavor_never_proposes_proot() {
    assert!(propose_escalation(
        DistributionFlavor::Play,
        BackendKind::LocalPack,
        &cwd(""),
        &failed("gyp ERR! build error")
    )
    .is_none());
}

#[tokio::test]
async fn proposal_has_no_side_effect_until_confirmed() {
    let tmp = tempfile::tempdir().unwrap();
    let fs = LocalFs::new(tmp.path().to_path_buf());
    let _ = sideload_proposal("cannot locate symbol \"foo\"", "apps/web").unwrap();

    assert!(!tmp.path().join(".androidcode/compat.json").exists());
    assert!(CompatStore::load(&fs).await.escalations.is_empty());
}

#[tokio::test]
async fn confirmed_escalation_is_saved_in_compat_json_and_scoped_to_the_cwd() {
    let tmp = tempfile::tempdir().unwrap();
    let fs = LocalFs::new(tmp.path().to_path_buf());
    let proposal = sideload_proposal(
        "Cannot find module '@rollup/rollup-android-arm64'",
        "apps/web",
    )
    .unwrap();

    confirm_escalation(&fs, &proposal).await.unwrap();

    assert!(tmp.path().join(".androidcode/compat.json").is_file());
    let store = CompatStore::load(&fs).await;
    assert_eq!(store.escalations.len(), 1);
    assert_eq!(store.escalations[0].backend, BackendKind::ProotLinux);
    assert_eq!(
        store.escalations[0].reason_signature,
        "Cannot find module '@rollup/rollup-android-arm64'"
    );
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("apps/web")),
        Some(BackendKind::ProotLinux)
    );
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("apps/web/src")),
        Some(BackendKind::ProotLinux)
    );
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("apps/api")),
        None,
        "sibling dir unaffected"
    );
}

#[tokio::test]
async fn confirming_again_updates_instead_of_duplicating_and_keeps_other_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let fs = LocalFs::new(tmp.path().to_path_buf());

    let mut store = CompatStore::load(&fs).await;
    store.proot_no_seccomp_models.push("Pixel 8".into());
    store.record_escalation("apps/api", BackendKind::RemoteSsh, "manual");
    store.save(&fs).await.unwrap();

    let first = sideload_proposal("Illegal instruction", "apps/web").unwrap();
    confirm_escalation(&fs, &first).await.unwrap();
    let second = sideload_proposal("gyp ERR! stack", "apps/web").unwrap();
    confirm_escalation(&fs, &second).await.unwrap();

    let store = CompatStore::load(&fs).await;
    assert_eq!(store.escalations.len(), 2, "{:?}", store.escalations);
    let web = store
        .escalations
        .iter()
        .find(|e| e.cwd_prefix == "apps/web")
        .unwrap();
    assert_eq!(web.reason_signature, "gyp ERR!");
    assert_eq!(store.proot_no_seccomp_models, vec!["Pixel 8".to_string()]);
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("apps/api")),
        Some(BackendKind::RemoteSsh)
    );
}

#[tokio::test]
async fn root_cwd_escalation_applies_to_the_whole_workspace() {
    let tmp = tempfile::tempdir().unwrap();
    let fs = LocalFs::new(tmp.path().to_path_buf());
    let proposal = sideload_proposal("No prebuilt binaries found", "").unwrap();
    confirm_escalation(&fs, &proposal).await.unwrap();
    let store = CompatStore::load(&fs).await;
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("any/where")),
        Some(BackendKind::ProotLinux)
    );
}

#[tokio::test]
async fn router_routes_to_proot_first_after_a_confirmed_escalation() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let _ = paths.ensure_layout();
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let fs = LocalFs::new(ws);
    fs.write_atomic(
        &cwd("package.json"),
        br#"{"dependencies":{"react":"19.0.0","next":"15.1.0"}}"#,
    )
    .await
    .unwrap();
    let proposal = sideload_proposal("gyp ERR! build error", "").unwrap();
    confirm_escalation(&fs, &proposal).await.unwrap();

    let router = BackendRouter::new(paths);
    let decision = router
        .route(
            &fs,
            &RouteRequest {
                cwd: WsPath::root(),
                intent: RouteIntent::RunCommand {
                    argv: vec!["pnpm".into(), "install".into()],
                },
                flavor: DistributionFlavor::Sideload,
            },
        )
        .await
        .unwrap();
    match decision {
        RouteDecision::Suggest { kind, .. } | RouteDecision::AskSetup { kind, .. } => {
            assert_eq!(kind, BackendKind::ProotLinux);
        }
        RouteDecision::Use { kind, .. } => assert_eq!(kind, BackendKind::ProotLinux),
        other => panic!("expected a ProotLinux decision, got {other:?}"),
    }
}
