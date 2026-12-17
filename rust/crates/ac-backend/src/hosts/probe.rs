//! TOFU host-key check and the single-command capability probe (Design Doc C.8).
//!
//! The probe runs exactly ONE POSIX `sh -c '...'` command through [`SshCore::exec`] (busybox safe:
//! only `uname`, `command -v`, `getconf`, `df`, `awk`, `nproc`/`grep`) and maps its output to
//! [`Capabilities`]. Nothing here ever bypasses a `HostKeyMismatch` (Invariant I-8).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::hosts::config::{build_connect_config, HostsFile};
use crate::ssh::{EncryptedSshKeyStore, KnownHostsStore, SshCore};
use crate::{BackendError, BackendErrorCode, Capabilities};

/// Tools looked up by the probe (`command -v`).
const PROBE_TOOLS: &str = "git node npm python3 docker tmux nvidia-smi apt-get";

/// Script body. MUST NOT contain a single quote: it is wrapped in `sh -c '...'` verbatim.
const PROBE_SCRIPT: &str = concat!(
    "echo \"os=$(uname -s 2>/dev/null) arch=$(uname -m 2>/dev/null)\"; ",
    "for t in git node npm python3 docker tmux nvidia-smi apt-get; do ",
    "p=$(command -v \"$t\" 2>/dev/null) && echo \"tool=$t path=$p\"; done; ",
    "g=$(getconf GNU_LIBC_VERSION 2>/dev/null); echo \"glibc=$g\"; ",
    "if command -v docker >/dev/null 2>&1; then ",
    "d=$(docker version --format \"{{.Server.Version}}\" 2>/dev/null </dev/null); ",
    "echo \"docker_ok=$d\"; fi; ",
    "k=$(df -Pk \"$HOME\" 2>/dev/null | awk \"NR==2{print \\$4}\"); echo \"disk_free_kb=$k\"; ",
    "c=$(nproc 2>/dev/null || grep -c ^processor /proc/cpuinfo 2>/dev/null); echo \"cpus=$c\"; ",
    "echo probe_done=1"
);

/// The single shell command sent over SSH.
pub fn probe_command() -> String {
    debug_assert!(PROBE_TOOLS.split(' ').count() == 8);
    format!("sh -c '{PROBE_SCRIPT}'")
}

/// Parsed probe output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeReport {
    /// `true` only when the `probe_done=1` sentinel was seen (output not truncated).
    pub complete: bool,
    pub os: String,
    pub arch: String,
    pub tools: BTreeMap<String, String>,
    pub glibc_version: Option<String>,
    pub docker_server_version: Option<String>,
    pub disk_free_kb: Option<u64>,
    pub cpus: Option<u32>,
    pub hints: Vec<String>,
}

impl ProbeReport {
    fn has(&self, tool: &str) -> bool {
        self.tools.contains_key(tool)
    }

    /// Capability set of the remote host (a remote SSH host always runs natively).
    pub fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities::NATIVE_SPEED;
        if self.has("node") {
            caps |= Capabilities::NODE;
        }
        if self.has("python3") {
            caps |= Capabilities::PYTHON;
        }
        if self.glibc_version.is_some() {
            caps |= Capabilities::GLIBC;
        }
        if self.has("apt-get") {
            caps |= Capabilities::APT;
        }
        if self.has("docker") && self.docker_server_version.is_some() {
            caps |= Capabilities::DOCKER;
        }
        if self.has("nvidia-smi") {
            caps |= Capabilities::GPU;
        }
        if self.has("tmux") {
            caps |= Capabilities::PERSISTENT_PTY;
        }
        caps
    }
}

/// Parses [`probe_command`] stdout. Unknown lines are ignored (login banners, MOTD noise).
pub fn parse_probe_output(out: &str) -> ProbeReport {
    let mut r = ProbeReport::default();
    for line in out.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("os=") {
            let (os, arch) = rest.split_once(" arch=").unwrap_or((rest, ""));
            r.os = os.trim().to_string();
            r.arch = arch.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("tool=") {
            if let Some((name, path)) = rest.split_once(" path=") {
                let (name, path) = (name.trim(), path.trim());
                if !name.is_empty() && !path.is_empty() {
                    r.tools.insert(name.to_string(), path.to_string());
                }
            }
        } else if let Some(v) = line.strip_prefix("glibc=") {
            if let Some(ver) = v.trim().strip_prefix("glibc") {
                let ver = ver.trim();
                if !ver.is_empty() {
                    r.glibc_version = Some(ver.to_string());
                }
            }
        } else if let Some(v) = line.strip_prefix("docker_ok=") {
            let v = v.trim();
            if !v.is_empty() {
                r.docker_server_version = Some(v.to_string());
            }
        } else if let Some(v) = line.strip_prefix("disk_free_kb=") {
            r.disk_free_kb = v.trim().parse().ok();
        } else if let Some(v) = line.strip_prefix("cpus=") {
            r.cpus = v.trim().parse().ok();
        } else if line == "probe_done=1" {
            r.complete = true;
        }
    }
    r.hints = hints_for(&r);
    r
}

fn hints_for(r: &ProbeReport) -> Vec<String> {
    let mut hints = Vec::new();
    if !r.complete {
        return hints;
    }
    if !r.has("tmux") {
        hints.push(
            "tmux not found: install tmux to keep terminal sessions alive across reconnects".into(),
        );
    }
    if r.has("docker") && r.docker_server_version.is_none() {
        hints.push("docker CLI found but the daemon is unreachable for this user".into());
    }
    if r.os == "Linux" && r.glibc_version.is_none() {
        hints.push(
            "no glibc detected (musl/busybox host): prebuilt glibc binaries may not run".into(),
        );
    }
    hints
}

/// Where a presented host key stands against `known_hosts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKeyState {
    /// Not pinned yet: the UI must show the fingerprint and ask the user (TOFU).
    Unknown,
    Matched,
    /// Pinned key differs: hard block, there is no override path (I-8).
    Mismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostKeyCheck {
    pub host: String,
    pub port: u16,
    pub state: HostKeyState,
    pub key_type: String,
    pub fingerprint_sha256: String,
    /// Pinned fingerprint when `state == Mismatch`.
    pub expected_fingerprint: Option<String>,
}

/// Fetches the server host key WITHOUT authenticating or pinning, and compares it to `known_hosts`.
pub async fn check_host_key(
    known_hosts: &KnownHostsStore,
    host: &str,
    port: u16,
    timeout: Duration,
) -> Result<HostKeyCheck, BackendError> {
    let probed = SshCore::probe_host_key(host, port, timeout).await?;
    let (state, expected_fingerprint) = match known_hosts.get(host, port) {
        None => (HostKeyState::Unknown, None),
        Some(e) if e.fingerprint_sha256 == probed.fingerprint_sha256 => {
            (HostKeyState::Matched, None)
        }
        Some(e) => (HostKeyState::Mismatch, Some(e.fingerprint_sha256)),
    };
    Ok(HostKeyCheck {
        host: probed.host,
        port: probed.port,
        state,
        key_type: probed.key_type,
        fingerprint_sha256: probed.fingerprint_sha256,
        expected_fingerprint,
    })
}

/// Result of "Test connection" in Settings -> Hosts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostTestReport {
    pub host_id: String,
    pub latency_ms: u64,
    pub probe: ProbeReport,
    /// Names of the set [`Capabilities`] bits (e.g. `NODE`, `PERSISTENT_PTY`).
    pub capabilities: Vec<String>,
}

async fn run_probe(core: &SshCore, timeout: Duration) -> Result<ProbeReport, BackendError> {
    core.connect().await?;
    let out = core
        .exec(
            &probe_command(),
            &BTreeMap::new(),
            timeout,
            CancellationToken::new(),
        )
        .await?;
    if out.timed_out {
        return Err(BackendError::coded(
            BackendErrorCode::Unreachable,
            format!("capability probe timed out after {}s", timeout.as_secs()),
        ));
    }
    if out.exit_code != 0 {
        let tail: String = out.stderr.trim().chars().take(200).collect();
        return Err(BackendError::Exec(format!(
            "capability probe exited with {}: {tail}",
            out.exit_code
        )));
    }
    let report = parse_probe_output(&out.stdout);
    if !report.complete {
        return Err(BackendError::Exec(
            "capability probe output was incomplete".into(),
        ));
    }
    Ok(report)
}

/// Connects with the Strict host-key policy (unknown -> `SetupRequired`, changed ->
/// `HostKeyMismatch`), runs the single probe command and reports the capabilities.
pub async fn test_host_connection(
    file: &HostsFile,
    id: &str,
    key_store: Arc<EncryptedSshKeyStore>,
    known_hosts: Arc<KnownHostsStore>,
    timeout: Duration,
) -> Result<HostTestReport, BackendError> {
    let core = SshCore::new(build_connect_config(file, id, key_store, known_hosts)?);
    let started = Instant::now();
    let result = run_probe(&core, timeout).await;
    core.disconnect().await;
    let probe = result?;
    let capabilities = probe
        .capabilities()
        .iter_names()
        .map(|(name, _)| name.to_string())
        .collect();
    Ok(HostTestReport {
        host_id: id.to_string(),
        latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        probe,
        capabilities,
    })
}
