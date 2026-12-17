//! P3-01: `ContainerRuntime` (None / Docker / Podman / Kiri) and `ContainerSpec`.
//!
//! Container commands run on the *remote host* through `SshCore::exec`; nothing here ever starts
//! a container on the local machine.
//!
//! * Docker / Podman: argv is built purely from a validated `ContainerSpec` (`command.rs`) and
//!   every word is shell-escaped. Mounts are `WsPath`s inside the workspace (I-6) and are
//!   re-checked on the host (symlink escape, missing source) before anything is created. Images
//!   follow the I-7 digest policy (`ImageRef`, `ImagePolicy`); a digest pull is verified against
//!   `RepoDigests`.
//! * Kiri: UNVERIFIED. Upstream (`libracoder/kiri`, Apache-2.0) was read from source/README only;
//!   no `kiri` binary could be run to check `--help`, and it is a local desktop daemon, not
//!   something verified on an SSH host. So there is no adapter: `ContainerRuntime::Kiri` returns
//!   `ContainerError::KiriUnverified` (`container.kiri_unverified`) and is never preferred or
//!   reported ready. `BackendKind::LocalKiri` stays deprecated and unroutable (I-10).

mod command;
mod docker;
mod host;
mod podman;
mod spec;

pub use command::ContainerCommand;
pub use host::{ContainerHost, PullOutcome};
pub use spec::{ContainerMount, ContainerSpec, ImagePolicy, ImageRef, NetworkPolicy};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fs::FsError;
use crate::{BackendError, BackendErrorCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContainerRuntime {
    None,
    Docker,
    Podman,
    /// Declared for the type system only; always refused (see module docs).
    Kiri,
}

impl ContainerRuntime {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Docker => "docker",
            Self::Podman => "podman",
            Self::Kiri => "kiri",
        }
    }

    /// Binary name on the host for runtimes that have a verified CLI adapter.
    pub fn cli_name(self) -> Option<&'static str> {
        self.cli().ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeAvailability {
    /// CLI not found on the host.
    Absent,
    /// CLI present but not usable (daemon down, permission denied, timeout...).
    Unusable {
        detail: String,
    },
    Ready {
        version: String,
    },
}

/// What the host offers. `kiri_cli_present` is informational only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeProbe {
    pub docker: RuntimeAvailability,
    pub podman: RuntimeAvailability,
    pub kiri_cli_present: bool,
}

impl RuntimeProbe {
    /// Docker first, then Podman, otherwise `None`. Never `Kiri` (unverified).
    pub fn preferred(&self) -> ContainerRuntime {
        if matches!(self.docker, RuntimeAvailability::Ready { .. }) {
            ContainerRuntime::Docker
        } else if matches!(self.podman, RuntimeAvailability::Ready { .. }) {
            ContainerRuntime::Podman
        } else {
            ContainerRuntime::None
        }
    }
}

#[derive(Debug, Clone, Error)]
pub enum ContainerError {
    #[error("invalid container spec: {0}")]
    InvalidSpec(String),
    #[error("image {0:?} is not pinned by digest (I-7 requires name@sha256:<hex>)")]
    ImageDigestRequired(String),
    #[error("no container runtime selected")]
    NoRuntime,
    #[error(
        "kiri runtime is UNVERIFIED: no adapter (CLI/--help not verified on a real binary), see .agent/evidence/P3-01/REPORT.md"
    )]
    KiriUnverified,
    #[error("{runtime:?} runtime unavailable on host: {detail}")]
    RuntimeUnavailable {
        runtime: ContainerRuntime,
        detail: String,
    },
    #[error("mount source {0:?} resolves outside the workspace root (I-6)")]
    MountOutsideWorkspace(String),
    #[error("mount source {0:?} does not exist on the host")]
    MountSourceMissing(String),
    #[error("workspace root does not exist or is not a directory on the host")]
    WorkspaceRootMissing,
    #[error("pulled image digest mismatch: expected {expected}, host reports {found:?}")]
    DigestMismatch {
        expected: String,
        found: Vec<String>,
    },
    #[error("container {command} failed with exit code {exit_code}: {stderr}")]
    CommandFailed {
        command: &'static str,
        exit_code: i32,
        stderr: String,
    },
    #[error("host command error: {0}")]
    Host(String),
}

impl ContainerError {
    /// Stable machine-readable code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidSpec(_) => "container.invalid_spec",
            Self::ImageDigestRequired(_) => "container.image_digest_required",
            Self::NoRuntime => "container.no_runtime",
            Self::KiriUnverified => "container.kiri_unverified",
            Self::RuntimeUnavailable { .. } => "container.runtime_unavailable",
            Self::MountOutsideWorkspace(_) => "container.mount_outside_workspace",
            Self::MountSourceMissing(_) => "container.mount_source_missing",
            Self::WorkspaceRootMissing => "container.workspace_root_missing",
            Self::DigestMismatch { .. } => "container.digest_mismatch",
            Self::CommandFailed { .. } => "container.command_failed",
            Self::Host(_) => "container.host_error",
        }
    }
}

impl From<ContainerError> for BackendError {
    fn from(err: ContainerError) -> Self {
        let message = format!("{}: {err}", err.code());
        match err {
            ContainerError::NoRuntime
            | ContainerError::KiriUnverified
            | ContainerError::RuntimeUnavailable { .. } => {
                Self::coded(BackendErrorCode::SetupRequired, message)
            }
            ContainerError::DigestMismatch { .. } | ContainerError::ImageDigestRequired(_) => {
                Self::coded(BackendErrorCode::IntegrityFailed, message)
            }
            ContainerError::MountOutsideWorkspace(path) => Self::Fs(FsError::PathEscape(path)),
            _ => Self::Exec(message),
        }
    }
}
