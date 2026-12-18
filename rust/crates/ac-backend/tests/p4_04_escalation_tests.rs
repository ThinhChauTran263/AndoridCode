//! P4-04 (RED first): T1 `LocalPack` -> T2A `ProotLinux` escalation proposal by stderr signature (Design 0.5 / 2.4).
//! The proposal has no side effect; only an explicit confirmation writes `.androidcode/compat.json`.

use ac_backend::escalation::{confirm_escalation, propose_escalation, EscalationProposal};
use ac_backend::{
    AndroidRuntimePaths, BackendKind, BackendRouter, CommandOutput, CompatStore,
    DistributionFlavor, LocalFs, RouteDecision, RouteIntent, RouteRequest, WorkspaceFs, WsPath,
    T1_ESCALATION_SIGNATURES,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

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

fn cwd(raw: &str) -> TestResult<WsPath> {
    Ok(WsPath::parse(raw)?)
}

fn sideload_proposal(stderr: &str, dir: &str) -> TestResult<Option<EscalationProposal>> {
    Ok(propose_escalation(
        DistributionFlavor::Sideload,
        BackendKind::LocalPack,
        &cwd(dir)?,
        &failed(stderr),
    ))
}

#[test]
fn every_design_2_4_signature_proposes_proot_linux() -> TestResult {
    assert_eq!(
        T1_ESCALATION_SIGNATURES.len(),
        6,
        "Design 2.4 lists six signatures"
    );
    for sig in T1_ESCALATION_SIGNATURES {
        let stderr = format!("npm error\n{sig}\n    at Object.<anonymous>");
        let p = sideload_proposal(&stderr, "apps/web")?
            .ok_or_else(|| format!("no proposal for signature {sig}"))?;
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
    Ok(())
}

#[test]
fn no_proposal_without_a_known_signature_or_failure() -> TestResult {
    assert!(sideload_proposal("SyntaxError: unexpected token", "")?.is_none());
    assert!(sideload_proposal("", "")?.is_none());

    let mut ok = failed("Illegal instruction");
    ok.exit_code = 0;
    assert!(propose_escalation(
        DistributionFlavor::Sideload,
        BackendKind::LocalPack,
        &cwd("")?,
        &ok
    )
    .is_none());

    let mut cancelled = failed("Illegal instruction");
    cancelled.cancelled = true;
    assert!(propose_escalation(
        DistributionFlavor::Sideload,
        BackendKind::LocalPack,
        &cwd("")?,
        &cancelled
    )
    .is_none());
    Ok(())
}

#[test]
fn only_a_t1_failure_escalates() -> TestResult {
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
                &cwd("")?,
                &failed("Illegal instruction")
            )
            .is_none(),
            "{kind:?} must not escalate to T2A"
        );
    }
    Ok(())
}

#[test]
fn play_flavor_never_proposes_proot() -> TestResult {
    assert!(propose_escalation(
        DistributionFlavor::Play,
        BackendKind::LocalPack,
        &cwd("")?,
        &failed("gyp ERR! build error")
    )
    .is_none());
    Ok(())
}

#[tokio::test]
async fn proposal_has_no_side_effect_until_confirmed() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let fs = LocalFs::new(tmp.path().to_path_buf());
    let _ = sideload_proposal("cannot locate symbol \"foo\"", "apps/web")?
        .ok_or("expected a proposal for 'cannot locate symbol'")?;

    assert!(!tmp.path().join(".androidcode/compat.json").exists());
    assert!(CompatStore::load(&fs).await.escalations.is_empty());
    Ok(())
}

#[tokio::test]
async fn confirmed_escalation_is_saved_in_compat_json_and_scoped_to_the_cwd() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let fs = LocalFs::new(tmp.path().to_path_buf());
    let proposal = sideload_proposal(
        "Cannot find module '@rollup/rollup-android-arm64'",
        "apps/web",
    )?
    .ok_or("expected a proposal for 'Cannot find module'")?;

    confirm_escalation(&fs, &proposal).await?;

    assert!(tmp.path().join(".androidcode/compat.json").is_file());
    let store = CompatStore::load(&fs).await;
    assert_eq!(store.escalations.len(), 1);
    assert_eq!(store.escalations[0].backend, BackendKind::ProotLinux);
    assert_eq!(
        store.escalations[0].reason_signature,
        "Cannot find module '@rollup/rollup-android-arm64'"
    );
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("apps/web")?),
        Some(BackendKind::ProotLinux)
    );
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("apps/web/src")?),
        Some(BackendKind::ProotLinux)
    );
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("apps/api")?),
        None,
        "sibling dir unaffected"
    );
    Ok(())
}

#[tokio::test]
async fn confirming_again_updates_instead_of_duplicating_and_keeps_other_entries() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let fs = LocalFs::new(tmp.path().to_path_buf());

    let mut store = CompatStore::load(&fs).await;
    store.proot_no_seccomp_models.push("Pixel 8".into());
    store.record_escalation("apps/api", BackendKind::RemoteSsh, "manual");
    store.save(&fs).await?;

    let first = sideload_proposal("Illegal instruction", "apps/web")?
        .ok_or("expected a proposal for 'Illegal instruction'")?;
    confirm_escalation(&fs, &first).await?;
    let second = sideload_proposal("gyp ERR! stack", "apps/web")?
        .ok_or("expected a proposal for 'gyp ERR!'")?;
    confirm_escalation(&fs, &second).await?;

    let store = CompatStore::load(&fs).await;
    assert_eq!(store.escalations.len(), 2, "{:?}", store.escalations);
    let web = store
        .escalations
        .iter()
        .find(|e| e.cwd_prefix == "apps/web")
        .ok_or("no escalation entry for apps/web")?;
    assert_eq!(web.reason_signature, "gyp ERR!");
    assert_eq!(store.proot_no_seccomp_models, vec!["Pixel 8".to_string()]);
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("apps/api")?),
        Some(BackendKind::RemoteSsh)
    );
    Ok(())
}

#[tokio::test]
async fn root_cwd_escalation_applies_to_the_whole_workspace() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let fs = LocalFs::new(tmp.path().to_path_buf());
    let proposal = sideload_proposal("No prebuilt binaries found", "")?
        .ok_or("expected a proposal for 'No prebuilt binaries found'")?;
    confirm_escalation(&fs, &proposal).await?;
    let store = CompatStore::load(&fs).await;
    assert_eq!(
        store.preferred_override_for_cwd(&cwd("any/where")?),
        Some(BackendKind::ProotLinux)
    );
    Ok(())
}

#[tokio::test]
async fn router_routes_to_proot_first_after_a_confirmed_escalation() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app.sideload".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let _ = paths.ensure_layout();
    let ws = tmp.path().join("ws");
    std::fs::create_dir_all(&ws)?;
    let fs = LocalFs::new(ws);
    fs.write_atomic(
        &cwd("package.json")?,
        br#"{"dependencies":{"react":"19.0.0","next":"15.1.0"}}"#,
    )
    .await?;
    let proposal = sideload_proposal("gyp ERR! build error", "")?
        .ok_or("expected a proposal for 'gyp ERR! build error'")?;
    confirm_escalation(&fs, &proposal).await?;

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
        .await?;
    match decision {
        RouteDecision::Suggest { kind, .. } | RouteDecision::AskSetup { kind, .. } => {
            assert_eq!(kind, BackendKind::ProotLinux);
        }
        RouteDecision::Use { kind, .. } => assert_eq!(kind, BackendKind::ProotLinux),
        other => return Err(format!("expected a ProotLinux decision, got {other:?}").into()),
    }
    Ok(())
}
