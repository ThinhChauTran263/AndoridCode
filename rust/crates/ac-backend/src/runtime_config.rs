//! Workspace runtime configuration (`.androidcode/runtime.toml`) and confirmed escalation
//! compatibility memory (`.androidcode/compat.json`) matching Design Doc §0.5 & §2.4.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::local_pack::is_safe_extra_env_key;
use crate::{BackendError, BackendKind, FsError, WorkspaceFs, WsPath};

pub const RUNTIME_TOML_PATH: &str = ".androidcode/runtime.toml";
pub const COMPAT_JSON_PATH: &str = ".androidcode/compat.json";

/// Workspace sync mode for backends without `Capabilities::LOCAL_FS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SyncMode {
    #[default]
    RemoteFirst,
    LocalFirst,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeLimitsConfig {
    #[serde(default = "default_max_parallel_jobs")]
    pub max_parallel_jobs: u32,
    #[serde(default = "default_node_heap_mb")]
    pub node_heap_mb: u32,
    #[serde(default = "default_command_timeout_s")]
    pub command_timeout_s: u64,
}

fn default_max_parallel_jobs() -> u32 {
    2
}
fn default_node_heap_mb() -> u32 {
    1024
}
fn default_command_timeout_s() -> u64 {
    900
}

impl Default for RuntimeLimitsConfig {
    fn default() -> Self {
        Self {
            max_parallel_jobs: default_max_parallel_jobs(),
            node_heap_mb: default_node_heap_mb(),
            command_timeout_s: default_command_timeout_s(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimePreviewConfig {
    #[serde(default = "default_auto_open_ports")]
    pub auto_open_ports: bool,
    #[serde(default)]
    pub ignore_ports: Vec<u16>,
    #[serde(default)]
    pub block_network: bool,
}

fn default_auto_open_ports() -> bool {
    true
}

impl Default for RuntimePreviewConfig {
    fn default() -> Self {
        Self {
            auto_open_ports: true,
            ignore_ports: vec![9229],
            block_network: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSection {
    #[serde(default = "default_backend_auto")]
    pub backend: String,
    #[serde(default)]
    pub sync_mode: SyncMode,
    #[serde(default)]
    pub limits: RuntimeLimitsConfig,
    #[serde(default)]
    pub preview: RuntimePreviewConfig,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

fn default_backend_auto() -> String {
    "auto".to_string()
}

impl Default for RuntimeSection {
    fn default() -> Self {
        Self {
            backend: default_backend_auto(),
            sync_mode: SyncMode::default(),
            limits: RuntimeLimitsConfig::default(),
            preview: RuntimePreviewConfig::default(),
            env: BTreeMap::new(),
        }
    }
}

/// Top-level `.androidcode/runtime.toml` document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeConfig {
    #[serde(default)]
    pub runtime: RuntimeSection,
}

impl RuntimeConfig {
    /// Loads `.androidcode/runtime.toml` via `fs`, returning default `backend = "auto"` when absent.
    pub async fn load(fs: &dyn WorkspaceFs) -> Result<Self, BackendError> {
        let path = WsPath::parse(RUNTIME_TOML_PATH)?;
        match fs.read(&path).await {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                toml::from_str::<Self>(&text).map_err(|e| {
                    BackendError::Exec(format!("invalid .androidcode/runtime.toml: {e}"))
                })
            }
            Err(FsError::NotFound(_)) => Ok(Self::default()),
            Err(e) => Err(BackendError::Fs(e)),
        }
    }

    pub async fn save(&self, fs: &dyn WorkspaceFs) -> Result<(), BackendError> {
        let path = WsPath::parse(RUNTIME_TOML_PATH)?;
        let serialized = toml::to_string_pretty(self)
            .map_err(|e| BackendError::Exec(format!("failed to serialize runtime.toml: {e}")))?;
        fs.write_atomic(&path, serialized.as_bytes()).await?;
        Ok(())
    }

    /// Parses the `[runtime].backend` string into an explicit [`BackendKind`] override (`None` for `"auto"`).
    pub fn explicit_backend(&self) -> Option<Result<BackendKind, String>> {
        let raw = self.runtime.backend.trim();
        if raw.is_empty() || raw.eq_ignore_ascii_case("auto") {
            return None;
        }
        let lower = raw.to_ascii_lowercase();
        if lower.starts_with("ssh:") {
            return Some(Ok(BackendKind::RemoteSsh));
        }
        if lower.starts_with("cloud:") {
            return Some(Ok(BackendKind::CloudSandbox));
        }
        #[allow(deprecated)]
        let parsed = match lower.as_str() {
            "instant" | "t0" => Ok(BackendKind::Instant),
            "local-pack" | "local_pack" | "t1" => Ok(BackendKind::LocalPack),
            "termux" | "external-termux" | "external_termux" => Ok(BackendKind::ExternalTermux),
            "proot" | "proot-linux" | "proot_linux" | "t2a" => Ok(BackendKind::ProotLinux),
            "avf" | "avf-linux" | "avf_linux" | "t2b" => Ok(BackendKind::AvfLinux),
            "remote-ssh" | "remote_ssh" | "ssh" => Ok(BackendKind::RemoteSsh),
            "cloud" | "cloud-sandbox" | "cloud_sandbox" => Ok(BackendKind::CloudSandbox),
            "local_kiri" | "local-kiri" | "kiri" => Ok(BackendKind::LocalKiri),
            _ => Err(format!("unknown runtime backend override '{raw}'")),
        };
        Some(parsed)
    }

    /// Builds process-limit and safe non-secret environment variables derived from `runtime.toml`.
    /// Secret-looking keys in `[runtime.env]` are strictly scrubbed (Invariant I-4).
    pub fn build_limit_env(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        let jobs = self.runtime.limits.max_parallel_jobs.max(1);
        let heap = self.runtime.limits.node_heap_mb.max(128);
        env.insert("CARGO_BUILD_JOBS".into(), jobs.to_string());
        env.insert("MAKEFLAGS".into(), format!("-j{jobs}"));
        env.insert("GOFLAGS".into(), format!("-p={jobs}"));
        env.insert(
            "NODE_OPTIONS".into(),
            format!("--max-old-space-size={heap}"),
        );

        for (k, v) in &self.runtime.env {
            if is_safe_extra_env_key(k) {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }
}

/// Confirmed backend escalation entry saved in `.androidcode/compat.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatEscalation {
    pub cwd_prefix: String,
    pub backend: BackendKind,
    pub reason_signature: String,
}

/// Per-workspace compatibility overrides (`.androidcode/compat.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatStore {
    #[serde(default = "default_compat_version")]
    pub version: u32,
    #[serde(default)]
    pub escalations: Vec<CompatEscalation>,
    #[serde(default)]
    pub proot_no_seccomp_models: Vec<String>,
}

fn default_compat_version() -> u32 {
    1
}

impl CompatStore {
    pub async fn load(fs: &dyn WorkspaceFs) -> Self {
        let Ok(path) = WsPath::parse(COMPAT_JSON_PATH) else {
            return Self::default();
        };
        match fs.read(&path).await {
            Ok(bytes) => serde_json::from_slice::<Self>(&bytes).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub async fn save(&self, fs: &dyn WorkspaceFs) -> Result<(), BackendError> {
        let path = WsPath::parse(COMPAT_JSON_PATH)?;
        let bytes = serde_json::to_vec_pretty(self)
            .map_err(|e| BackendError::Exec(format!("failed to serialize compat.json: {e}")))?;
        fs.write_atomic(&path, &bytes).await?;
        Ok(())
    }

    pub fn record_escalation(
        &mut self,
        cwd_prefix: impl Into<String>,
        backend: BackendKind,
        reason_signature: impl Into<String>,
    ) {
        let prefix = cwd_prefix.into().trim_matches('/').to_string();
        let reason = reason_signature.into();
        if let Some(existing) = self.escalations.iter_mut().find(|e| e.cwd_prefix == prefix) {
            existing.backend = backend;
            existing.reason_signature = reason;
        } else {
            self.escalations.push(CompatEscalation {
                cwd_prefix: prefix,
                backend,
                reason_signature: reason,
            });
        }
    }

    pub fn preferred_override_for_cwd(&self, cwd: &WsPath) -> Option<BackendKind> {
        let target = cwd.as_str();
        let mut best: Option<(isize, BackendKind)> = None;
        for esc in &self.escalations {
            let matches = if esc.cwd_prefix.is_empty() {
                true
            } else {
                target == esc.cwd_prefix
                    || target
                        .strip_prefix(&esc.cwd_prefix)
                        .map(|rest| rest.starts_with('/'))
                        .unwrap_or(false)
            };
            if matches {
                let len = esc.cwd_prefix.len() as isize;
                if best.map(|(b_len, _)| len > b_len).unwrap_or(true) {
                    best = Some((len, esc.backend));
                }
            }
        }
        best.map(|(_, k)| k)
    }
}

/// Known Tầng 1 Bionic/android-arm64 stderr signatures triggering confirmed escalation to Tầng 2A Debian
/// (Design Doc §2.4).
pub const T1_ESCALATION_SIGNATURES: &[&str] = &[
    "Illegal instruction",
    "Cannot find module '@rollup/rollup-android-arm64'",
    "No prebuilt binaries found",
    "cannot locate symbol",
    "/lib/ld-linux-aarch64.so.1",
    "gyp ERR!",
];

/// Returns the first matched escalation error signature found in `stderr`, if any.
pub fn detect_t1_escalation_signature(stderr: &str) -> Option<&'static str> {
    T1_ESCALATION_SIGNATURES
        .iter()
        .copied()
        .find(|sig| stderr.contains(sig))
}
