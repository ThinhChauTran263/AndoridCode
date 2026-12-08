pub mod backends;
pub mod local_pack;
pub mod pack_installer;
pub mod router;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio_util::sync::CancellationToken;

pub use backends::{
    build_kiri_argv, AvfLinuxBackend, ExternalTermuxBackend, KiriContainerConfig, LocalKiriBackend,
    RemoteSshBackend, UnavailableBackend,
};
pub use local_pack::LocalPackBackend;
pub use pack_installer::{PackInstallOutcome, PackInstaller, PackManifest};
pub use router::{
    detect_kiri_binary, probe_backends, BackendProbeConfig, BackendRouter, BackendRouterConfig,
    BackendStatus, WorkspaceRoutedBackend,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    LocalPack,
    LocalKiri,
    ExternalTermux,
    AvfLinux,
    RemoteSsh,
}

impl BackendKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LocalPack => "local_pack",
            Self::LocalKiri => "local_kiri",
            Self::ExternalTermux => "external_termux",
            Self::AvfLinux => "avf_linux",
            Self::RemoteSsh => "remote_ssh",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "local_kiri" | "kiri" => Self::LocalKiri,
            "external_termux" | "termux" => Self::ExternalTermux,
            "avf_linux" | "avf" => Self::AvfLinux,
            "remote_ssh" | "ssh" => Self::RemoteSsh,
            _ => Self::LocalPack,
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
}

#[async_trait]
pub trait ExecutionBackend: Send + Sync {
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
}
