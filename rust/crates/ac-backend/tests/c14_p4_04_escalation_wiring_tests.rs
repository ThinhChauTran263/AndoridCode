//! C14 / P4-04 wiring (RED first): the routed backend that every agent command goes through records a
//! T1 -> T2A escalation proposal when a REAL `LocalPack` command fails with a Design 2.4 signature.
//! Nothing is written to disk until the user confirms; `play` (the router default) never proposes (I-1).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ac_backend::{
    AndroidRuntimePaths, BackendKind, BackendRouter, CommandSpec, CompatStore, DistributionFlavor,
    LocalFs, ProcessLimits,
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

/// Writes a script that prints `stderr_line` to stderr and exits with `code`; returns the spec running it.
fn script_spec(dir: &Path, stderr_line: &str, code: i32) -> TestResult<CommandSpec> {
    std::fs::create_dir_all(dir)?;
    let (program, args) = if cfg!(windows) {
        std::fs::write(
            dir.join("t.cmd"),
            format!("@echo {stderr_line} 1>&2\r\n@exit /b {code}\r\n"),
        )?;
        ("cmd", vec!["/C".to_string(), "t.cmd".to_string()])
    } else {
        std::fs::write(
            dir.join("t.sh"),
            format!("echo '{stderr_line}' 1>&2\nexit {code}\n"),
        )?;
        ("sh", vec!["t.sh".to_string()])
    };
    Ok(CommandSpec {
        program: program.into(),
        args,
        cwd: dir.to_path_buf(),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(20),
        limits: ProcessLimits::default(),
    })
}

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    router: Arc<BackendRouter>,
}

fn fixture(flavor: Option<DistributionFlavor>) -> TestResult<Fixture> {
    let tmp = tempfile::tempdir()?;
    let paths = paths_in(tmp.path());
    let _ = paths.ensure_layout();
    let root = tmp.path().join("ws");
    std::fs::create_dir_all(&root)?;
    let router = Arc::new(BackendRouter::new(paths));
    if let Some(f) = flavor {
        router.set_distribution_flavor(f);
    }
    Ok(Fixture {
        _tmp: tmp,
        root,
        router,
    })
}

#[tokio::test]
async fn failing_t1_command_with_a_known_signature_records_one_pending_proposal() -> TestResult {
    let fx = fixture(Some(DistributionFlavor::Sideload))?;
    let backend = fx
        .router
        .routed_backend_in(BackendKind::LocalPack, fx.root.clone());
    let dir = fx.root.join("apps").join("web");

    let out = backend
        .exec_command(
            script_spec(&dir, "Illegal instruction", 1)?,
            CancellationToken::new(),
        )
        .await?;

    assert_eq!(
        out.exit_code, 1,
        "the command result must pass through unchanged"
    );
    assert!(out.stderr.contains("Illegal instruction"));
    let pending = fx.router.escalations().pending();
    assert_eq!(pending.len(), 1, "{pending:?}");
    assert_eq!(pending[0].proposal.cwd.as_str(), "apps/web");
    assert_eq!(pending[0].proposal.to, BackendKind::ProotLinux);
    assert_eq!(pending[0].workspace_root, fx.root);
    // Proposing has no side effect (Design 2.4): nothing on disk until confirmed.
    assert!(!fx.root.join(".androidcode/compat.json").exists());
    Ok(())
}

#[tokio::test]
async fn repeating_the_same_failure_does_not_duplicate_the_proposal() -> TestResult {
    let fx = fixture(Some(DistributionFlavor::Sideload))?;
    let backend = fx
        .router
        .routed_backend_in(BackendKind::LocalPack, fx.root.clone());
    for _ in 0..2 {
        backend
            .exec_command(
                script_spec(&fx.root, "gyp ERR! stack", 1)?,
                CancellationToken::new(),
            )
            .await?;
    }
    let pending = fx.router.escalations().pending();
    assert_eq!(pending.len(), 1, "{pending:?}");
    assert_eq!(pending[0].proposal.cwd.as_str(), "");
    Ok(())
}

#[tokio::test]
async fn success_unknown_error_and_play_flavor_never_propose() -> TestResult {
    let sideload = fixture(Some(DistributionFlavor::Sideload))?;
    let b = sideload
        .router
        .routed_backend_in(BackendKind::LocalPack, sideload.root.clone());
    b.exec_command(
        script_spec(&sideload.root, "Illegal instruction", 0)?,
        CancellationToken::new(),
    )
    .await?;
    b.exec_command(
        script_spec(&sideload.root, "SyntaxError: unexpected token", 1)?,
        CancellationToken::new(),
    )
    .await?;
    assert!(sideload.router.escalations().pending().is_empty());

    // The router default is Play (fail closed): a known signature still proposes nothing (I-1).
    let play = fixture(None)?;
    let b = play
        .router
        .routed_backend_in(BackendKind::LocalPack, play.root.clone());
    b.exec_command(
        script_spec(&play.root, "Illegal instruction", 1)?,
        CancellationToken::new(),
    )
    .await?;
    assert!(play.router.escalations().pending().is_empty());
    Ok(())
}

#[tokio::test]
async fn confirming_writes_compat_json_and_clears_the_pending_entry() -> TestResult {
    let fx = fixture(Some(DistributionFlavor::Sideload))?;
    let backend = fx
        .router
        .routed_backend_in(BackendKind::LocalPack, fx.root.clone());
    let dir = fx.root.join("apps").join("web");
    backend
        .exec_command(
            script_spec(&dir, "No prebuilt binaries found", 1)?,
            CancellationToken::new(),
        )
        .await?;

    let fs = LocalFs::new(fx.root.clone());
    let done = fx
        .router
        .escalations()
        .confirm(&fs, &fx.root, "apps/web")
        .await?;

    assert_eq!(done.to, BackendKind::ProotLinux);
    assert!(fx.root.join(".androidcode/compat.json").is_file());
    let store = CompatStore::load(&fs).await;
    assert_eq!(store.escalations.len(), 1);
    assert_eq!(
        store.escalations[0].reason_signature,
        "No prebuilt binaries found"
    );
    assert!(fx.router.escalations().pending().is_empty());

    // Confirming something that was never proposed is an error, not a silent write.
    let Err(err) = fx
        .router
        .escalations()
        .confirm(&fs, &fx.root, "apps/other")
        .await
    else {
        return Err("expected confirm of a never-proposed cwd to fail".into());
    };
    assert!(err.to_string().contains("no pending escalation"), "{err}");
    Ok(())
}

#[tokio::test]
async fn dismissing_removes_the_proposal_without_touching_disk() -> TestResult {
    let fx = fixture(Some(DistributionFlavor::Sideload))?;
    let backend = fx
        .router
        .routed_backend_in(BackendKind::LocalPack, fx.root.clone());
    backend
        .exec_command(
            script_spec(&fx.root, "cannot locate symbol", 1)?,
            CancellationToken::new(),
        )
        .await?;
    assert!(fx.router.escalations().dismiss(&fx.root, ""));
    assert!(fx.router.escalations().pending().is_empty());
    assert!(!fx.root.join(".androidcode/compat.json").exists());
    assert!(!fx.router.escalations().dismiss(&fx.root, ""));
    Ok(())
}
