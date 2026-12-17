//! Harness for `p3_01_docker_engine_tests.rs`: a REAL Docker engine reached over SSH.
//!
//! `scripts/p3-01-docker-gateway.ps1 -Action Up` starts `ac-p3-01-gw` (sshd + docker-cli + the
//! engine socket). Env: `ANDROIDCODE_TEST_DOCKER_SSH_PORT`, `ANDROIDCODE_TEST_SSH_KEY`,
//! `ANDROIDCODE_TEST_DOCKER_IMAGE` (digest-pinned), `ANDROIDCODE_TEST_DOCKER_WS_BASE` (the same
//! path in the gateway and in the engine). `ANDROIDCODE_TEST_DOCKER_REQUIRED=1` turns a missing or
//! unusable Docker into a hard failure instead of a skip (same idea as
//! `ANDROIDCODE_TEST_SSH_REQUIRED`).

/// Non-panicking checks for code that runs between container creation and cleanup: a failed
/// check returns `Err`, so the cleanup that follows still removes the container (a panic would
/// skip it and leak the container).
macro_rules! ensure {
    ($cond:expr $(,)?) => {
        if !$cond {
            return Err(format!("check failed: {}", stringify!($cond)).into());
        }
    };
    ($cond:expr, $($arg:tt)+) => {
        if !$cond {
            return Err(format!(
                "check failed: {}: {}",
                stringify!($cond),
                format!($($arg)+)
            )
            .into());
        }
    };
}

macro_rules! ensure_eq {
    ($left:expr, $right:expr $(,)?) => {
        match (&$left, &$right) {
            (l, r) => {
                if *l != *r {
                    return Err(format!(
                        "check failed: {} == {}\n  left: {:?}\n right: {:?}",
                        stringify!($left),
                        stringify!($right),
                        l,
                        r
                    )
                    .into());
                }
            }
        }
    };
    ($left:expr, $right:expr, $($arg:tt)+) => {
        match (&$left, &$right) {
            (l, r) => {
                if *l != *r {
                    return Err(format!(
                        "check failed: {} == {}: {}\n  left: {:?}\n right: {:?}",
                        stringify!($left),
                        stringify!($right),
                        format!($($arg)+),
                        l,
                        r
                    )
                    .into());
                }
            }
        }
    };
}

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_backend::{
    CommandOutput, ContainerHost, ContainerRuntime, EncryptedSshKeyStore, HostKeyPolicy, ImageRef,
    KnownHostsStore, RuntimeAvailability, SshAuth, SshConnectConfig, SshCore,
};
use serde_json::Value;
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

pub type TestResult = Result<(), Box<dyn Error>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerEnv {
    pub port: u16,
    pub host: String,
    pub user: String,
    pub key_path: PathBuf,
    pub image: String,
    pub ws_base: String,
}

pub fn is_required(get: &dyn Fn(&str) -> Option<String>) -> bool {
    get("ANDROIDCODE_TEST_DOCKER_REQUIRED").is_some_and(|v| !v.is_empty() && v != "0")
}

/// `Ok(None)` = Docker tests not configured (skip); `Err` = configured wrongly, or REQUIRED is set
/// while the configuration is missing.
pub fn decide_env(get: &dyn Fn(&str) -> Option<String>) -> Result<Option<DockerEnv>, String> {
    let Some(port) = get("ANDROIDCODE_TEST_DOCKER_SSH_PORT") else {
        if is_required(get) {
            return Err(
                "ANDROIDCODE_TEST_DOCKER_REQUIRED is set but ANDROIDCODE_TEST_DOCKER_SSH_PORT is missing"
                    .into(),
            );
        }
        return Ok(None);
    };
    let port: u16 = port
        .parse()
        .map_err(|e| format!("ANDROIDCODE_TEST_DOCKER_SSH_PORT is not a port: {e}"))?;
    let need = |name: &str| {
        get(name).filter(|v| !v.is_empty()).ok_or_else(|| {
            format!("{name} is missing while ANDROIDCODE_TEST_DOCKER_SSH_PORT is set")
        })
    };
    Ok(Some(DockerEnv {
        port,
        host: get("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|| "127.0.0.1".into()),
        user: get("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|| "acdev".into()),
        key_path: PathBuf::from(need("ANDROIDCODE_TEST_SSH_KEY")?),
        image: need("ANDROIDCODE_TEST_DOCKER_IMAGE")?,
        ws_base: need("ANDROIDCODE_TEST_DOCKER_WS_BASE")?,
    }))
}

pub struct Live {
    pub core: Arc<SshCore>,
    pub host: ContainerHost,
    pub image: ImageRef,
    pub ws_base: String,
    _dir: TempDir,
}

pub fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Unique name used for BOTH the container and its workspace directory (prefix `ac-p3-01-`).
pub fn unique(tag: &str) -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    format!(
        "ac-p3-01-{}-{}-{tag}",
        nanos(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

/// Single-quotes a word for the remote POSIX shell (test-side helper for raw verification commands).
pub fn q(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

pub async fn sh(core: &SshCore, cmd: &str) -> Result<CommandOutput, Box<dyn Error>> {
    Ok(core
        .exec(
            cmd,
            &BTreeMap::new(),
            Duration::from_secs(60),
            CancellationToken::new(),
        )
        .await?)
}

pub async fn connect() -> Result<Option<Live>, Box<dyn Error>> {
    let get = |k: &str| std::env::var(k).ok();
    let Some(env) = decide_env(&get)? else {
        eprintln!("SKIPPED (this is not a PASS): ANDROIDCODE_TEST_DOCKER_SSH_PORT is not set");
        return Ok(None);
    };
    let dir = TempDir::new()?;
    let known_hosts = Arc::new(KnownHostsStore::open(dir.path().join("known_hosts"))?);
    let probed = SshCore::probe_host_key(&env.host, env.port, Duration::from_secs(10)).await?;
    known_hosts.pin_host_key(
        &env.host,
        env.port,
        &probed.key_type,
        &probed.fingerprint_sha256,
    )?;

    let key_pem = std::fs::read_to_string(&env.key_path)?;
    let secret = format!("p3-01-docker-{}", nanos());
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        secret.as_bytes(),
    ));
    key_store.import_and_store("p3-01-docker", &key_pem, None)?;
    let cfg = SshConnectConfig::new(
        env.host.clone(),
        env.port,
        env.user.clone(),
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p3-01-docker".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = Arc::new(SshCore::new(cfg));
    core.connect().await?;

    let host = ContainerHost::new(core.clone());
    let probe = host.probe().await?;
    if !matches!(probe.docker, RuntimeAvailability::Ready { .. }) {
        if crate::p3_01_docker_support::is_required(&get) {
            return Err(format!(
                "ANDROIDCODE_TEST_DOCKER_REQUIRED is set but Docker is not ready on the host: {:?}",
                probe.docker
            )
            .into());
        }
        eprintln!(
            "SKIPPED (this is not a PASS): Docker not ready: {:?}",
            probe.docker
        );
        return Ok(None);
    }
    let image = ImageRef::parse(&env.image)?;
    if !image.is_pinned() {
        return Err("ANDROIDCODE_TEST_DOCKER_IMAGE must be digest-pinned (I-7)".into());
    }
    Ok(Some(Live {
        core,
        host,
        image,
        ws_base: env.ws_base,
        _dir: dir,
    }))
}

pub async fn container_exists(live: &Live, name: &str) -> Result<bool, Box<dyn Error>> {
    let filter = q(&format!("name=^/{name}$"));
    let out = sh(&live.core, &format!("docker ps -a -q --filter {filter}")).await?;
    if out.exit_code != 0 {
        return Err(format!("docker ps: {}", out.stderr.trim()).into());
    }
    Ok(!out.stdout.trim().is_empty())
}

/// `docker inspect --format <format> <name>` parsed as JSON (format must emit JSON).
pub async fn inspect(live: &Live, name: &str, format: &str) -> Result<Value, Box<dyn Error>> {
    let cmd = format!("docker inspect --format {} {}", q(format), q(name));
    let out = sh(&live.core, &cmd).await?;
    if out.exit_code != 0 {
        return Err(format!("docker inspect {name}: {}", out.stderr.trim()).into());
    }
    Ok(serde_json::from_str(out.stdout.trim())?)
}

/// Empties the workspace from inside the container (files made there are owned by container root),
/// removes the container, removes the workspace dir, and proves the container is gone.
pub async fn cleanup(live: &Live, name: &str, root: &str) -> TestResult {
    let _ = live
        .host
        .exec(
            ContainerRuntime::Docker,
            name,
            &["sh", "-c", "rm -rf /workspace/* /workspace/.[!.]*"],
            Duration::from_secs(30),
        )
        .await;
    let _ = live.host.remove(ContainerRuntime::Docker, name).await;
    let rm = sh(&live.core, &format!("rm -rf {}", q(root))).await?;
    if rm.exit_code != 0 {
        return Err(format!("cleanup rm -rf {root}: {}", rm.stderr.trim()).into());
    }
    if container_exists(live, name).await? {
        return Err(format!("container {name} still exists after cleanup").into());
    }
    Ok(())
}
