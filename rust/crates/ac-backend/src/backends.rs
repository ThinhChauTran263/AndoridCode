//! Phase 3 multi-backend implementations behind `ExecutionBackend`:
//! - `ExternalTermuxBackend`: bridges to user-installed Termux prefix / `RUN_COMMAND` layout.
//! - `AvfLinuxBackend`: executes commands inside Android 15/16 Virtualization Framework (AVF)
//!   Debian VM via optional `kiri` lightweight container runtime (`kiri run`).
//! - `RemoteSshBackend`: executes workspace commands over SSH (`ssh -o BatchMode=yes`) with
//!   optional `kiri` container wrapping on remote Linux hosts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::{
    BackendError, BackendKind, CommandOutput, CommandSpec, ExecutionBackend, FileSlice, LineRange,
};

fn read_local_slice(
    canonical_path: &Path,
    range: Option<LineRange>,
) -> Result<FileSlice, BackendError> {
    let bytes = std::fs::read(canonical_path)?;
    let sha256 = hex::encode(Sha256::digest(&bytes));
    let full = String::from_utf8_lossy(&bytes).into_owned();
    let lines: Vec<&str> = full.lines().collect();
    let total_lines = lines.len();
    let content = match range {
        Some(r) => {
            let start = r.start_line.saturating_sub(1).min(total_lines);
            let end = start.saturating_add(r.limit_lines).min(total_lines);
            lines[start..end].join("\n")
        }
        None => full,
    };
    Ok(FileSlice {
        content,
        total_lines,
        sha256,
    })
}

fn write_local_atomic(canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
    if let Some(parent) = canonical_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = canonical_path.with_extension("ac_tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, canonical_path)?;
    Ok(())
}

/// Optional `kiri` container isolation configuration (for AVF Linux VM & Remote Linux SSH hosts).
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
        self.termux_prefix.join("bin").exists()
    }
}

#[async_trait]
impl ExecutionBackend for ExternalTermuxBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::ExternalTermux
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        let prefix = self.termux_prefix.to_string_lossy().to_string();
        env.insert("PREFIX".into(), prefix.clone());
        env.insert("HOME".into(), self.termux_home.to_string_lossy().to_string());
        env.insert("PATH".into(), format!("{prefix}/bin:/system/bin"));
        env.insert("TERM".into(), "xterm-256color".into());
        for (k, v) in extra_env {
            env.insert(k.clone(), v.clone());
        }
        env
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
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
            .kill_on_drop(true);
        let fut = cmd.output();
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
        read_local_slice(canonical_path, range)
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_atomic(canonical_path, content)
    }
}

/// Android 15/16 AVF Linux Terminal VM backend with optional `kiri` container isolation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvfLinuxBackend {
    pub vm_ssh_host: String,
    pub vm_ssh_port: u16,
    pub vm_user: String,
    pub kiri: KiriContainerConfig,
}

impl Default for AvfLinuxBackend {
    fn default() -> Self {
        Self {
            vm_ssh_host: "127.0.0.1".to_string(),
            vm_ssh_port: 2222,
            vm_user: "droid".to_string(),
            kiri: KiriContainerConfig::default(),
        }
    }
}

impl AvfLinuxBackend {
    pub fn build_vm_ssh_args(&self, spec: &CommandSpec) -> Vec<String> {
        let remote_cmd = if self.kiri.enabled {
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
            format!("cd {} && {}", shell_escape(&spec.cwd.to_string_lossy()), parts.join(" "))
        };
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
}

#[async_trait]
impl ExecutionBackend for AvfLinuxBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::AvfLinux
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ANDROIDCODE_BACKEND".into(), "avf_linux".into());
        for (k, v) in extra_env {
            env.insert(k.clone(), v.clone());
        }
        env
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        let ssh_args = self.build_vm_ssh_args(&spec);
        run_ssh_command(&ssh_args, spec.timeout, cancel).await
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        read_local_slice(canonical_path, range)
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_atomic(canonical_path, content)
    }
}

/// Remote SSH Linux host backend with optional `kiri` container isolation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteSshBackend {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub identity_file: Option<PathBuf>,
    pub remote_workspace_root: String,
    pub kiri: KiriContainerConfig,
}

impl RemoteSshBackend {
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

        let remote_cmd = if self.kiri.enabled {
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
        };
        args.push(remote_cmd);
        args
    }
}

#[async_trait]
impl ExecutionBackend for RemoteSshBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::RemoteSsh
    }

    fn build_child_env(&self, extra_env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("ANDROIDCODE_BACKEND".into(), "remote_ssh".into());
        for (k, v) in extra_env {
            env.insert(k.clone(), v.clone());
        }
        env
    }

    async fn exec_command(
        &self,
        spec: CommandSpec,
        cancel: CancellationToken,
    ) -> Result<CommandOutput, BackendError> {
        let ssh_args = self.build_ssh_args(&spec);
        run_ssh_command(&ssh_args, spec.timeout, cancel).await
    }

    async fn read_file(
        &self,
        canonical_path: &Path,
        range: Option<LineRange>,
    ) -> Result<FileSlice, BackendError> {
        read_local_slice(canonical_path, range)
    }

    async fn write_file(&self, canonical_path: &Path, content: &[u8]) -> Result<(), BackendError> {
        write_local_atomic(canonical_path, content)
    }
}

async fn run_ssh_command(
    ssh_args: &[String],
    timeout: std::time::Duration,
    cancel: CancellationToken,
) -> Result<CommandOutput, BackendError> {
    let mut cmd = Command::new("ssh");
    cmd.args(ssh_args).kill_on_drop(true);
    let fut = cmd.output();
    tokio::select! {
        _ = cancel.cancelled() => Ok(CommandOutput {
            exit_code: 130,
            stdout: String::new(),
            stderr: "Cancelled by user".into(),
            timed_out: false,
            cancelled: true,
            suspected_phantom_kill: false,
        }),
        res = tokio::time::timeout(timeout, fut) => match res {
            Ok(Ok(out)) => Ok(CommandOutput {
                exit_code: out.status.code().unwrap_or(1),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                timed_out: false,
                cancelled: false,
                suspected_phantom_kill: false,
            }),
            Ok(Err(e)) => Err(BackendError::Unavailable(format!("ssh transport unavailable: {e}"))),
            Err(_) => Ok(CommandOutput {
                exit_code: 124,
                stdout: String::new(),
                stderr: format!("Remote command timed out after {}s", timeout.as_secs()),
                timed_out: true,
                cancelled: false,
                suspected_phantom_kill: false,
            }),
        }
    }
}

fn shell_escape(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    if s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b':' | b'='))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}
