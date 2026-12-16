//! Runtime backend discovery (`probe_backends`), `kiri` CLI detection, and dynamic per-workspace
//! routing (`BackendRouter` + `WorkspaceRoutedBackend`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::{
    AndroidRuntimePaths, AvfLinuxBackend, BackendError, BackendKind, Capabilities, CommandOutput,
    CommandSpec, ExecutionBackend, ExternalTermuxBackend, FileSlice, InstantBackend,
    KiriContainerConfig, LineRange, LocalEndpoint, LocalKiriBackend, LocalPackBackend,
    ProcessHandle, ProgressSink, RemoteSshBackend, RuntimeBackendStatus, SpawnRequest,
    UnavailableBackend, WorkspaceFs, WorkspaceRef,
};

/// Structured diagnostic status for an execution backend returned by `probe_backends()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendStatus {
    pub kind: BackendKind,
    pub available: bool,
    pub version_or_detail: String,
    pub kiri_supported: bool,
    pub recommended_action: String,
}

/// Configuration inputs for `probe_backends()`.
#[derive(Debug, Clone)]
pub struct BackendProbeConfig {
    pub paths: AndroidRuntimePaths,
    pub kiri_binary: Option<String>,
    pub avf_host: String,
    pub avf_port: u16,
    pub avf_probe_timeout: Duration,
    pub external_termux_prefix: Option<PathBuf>,
    pub remote_ssh: Option<RemoteSshBackend>,
}

impl BackendProbeConfig {
    pub fn from_paths(paths: AndroidRuntimePaths) -> Self {
        let kiri_binary = std::env::var("ANDROIDCODE_KIRI_BIN")
            .ok()
            .filter(|v| !v.trim().is_empty());
        let avf_host = std::env::var("ANDROIDCODE_AVF_SSH_HOST")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "127.0.0.1".to_string());
        let avf_port = std::env::var("ANDROIDCODE_AVF_SSH_PORT")
            .ok()
            .and_then(|v| v.trim().parse::<u16>().ok())
            .unwrap_or(2222);
        let external_termux_prefix = std::env::var("ANDROIDCODE_EXTERNAL_TERMUX_PREFIX")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from);
        let remote_ssh = env_remote_ssh_config();

        Self {
            paths,
            kiri_binary,
            avf_host,
            avf_port,
            avf_probe_timeout: Duration::from_millis(150),
            external_termux_prefix,
            remote_ssh,
        }
    }
}

fn env_remote_ssh_config() -> Option<RemoteSshBackend> {
    let host = std::env::var("ANDROIDCODE_SSH_HOST")
        .ok()
        .filter(|v| !v.trim().is_empty())?;
    let user = std::env::var("ANDROIDCODE_SSH_USER")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "dev".to_string());
    let port = std::env::var("ANDROIDCODE_SSH_PORT")
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .unwrap_or(22);
    let remote_workspace_root = std::env::var("ANDROIDCODE_SSH_WORKSPACE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "/workspace".to_string());
    let identity_file = std::env::var("ANDROIDCODE_SSH_IDENTITY")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from);
    let kiri_enabled = std::env::var("ANDROIDCODE_SSH_KIRI_ENABLED")
        .ok()
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false);

    Some(RemoteSshBackend {
        host,
        port,
        user,
        identity_file,
        remote_workspace_root,
        kiri: KiriContainerConfig {
            enabled: kiri_enabled,
            ..KiriContainerConfig::default()
        },
    })
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && (meta.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

fn find_binary_in_path_list(binary_name: &str, path_var: &std::ffi::OsStr) -> Option<PathBuf> {
    let trimmed = binary_name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.components().count() > 1 || direct.is_absolute() {
        if is_executable_file(direct) {
            return Some(direct.to_path_buf());
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let with_ext = direct.with_extension(ext);
                if is_executable_file(&with_ext) {
                    return Some(with_ext);
                }
            }
        }
        return None;
    }

    for dir in std::env::split_paths(path_var) {
        let candidate = dir.join(trimmed);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let pathext =
                std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string());
            for ext in pathext.split(';').filter(|s| !s.is_empty()) {
                let ext_clean = ext.trim().trim_start_matches('.');
                let mut file_name = trimmed.to_string();
                file_name.push('.');
                file_name.push_str(ext_clean);
                let with_ext = dir.join(&file_name);
                if is_executable_file(&with_ext) {
                    return Some(with_ext);
                }
            }
        }
    }
    None
}

/// Detects a real `kiri` executable from an optional configured path or current `PATH`.
pub fn detect_kiri_binary(configured: Option<&str>) -> Option<PathBuf> {
    let candidate = configured
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("kiri");
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    find_binary_in_path_list(candidate, &path_var)
}

/// Detects `ssh` client executable in `PATH`.
fn detect_ssh_binary() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    find_binary_in_path_list("ssh", &path_var)
}

async fn probe_binary_version(binary: &Path) -> Option<String> {
    let mut cmd = Command::new(binary);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let child = cmd.spawn().ok()?;
    let out = tokio::time::timeout(Duration::from_millis(600), child.wait_with_output())
        .await
        .ok()?
        .ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    stdout
        .lines()
        .chain(stderr.lines())
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(120).collect())
}

async fn probe_tcp_reachable(host: &str, port: u16, timeout: Duration) -> bool {
    let addr = format!("{host}:{port}");
    matches!(
        tokio::time::timeout(timeout, TcpStream::connect(addr)).await,
        Ok(Ok(_))
    )
}

/// Probes all supported execution backends (`LocalPack`, `LocalKiri`, `AvfLinux`, `ExternalTermux`,
/// `RemoteSsh`) using SELinux-safe filesystem & loopback TCP connect checks.
pub async fn probe_backends(cfg: &BackendProbeConfig) -> Vec<BackendStatus> {
    let kiri_bin = detect_kiri_binary(cfg.kiri_binary.as_deref());
    let kiri_version = match kiri_bin.as_deref() {
        Some(path) => probe_binary_version(path).await,
        None => None,
    };

    // 1. LocalPack availability
    let prefix_bin = cfg.paths.prefix_dir().join("bin");
    let prefix_bin_ready = prefix_bin.is_dir();
    let local_tool_count = std::fs::read_dir(&prefix_bin)
        .map(|it| it.flatten().count())
        .unwrap_or(0);
    let local_pack_available = prefix_bin_ready || cfg.paths.files_dir.is_dir();
    let local_pack_status = BackendStatus {
        kind: BackendKind::LocalPack,
        available: local_pack_available,
        version_or_detail: if prefix_bin_ready {
            format!(
                "Local prefix ready at {} ({local_tool_count} tools)",
                cfg.paths.prefix_dir().display()
            )
        } else {
            format!(
                "App runtime directory ready at {} (no runtime packs extracted yet)",
                cfg.paths.files_dir.display()
            )
        },
        kiri_supported: kiri_bin.is_some(),
        recommended_action: if local_tool_count > 0 {
            "Ready for immediate local execution".to_string()
        } else {
            "Install base/node/python runtime packs for full local CLI toolchain".to_string()
        },
    };

    // 2. LocalKiri availability — ALWAYS Unavailable per Invariant I-10 (kiri cannot run on unrooted Android)
    let _ = (&kiri_bin, &kiri_version);
    #[allow(deprecated)]
    let local_kiri_status = BackendStatus {
        kind: BackendKind::LocalKiri,
        available: false,
        version_or_detail:
            "Deprecated: kiri requires Linux namespaces/cgroups/pivot_root unavailable on unrooted Android"
                .to_string(),
        kiri_supported: false,
        recommended_action:
            "Use ContainerRuntime::Kiri on AVF Linux VM or a Remote Linux SSH host instead"
                .to_string(),
    };

    // 3. AVF Linux Debian VM availability (loopback TCP probe on configured host:port, default 127.0.0.1:2222)
    let avf_reachable =
        probe_tcp_reachable(&cfg.avf_host, cfg.avf_port, cfg.avf_probe_timeout).await;
    let ssh_present = detect_ssh_binary().is_some();
    let avf_status = BackendStatus {
        kind: BackendKind::AvfLinux,
        available: avf_reachable,
        version_or_detail: if avf_reachable {
            format!(
                "AVF Linux VM reachable at {}:{}{}",
                cfg.avf_host,
                cfg.avf_port,
                if ssh_present {
                    ""
                } else {
                    " (ssh client not on PATH)"
                }
            )
        } else {
            format!(
                "AVF Linux VM not reachable at {}:{}",
                cfg.avf_host, cfg.avf_port
            )
        },
        kiri_supported: true,
        recommended_action: if avf_reachable {
            "Ready for AVF Debian VM execution (enable Kiri for container isolation)".to_string()
        } else {
            "Start Android 15/16 Linux Terminal (AVF) VM and enable SSH on 127.0.0.1:2222"
                .to_string()
        },
    };

    // 4. External Termux prefix availability (strictly dynamic/configured path)
    let termux_status = match cfg.external_termux_prefix.as_deref() {
        Some(prefix) if prefix.join("bin").is_dir() => BackendStatus {
            kind: BackendKind::ExternalTermux,
            available: true,
            version_or_detail: format!("External Termux prefix accessible at {}", prefix.display()),
            kiri_supported: false,
            recommended_action: "Ready for External Termux execution".to_string(),
        },
        Some(prefix) => BackendStatus {
            kind: BackendKind::ExternalTermux,
            available: false,
            version_or_detail: format!(
                "Configured External Termux prefix missing bin/ at {}",
                prefix.display()
            ),
            kiri_supported: false,
            recommended_action:
                "Verify External Termux prefix path or switch workspace to Local Pack".to_string(),
        },
        None => BackendStatus {
            kind: BackendKind::ExternalTermux,
            available: false,
            version_or_detail: "External Termux prefix not configured".to_string(),
            kiri_supported: false,
            recommended_action:
                "Configure External Termux prefix path in Runtime settings or use Local Pack"
                    .to_string(),
        },
    };

    // 5. Remote SSH availability
    let remote_ssh_status = match cfg.remote_ssh.as_ref() {
        Some(ssh) => {
            let reachable = probe_tcp_reachable(&ssh.host, ssh.port, cfg.avf_probe_timeout).await;
            BackendStatus {
                kind: BackendKind::RemoteSsh,
                available: reachable && ssh_present,
                version_or_detail: format!(
                    "{}@{}:{} ({}, kiri={})",
                    ssh.user,
                    ssh.host,
                    ssh.port,
                    if reachable {
                        "reachable"
                    } else {
                        "unreachable"
                    },
                    if ssh.kiri.enabled { "on" } else { "off" }
                ),
                kiri_supported: true,
                recommended_action: if reachable && ssh_present {
                    "Ready for Remote SSH execution".to_string()
                } else if !ssh_present {
                    "Install OpenSSH client in runtime pack to use Remote SSH".to_string()
                } else {
                    format!(
                        "Verify network/VPN connectivity to {}:{}",
                        ssh.host, ssh.port
                    )
                },
            }
        }
        None => BackendStatus {
            kind: BackendKind::RemoteSsh,
            available: false,
            version_or_detail: format!(
                "Remote SSH host not configured (ssh client: {})",
                if ssh_present { "available" } else { "missing" }
            ),
            kiri_supported: true,
            recommended_action:
                "Configure remote SSH host, user, and identity key in Runtime settings".to_string(),
        },
    };

    vec![
        local_pack_status,
        local_kiri_status,
        avf_status,
        termux_status,
        remote_ssh_status,
    ]
}

/// Initialization bundle for `BackendRouter`.
#[derive(Debug, Clone)]
pub struct BackendRouterConfig {
    pub paths: AndroidRuntimePaths,
    pub local_kiri: Option<LocalKiriBackend>,
    pub external_termux: Option<ExternalTermuxBackend>,
    pub avf_linux: AvfLinuxBackend,
    pub remote_ssh: Option<RemoteSshBackend>,
    pub prefer_local_kiri_for_avf: bool,
    pub use_local_kiri_for_local_pack: bool,
}

impl BackendRouterConfig {
    pub fn from_paths(paths: AndroidRuntimePaths) -> Self {
        let probe_defaults = BackendProbeConfig::from_paths(paths.clone());
        let kiri_enabled_env = std::env::var("ANDROIDCODE_KIRI_ENABLED")
            .ok()
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        let kiri_image_env = std::env::var("ANDROIDCODE_KIRI_IMAGE")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| KiriContainerConfig::default().image);

        let local_kiri = probe_defaults.kiri_binary.clone().map(|bin| {
            LocalKiriBackend::new(KiriContainerConfig {
                enabled: kiri_enabled_env,
                binary_path: bin,
                image: kiri_image_env.clone(),
                ..KiriContainerConfig::default()
            })
        });

        let external_termux = probe_defaults.external_termux_prefix.clone().map(|prefix| {
            let home = prefix
                .parent()
                .map(|p| p.join("home"))
                .unwrap_or_else(|| paths.home_dir());
            ExternalTermuxBackend::new(prefix, home)
        });

        let avf_linux = AvfLinuxBackend {
            vm_ssh_host: probe_defaults.avf_host,
            vm_ssh_port: probe_defaults.avf_port,
            vm_user: std::env::var("ANDROIDCODE_AVF_SSH_USER")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "droid".to_string()),
            kiri: KiriContainerConfig {
                enabled: kiri_enabled_env,
                binary_path: probe_defaults
                    .kiri_binary
                    .unwrap_or_else(|| "kiri".to_string()),
                image: kiri_image_env,
                ..KiriContainerConfig::default()
            },
        };

        Self {
            paths,
            local_kiri,
            external_termux,
            avf_linux,
            remote_ssh: probe_defaults.remote_ssh,
            prefer_local_kiri_for_avf: false,
            use_local_kiri_for_local_pack: false,
        }
    }
}

/// Routes workspace execution dynamically across `Instant`, `LocalPack`, `ExternalTermux`,
/// `ProotLinux`, `AvfLinux`, `RemoteSsh`, and `CloudSandbox` backends (`LocalKiri` is deprecated
/// and never selected per Invariant I-10).
pub struct BackendRouter {
    instant: Arc<InstantBackend>,
    local_pack: Arc<LocalPackBackend>,
    local_kiri: RwLock<Option<Arc<LocalKiriBackend>>>,
    external_termux: RwLock<Option<Arc<ExternalTermuxBackend>>>,
    avf_linux: RwLock<Arc<AvfLinuxBackend>>,
    remote_ssh: RwLock<Option<Arc<RemoteSshBackend>>>,
    prefer_local_kiri_for_avf: AtomicBool,
    use_local_kiri_for_local_pack: AtomicBool,
}

impl BackendRouter {
    pub fn new(paths: AndroidRuntimePaths) -> Self {
        Self::from_config(BackendRouterConfig::from_paths(paths))
    }

    pub fn from_local_pack(local_pack: Arc<LocalPackBackend>) -> Self {
        let cfg = BackendRouterConfig::from_paths(local_pack.paths().clone());
        Self::with_local_pack_and_config(local_pack, cfg)
    }

    pub fn from_config(cfg: BackendRouterConfig) -> Self {
        let local_pack = Arc::new(LocalPackBackend::new(cfg.paths.clone()));
        Self::with_local_pack_and_config(local_pack, cfg)
    }

    fn with_local_pack_and_config(
        local_pack: Arc<LocalPackBackend>,
        cfg: BackendRouterConfig,
    ) -> Self {
        let instant = Arc::new(InstantBackend::new(cfg.paths.clone()));
        Self {
            instant,
            local_pack,
            local_kiri: RwLock::new(cfg.local_kiri.map(Arc::new)),
            external_termux: RwLock::new(cfg.external_termux.map(Arc::new)),
            avf_linux: RwLock::new(Arc::new(cfg.avf_linux)),
            remote_ssh: RwLock::new(cfg.remote_ssh.map(Arc::new)),
            prefer_local_kiri_for_avf: AtomicBool::new(cfg.prefer_local_kiri_for_avf),
            use_local_kiri_for_local_pack: AtomicBool::new(cfg.use_local_kiri_for_local_pack),
        }
    }

    pub fn instant(&self) -> Arc<InstantBackend> {
        Arc::clone(&self.instant)
    }

    pub fn local_pack(&self) -> Arc<LocalPackBackend> {
        Arc::clone(&self.local_pack)
    }

    pub fn set_local_kiri(&self, backend: Option<LocalKiriBackend>) {
        if let Ok(mut guard) = self.local_kiri.write() {
            *guard = backend.map(Arc::new);
        }
    }

    pub fn local_kiri_config(&self) -> Option<KiriContainerConfig> {
        self.local_kiri
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|lk| lk.kiri.clone()))
    }

    pub fn set_prefer_local_kiri_for_avf(&self, enabled: bool) {
        self.prefer_local_kiri_for_avf
            .store(enabled, Ordering::Relaxed);
    }

    pub fn set_use_local_kiri_for_local_pack(&self, enabled: bool) {
        self.use_local_kiri_for_local_pack
            .store(enabled, Ordering::Relaxed);
    }

    pub fn set_external_termux(&self, backend: Option<ExternalTermuxBackend>) {
        if let Ok(mut guard) = self.external_termux.write() {
            *guard = backend.map(Arc::new);
        }
    }

    pub fn set_avf_linux(&self, backend: AvfLinuxBackend) {
        if let Ok(mut guard) = self.avf_linux.write() {
            *guard = Arc::new(backend);
        }
    }

    pub fn set_remote_ssh(&self, backend: Option<RemoteSshBackend>) {
        if let Ok(mut guard) = self.remote_ssh.write() {
            *guard = backend.map(Arc::new);
        }
    }

    /// Resolves the concrete `ExecutionBackend` for `kind`. Never silently falls back to `LocalPack`
    /// when a distinct backend is requested but unavailable, and NEVER selects deprecated `LocalKiri` (I-10).
    #[allow(deprecated)]
    pub fn resolve(&self, kind: BackendKind) -> Result<Arc<dyn ExecutionBackend>, BackendError> {
        match kind {
            BackendKind::Instant => Ok(Arc::clone(&self.instant) as Arc<dyn ExecutionBackend>),
            BackendKind::LocalPack => {
                let _ = self.use_local_kiri_for_local_pack.load(Ordering::Relaxed);
                Ok(Arc::clone(&self.local_pack) as Arc<dyn ExecutionBackend>)
            }
            BackendKind::LocalKiri => Err(BackendError::Unavailable(
                "BackendKind::LocalKiri is deprecated and disabled (kiri cannot run on unrooted Android); use ContainerRuntime::Kiri on AVF or Remote SSH hosts"
                    .into(),
            )),
            BackendKind::ExternalTermux => {
                let guard = self
                    .external_termux
                    .read()
                    .map_err(|_| BackendError::Unavailable("backend router lock poisoned".into()))?;
                let Some(ref ext) = *guard else {
                    return Err(BackendError::Unavailable(
                        "External Termux backend is not configured; set prefix path or switch workspace to local_pack"
                            .into(),
                    ));
                };
                if !ext.is_available() {
                    return Err(BackendError::Unavailable(format!(
                        "External Termux prefix bin/ not accessible at {}",
                        ext.termux_prefix.display()
                    )));
                }
                Ok(Arc::clone(ext) as Arc<dyn ExecutionBackend>)
            }
            BackendKind::ProotLinux => Err(BackendError::Unavailable(
                "PRoot Debian backend is not yet installed or enabled in this flavor".into(),
            )),
            BackendKind::AvfLinux => {
                let _ = self.prefer_local_kiri_for_avf.load(Ordering::Relaxed);
                let avf = self
                    .avf_linux
                    .read()
                    .map_err(|_| BackendError::Unavailable("backend router lock poisoned".into()))?
                    .clone();
                Ok(avf as Arc<dyn ExecutionBackend>)
            }
            BackendKind::RemoteSsh => {
                let guard = self
                    .remote_ssh
                    .read()
                    .map_err(|_| BackendError::Unavailable("backend router lock poisoned".into()))?;
                let Some(ref ssh) = *guard else {
                    return Err(BackendError::Unavailable(
                        "Remote SSH backend is not configured; provide host, user, and SSH key"
                            .into(),
                    ));
                };
                Ok(Arc::clone(ssh) as Arc<dyn ExecutionBackend>)
            }
            BackendKind::CloudSandbox => Err(BackendError::Unavailable(
                "Cloud Sandbox provider is not configured".into(),
            )),
        }
    }

    pub fn resolve_str(&self, kind: &str) -> Result<Arc<dyn ExecutionBackend>, BackendError> {
        self.resolve(BackendKind::parse(kind))
    }

    /// Returns a dynamic `ExecutionBackend` handle bound to `kind` that always resolves against
    /// this router's latest configuration, failing closed with `BackendError::Unavailable` if
    /// the requested backend is currently unconfigured or unreachable.
    pub fn routed_backend(self: &Arc<Self>, kind: BackendKind) -> Arc<dyn ExecutionBackend> {
        Arc::new(WorkspaceRoutedBackend {
            router: Arc::clone(self),
            kind,
        })
    }

    pub fn probe_config(&self) -> BackendProbeConfig {
        let kiri_binary = self
            .local_kiri
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|lk| lk.kiri.binary_path.clone()));
        let avf = self
            .avf_linux
            .read()
            .ok()
            .map(|g| (**g).clone())
            .unwrap_or_default();
        let external_termux_prefix = self
            .external_termux
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|e| e.termux_prefix.clone()));
        let remote_ssh = self
            .remote_ssh
            .read()
            .ok()
            .and_then(|g| g.as_ref().map(|s| (**s).clone()));

        BackendProbeConfig {
            paths: self.local_pack.paths().clone(),
            kiri_binary,
            avf_host: avf.vm_ssh_host,
            avf_port: avf.vm_ssh_port,
            avf_probe_timeout: Duration::from_millis(150),
            external_termux_prefix,
            remote_ssh,
        }
    }

    pub async fn probe_all(&self) -> Vec<BackendStatus> {
        let cfg = self.probe_config();
        probe_backends(&cfg).await
    }
}

/// Dynamic per-workspace `ExecutionBackend` facade delegating every call through `BackendRouter`.
pub struct WorkspaceRoutedBackend {
    router: Arc<BackendRouter>,
    kind: BackendKind,
}

impl WorkspaceRoutedBackend {
    fn resolve_or_unavailable(&self) -> Arc<dyn ExecutionBackend> {
        match self.router.resolve(self.kind) {
            Ok(b) => b,
            Err(err) => Arc::new(UnavailableBackend::new(self.kind, err.to_string())),
        }
    }
}

#[async_trait]
impl ExecutionBackend for WorkspaceRoutedBackend {
    fn kind(&self) -> BackendKind {
        self.resolve_or_unavailable().kind()
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        self.resolve_or_unavailable().build_child_env(extra_env)
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        self.resolve_or_unavailable()
            .exec_command(spec, cancel)
            .await
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        self.resolve_or_unavailable()
            .read_file(canonical_path, range)
            .await
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        self.resolve_or_unavailable()
            .write_file(canonical_path, content)
            .await
    }

    fn capabilities(&self) -> Capabilities {
        self.resolve_or_unavailable().capabilities()
    }

    async fn status(&self) -> RuntimeBackendStatus {
        self.resolve_or_unavailable().status().await
    }

    async fn prepare(
        &self,
        ws: &WorkspaceRef,
        progress: Option<ProgressSink>,
    ) -> Result<(), BackendError> {
        self.resolve_or_unavailable().prepare(ws, progress).await
    }

    async fn spawn(&self, req: SpawnRequest) -> Result<ProcessHandle, BackendError> {
        self.resolve_or_unavailable().spawn(req).await
    }

    fn workspace_fs(&self, ws: &WorkspaceRef) -> Arc<dyn WorkspaceFs> {
        self.resolve_or_unavailable().workspace_fs(ws)
    }

    async fn expose_port(
        &self,
        ws: &WorkspaceRef,
        port: u16,
    ) -> Result<LocalEndpoint, BackendError> {
        self.resolve_or_unavailable().expose_port(ws, port).await
    }

    async fn shutdown(&self, ws: &WorkspaceRef) -> Result<(), BackendError> {
        self.resolve_or_unavailable().shutdown(ws).await
    }
}
