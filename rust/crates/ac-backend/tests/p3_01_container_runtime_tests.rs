//! P3-01: `ContainerRuntime` (None/Docker/Podman) + `ContainerSpec` command building over
//! `SshCore::exec`.
//!
//! (a) Pure logic: argv built from `ContainerSpec`, shell escaping, I-6 mount guards, I-7 digest
//!     policy, stable error codes.
//! (b) Live: the REAL Docker sshd harness (`ac-test-sshd`), which has no docker/podman/kiri. The
//!     probe must report that, and every container command must be refused with a stable code
//!     instead of pretending success.
//!
//! Harness env (same as `p2_02_sftp_fs_tests.rs`): `ANDROIDCODE_TEST_SSH_PORT`,
//! `ANDROIDCODE_TEST_SSH_KEY`, optional `ANDROIDCODE_TEST_SSH_HOST` / `ANDROIDCODE_TEST_SSH_USER`.
//! `ANDROIDCODE_TEST_SSH_REQUIRED=1` turns a missing harness into a hard failure.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_backend::{
    BackendError, BackendErrorCode, CommandOutput, ContainerError, ContainerHost, ContainerMount,
    ContainerRuntime, ContainerSpec, EncryptedSshKeyStore, HostKeyPolicy, ImagePolicy, ImageRef,
    KnownHostsStore, NetworkPolicy, RuntimeAvailability, RuntimeProbe, SshAuth, SshConnectConfig,
    SshCore, WsPath,
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

type TestResult = Result<(), Box<dyn Error>>;

fn digest_ref(name: &str) -> String {
    format!("{name}@sha256:{}", "a".repeat(64))
}

fn code_of<T: std::fmt::Debug>(r: Result<T, ContainerError>) -> Result<&'static str, String> {
    match r {
        Ok(v) => Err(format!("expected an error, got Ok({v:?})")),
        Err(e) => Ok(e.code()),
    }
}

fn sample_spec() -> Result<ContainerSpec, Box<dyn Error>> {
    let mut spec =
        ContainerSpec::for_workspace("ac-ws1", ImageRef::parse(&digest_ref("node"))?, "/srv/ws1");
    spec.mounts.push(ContainerMount {
        source: WsPath::parse("data")?,
        target: "/data".into(),
        read_only: true,
    });
    spec.env.insert("A".into(), "x y".into());
    spec.env.insert("B".into(), "it's".into());
    spec.ports.push(5173);
    spec.cpu_limit = Some(2.0);
    spec.mem_limit_mb = Some(2048);
    spec.network = NetworkPolicy::None;
    Ok(spec)
}

#[test]
fn run_command_is_built_from_spec_and_shell_escaped() -> TestResult {
    let spec = sample_spec()?;
    let image = digest_ref("node");
    let expected: Vec<String> = [
        "run",
        "-d",
        "--name",
        "ac-ws1",
        "--label",
        "androidcode.managed=1",
        "-v",
        "/srv/ws1:/workspace",
        "-v",
        "/srv/ws1/data:/data:ro",
        "-w",
        "/workspace",
        "-e",
        "A=x y",
        "-e",
        "B=it's",
        "-p",
        "127.0.0.1:5173:5173",
        "--cpus",
        "2",
        "--memory",
        "2048m",
        "--network",
        "none",
        image.as_str(),
        "sleep",
        "infinity",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();

    let docker = ContainerRuntime::Docker.run_command(&spec)?;
    assert_eq!(docker.program(), "docker");
    assert_eq!(docker.args(), expected.as_slice());
    assert_eq!(
        docker.to_shell(),
        format!(
            "docker run -d --name ac-ws1 --label androidcode.managed=1 -v /srv/ws1:/workspace \
             -v /srv/ws1/data:/data:ro -w /workspace -e 'A=x y' -e 'B=it'\\''s' \
             -p 127.0.0.1:5173:5173 --cpus 2 --memory 2048m --network none {image} sleep infinity"
        )
    );

    let podman = ContainerRuntime::Podman.run_command(&spec)?;
    assert_eq!(podman.program(), "podman");
    assert_eq!(podman.args(), expected.as_slice());

    // Default network policy adds no --network flag.
    let mut open = sample_spec()?;
    open.network = NetworkPolicy::Default;
    let cmd = ContainerRuntime::Docker.run_command(&open)?;
    assert!(!cmd.args().iter().any(|a| a == "--network"));
    Ok(())
}

#[test]
fn pull_exec_remove_commands_are_escaped() -> TestResult {
    let image = ImageRef::parse(&digest_ref("alpine"))?;
    let pull = ContainerRuntime::Docker.pull_command(&image);
    assert_eq!(
        pull.to_shell(),
        format!("docker pull {}", digest_ref("alpine"))
    );

    let exec = ContainerRuntime::Podman.exec_command("ac-ws1", &["sh", "-c", "echo hi; rm x"])?;
    assert_eq!(exec.to_shell(), "podman exec ac-ws1 sh -c 'echo hi; rm x'");

    let rm = ContainerRuntime::Docker.remove_command("ac-ws1")?;
    assert_eq!(rm.to_shell(), "docker rm -f ac-ws1");

    let empty: [&str; 0] = [];
    assert_eq!(
        code_of(ContainerRuntime::Docker.exec_command("ac-ws1", &empty))?,
        "container.invalid_spec"
    );
    assert_eq!(
        code_of(ContainerRuntime::Docker.remove_command("-rf"))?,
        "container.invalid_spec"
    );
    Ok(())
}

#[test]
fn image_digest_policy_i7() -> TestResult {
    let pinned = ImageRef::parse(&digest_ref("ghcr.io/org/app"))?;
    assert!(pinned.is_pinned());
    assert_eq!(
        pinned.digest(),
        Some(format!("sha256:{}", "a".repeat(64)).as_str())
    );

    let tagged = ImageRef::parse("node:22")?;
    assert!(!tagged.is_pinned());
    assert_eq!(tagged.digest(), None);

    // RequireDigest is the default: a mutable tag is refused before any command is built.
    let spec = ContainerSpec::for_workspace("ac-ws1", tagged.clone(), "/srv/ws1");
    assert_eq!(spec.image_policy, ImagePolicy::RequireDigest);
    assert_eq!(
        code_of(ContainerRuntime::Docker.run_command(&spec))?,
        "container.image_digest_required"
    );
    let mut relaxed = spec;
    relaxed.image_policy = ImagePolicy::AllowMutableTag;
    ContainerRuntime::Docker.run_command(&relaxed)?;

    for bad in [
        "",
        "-v",
        "node 22",
        "node;rm",
        "node$(id)",
        "node@sha256:abc",
        "node@md5:aaaa",
        &format!("node@sha256:{}", "A".repeat(64)),
        &format!("@sha256:{}", "a".repeat(64)),
    ] {
        assert_eq!(
            code_of(ImageRef::parse(bad))?,
            "container.invalid_spec",
            "{bad:?}"
        );
    }
    Ok(())
}

#[test]
fn spec_validation_rejects_unsafe_fields() -> TestResult {
    type Mutator = fn(&mut ContainerSpec) -> Result<(), Box<dyn Error>>;
    let cases: Vec<(&str, Mutator)> = vec![
        ("relative root", |s| {
            s.workspace_root = "srv/ws1".into();
            Ok(())
        }),
        ("dotdot root", |s| {
            s.workspace_root = "/srv/../etc".into();
            Ok(())
        }),
        ("colon root", |s| {
            s.workspace_root = "/srv/a:b".into();
            Ok(())
        }),
        ("slash root", |s| {
            s.workspace_root = "/".into();
            Ok(())
        }),
        ("relative target", |s| {
            s.mounts[0].target = "workspace".into();
            Ok(())
        }),
        ("dotdot target", |s| {
            s.mounts[0].target = "/a/../b".into();
            Ok(())
        }),
        ("colon target", |s| {
            s.mounts[0].target = "/a:rw".into();
            Ok(())
        }),
        ("colon source", |s| {
            s.mounts[0].source = WsPath::parse("dir/a:b")?;
            Ok(())
        }),
        ("relative workdir", |s| {
            s.workdir = "workspace".into();
            Ok(())
        }),
        ("bad env key digit", |s| {
            s.env.insert("1BAD".into(), "v".into());
            Ok(())
        }),
        ("bad env key dash", |s| {
            s.env.insert("A-B".into(), "v".into());
            Ok(())
        }),
        ("nul env value", |s| {
            s.env.insert("OK".into(), "a\0b".into());
            Ok(())
        }),
        ("port zero", |s| {
            s.ports.push(0);
            Ok(())
        }),
        ("cpu zero", |s| {
            s.cpu_limit = Some(0.0);
            Ok(())
        }),
        ("cpu nan", |s| {
            s.cpu_limit = Some(f32::NAN);
            Ok(())
        }),
        ("mem zero", |s| {
            s.mem_limit_mb = Some(0);
            Ok(())
        }),
        ("name option", |s| {
            s.name = "--privileged".into();
            Ok(())
        }),
        ("name space", |s| {
            s.name = "a b".into();
            Ok(())
        }),
        ("name empty", |s| {
            s.name = String::new();
            Ok(())
        }),
    ];
    for (label, mutate) in cases {
        let mut spec = sample_spec()?;
        mutate(&mut spec)?;
        assert_eq!(
            code_of(ContainerRuntime::Docker.run_command(&spec))?,
            "container.invalid_spec",
            "{label}"
        );
    }
    // I-6 at the type level: a mount source can never escape the workspace root.
    assert!(WsPath::parse("../etc").is_err());
    assert!(WsPath::parse("/etc").is_err());
    Ok(())
}

#[test]
fn none_is_refused_and_never_preferred() -> TestResult {
    let spec = sample_spec()?;
    assert_eq!(
        code_of(ContainerRuntime::None.run_command(&spec))?,
        "container.no_runtime"
    );
    assert_eq!(
        code_of(ContainerRuntime::None.version_command())?,
        "container.no_runtime"
    );
    assert!(matches!(
        BackendError::from(ContainerError::NoRuntime),
        BackendError::Coded {
            code: BackendErrorCode::SetupRequired,
            ..
        }
    ));
    assert!(matches!(
        BackendError::from(ContainerError::DigestMismatch {
            expected: "sha256:x".into(),
            found: vec![],
        }),
        BackendError::Coded {
            code: BackendErrorCode::IntegrityFailed,
            ..
        }
    ));

    let ready = || RuntimeAvailability::Ready {
        version: "27.0".into(),
    };
    let none_ready = RuntimeProbe {
        docker: RuntimeAvailability::Absent,
        podman: RuntimeAvailability::Unusable { detail: "x".into() },
    };
    assert_eq!(none_ready.preferred(), ContainerRuntime::None);
    let both = RuntimeProbe {
        docker: ready(),
        podman: ready(),
    };
    assert_eq!(both.preferred(), ContainerRuntime::Docker);
    let podman = RuntimeProbe {
        docker: RuntimeAvailability::Absent,
        podman: ready(),
    };
    assert_eq!(podman.preferred(), ContainerRuntime::Podman);
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Live harness
// ---------------------------------------------------------------------------------------------

async fn sh(core: &SshCore, cmd: &str) -> Result<CommandOutput, Box<dyn Error>> {
    Ok(core
        .exec(
            cmd,
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await?)
}

async fn live_core(dir: &TempDir) -> Result<Option<SshCore>, Box<dyn Error>> {
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        if std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_ok() {
            return Err(
                "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
                    .into(),
            );
        }
        return Ok(None);
    };
    let port: u16 = port_str.parse()?;
    let host = std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let user = std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into());
    let key_path = PathBuf::from(std::env::var("ANDROIDCODE_TEST_SSH_KEY")?);

    let known_hosts = Arc::new(KnownHostsStore::open(dir.path().join("known_hosts"))?);
    let probed = SshCore::probe_host_key(&host, port, Duration::from_secs(10)).await?;
    known_hosts.pin_host_key(&host, port, &probed.key_type, &probed.fingerprint_sha256)?;

    let key_pem = std::fs::read_to_string(&key_path)?;
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"p3-01-container-test-master-key",
    ));
    key_store.import_and_store("p3-01", &key_pem, None)?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p3-01".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = SshCore::new(cfg);
    core.connect().await?;
    Ok(Some(core))
}

fn unique_root() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("ac-p3-01-{nanos}")
}

#[tokio::test]
async fn live_probe_reports_no_container_runtime_on_harness_host() -> TestResult {
    let dir = TempDir::new()?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let host = ContainerHost::new(Arc::new(core));
    let probe = host.probe().await?;
    assert_eq!(probe.docker, RuntimeAvailability::Absent, "{probe:?}");
    assert_eq!(probe.podman, RuntimeAvailability::Absent, "{probe:?}");
    assert_eq!(probe.preferred(), ContainerRuntime::None);
    Ok(())
}

#[tokio::test]
async fn live_container_commands_are_refused_with_codes_never_faked() -> TestResult {
    let dir = TempDir::new()?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let core = Arc::new(core);
    let home = sh(&core, "pwd").await?.stdout.trim().to_string();
    let root = format!("{home}/{}", unique_root());
    let setup = sh(
        &core,
        &format!("mkdir -p '{root}/data' && ln -s /etc '{root}/escape'"),
    )
    .await?;
    assert_eq!(setup.exit_code, 0, "setup: {}", setup.stderr);

    let body = async {
        let host = ContainerHost::new(core.clone());
        let mut spec =
            ContainerSpec::for_workspace("ac-p301", ImageRef::parse(&digest_ref("alpine"))?, &root);
        spec.mounts.push(ContainerMount {
            source: WsPath::parse("data")?,
            target: "/data".into(),
            read_only: false,
        });

        // I-6 on the real host: a symlink inside the workspace pointing at /etc is refused.
        let mut escape = spec.clone();
        escape.mounts.push(ContainerMount {
            source: WsPath::parse("escape")?,
            target: "/x".into(),
            read_only: true,
        });
        assert_eq!(
            code_of(host.create(ContainerRuntime::Docker, &escape).await)?,
            "container.mount_outside_workspace"
        );
        let mut missing = spec.clone();
        missing.mounts.push(ContainerMount {
            source: WsPath::parse("nope")?,
            target: "/x".into(),
            read_only: true,
        });
        assert_eq!(
            code_of(host.create(ContainerRuntime::Docker, &missing).await)?,
            "container.mount_source_missing"
        );

        // A valid spec reaches the runtime check and is refused: no docker/podman on this host.
        for rt in [ContainerRuntime::Docker, ContainerRuntime::Podman] {
            assert_eq!(
                code_of(host.create(rt, &spec).await)?,
                "container.runtime_unavailable",
                "{rt:?}"
            );
            assert_eq!(
                code_of(host.pull(rt, &spec.image).await)?,
                "container.runtime_unavailable"
            );
            assert_eq!(
                code_of(host.remove(rt, "ac-p301").await)?,
                "container.runtime_unavailable"
            );
            assert_eq!(
                code_of(
                    host.exec(rt, "ac-p301", &["true"], Duration::from_secs(10))
                        .await
                )?,
                "container.runtime_unavailable"
            );
        }
        assert_eq!(
            code_of(host.create(ContainerRuntime::None, &spec).await)?,
            "container.no_runtime"
        );

        // The built command really is what would run: executing it raw fails (127), not faked.
        let raw = ContainerRuntime::Docker.run_command(&spec)?.to_shell();
        let out = sh(&core, &raw).await?;
        assert_eq!(out.exit_code, 127, "raw docker run: {}", out.stderr);
        Ok::<(), Box<dyn Error>>(())
    }
    .await;

    let cleanup = sh(&core, &format!("rm -rf '{root}'")).await?;
    body?;
    assert_eq!(cleanup.exit_code, 0, "cleanup: {}", cleanup.stderr);
    Ok(())
}

/// D-021 C8: kiri is out of v1. Only Docker/Podman (and `None`) exist as runtimes, so the name
/// `kiri` must not round-trip through the serialized runtime type.
#[test]
fn kiri_is_not_a_v1_runtime_c8() -> TestResult {
    for name in ["kiri", "Kiri", "KIRI"] {
        let parsed = serde_json::from_str::<ContainerRuntime>(&format!("\"{name}\""));
        assert!(
            parsed.is_err(),
            "{name:?} must not parse as a runtime: {parsed:?}"
        );
    }
    for (rt, expect) in [
        (ContainerRuntime::None, "none"),
        (ContainerRuntime::Docker, "docker"),
        (ContainerRuntime::Podman, "podman"),
    ] {
        assert_eq!(rt.as_str(), expect);
        assert_eq!(serde_json::to_string(&rt)?, format!("\"{expect}\""));
        assert_eq!(
            serde_json::from_str::<ContainerRuntime>(&format!("\"{expect}\""))?,
            rt
        );
    }
    Ok(())
}
