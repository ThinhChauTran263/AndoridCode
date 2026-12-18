//! P4-03: `ExternalTermuxBackend` rewritten over pure-Rust [`SshCore`] (design 2.5 / C.6).
//!
//! Default mechanism: SSH to Termux `sshd` on `127.0.0.1:8022` (port configurable), host key
//! pinned with [`HostKeyPolicy::Strict`] so a changed key is a hard `HostKeyMismatch` (I-8).
//! Workspace files go through [`SftpFs`] (Remote-first). The auxiliary `RUN_COMMAND` intent lives
//! in [`run_command`]. Without an attached `SshCore` the backend fails closed and NEVER spawns a
//! local process.

pub mod run_command;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::net::TcpStream;
use tokio_util::sync::CancellationToken;

use crate::local_pack::{is_safe_extra_env_key, read_local_file_slice, write_local_file_atomic};
use crate::ssh::{
    shell_escape, HostKeyPolicy, KnownHostsStore, SftpFs, SshAuth, SshConnectConfig, SshCore,
};
use crate::{
    BackendError, BackendErrorCode, BackendKind, Capabilities, CommandOutput, CommandSpec,
    ExecutionBackend, FileSlice, LineRange, RuntimeBackendStatus, SetupStep,
    UnavailableWorkspaceFs, WorkspaceFs, WorkspaceRef,
};

pub use run_command::{
    termux_setup_command, TermuxRunCommand, RUN_COMMAND_ACTION, RUN_COMMAND_EXTRA_ARGUMENTS,
    RUN_COMMAND_EXTRA_BACKGROUND, RUN_COMMAND_EXTRA_PATH, RUN_COMMAND_EXTRA_WORKDIR,
    RUN_COMMAND_PERMISSION, RUN_COMMAND_SERVICE, TERMUX_PACKAGE,
};

/// Termux `sshd` always listens on the device loopback.
pub const TERMUX_SSHD_DEFAULT_HOST: &str = "127.0.0.1";
/// Termux `sshd` default port.
pub const TERMUX_SSHD_DEFAULT_PORT: u16 = 8022;
pub const TERMUX_DEFAULT_PREFIX: &str = "/data/data/com.termux/files/usr";
pub const TERMUX_DEFAULT_HOME: &str = "/data/data/com.termux/files/home";
/// Remote-first workspace root inside Termux (`~/androidcode/projects`).
pub const TERMUX_DEFAULT_PROJECTS_ROOT: &str =
    "/data/data/com.termux/files/home/androidcode/projects";

/// Builds the `SshCore` config for Termux `sshd` on loopback. Termux ignores the user name, but
/// it is kept configurable. Host keys are always verified strictly (TOFU pin done beforehand).
pub fn termux_connect_config(
    port: u16,
    user: impl Into<String>,
    auth: SshAuth,
    known_hosts: Arc<KnownHostsStore>,
) -> SshConnectConfig {
    SshConnectConfig::new(TERMUX_SSHD_DEFAULT_HOST, port, user, auth, known_hosts)
        .with_policy(HostKeyPolicy::Strict)
}

/// External Termux backend (sideload power users) reached through Termux `sshd`.
#[derive(Debug, Clone)]
pub struct ExternalTermuxBackend {
    pub termux_prefix: PathBuf,
    pub termux_home: PathBuf,
    pub host: String,
    pub port: u16,
    pub remote_workspace_root: String,
    ssh_core: Option<SshCore>,
}

impl ExternalTermuxBackend {
    /// Legacy constructor from a configured prefix; no `SshCore` attached yet, so command
    /// execution reports `SetupRequired` until [`Self::with_ssh_core`] is used.
    pub fn new(termux_prefix: PathBuf, termux_home: PathBuf) -> Self {
        Self {
            termux_prefix,
            termux_home,
            host: TERMUX_SSHD_DEFAULT_HOST.to_string(),
            port: TERMUX_SSHD_DEFAULT_PORT,
            remote_workspace_root: TERMUX_DEFAULT_PROJECTS_ROOT.to_string(),
            ssh_core: None,
        }
    }

    /// Attaches a Termux `sshd` session (see [`termux_connect_config`]).
    pub fn with_ssh_core(core: SshCore, remote_workspace_root: impl Into<String>) -> Self {
        let cfg = core.config();
        Self {
            termux_prefix: PathBuf::from(TERMUX_DEFAULT_PREFIX),
            termux_home: PathBuf::from(TERMUX_DEFAULT_HOME),
            host: cfg.host.clone(),
            port: cfg.port,
            remote_workspace_root: remote_workspace_root.into(),
            ssh_core: Some(core),
        }
    }

    pub fn is_ssh_attached(&self) -> bool {
        self.ssh_core.is_some()
    }

    /// Configured either via an attached `SshCore` or a legacy prefix layout.
    pub fn is_available(&self) -> bool {
        self.is_ssh_attached() || self.termux_prefix.join("bin").is_dir()
    }

    pub fn build_remote_command(&self, spec: &CommandSpec) -> String {
        let mut parts = vec![shell_escape(&spec.program)];
        parts.extend(spec.args.iter().map(|a| shell_escape(a)));
        format!(
            "cd {} && {}",
            shell_escape(&self.remote_workspace_root),
            parts.join(" ")
        )
    }

    fn resolve_ssh_core(&self) -> Result<SshCore, BackendError> {
        self.ssh_core.clone().ok_or_else(|| {
            BackendError::coded(
                BackendErrorCode::SetupRequired,
                format!(
                    "External Termux sshd {}:{} is not paired; run the Termux setup command and pin its host key",
                    self.host, self.port
                ),
            )
        })
    }
}

fn setup_steps() -> Vec<SetupStep> {
    vec![SetupStep {
        title: "Enable Termux SSH".to_string(),
        description: "Install openssh and tmux in Termux, register the AndroidCode public key, and start sshd on port 8022.".to_string(),
        command_hint: Some("pkg install -y openssh tmux && mkdir -p ~/.ssh && sshd".to_string()),
    }]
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
        if !self.is_ssh_attached() {
            return RuntimeBackendStatus::NeedsSetup {
                steps: setup_steps(),
            };
        }
        let addr = format!("{}:{}", self.host, self.port);
        match tokio::time::timeout(Duration::from_millis(500), TcpStream::connect(addr)).await {
            Ok(Ok(_)) => RuntimeBackendStatus::Ready,
            _ => RuntimeBackendStatus::Error {
                code: BackendErrorCode::Unreachable,
                message: format!(
                    "Termux sshd {}:{} is not listening; start sshd in Termux (or via RUN_COMMAND)",
                    self.host, self.port
                ),
            },
        }
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ANDROIDCODE_BACKEND".into(), "external_termux".into());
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

    /// Remote-first: Termux workspace files go through SFTP rooted at `remote_workspace_root`.
    fn workspace_fs(&self, _ws: &WorkspaceRef) -> Arc<dyn WorkspaceFs> {
        match self.resolve_ssh_core() {
            Ok(core) => Arc::new(SftpFs::new(core, self.remote_workspace_root.clone())),
            Err(e) => Arc::new(UnavailableWorkspaceFs::new(e.to_string())),
        }
    }

    /// Legacy path I/O: fail closed once SSH is attached (I-5, use `workspace_fs`); before pairing
    /// it only touches the given local path, preserving the I-9 legacy contract.
    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        if self.is_ssh_attached() {
            return Err(legacy_io_error("read_file", canonical_path));
        }
        read_local_file_slice(canonical_path, range).await
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        if self.is_ssh_attached() {
            return Err(legacy_io_error("write_file", canonical_path));
        }
        write_local_file_atomic(canonical_path, content).await
    }
}

fn legacy_io_error(op: &str, canonical_path: &Path) -> BackendError {
    BackendError::coded(
        BackendErrorCode::UnsupportedOnRemoteWorkspace,
        format!(
            "{op} on a Termux SSH workspace must go through workspace_fs (SFTP); refusing local path {}",
            canonical_path.display()
        ),
    )
}
