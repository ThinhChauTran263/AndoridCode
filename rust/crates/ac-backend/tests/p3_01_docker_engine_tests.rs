//! P3-01 / D-021 C7: `ContainerHost` against a REAL Docker engine (Docker Desktop), driven over
//! SSH through the `ac-p3-01-gw` gateway (see `p3_01_docker_support`). Nothing is mocked: real
//! `docker pull/run/exec/rm/inspect`, real bind mounts, real exit codes.
//!
//! Podman is NOT covered here: it is not installed on this host (UNVERIFIED, see REPORT-2).
//! Errors are propagated with `?` (no `unwrap`/`expect`). Checks made while a container exists
//! use `ensure!`/`ensure_eq!` (return `Err`, never panic) so cleanup always runs.

#[macro_use]
mod p3_01_docker_support;

use std::collections::BTreeSet;
use std::error::Error;
use std::time::Duration;

use ac_backend::{
    CommandOutput, ContainerError, ContainerMount, ContainerRuntime, ContainerSpec, ImagePolicy,
    ImageRef, NetworkPolicy, RuntimeAvailability, WsPath,
};
use p3_01_docker_support::{
    cleanup, connect, decide_env, inspect, nanos, q, sh, unique, Live, TestResult,
};
use serde_json::Value;

const DOCKER: ContainerRuntime = ContainerRuntime::Docker;
const LIMIT: Duration = Duration::from_secs(60);

fn code_of<V: std::fmt::Debug>(r: Result<V, ContainerError>) -> Result<&'static str, String> {
    match r {
        Ok(v) => Err(format!("expected an error, got Ok({v:?})")),
        Err(e) => Ok(e.code()),
    }
}

async fn ex(live: &Live, name: &str, argv: &[&str]) -> Result<CommandOutput, Box<dyn Error>> {
    Ok(live.host.exec(DOCKER, name, argv, LIMIT).await?)
}

fn triple(o: &CommandOutput) -> (i32, &str, &str) {
    (o.exit_code, o.stdout.as_str(), o.stderr.as_str())
}

fn empty_or_null(v: &Value) -> bool {
    v.is_null() || v.as_array().is_some_and(Vec::is_empty)
}

fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |k| {
        pairs
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| (*v).to_string())
    }
}

// ---------------------------------------------------------------------------------------------
// REQUIRED gate (pure, always runs)
// ---------------------------------------------------------------------------------------------

#[test]
fn docker_required_flag_fails_when_docker_env_is_missing() -> TestResult {
    let required = [("ANDROIDCODE_TEST_DOCKER_REQUIRED", "1")];
    let err = decide_env(&env_of(&required)).err().unwrap_or_default();
    assert!(err.contains("ANDROIDCODE_TEST_DOCKER_SSH_PORT"), "{err:?}");

    assert_eq!(decide_env(&env_of(&[])), Ok(None));
    let zero = [("ANDROIDCODE_TEST_DOCKER_REQUIRED", "0")];
    assert_eq!(decide_env(&env_of(&zero)), Ok(None));

    let port_only = [("ANDROIDCODE_TEST_DOCKER_SSH_PORT", "22231")];
    assert!(decide_env(&env_of(&port_only)).is_err());
    let bad_port = [("ANDROIDCODE_TEST_DOCKER_SSH_PORT", "nope")];
    assert!(decide_env(&env_of(&bad_port)).is_err());

    let full = [
        ("ANDROIDCODE_TEST_DOCKER_SSH_PORT", "22231"),
        ("ANDROIDCODE_TEST_SSH_KEY", "k"),
        ("ANDROIDCODE_TEST_DOCKER_IMAGE", "alpine@sha256:x"),
        ("ANDROIDCODE_TEST_DOCKER_WS_BASE", "/tmp/w"),
    ];
    let env = decide_env(&env_of(&full))?.ok_or("expected a configuration")?;
    assert_eq!((env.port, env.user.as_str()), (22231, "acdev"));
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Live, real engine
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn live_probe_finds_the_real_docker_engine() -> TestResult {
    let Some(live) = connect().await? else {
        return Ok(());
    };
    let probe = live.host.probe().await?;
    let RuntimeAvailability::Ready { version } = &probe.docker else {
        return Err(format!("docker not ready: {probe:?}").into());
    };
    println!("docker client version reported by the host: {version}");
    assert!(
        version.starts_with(|c: char| c.is_ascii_digit()),
        "{version:?}"
    );
    assert_eq!(probe.preferred(), DOCKER);
    Ok(())
}

#[tokio::test]
async fn live_pull_enforces_the_digest_policy_i7() -> TestResult {
    let Some(live) = connect().await? else {
        return Ok(());
    };
    let out = live.host.pull(DOCKER, &live.image).await?;
    let want = live.image.digest().ok_or("image is not pinned")?;
    assert!(out.digest_verified, "{out:?}");
    assert!(
        out.repo_digests.iter().any(|r| r.ends_with(want)),
        "{out:?}"
    );

    // A mutable tag is refused by default, before the engine is touched.
    let tag = ImageRef::parse("alpine:3.20")?;
    assert_eq!(
        code_of(live.host.pull(DOCKER, &tag).await)?,
        "container.image_digest_required"
    );
    // Explicit opt-in works, and is reported as NOT digest-verified.
    let relaxed = live
        .host
        .pull_with_policy(DOCKER, &tag, ImagePolicy::AllowMutableTag)
        .await?;
    assert!(!relaxed.digest_verified, "{relaxed:?}");
    // A pinned digest that does not exist is refused by the engine, never accepted.
    let bogus = ImageRef::parse(&format!("alpine@sha256:{}", "0".repeat(64)))?;
    assert_eq!(
        code_of(live.host.pull(DOCKER, &bogus).await)?,
        "container.command_failed"
    );
    Ok(())
}

#[tokio::test]
async fn live_container_runs_from_spec_with_workspace_only_mounts() -> TestResult {
    let Some(live) = connect().await? else {
        return Ok(());
    };
    let name = unique("life");
    let root = format!("{}/{name}", live.ws_base);
    let r = q(&root);
    let setup = sh(
        &live.core,
        &format!(
            "mkdir -p {r}/data {r}/shared && printf %s ro-data > {r}/data/seed.txt \
             && printf %s host-wrote > {r}/hello.txt"
        ),
    )
    .await?;
    assert_eq!(setup.exit_code, 0, "setup: {}", setup.stderr);

    let body = async {
        let mut spec = ContainerSpec::for_workspace(&name, live.image.clone(), &root);
        spec.mounts.push(ContainerMount {
            source: WsPath::parse("data")?,
            target: "/data".into(),
            read_only: true,
        });
        spec.mounts.push(ContainerMount {
            source: WsPath::parse("shared")?,
            target: "/shared".into(),
            read_only: false,
        });
        spec.cpu_limit = Some(0.5);
        spec.mem_limit_mb = Some(64);
        spec.network = NetworkPolicy::None;
        let id = live.host.create(DOCKER, &spec).await?;
        ensure_eq!(id.len(), 64, "{id:?}");
        ensure!(id.bytes().all(|b| b.is_ascii_hexdigit()), "{id:?}");

        // Exit code, stdout and stderr are reported exactly.
        let o = ex(&live, &name, &["cat", "/workspace/hello.txt"]).await?;
        ensure_eq!(triple(&o), (0, "host-wrote", ""));
        let o = ex(
            &live,
            &name,
            &["sh", "-c", "echo out; echo err >&2; exit 7"],
        )
        .await?;
        ensure_eq!(triple(&o), (7, "out\n", "err\n"));
        let o = ex(&live, &name, &["pwd"]).await?;
        ensure_eq!(triple(&o), (0, "/workspace\n", ""));

        // Write through the mount (container -> host) and read it back on the host.
        let w = "printf %s from-container > /workspace/out.txt && printf %s shared > /shared/s.txt";
        ensure_eq!(ex(&live, &name, &["sh", "-c", w]).await?.exit_code, 0);
        let h = sh(&live.core, &format!("cat {r}/out.txt {r}/shared/s.txt")).await?;
        ensure_eq!(triple(&h), (0, "from-containershared", ""));
        // And host -> container, after the container is already running.
        let late = sh(&live.core, &format!("printf %s late > {r}/late.txt")).await?;
        ensure_eq!(late.exit_code, 0, "{}", late.stderr);
        let o = ex(&live, &name, &["cat", "/workspace/late.txt"]).await?;
        ensure_eq!(triple(&o), (0, "late", ""));

        // Read-only mount: readable, not writable, and the host file is never created.
        let o = ex(&live, &name, &["cat", "/data/seed.txt"]).await?;
        ensure_eq!(triple(&o), (0, "ro-data", ""));
        let o = ex(&live, &name, &["sh", "-c", "echo x > /data/w"]).await?;
        ensure!(o.exit_code != 0, "{o:?}");
        ensure!(o.stderr.contains("Read-only"), "{o:?}");
        let absent = sh(&live.core, &format!("test ! -e {r}/data/w")).await?;
        ensure_eq!(absent.exit_code, 0);

        // `--network none`: no external interface and an empty routing table. (The kernel's
        // never-up tunnel stubs such as `tunl0`/`gre0` are listed in every netns, so the check is
        // for the absence of a real NIC and of any route, not for `lo` alone.)
        let script = "ls /sys/class/net; echo ---; cat /proc/net/route";
        let o = ex(&live, &name, &["sh", "-c", script]).await?;
        ensure_eq!(o.exit_code, 0, "{o:?}");
        let (ifaces, routes) = o
            .stdout
            .split_once("---\n")
            .ok_or("no separator in output")?;
        let names: Vec<&str> = ifaces.split_whitespace().collect();
        ensure!(names.contains(&"lo"), "{names:?}");
        ensure!(
            !names
                .iter()
                .any(|n| n.starts_with("eth") || n.starts_with("en") || n.starts_with("wl")),
            "{names:?}"
        );
        ensure_eq!(
            routes.lines().count(),
            1,
            "only the header line is expected: {routes:?}"
        );

        // The engine's own view: exactly the three declared bind mounts, nothing else.
        let mounts = inspect(&live, &name, "{{json .Mounts}}").await?;
        let mut got = BTreeSet::new();
        for m in mounts.as_array().ok_or("Mounts is not an array")? {
            let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let rw = m.get("RW").and_then(Value::as_bool).unwrap_or(false);
            got.insert((s("Type"), s("Source"), s("Destination"), rw));
        }
        let bind =
            |src: String, dst: &str, rw: bool| ("bind".to_string(), src, dst.to_string(), rw);
        let want = BTreeSet::from([
            bind(root.clone(), "/workspace", true),
            bind(format!("{root}/data"), "/data", false),
            bind(format!("{root}/shared"), "/shared", true),
        ]);
        ensure_eq!(got, want);

        // No privileged / host-namespace / device / extra-capability escape hatches.
        let hc = inspect(&live, &name, "{{json .HostConfig}}").await?;
        ensure_eq!(hc["Privileged"], Value::Bool(false));
        ensure!(empty_or_null(&hc["CapAdd"]), "{}", hc["CapAdd"]);
        ensure!(empty_or_null(&hc["Devices"]), "{}", hc["Devices"]);
        ensure!(empty_or_null(&hc["SecurityOpt"]), "{}", hc["SecurityOpt"]);
        ensure_eq!(hc["PidMode"].as_str().unwrap_or(""), "");
        ensure!(hc["IpcMode"].as_str() != Some("host"), "{}", hc["IpcMode"]);
        ensure_eq!(hc["UsernsMode"].as_str().unwrap_or(""), "");
        ensure_eq!(hc["NetworkMode"].as_str(), Some("none"));
        ensure_eq!(hc["NanoCpus"].as_i64(), Some(500_000_000));
        ensure_eq!(hc["Memory"].as_i64(), Some(64 * 1024 * 1024));
        let binds: BTreeSet<String> = hc["Binds"]
            .as_array()
            .ok_or("Binds is not an array")?
            .iter()
            .filter_map(|b| b.as_str().map(str::to_string))
            .collect();
        let want_binds = BTreeSet::from([
            format!("{root}:/workspace"),
            format!("{root}/data:/data:ro"),
            format!("{root}/shared:/shared"),
        ]);
        ensure_eq!(binds, want_binds);
        let labels = inspect(&live, &name, "{{json .Config.Labels}}").await?;
        ensure_eq!(labels["androidcode.managed"].as_str(), Some("1"));
        Ok::<(), Box<dyn Error>>(())
    }
    .await;

    let clean = cleanup(&live, &name, &root).await;
    body?;
    clean
}

#[tokio::test]
async fn live_resource_limits_and_loopback_only_ports() -> TestResult {
    let Some(live) = connect().await? else {
        return Ok(());
    };
    let name = unique("port");
    let root = format!("{}/{name}", live.ws_base);
    let setup = sh(&live.core, &format!("mkdir -p {}", q(&root))).await?;
    assert_eq!(setup.exit_code, 0, "setup: {}", setup.stderr);

    let body = async {
        let port = 40_000 + u16::try_from(nanos() % 20_000)?;
        let mut spec = ContainerSpec::for_workspace(&name, live.image.clone(), &root);
        spec.ports.push(port);
        live.host.create(DOCKER, &spec).await?;

        let hc = inspect(&live, &name, "{{json .HostConfig}}").await?;
        let bindings = hc["PortBindings"]
            .as_object()
            .ok_or("PortBindings is not an object")?;
        ensure_eq!(bindings.len(), 1, "{bindings:?}");
        let list = bindings
            .get(&format!("{port}/tcp"))
            .and_then(Value::as_array)
            .ok_or("no binding for the requested port")?;
        ensure_eq!(list.len(), 1, "{list:?}");
        ensure_eq!(list[0]["HostIp"].as_str(), Some("127.0.0.1"));
        ensure_eq!(
            list[0]["HostPort"].as_str(),
            Some(port.to_string().as_str())
        );
        ensure!(
            matches!(hc["NetworkMode"].as_str(), Some("default" | "bridge")),
            "{}",
            hc["NetworkMode"]
        );
        ensure_eq!(hc["Privileged"], Value::Bool(false));

        // Default network policy: the container has a real interface besides loopback.
        let o = ex(&live, &name, &["ls", "/sys/class/net"]).await?;
        ensure_eq!(o.exit_code, 0, "{o:?}");
        ensure!(o.stdout.contains("eth0"), "{o:?}");
        Ok::<(), Box<dyn Error>>(())
    }
    .await;

    let clean = cleanup(&live, &name, &root).await;
    body?;
    clean
}

#[tokio::test]
async fn live_exec_failures_are_reported_not_hidden() -> TestResult {
    let Some(live) = connect().await? else {
        return Ok(());
    };
    let name = unique("exec");
    let root = format!("{}/{name}", live.ws_base);
    let setup = sh(&live.core, &format!("mkdir -p {}", q(&root))).await?;
    assert_eq!(setup.exit_code, 0, "setup: {}", setup.stderr);

    let body = async {
        let spec = ContainerSpec::for_workspace(&name, live.image.clone(), &root);
        live.host.create(DOCKER, &spec).await?;
        for code in [0, 1, 3, 255] {
            let o = ex(&live, &name, &["sh", "-c", &format!("exit {code}")]).await?;
            ensure_eq!(o.exit_code, code, "{o:?}");
        }
        // The engine reports a missing binary on stdout or stderr depending on its version, so
        // the message is looked for in both; the exit code is the contract.
        let o = ex(&live, &name, &["definitely-not-a-binary"]).await?;
        ensure!(matches!(o.exit_code, 126 | 127), "{o:?}");
        ensure!(
            format!("{}{}", o.stdout, o.stderr).contains("not found"),
            "{o:?}"
        );

        let ghost = "ac-p3-01-does-not-exist";
        let o = ex(&live, ghost, &["true"]).await?;
        ensure!(o.exit_code != 0, "{o:?}");
        ensure!(
            format!("{}{}", o.stdout, o.stderr).contains("No such container"),
            "{o:?}"
        );
        // `docker rm -f` is idempotent (verified on the real engine: exit 0 for a missing name).
        live.host.remove(DOCKER, ghost).await?;
        // A name the validator refuses never reaches the engine.
        ensure_eq!(
            code_of(live.host.remove(DOCKER, "bad name; rm -rf /").await)?,
            "container.invalid_spec"
        );
        Ok::<(), Box<dyn Error>>(())
    }
    .await;

    let clean = cleanup(&live, &name, &root).await;
    body?;
    clean
}
