pub mod backends;
pub mod container;
pub mod detect;
pub mod escalation;
pub mod fs;
pub mod hosts;
pub mod local_pack;
pub mod oci;
pub mod pack_installer;
pub mod proot;
pub mod router;
pub mod runtime_config;
pub mod ssh;
pub mod sync;
pub mod termux;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bitflags::bitflags;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

pub use backends::{
    build_kiri_argv, AvfLinuxBackend, ExternalTermuxBackend, InstantBackend, KiriContainerConfig,
    LocalKiriBackend, RemoteSshBackend, UnavailableBackend,
};
pub use container::{
    ContainerCommand, ContainerError, ContainerHost, ContainerMount, ContainerRuntime,
    ContainerSpec, ImagePolicy, ImageRef, NetworkPolicy, PullOutcome, RemoteContainer,
    RuntimeAvailability, RuntimeProbe,
};
pub use detect::{DetectionReport, ProjectDetector, ProjectKind, SubprojectDetection};
pub use fs::{
    FsEntry, FsError, FsWatchEvent, FsWatchStream, LocalFs, SearchMatch, SearchQuery,
    UnavailableWorkspaceFs, WorkspaceFs, WsPath,
};
pub use hosts::{
    build_connect_config, check_host_key, host_public_key, parse_probe_output, probe_command,
    test_host_connection, HostConfig, HostKeyCheck, HostKeyState, HostTestReport, HostsConfigStore,
    HostsFile, HostsPaths, ProbeReport, KEY_REF_PREFIX,
};
pub use local_pack::LocalPackBackend;
pub use router::{
    detect_kiri_binary, probe_backends, BackendProbeConfig, BackendRouter, BackendRouterConfig,
    BackendStatus, RouteDecision, RouteIntent, RouteRequest, WorkspaceRoutedBackend,
};
pub use runtime_config::{
    detect_t1_escalation_signature, CompatEscalation, CompatStore, RuntimeConfig,
    RuntimeLimitsConfig, RuntimePreviewConfig, RuntimeSection, SyncMode, T1_ESCALATION_SIGNATURES,
};
pub use ssh::{
    build_tmux_attach_command, generate_ed25519_keypair, parse_openssh_private_key,
    public_key_info, sanitize_key_id, EncryptedSshKeyStore, GeneratedSshKey, HostKeyPolicy,
    HostKeyVerification, KnownHostEntry, KnownHostsStore, ProbedHostKey, SftpFs, SshAuth,
    SshConnectConfig, SshCore, SshPtyHandle, SshPublicKeyInfo, DEFAULT_KEEPALIVE_INTERVAL,
    DEFAULT_KEEPALIVE_MAX, DEFAULT_RECONNECT_BACKOFF_SECS,
};
pub use ssh::{
    parse_listen_ports, parse_url_ports, ForwardInfo, PortDelta, PortForwarder, RemotePortDetector,
    DETECT_INTERVAL,
};

/// Distribution flavor of the running AndroidCode build (matches Gradle `distribution` dimension).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistributionFlavor {
    Sideload,
    Play,
}

impl DistributionFlavor {
    pub fn parse(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("play") {
            Self::Play
        } else {
            Self::Sideload
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    Instant,
    LocalPack,
    #[deprecated(
        note = "kiri requires Linux namespaces/cgroups/pivot_root unavailable on unrooted Android; use ContainerRuntime::Kiri on T2B/T3 hosts"
    )]
    LocalKiri,
    ExternalTermux,
    ProotLinux,
    AvfLinux,
    RemoteSsh,
    CloudSandbox,
}

impl BackendKind {
    #[allow(deprecated)]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Instant => "instant",
            Self::LocalPack => "local_pack",
            Self::LocalKiri => "local_kiri",
            Self::ExternalTermux => "external_termux",
            Self::ProotLinux => "proot_linux",
            Self::AvfLinux => "avf_linux",
            Self::RemoteSsh => "remote_ssh",
            Self::CloudSandbox => "cloud_sandbox",
        }
    }

    #[allow(deprecated)]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "instant" | "t0" => Self::Instant,
            "local_kiri" | "kiri" => Self::LocalKiri,
            "external_termux" | "termux" => Self::ExternalTermux,
            "proot_linux" | "proot" | "t2a" => Self::ProotLinux,
            "avf_linux" | "avf" | "t2b" => Self::AvfLinux,
            "remote_ssh" | "ssh" => Self::RemoteSsh,
            "cloud_sandbox" | "cloud" => Self::CloudSandbox,
            _ => Self::LocalPack,
        }
    }
}

bitflags! {
    /// Capability bitset advertised by each [`ExecutionBackend`] implementation.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub struct Capabilities: u32 {
        const SPA_PREVIEW    = 1 << 0;
        const NODE           = 1 << 1;
        const PYTHON         = 1 << 2;
        const GLIBC          = 1 << 3;
        const APT            = 1 << 4;
        const DOCKER         = 1 << 5;
        const NATIVE_SPEED   = 1 << 6;
        const OFFLINE        = 1 << 7;
        const PLAY_ALLOWED   = 1 << 8;
        const GPU            = 1 << 9;
        const PERSISTENT_PTY = 1 << 10;
        const LOCAL_FS       = 1 << 11;
    }
}

/// Standardized error codes surfaced to UI, EventBus, and Agents (Design Doc §0.7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendErrorCode {
    NotAllowedInFlavor,
    SetupRequired,
    IntegrityFailed,
    StorageLow,
    KilledBySystem,
    Unreachable,
    HostKeyMismatch,
    UnsupportedProject,
    UnsupportedOnRemoteWorkspace,
}

/// Actionable setup step surfaced when a backend reports [`RuntimeBackendStatus::NeedsSetup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupStep {
    pub title: String,
    pub description: String,
    pub command_hint: Option<String>,
}

/// Readiness status returned by [`ExecutionBackend::status`] (coexists with legacy
/// [`router::BackendStatus`] struct for backwards compatibility per I-9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RuntimeBackendStatus {
    Unavailable {
        reason: String,
    },
    NeedsSetup {
        steps: Vec<SetupStep>,
    },
    Installing {
        progress: f32,
        stage: String,
    },
    Ready,
    Degraded {
        warnings: Vec<String>,
    },
    Error {
        code: BackendErrorCode,
        message: String,
    },
}

/// Reference to a workspace passed to backend lifecycle, FS, and port-forwarding APIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRef {
    pub id: String,
    pub root_path: PathBuf,
}

impl WorkspaceRef {
    pub fn new(id: impl Into<String>, root_path: PathBuf) -> Self {
        Self {
            id: id.into(),
            root_path,
        }
    }
}

/// Process ownership tag tracked by `ProcessSupervisor`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum ProcTag {
    Agent,
    Bot(String),
    User,
    Service(String),
}

/// Terminal dimensions for PTY spawns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
}

/// Resource hints forwarded to spawned processes (maps to `CARGO_BUILD_JOBS`, `MAKEFLAGS`,
/// `NODE_OPTIONS`, and command timeouts).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceHints {
    pub max_parallel_jobs: u32,
    pub node_heap_mb: u32,
    pub timeout: Duration,
}

impl Default for ResourceHints {
    fn default() -> Self {
        Self {
            max_parallel_jobs: 2,
            node_heap_mb: 1024,
            timeout: Duration::from_secs(900),
        }
    }
}

/// Loopback TCP endpoint reachable by the in-app Preview WebView.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalEndpoint {
    pub host: String,
    pub port: u16,
    pub url: String,
}

impl LocalEndpoint {
    pub fn loopback(port: u16) -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port,
            url: format!("http://127.0.0.1:{port}"),
        }
    }
}

/// Progress reporting callback used by [`ExecutionBackend::prepare`].
pub type ProgressSink = Arc<dyn Fn(f32, String) + Send + Sync>;

/// Unified process spawn request for [`ExecutionBackend::spawn`].
#[derive(Debug, Clone)]
pub struct SpawnRequest {
    pub workspace: WorkspaceRef,
    pub argv: Vec<String>,
    pub cwd: WsPath,
    pub env: BTreeMap<String, String>,
    pub tag: ProcTag,
    pub limits: ResourceHints,
    pub pty: Option<PtySize>,
    pub cancel: CancellationToken,
}

/// Handle to a spawned backend process supporting wait, cancellation/tree-kill, and PID lookup.
pub struct ProcessHandle {
    pid: Option<u32>,
    cancel: CancellationToken,
    done_rx: oneshot::Receiver<Result<CommandOutput, BackendError>>,
}

impl ProcessHandle {
    pub fn from_output(
        pid: Option<u32>,
        cancel: CancellationToken,
        result: Result<CommandOutput, BackendError>,
    ) -> Self {
        let (tx, rx) = oneshot::channel();
        let _ = tx.send(result);
        Self {
            pid,
            cancel,
            done_rx: rx,
        }
    }

    pub fn from_channel(
        pid: Option<u32>,
        cancel: CancellationToken,
        done_rx: oneshot::Receiver<Result<CommandOutput, BackendError>>,
    ) -> Self {
        Self {
            pid,
            cancel,
            done_rx,
        }
    }

    pub fn pid_hint(&self) -> Option<u32> {
        self.pid
    }

    pub fn kill_tree(&self) {
        self.cancel.cancel();
    }

    pub async fn wait(self) -> Result<CommandOutput, BackendError> {
        match self.done_rx.await {
            Ok(res) => res,
            Err(_) => Err(BackendError::Exec(
                "spawned process handle dropped before completion".into(),
            )),
        }
    }
}

/// Typed runtime paths derived dynamically from Android Context (never hardcoded).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidRuntimePaths {
    pub app_id: String,
    pub files_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub native_lib_dir: PathBuf,
}

impl AndroidRuntimePaths {
    pub fn prefix_dir(&self) -> PathBuf {
        self.files_dir.join("usr")
    }

    pub fn home_dir(&self) -> PathBuf {
        self.files_dir.join("home")
    }

    pub fn projects_dir(&self) -> PathBuf {
        self.home_dir().join("projects")
    }

    pub fn run_dir(&self) -> PathBuf {
        self.files_dir.join("run")
    }

    pub fn db_path(&self) -> PathBuf {
        self.files_dir.join("db").join("androidcode.db")
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.files_dir.join("tmp")
    }

    pub fn core_socket_path(&self) -> PathBuf {
        self.run_dir().join("core.sock")
    }

    pub fn pty_helper_path(&self) -> PathBuf {
        self.native_lib_dir.join("libandroidcode_pty_helper.so")
    }

    pub fn termux_exec_preload_path(&self) -> PathBuf {
        let modern = self
            .prefix_dir()
            .join("lib")
            .join("libtermux-exec-ld-preload.so");
        if modern.exists() {
            modern
        } else {
            self.prefix_dir().join("lib").join("libtermux-exec.so")
        }
    }

    pub fn ensure_layout(&self) -> std::io::Result<()> {
        for dir in [
            self.prefix_dir(),
            self.home_dir(),
            self.projects_dir(),
            self.run_dir(),
            self.files_dir.join("db"),
            self.tmp_dir(),
            self.cache_dir.join("packs"),
        ] {
            std::fs::create_dir_all(&dir)?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(self.run_dir(), std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessLimits {
    pub max_memory_bytes: Option<u64>,
    pub max_file_size_bytes: Option<u64>,
    pub max_processes: Option<u64>,
    pub max_parallel_jobs: u32,
}

impl Default for ProcessLimits {
    fn default() -> Self {
        Self {
            max_memory_bytes: Some(1024 * 1024 * 1024),
            max_file_size_bytes: Some(256 * 1024 * 1024),
            max_processes: Some(128),
            max_parallel_jobs: 2,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub extra_env: BTreeMap<String, String>,
    pub timeout: Duration,
    pub limits: ProcessLimits,
}

#[derive(Debug, Clone)]
pub struct CommandOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub cancelled: bool,
    pub suspected_phantom_kill: bool,
}

#[derive(Debug, Clone)]
pub struct LineRange {
    pub start_line: usize,
    pub limit_lines: usize,
}

#[derive(Debug, Clone)]
pub struct FileSlice {
    pub content: String,
    pub total_lines: usize,
    pub sha256: String,
}

impl FileSlice {
    /// Builds a slice (optional 1-based line range + SHA-256 of the FULL content) from raw bytes.
    /// Shared by local reads and `WorkspaceFs`-backed (remote) reads so both report identical
    /// `total_lines` / `sha256` values (BUG-3).
    pub fn from_bytes(bytes: &[u8], range: Option<LineRange>) -> Self {
        use sha2::Digest;
        let sha256 = hex::encode(sha2::Sha256::digest(bytes));
        let text = String::from_utf8_lossy(bytes).into_owned();
        let all_lines: Vec<&str> = text.lines().collect();
        let total_lines = all_lines.len();
        let content = match range {
            Some(r) => {
                let start = r.start_line.saturating_sub(1).min(total_lines);
                let end = start.saturating_add(r.limit_lines).min(total_lines);
                all_lines[start..end].join("\n")
            }
            None => text,
        };
        Self {
            content,
            total_lines,
            sha256,
        }
    }
}

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("command execution failed: {0}")]
    Exec(String),
    #[error("pack verification failed: {0}")]
    PackVerification(String),
    #[error("backend unavailable: {0}")]
    Unavailable(String),
    #[error("backend error [{code:?}]: {message}")]
    Coded {
        code: BackendErrorCode,
        message: String,
    },
    #[error("workspace filesystem error: {0}")]
    Fs(#[from] FsError),
}

impl BackendError {
    /// The standardized [`BackendErrorCode`] when this error carries one.
    pub fn code(&self) -> Option<BackendErrorCode> {
        match self {
            Self::Coded { code, .. } => Some(*code),
            _ => None,
        }
    }

    pub fn coded(code: BackendErrorCode, message: impl Into<String>) -> Self {
        Self::Coded {
            code,
            message: message.into(),
        }
    }
}

#[async_trait]
pub trait ExecutionBackend: Send + Sync {
    // --- Legacy 5 methods preserved verbatim for incremental compatibility (I-9) ---
    fn kind(&self) -> BackendKind;
    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String>;
    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError>;
    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError>;
    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError>;

    // --- Extended 4-tier methods with safe default adapters ---
    fn capabilities(&self) -> Capabilities {
        Capabilities::empty()
    }

    async fn status(&self) -> RuntimeBackendStatus {
        RuntimeBackendStatus::Unavailable {
            reason: format!("backend '{}' status not implemented", self.kind().as_str()),
        }
    }

    async fn prepare(
        &self,
        _ws: &WorkspaceRef,
        _progress: Option<ProgressSink>,
    ) -> Result<(), BackendError> {
        Ok(())
    }

    async fn spawn(&self, req: SpawnRequest) -> Result<ProcessHandle, BackendError> {
        let Some((program, args)) = req.argv.split_first() else {
            return Err(BackendError::Exec("spawn argv cannot be empty".into()));
        };
        let cwd = if self.capabilities().contains(Capabilities::LOCAL_FS) {
            req.cwd.resolve_within(&req.workspace.root_path)?
        } else if req.cwd.is_root() {
            req.workspace.root_path.clone()
        } else {
            req.workspace.root_path.join(req.cwd.as_str())
        };
        let spec = CommandSpec {
            program: program.clone(),
            args: args.to_vec(),
            cwd,
            extra_env: req.env,
            timeout: req.limits.timeout,
            limits: ProcessLimits {
                max_memory_bytes: Some(u64::from(req.limits.node_heap_mb) * 1024 * 1024),
                max_parallel_jobs: req.limits.max_parallel_jobs.max(1),
                ..ProcessLimits::default()
            },
        };
        let cancel = req.cancel.clone();
        let res = self.exec_command(spec, req.cancel).await;
        Ok(ProcessHandle::from_output(None, cancel, res))
    }

    fn workspace_fs(&self, ws: &WorkspaceRef) -> Arc<dyn WorkspaceFs> {
        if self.capabilities().contains(Capabilities::LOCAL_FS) {
            Arc::new(LocalFs::new(ws.root_path.clone()))
        } else {
            Arc::new(UnavailableWorkspaceFs::new(format!(
                "remote WorkspaceFs not attached for backend '{}'",
                self.kind().as_str()
            )))
        }
    }

    async fn expose_port(
        &self,
        _ws: &WorkspaceRef,
        port: u16,
    ) -> Result<LocalEndpoint, BackendError> {
        if self.capabilities().contains(Capabilities::LOCAL_FS) {
            Ok(LocalEndpoint::loopback(port))
        } else {
            Err(BackendError::coded(
                BackendErrorCode::Unreachable,
                format!(
                    "port forwarding not configured for backend '{}'",
                    self.kind().as_str()
                ),
            ))
        }
    }

    async fn shutdown(&self, _ws: &WorkspaceRef) -> Result<(), BackendError> {
        Ok(())
    }
}
