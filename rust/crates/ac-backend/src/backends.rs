//! Multi-backend implementations behind `ExecutionBackend`:
//! - `LocalKiriBackend`: runs commands directly via local `kiri` container CLI
//!   (`kiri run --rm -v <ws>:/workspace -w /workspace [--network=none] [--memory=Nm] <image> <program> <args...>`).
//! - `ExternalTermuxBackend`: bridges to user-configured External Termux prefix layout.
//! - `AvfLinuxBackend`: executes commands inside Android 15/16 Virtualization Framework (AVF)
//!   Debian VM via optional `kiri` lightweight container runtime (`kiri run`).
//! - `RemoteSshBackend`: executes workspace commands over SSH (`ssh -o BatchMode=yes`) with
//!   optional `kiri` container wrapping on remote Linux hosts.
//! - `UnavailableBackend`: explicit fail-closed backend returned when a requested backend is
//!   not configured or reachable (never silently falls back to `LocalPackBackend`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::local_pack::{is_safe_extra_env_key, read_local_file_slice, write_local_file_atomic};
use crate::router::detect_kiri_binary;
use crate::ssh::{
    shell_escape, HostKeyPolicy, KnownHostsStore, SftpFs, SshAuth, SshConnectConfig, SshCore,
};
use crate::{
    AndroidRuntimePaths, BackendError, BackendErrorCode, BackendKind, Capabilities, CommandOutput,
    CommandSpec, ExecutionBackend, FileSlice, LineRange, RuntimeBackendStatus, SetupStep,
    UnavailableWorkspaceFs, WorkspaceFs, WorkspaceRef,
};

/// Tier 0 Instant SPA Preview & WASM Runtime backend (Play + Sideload, Android 9-17).
#[derive(Debug, Clone)]
pub struct InstantBackend {
    paths: AndroidRuntimePaths,
}

impl InstantBackend {
    pub fn new(paths: AndroidRuntimePaths) -> Self {
        Self { paths }
    }

    pub fn paths(&self) -> &AndroidRuntimePaths {
        &self.paths
    }
}

#[async_trait]
impl ExecutionBackend for InstantBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Instant
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::SPA_PREVIEW
            | Capabilities::OFFLINE
            | Capabilities::PLAY_ALLOWED
            | Capabilities::LOCAL_FS
    }

    async fn status(&self) -> RuntimeBackendStatus {
        RuntimeBackendStatus::Ready
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ANDROIDCODE_BACKEND".into(), "instant".into());
        for (k, v) in extra_env {
            if is_safe_extra_env_key(k) {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }

    async fn exec_command(
        &self,
        _spec: CommandSpec,
        _cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        Err(BackendError::coded(
            BackendErrorCode::UnsupportedProject,
            "Instant backend executes SPA/WASM in PreviewEngine; select LocalPack, PRoot, AVF, or Remote SSH for shell commands",
        ))
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        read_local_file_slice(canonical_path, range).await
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_file_atomic(canonical_path, content).await
    }
}

/// Optional `kiri` container isolation configuration (for Local Kiri, AVF Linux VM & Remote Linux SSH hosts).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KiriContainerConfig {
    pub enabled: bool,
    pub binary_path: String,
    pub image: String,
    pub network_enabled: bool,
    pub memory_limit_mb: Option<u32>,
}

impl Default for KiriContainerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            binary_path: "kiri".to_string(),
            image: "debian:bookworm-slim".to_string(),
            network_enabled: true,
            memory_limit_mb: Some(1024),
        }
    }
}

/// Builds a shell-safe `kiri run` argument vector wrapping a command inside an isolated container.
pub fn build_kiri_argv(
    cfg: &KiriContainerConfig,
    workspace_mount: &str,
    program: &str,
    args: &[String],
) -> Vec<String> {
    let mut argv = vec![
        cfg.binary_path.clone(),
        "run".to_string(),
        "--rm".to_string(),
        "-v".to_string(),
        format!("{workspace_mount}:/workspace"),
        "-w".to_string(),
        "/workspace".to_string(),
    ];
    if !cfg.network_enabled {
        argv.push("--network=none".to_string());
    }
    if let Some(mem) = cfg.memory_limit_mb {
        argv.push(format!("--memory={mem}m"));
    }
    argv.push(cfg.image.clone());
    argv.push(program.to_string());
    argv.extend(args.iter().cloned());
    argv
}

/// Direct local `kiri` container execution backend (`kiri run --rm -v <ws>:/workspace ...`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalKiriBackend {
    pub kiri: KiriContainerConfig,
    pub workspace_mount_override: Option<PathBuf>,
}

impl LocalKiriBackend {
    pub fn new(kiri: KiriContainerConfig) -> Self {
        Self {
            kiri,
            workspace_mount_override: None,
        }
    }

    pub fn with_workspace_mount(mut self, mount: PathBuf) -> Self {
        self.workspace_mount_override = Some(mount);
        self
    }

    pub fn resolved_binary(&self) -> Option<PathBuf> {
        detect_kiri_binary(Some(&self.kiri.binary_path))
    }

    pub fn is_available(&self) -> bool {
        self.resolved_binary().is_some()
    }

    pub fn build_command_argv(&self, spec: &CommandSpec) -> Vec<String> {
        let mount = self
            .workspace_mount_override
            .as_deref()
            .unwrap_or(spec.cwd.as_path())
            .to_string_lossy()
            .into_owned();
        build_kiri_argv(&self.kiri, &mount, &spec.program, &spec.args)
    }
}

#[async_trait]
impl ExecutionBackend for LocalKiriBackend {
    #[allow(deprecated)]
    fn kind(&self) -> BackendKind {
        BackendKind::LocalKiri
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::empty()
    }

    async fn status(&self) -> RuntimeBackendStatus {
        RuntimeBackendStatus::Unavailable {
            reason: "BackendKind::LocalKiri is deprecated: kiri requires Linux namespaces/cgroups/pivot_root unavailable on unrooted Android. Use ContainerRuntime::Kiri on AVF or Remote SSH hosts.".to_string(),
        }
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ANDROIDCODE_BACKEND".into(), "local_kiri".into());
        env.insert("TERM".into(), "xterm-256color".into());
        env.insert("COLORTERM".into(), "truecolor".into());
        if let Ok(path) = std::env::var("PATH") {
            env.insert("PATH".into(), path);
        }
        #[cfg(windows)]
        {
            for win_key in ["SYSTEMROOT", "COMSPEC", "PATHEXT", "TEMP", "TMP"] {
                if let Ok(val) = std::env::var(win_key) {
                    env.insert(win_key.to_string(), val);
                }
            }
        }
        for (k, v) in extra_env {
            if is_safe_extra_env_key(k) {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        if cancel.is_cancelled() {
            return Ok(CommandOutput {
                exit_code: 130,
                stdout: String::new(),
                stderr: "Cancelled by user".into(),
                timed_out: false,
                cancelled: true,
                suspected_phantom_kill: false,
            });
        }

        let Some(binary) = self.resolved_binary() else {
            return Err(BackendError::Unavailable(format!(
                "kiri binary '{}' not found on PATH or filesystem; install kiri or switch workspace backend",
                self.kiri.binary_path
            )));
        };

        let argv = self.build_command_argv(&spec);
        let env = self.build_child_env(&spec.extra_env);

        let mut cmd = Command::new(&binary);
        cmd.args(&argv[1..])
            .current_dir(&spec.cwd)
            .env_clear()
            .envs(&env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let child = cmd.spawn().map_err(|e| {
            BackendError::Unavailable(format!(
                "failed to launch kiri runtime '{}': {e}",
                binary.display()
            ))
        })?;
        let wait_fut = child.wait_with_output();

        tokio::select! {
            _ = cancel.cancelled() => Ok(CommandOutput {
                exit_code: 130,
                stdout: String::new(),
                stderr: "Cancelled by user".into(),
                timed_out: false,
                cancelled: true,
                suspected_phantom_kill: false,
            }),
            res = tokio::time::timeout(spec.timeout, wait_fut) => match res {
                Ok(Ok(out)) => {
                    let code = out.status.code().unwrap_or(137);
                    #[cfg(unix)]
                    let suspected_phantom = {
                        use std::os::unix::process::ExitStatusExt;
                        out.status.signal() == Some(libc::SIGKILL) || code == 137
                    };
                    #[cfg(not(unix))]
                    let suspected_phantom = code == 137;
                    Ok(CommandOutput {
                        exit_code: code,
                        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                        timed_out: false,
                        cancelled: false,
                        suspected_phantom_kill: suspected_phantom,
                    })
                }
                Ok(Err(e)) => Err(BackendError::Exec(e.to_string())),
                Err(_) => Ok(CommandOutput {
                    exit_code: 124,
                    stdout: String::new(),
                    stderr: format!("Kiri command timed out after {}s", spec.timeout.as_secs()),
                    timed_out: true,
                    cancelled: false,
                    suspected_phantom_kill: false,
                }),
            }
        }
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        read_local_file_slice(canonical_path, range).await
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_file_atomic(canonical_path, content).await
    }
}

/// External Termux prefix backend (for power users opting into an existing Termux environment).
#[derive(Debug, Clone)]
pub struct ExternalTermuxBackend {
    pub termux_prefix: PathBuf,
    pub termux_home: PathBuf,
}

impl ExternalTermuxBackend {
    pub fn new(termux_prefix: PathBuf, termux_home: PathBuf) -> Self {
        Self {
            termux_prefix,
            termux_home,
        }
    }

    pub fn is_available(&self) -> bool {
        self.termux_prefix.join("bin").is_dir()
    }
}

#[async_trait]
impl ExecutionBackend for ExternalTermuxBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::ExternalTermux
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::NODE
            | Capabilities::PYTHON
            | Capabilities::NATIVE_SPEED
            | Capabilities::OFFLINE
            | Capabilities::PERSISTENT_PTY
    }

    async fn status(&self) -> RuntimeBackendStatus {
        if self.is_available() {
            RuntimeBackendStatus::Ready
        } else {
            RuntimeBackendStatus::NeedsSetup {
                steps: vec![SetupStep {
                    title: "Enable Termux SSH".to_string(),
                    description: "Install openssh and tmux in Termux, register AndroidCode public key, and start sshd on port 8022.".to_string(),
                    command_hint: Some("pkg install -y openssh tmux && sshd".to_string()),
                }],
            }
        }
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        let prefix = self.termux_prefix.to_string_lossy().to_string();
        let path_val = if cfg!(windows) {
            let bin = self.termux_prefix.join("bin");
            match std::env::var("PATH") {
                Ok(existing) if !existing.is_empty() => format!("{};{existing}", bin.display()),
                _ => bin.display().to_string(),
            }
        } else {
            format!("{prefix}/bin:/system/bin")
        };
        env.insert("PREFIX".into(), prefix);
        env.insert(
            "HOME".into(),
            self.termux_home.to_string_lossy().to_string(),
        );
        env.insert("PATH".into(), path_val);
        env.insert("TERM".into(), "xterm-256color".into());
        env.insert("COLORTERM".into(), "truecolor".into());
        env.insert("ANDROIDCODE_BACKEND".into(), "external_termux".into());
        #[cfg(windows)]
        {
            for win_key in ["SYSTEMROOT", "COMSPEC", "PATHEXT", "TEMP", "TMP"] {
                if let Ok(val) = std::env::var(win_key) {
                    env.insert(win_key.to_string(), val);
                }
            }
        }
        for (k, v) in extra_env {
            if is_safe_extra_env_key(k) {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        if cancel.is_cancelled() {
            return Ok(CommandOutput {
                exit_code: 130,
                stdout: String::new(),
                stderr: "Cancelled by user".into(),
                timed_out: false,
                cancelled: true,
                suspected_phantom_kill: false,
            });
        }
        if !self.is_available() {
            return Err(BackendError::Unavailable(format!(
                "External Termux prefix not accessible at {}",
                self.termux_prefix.display()
            )));
        }
        let env = self.build_child_env(&spec.extra_env);
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .env_clear()
            .envs(&env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let child = cmd.spawn().map_err(|e| BackendError::Exec(e.to_string()))?;
        let fut = child.wait_with_output();
        tokio::select! {
            _ = cancel.cancelled() => Ok(CommandOutput {
                exit_code: 130,
                stdout: String::new(),
                stderr: "Cancelled by user".into(),
                timed_out: false,
                cancelled: true,
                suspected_phantom_kill: false,
            }),
            res = tokio::time::timeout(spec.timeout, fut) => match res {
                Ok(Ok(out)) => Ok(CommandOutput {
                    exit_code: out.status.code().unwrap_or(1),
                    stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                    timed_out: false,
                    cancelled: false,
                    suspected_phantom_kill: out.status.code() == Some(137),
                }),
                Ok(Err(e)) => Err(BackendError::Exec(e.to_string())),
                Err(_) => Ok(CommandOutput {
                    exit_code: 124,
                    stdout: String::new(),
                    stderr: format!("Command timed out after {}s", spec.timeout.as_secs()),
                    timed_out: true,
                    cancelled: false,
                    suspected_phantom_kill: false,
                }),
            }
        }
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        read_local_file_slice(canonical_path, range).await
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_file_atomic(canonical_path, content).await
    }
}

/// Android 15/16/17 AVF Linux Terminal VM backend via pure-Rust [`SshCore`] (`russh`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvfLinuxBackend {
    pub vm_ssh_host: String,
    pub vm_ssh_port: u16,
    pub vm_user: String,
    pub kiri: KiriContainerConfig,
    #[serde(skip)]
    pub ssh_core: Option<SshCore>,
}

impl Default for AvfLinuxBackend {
    fn default() -> Self {
        Self {
            vm_ssh_host: "127.0.0.1".to_string(),
            vm_ssh_port: 2222,
            vm_user: "droid".to_string(),
            kiri: KiriContainerConfig::default(),
            ssh_core: None,
        }
    }
}

impl AvfLinuxBackend {
    pub fn with_ssh_core(core: SshCore) -> Self {
        let cfg = core.config();
        Self {
            vm_ssh_host: cfg.host.clone(),
            vm_ssh_port: cfg.port,
            vm_user: cfg.user.clone(),
            kiri: KiriContainerConfig::default(),
            ssh_core: Some(core),
        }
    }

    pub async fn probe_vm_reachable(&self, timeout: Duration) -> bool {
        let addr = format!("{}:{}", self.vm_ssh_host, self.vm_ssh_port);
        matches!(
            tokio::time::timeout(timeout, TcpStream::connect(addr)).await,
            Ok(Ok(_))
        )
    }

    pub fn build_remote_command(&self, spec: &CommandSpec) -> String {
        if self.kiri.enabled {
            let argv = build_kiri_argv(
                &self.kiri,
                &spec.cwd.to_string_lossy(),
                &spec.program,
                &spec.args,
            );
            argv.into_iter()
                .map(|a| shell_escape(&a))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            let mut parts = vec![shell_escape(&spec.program)];
            parts.extend(spec.args.iter().map(|a| shell_escape(a)));
            format!(
                "cd {} && {}",
                shell_escape(&spec.cwd.to_string_lossy()),
                parts.join(" ")
            )
        }
    }

    pub fn build_vm_ssh_args(&self, spec: &CommandSpec) -> Vec<String> {
        let remote_cmd = self.build_remote_command(spec);
        vec![
            "-o".into(),
            "BatchMode=yes".into(),
            "-o".into(),
            "ConnectTimeout=8".into(),
            "-p".into(),
            self.vm_ssh_port.to_string(),
            format!("{}@{}", self.vm_user, self.vm_ssh_host),
            remote_cmd,
        ]
    }

    fn resolve_ssh_core(&self) -> Result<SshCore, BackendError> {
        if let Some(ref core) = self.ssh_core {
            return Ok(core.clone());
        }
        Err(BackendError::coded(
            BackendErrorCode::SetupRequired,
            format!(
                "AVF SSH transport for {}@{}:{} is not configured with an SshCore key/known_hosts store",
                self.vm_user, self.vm_ssh_host, self.vm_ssh_port
            ),
        ))
    }
}

#[async_trait]
impl ExecutionBackend for AvfLinuxBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::AvfLinux
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::NODE
            | Capabilities::PYTHON
            | Capabilities::GLIBC
            | Capabilities::APT
            | Capabilities::NATIVE_SPEED
            | Capabilities::OFFLINE
            | Capabilities::PLAY_ALLOWED
            | Capabilities::PERSISTENT_PTY
    }

    async fn status(&self) -> RuntimeBackendStatus {
        if self.probe_vm_reachable(Duration::from_millis(300)).await {
            RuntimeBackendStatus::Ready
        } else {
            RuntimeBackendStatus::NeedsSetup {
                steps: vec![SetupStep {
                    title: "Enable AVF Linux Terminal SSH".to_string(),
                    description: "Start Android Linux Terminal VM, install openssh-server + tmux on port 2222, and allow port forwarding.".to_string(),
                    command_hint: Some("sudo apt-get update && sudo apt-get install -y openssh-server tmux".to_string()),
                }],
            }
        }
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ANDROIDCODE_BACKEND".into(), "avf_linux".into());
        env.insert("TERM".into(), "xterm-256color".into());
        env.insert("COLORTERM".into(), "truecolor".into());
        for (k, v) in extra_env {
            if is_safe_extra_env_key(k) {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        let core = self.resolve_ssh_core()?;
        let remote_cmd = self.build_remote_command(&spec);
        let env = self.build_child_env(&spec.extra_env);
        core.exec(&remote_cmd, &env, spec.timeout, cancel).await
    }

    /// P2-02: VM workspace files go through SFTP on the AVF guest (`ws.root_path` is the guest path).
    fn workspace_fs(&self, ws: &WorkspaceRef) -> Arc<dyn WorkspaceFs> {
        match self.resolve_ssh_core() {
            Ok(core) => Arc::new(SftpFs::new(
                core,
                ws.root_path.to_string_lossy().replace('\\', "/"),
            )),
            Err(e) => Arc::new(UnavailableWorkspaceFs::new(e.to_string())),
        }
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        read_local_file_slice(canonical_path, range).await
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_file_atomic(canonical_path, content).await
    }
}

/// Remote SSH Linux host backend powered by pure-Rust [`SshCore`] (`russh` + `russh-sftp`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteSshBackend {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub identity_file: Option<PathBuf>,
    pub remote_workspace_root: String,
    pub kiri: KiriContainerConfig,
    #[serde(skip)]
    pub ssh_core: Option<SshCore>,
}

impl RemoteSshBackend {
    pub fn with_ssh_core(core: SshCore, remote_workspace_root: impl Into<String>) -> Self {
        let cfg = core.config();
        Self {
            host: cfg.host.clone(),
            port: cfg.port,
            user: cfg.user.clone(),
            identity_file: None,
            remote_workspace_root: remote_workspace_root.into(),
            kiri: KiriContainerConfig::default(),
            ssh_core: Some(core),
        }
    }

    pub fn build_remote_command(&self, spec: &CommandSpec) -> String {
        if self.kiri.enabled {
            let argv = build_kiri_argv(
                &self.kiri,
                &self.remote_workspace_root,
                &spec.program,
                &spec.args,
            );
            argv.into_iter()
                .map(|a| shell_escape(&a))
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            let mut parts = vec![shell_escape(&spec.program)];
            parts.extend(spec.args.iter().map(|a| shell_escape(a)));
            format!(
                "cd {} && {}",
                shell_escape(&self.remote_workspace_root),
                parts.join(" ")
            )
        }
    }

    pub fn build_ssh_args(&self, spec: &CommandSpec) -> Vec<String> {
        let mut args = vec![
            "-o".into(),
            "BatchMode=yes".into(),
            "-o".into(),
            "StrictHostKeyChecking=accept-new".into(),
            "-o".into(),
            "ConnectTimeout=10".into(),
            "-p".into(),
            self.port.to_string(),
        ];
        if let Some(ref key) = self.identity_file {
            args.push("-i".into());
            args.push(key.to_string_lossy().to_string());
        }
        args.push(format!("{}@{}", self.user, self.host));
        args.push(self.build_remote_command(spec));
        args
    }

    pub fn resolve_ssh_core(&self) -> Result<SshCore, BackendError> {
        if let Some(ref core) = self.ssh_core {
            return Ok(core.clone());
        }
        let Some(ref key_path) = self.identity_file else {
            return Err(BackendError::coded(
                BackendErrorCode::SetupRequired,
                format!(
                    "Remote SSH host {}@{}:{} has no SshCore or identity_file configured",
                    self.user, self.host, self.port
                ),
            ));
        };
        let known_hosts_path = key_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("known_hosts");
        let known_hosts = std::sync::Arc::new(KnownHostsStore::open(known_hosts_path)?);
        let cfg = SshConnectConfig::new(
            self.host.clone(),
            self.port,
            self.user.clone(),
            SshAuth::IdentityFile {
                path: key_path.clone(),
                passphrase: None,
            },
            known_hosts,
        )
        .with_policy(HostKeyPolicy::Strict);
        Ok(SshCore::new(cfg))
    }
}

#[async_trait]
impl ExecutionBackend for RemoteSshBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::RemoteSsh
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::NODE
            | Capabilities::PYTHON
            | Capabilities::GLIBC
            | Capabilities::APT
            | Capabilities::DOCKER
            | Capabilities::NATIVE_SPEED
            | Capabilities::PLAY_ALLOWED
            | Capabilities::PERSISTENT_PTY
    }

    async fn status(&self) -> RuntimeBackendStatus {
        let addr = format!("{}:{}", self.host, self.port);
        let reachable = matches!(
            tokio::time::timeout(Duration::from_millis(500), TcpStream::connect(addr)).await,
            Ok(Ok(_))
        );
        if reachable {
            RuntimeBackendStatus::Ready
        } else {
            RuntimeBackendStatus::Error {
                code: BackendErrorCode::Unreachable,
                message: format!("SSH host {}:{} is unreachable", self.host, self.port),
            }
        }
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ANDROIDCODE_BACKEND".into(), "remote_ssh".into());
        env.insert("TERM".into(), "xterm-256color".into());
        env.insert("COLORTERM".into(), "truecolor".into());
        for (k, v) in extra_env {
            if is_safe_extra_env_key(k) {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        let core = self.resolve_ssh_core()?;
        let remote_cmd = self.build_remote_command(&spec);
        let env = self.build_child_env(&spec.extra_env);
        core.exec(&remote_cmd, &env, spec.timeout, cancel).await
    }

    /// P2-02: remote workspace files go through SFTP rooted at `remote_workspace_root`.
    fn workspace_fs(&self, _ws: &WorkspaceRef) -> Arc<dyn WorkspaceFs> {
        match self.resolve_ssh_core() {
            Ok(core) => Arc::new(SftpFs::new(core, self.remote_workspace_root.clone())),
            Err(e) => Arc::new(UnavailableWorkspaceFs::new(e.to_string())),
        }
    }

    /// BUG-3 (I-5): legacy path-based I/O receives a LOCAL canonical path, which is meaningless for
    /// a remote workspace. Fail closed instead of silently reading the device disk; callers must use
    /// [`ExecutionBackend::workspace_fs`] (SFTP) for remote workspace files.
    async fn read_file(
        &self,
        canonical_path: &Path,
        _range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        Err(remote_legacy_io_error("read_file", canonical_path))
    }

    /// BUG-3 (I-5): see [`Self::read_file`]; never writes the local disk.
    async fn write_file(&self, canonical_path: &Path, _content: &[u8]) -> Result<(), BackendError> {
        Err(remote_legacy_io_error("write_file", canonical_path))
    }
}

fn remote_legacy_io_error(op: &str, canonical_path: &Path) -> BackendError {
    BackendError::coded(
        BackendErrorCode::UnsupportedOnRemoteWorkspace,
        format!(
            "{op} on a remote SSH workspace must go through workspace_fs (SFTP); refusing local path {}",
            canonical_path.display()
        ),
    )
}

/// Fail-closed backend returned when a requested workspace backend is not configured or reachable.
/// Local workspace file inspection still works while command execution returns a clear `Unavailable` error.
#[derive(Debug, Clone)]
pub struct UnavailableBackend {
    pub kind: BackendKind,
    pub reason: String,
}

impl UnavailableBackend {
    pub fn new(kind: BackendKind, reason: impl Into<String>) -> Self {
        Self {
            kind,
            reason: reason.into(),
        }
    }
}

#[async_trait]
impl ExecutionBackend for UnavailableBackend {
    fn kind(&self) -> BackendKind {
        self.kind
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities::empty()
    }

    async fn status(&self) -> RuntimeBackendStatus {
        RuntimeBackendStatus::Unavailable {
            reason: self.reason.clone(),
        }
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ANDROIDCODE_BACKEND".into(), self.kind.as_str().into());
        env.insert("TERM".into(), "xterm-256color".into());
        env.insert("COLORTERM".into(), "truecolor".into());
        for (k, v) in extra_env {
            if is_safe_extra_env_key(k) {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }

    async fn exec_command(
        &self,
        _spec: CommandSpec,
        _cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        Err(BackendError::Unavailable(self.reason.clone()))
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        read_local_file_slice(canonical_path, range).await
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_file_atomic(canonical_path, content).await
    }
}
