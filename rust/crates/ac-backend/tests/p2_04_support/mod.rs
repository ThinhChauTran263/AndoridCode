//! Live harness for P2-04. The shared Docker sshd forbids TCP forwarding (`AllowTcpForwarding no`)
//! and must not be reconfigured, so each run starts a throwaway forwarding-enabled `sshd` as the
//! unprivileged user inside the SAME container (`docker exec`) and reaches it through a host-side
//! stdio relay (`docker exec -i nc`). Both are torn down by [`Live::teardown`].
//!
//! Errors are propagated with `?` (no `expect()`), so this adds nothing to the workspace
//! `clippy::expect_used` set under `-D warnings`.

pub mod ws;

use std::fmt::Debug;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_backend::{
    EncryptedSshKeyStore, HostKeyPolicy, KnownHostsStore, SshAuth, SshConnectConfig, SshCore,
};
use tempfile::TempDir;
use tokio::net::{TcpListener, TcpStream};
use tokio::process::Command;
use tokio::task::{JoinHandle, JoinSet};

pub type TestResult<T = ()> = Result<T, String>;

/// Turns any `Debug` error into a contextual `String` so tests can propagate with `?`.
pub trait Ctx<T> {
    fn ctx(self, what: &str) -> TestResult<T>;
}

impl<T, E: Debug> Ctx<T> for Result<T, E> {
    fn ctx(self, what: &str) -> TestResult<T> {
        self.map_err(|e| format!("{what}: {e:?}"))
    }
}

const PROBE: Duration = Duration::from_secs(10);
const SSH_USER_DEFAULT: &str = "acdev";

pub fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

async fn docker(args: &[&str]) -> bool {
    Command::new("docker")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

async fn relay_one(container: String, sshd_port: u16, mut sock: TcpStream) {
    let port = sshd_port.to_string();
    let spawned = Command::new("docker")
        .args([
            "exec",
            "-i",
            "-u",
            SSH_USER_DEFAULT,
            &container,
            "nc",
            "127.0.0.1",
            &port,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut child) = spawned else {
        return;
    };
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return;
    };
    let mut pipe = tokio::io::join(stdout, stdin);
    let _ = tokio::io::copy_bidirectional(&mut sock, &mut pipe).await;
}

async fn start_sshd(container: &str, port: u16) -> TestResult {
    let pid = format!("/tmp/ac-p2-04-sshd-{port}.pid");
    let log = format!("/tmp/ac-p2-04-sshd-{port}.log");
    let port_arg = port.to_string();
    let pid_opt = format!("PidFile={pid}");
    let started = docker(&[
        "exec",
        "-u",
        SSH_USER_DEFAULT,
        "-d",
        container,
        "/usr/sbin/sshd.pam",
        "-D",
        "-f",
        "/config/sshd/sshd_config",
        "-p",
        &port_arg,
        "-o",
        "AllowTcpForwarding=yes",
        "-o",
        &pid_opt,
        "-h",
        "/config/ssh_host_keys/ssh_host_ed25519_key",
        "-E",
        &log,
    ])
    .await;
    if !started {
        return Err(format!("start throwaway forwarding sshd in {container}"));
    }
    let probe_cmd = format!("netstat -ltn | grep -q ':{port} '");
    for _ in 0..20 {
        if docker(&["exec", container, "sh", "-c", &probe_cmd]).await {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Err(format!("throwaway sshd never started listening on {port}"))
}

async fn stop_sshd(container: &str, port: u16) {
    // `kill_on_drop` only kills the host-side `docker exec`; the `nc` it started inside the container
    // survives and keeps its `sshd-session` alive, so reap this port's relay `nc` processes here too.
    let cmd = format!(
        "pkill -f '^nc 127.0.0.1 {port}$' 2>/dev/null; kill $(cat /tmp/ac-p2-04-sshd-{port}.pid) 2>/dev/null; rm -f /tmp/ac-p2-04-sshd-{port}.pid /tmp/ac-p2-04-sshd-{port}.log"
    );
    docker(&["exec", "-u", SSH_USER_DEFAULT, container, "sh", "-c", &cmd]).await;
}

async fn connect(dir: &TempDir, port: u16, user: &str, key_path: &str) -> TestResult<SshCore> {
    let host = "127.0.0.1".to_string();
    let known_hosts =
        Arc::new(KnownHostsStore::open(dir.path().join("known_hosts")).ctx("known_hosts")?);
    let probed = SshCore::probe_host_key(&host, port, PROBE)
        .await
        .ctx("probe host key")?;
    known_hosts
        .pin_host_key(&host, port, &probed.key_type, &probed.fingerprint_sha256)
        .ctx("pin host key")?;
    let key_pem = std::fs::read_to_string(key_path).ctx("read ephemeral test key")?;
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"p2-04-port-test-master-key",
    ));
    key_store
        .import_and_store("p2-04", &key_pem, None)
        .ctx("import key")?;
    let cfg = SshConnectConfig::new(
        host,
        port,
        user.to_string(),
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-04".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = SshCore::new(cfg);
    core.connect().await.ctx("connect to throwaway sshd")?;
    Ok(core)
}

async fn bring_up(
    dir: &TempDir,
    container: &str,
    user: &str,
    key_path: &str,
    sshd_port: u16,
) -> TestResult<(JoinHandle<()>, SshCore, u16)> {
    start_sshd(container, sshd_port).await?;
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .ctx("bind relay")?;
    let relay_port = listener.local_addr().ctx("relay addr")?.port();
    let c = container.to_string();
    let relay = tokio::spawn(async move {
        let mut conns = JoinSet::new();
        while let Ok((sock, _)) = listener.accept().await {
            conns.spawn(relay_one(c.clone(), sshd_port, sock));
        }
    });
    match connect(dir, relay_port, user, key_path).await {
        Ok(core) => Ok((relay, core, relay_port)),
        Err(e) => {
            relay.abort();
            Err(e)
        }
    }
}

/// A live SSH session over a forwarding-enabled throwaway sshd inside the Docker container.
pub struct Live {
    pub core: Arc<SshCore>,
    container: String,
    sshd_port: u16,
    relay: JoinHandle<()>,
    /// Device-side loopback port of the stdio relay: point a `hosts.toml` entry at `127.0.0.1:<relay_port>`.
    pub relay_port: u16,
}

impl Live {
    /// `Ok(None)` (skip) when the harness env is absent and not REQUIRED.
    pub async fn start(dir: &TempDir) -> TestResult<Option<Self>> {
        if std::env::var("ANDROIDCODE_TEST_SSH_PORT").is_err() {
            if std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_ok() {
                return Err(
                    "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
                        .into(),
                );
            }
            return Ok(None);
        }
        let container = std::env::var("ANDROIDCODE_TEST_SSH_CONTAINER")
            .unwrap_or_else(|_| "ac-test-sshd".into());
        let user =
            std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| SSH_USER_DEFAULT.into());
        let key_path = std::env::var("ANDROIDCODE_TEST_SSH_KEY").ctx("ANDROIDCODE_TEST_SSH_KEY")?;
        let sshd_port = 52000 + (nanos() % 3000) as u16;
        match bring_up(dir, &container, &user, &key_path, sshd_port).await {
            Ok((relay, core, relay_port)) => Ok(Some(Self {
                core: Arc::new(core),
                container,
                sshd_port,
                relay,
                relay_port,
            })),
            Err(e) => {
                stop_sshd(&container, sshd_port).await;
                Err(e)
            }
        }
    }

    /// Stops the relay and the throwaway sshd (PID file located by port) and removes its files.
    pub async fn teardown(self) {
        self.core.disconnect().await;
        self.relay.abort();
        stop_sshd(&self.container, self.sshd_port).await;
    }
}
