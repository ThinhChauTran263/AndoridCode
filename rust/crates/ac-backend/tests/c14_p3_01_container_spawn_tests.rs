//! C14 / P3-01 wiring (RED first): `RemoteSshBackend` runs commands INSIDE a digest-pinned container when one
//! is configured (`ContainerHost` is the production caller behind `ExecutionBackend::exec_command`/`spawn`).
//! A configured-but-not-started container is refused with a clear error; it never falls back to running on
//! the bare host (that would silently drop the isolation the user asked for). The live test needs the real
//! Docker engine behind the P3-01 gateway and skips itself when it is not configured.

#[allow(dead_code, unused_macros)]
#[path = "p3_01_docker_support/mod.rs"]
mod p3_01_docker_support;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ac_backend::{
    CommandSpec, ContainerRuntime, ExecutionBackend, ImageRef, KiriContainerConfig, ProcessLimits,
    RemoteContainer, RemoteSshBackend,
};
use tokio_util::sync::CancellationToken;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn pinned() -> TestResult<ImageRef> {
    Ok(ImageRef::parse(&format!(
        "alpine@sha256:{}",
        "0".repeat(64)
    ))?)
}

fn bare_backend(container: Option<RemoteContainer>) -> RemoteSshBackend {
    RemoteSshBackend {
        host: "127.0.0.1".into(),
        port: 22,
        user: "u".into(),
        identity_file: None,
        remote_workspace_root: "/srv/ws".into(),
        kiri: KiriContainerConfig::default(),
        ssh_core: None,
        port_forwarder: None,
        container: container.map(Arc::new),
    }
}

fn spec(program: &str, args: &[&str], env: &[(&str, &str)]) -> CommandSpec {
    CommandSpec {
        program: program.into(),
        args: args.iter().map(|s| s.to_string()).collect(),
        cwd: PathBuf::from("/local/only/path"),
        extra_env: env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<BTreeMap<_, _>>(),
        timeout: Duration::from_secs(20),
        limits: ProcessLimits::default(),
    }
}

#[test]
fn remote_container_requires_a_digest_pinned_image_and_a_real_runtime() -> TestResult {
    let mutable = ImageRef::parse("alpine:3.20")?;
    let Err(err) = RemoteContainer::new(ContainerRuntime::Docker, "ac-ws", mutable) else {
        return Err("expected container.image_digest_required for a mutable tag".into());
    };
    assert_eq!(err.code(), "container.image_digest_required", "I-7: {err}");

    let Err(err) = RemoteContainer::new(ContainerRuntime::None, "ac-ws", pinned()?) else {
        return Err("expected container.no_runtime for ContainerRuntime::None".into());
    };
    assert_eq!(err.code(), "container.no_runtime");

    let Err(err) = RemoteContainer::new(ContainerRuntime::Docker, "bad name; rm -rf /", pinned()?)
    else {
        return Err("expected container.invalid_spec for an unsafe name".into());
    };
    assert_eq!(err.code(), "container.invalid_spec", "{err}");

    assert!(RemoteContainer::new(ContainerRuntime::Docker, "ac-ws", pinned()?).is_ok());
    Ok(())
}

#[test]
fn container_exec_argv_runs_in_the_container_workspace_and_hides_host_paths_and_secrets(
) -> TestResult {
    let c = RemoteContainer::new(ContainerRuntime::Docker, "ac-ws", pinned()?)?;
    let b = bare_backend(Some(c));
    let argv = b.container_exec_argv(&spec(
        "node",
        &["-e", "console.log('x y')"],
        &[("NODE_ENV", "test"), ("OPENAI_API_KEY", "sk-must-not-leak")],
    ))?;

    assert_eq!(&argv[..2], ["sh", "-c"]);
    let script = &argv[2];
    assert!(script.starts_with("cd /workspace && "), "{script}");
    assert!(script.contains("node"), "{script}");
    assert!(script.contains("NODE_ENV=test"), "{script}");
    assert!(
        script.contains("ANDROIDCODE_BACKEND=remote_ssh"),
        "{script}"
    );
    assert!(
        !script.contains("sk-must-not-leak"),
        "I-4: secret env leaked: {script}"
    );
    assert!(
        !script.contains("/srv/ws"),
        "host path leaked into the container script: {script}"
    );
    assert!(!script.contains("/local/only/path"), "{script}");
    Ok(())
}

#[test]
fn without_a_container_there_is_no_container_argv() {
    let b = bare_backend(None);
    assert!(b.container_exec_argv(&spec("ls", &[], &[])).is_err());
}

#[tokio::test]
async fn configured_but_not_started_container_is_refused_not_run_on_the_host() -> TestResult {
    let c = RemoteContainer::new(ContainerRuntime::Docker, "ac-ws", pinned()?)?;
    let b = bare_backend(Some(c));
    let Err(err) = b
        .exec_command(spec("ls", &[], &[]), CancellationToken::new())
        .await
    else {
        return Err("expected exec_command to be refused before the container starts".into());
    };
    // The error must be about the container, not the (also missing) SSH core of this bare backend.
    assert!(err.to_string().contains("not started"), "{err}");
    Ok(())
}

/// Live: real Docker engine over SSH (gateway `ac-p3-01-gw`). Skips when not configured; set
/// `ANDROIDCODE_TEST_DOCKER_REQUIRED=1` to turn a missing engine into a failure.
#[tokio::test]
async fn live_exec_runs_inside_the_container_not_on_the_ssh_host() -> TestResult {
    use p3_01_docker_support::{connect, nanos, q, sh};
    let Some(live) = connect().await? else {
        return Ok(());
    };
    let name = format!("ac-p3-01-spawn-{}", nanos());
    let root = format!("{}/{name}", live.ws_base);
    let mk = sh(&live.core, &format!("mkdir -p {}", q(&root))).await?;
    assert_eq!(mk.exit_code, 0, "{}", mk.stderr);

    let c = RemoteContainer::new(ContainerRuntime::Docker, &name, live.image.clone())?;
    let backend =
        RemoteSshBackend::with_ssh_core((*live.core).clone(), root.clone()).with_container(c);

    let body = async {
        // Before start: refused.
        let early = backend
            .exec_command(spec("true", &[], &[]), CancellationToken::new())
            .await;
        assert!(
            early.is_err(),
            "must be refused before the container starts"
        );

        backend.start_container().await?;

        // pid 1 of the container is `sleep infinity`; on the SSH gateway it is not.
        let out = backend
            .exec_command(
                spec(
                    "sh",
                    &[
                        "-c",
                        "tr '\\0' ' ' < /proc/1/cmdline; echo; echo hi > out.txt; pwd",
                    ],
                    &[],
                ),
                CancellationToken::new(),
            )
            .await?;
        assert_eq!(out.exit_code, 0, "{}", out.stderr);
        assert!(
            out.stdout.contains("sleep infinity"),
            "not inside the container: {}",
            out.stdout
        );
        assert!(out.stdout.contains("/workspace"), "{}", out.stdout);

        // The file written in the container is on the host workspace (bind mount).
        let cat = sh(&live.core, &format!("cat {}/out.txt", q(&root))).await?;
        assert_eq!(cat.stdout.trim(), "hi", "{}", cat.stderr);
        TestResult::Ok(())
    };
    let outcome = body.await;

    backend.shutdown(&ac_backend_test_ws(&root)).await?;
    let _ = sh(
        &live.core,
        &format!(
            "docker rm -f {} >/dev/null 2>&1; rm -rf {}",
            q(&name),
            q(&root)
        ),
    )
    .await;
    outcome
}

fn ac_backend_test_ws(root: &str) -> ac_backend::WorkspaceRef {
    ac_backend::WorkspaceRef {
        id: "ws-c14".into(),
        root_path: PathBuf::from(root),
    }
}
