//! P2-09: RPC handlers behind Settings -> Runtime Environments and Settings -> Storage.
//!
//! - `RuntimeStatus` reports the real `ExecutionBackend::status()` of every backend the flavor may
//!   show. A backend that cannot be resolved is reported as `unavailable` with the router's reason;
//!   nothing here ever fabricates `ready`.
//! - `StorageUsage` measures real directories on disk (no estimates).
//! - `StorageClear` only clears the ESM cache (same operation as `DELETE /__ac/cache`).

use std::path::{Path, PathBuf};

use ac_backend::{BackendKind, RuntimeBackendStatus};
use ac_protocol::v1::{
    server_envelope, RuntimeBackendEntry, RuntimeStatusRequest, RuntimeStatusResponse,
    ServerEnvelope, StorageClearRequest, StorageGroupEntry, StorageUsageResponse,
};

use crate::handlers::{ack_envelope, error_envelope};
use crate::CoreDaemon;

/// Backends shown outside the sideload build. PRoot / LocalPack / Termux are never listed here.
/// C6 (D-021): Cloud is deferred for v1 (P3-02 DROPPED) and never listed; the trait stays, no provider.
const PLAY_KINDS: [BackendKind; 3] = [
    BackendKind::Instant,
    BackendKind::AvfLinux,
    BackendKind::RemoteSsh,
];

const SIDELOAD_KINDS: [BackendKind; 6] = [
    BackendKind::Instant,
    BackendKind::LocalPack,
    BackendKind::ExternalTermux,
    BackendKind::ProotLinux,
    BackendKind::AvfLinux,
    BackendKind::RemoteSsh,
];

/// C1 (D-021): AVF is deferred for v1 (P0-05 / P2-08 DROPPED); Tier 3 SSH replaces it.
/// The card stays visible but is always reported `unavailable` with this reason.
const AVF_DEFERRED_REASON: &str = "AVF deferred for v1 - use Remote SSH (Tier 3) instead";

fn kinds_for_flavor(flavor: &str) -> &'static [BackendKind] {
    if flavor.trim().eq_ignore_ascii_case("sideload") {
        &SIDELOAD_KINDS
    } else {
        &PLAY_KINDS
    }
}

fn entry_from_status(kind: &str, status: RuntimeBackendStatus) -> RuntimeBackendEntry {
    let mut entry = RuntimeBackendEntry {
        kind: kind.to_string(),
        ..Default::default()
    };
    match status {
        RuntimeBackendStatus::Ready => entry.state = "ready".into(),
        RuntimeBackendStatus::NeedsSetup { steps } => {
            entry.state = "needs_setup".into();
            entry.steps = steps
                .into_iter()
                .map(|s| format!("{}: {}", s.title, s.description))
                .collect();
        }
        RuntimeBackendStatus::Installing { progress, stage } => {
            entry.state = "installing".into();
            entry.progress = progress;
            entry.stage = stage;
        }
        RuntimeBackendStatus::Degraded { warnings } => {
            entry.state = "degraded".into();
            entry.detail = warnings.join("; ");
            entry.steps = warnings;
        }
        RuntimeBackendStatus::Unavailable { reason } => {
            entry.state = "unavailable".into();
            entry.detail = reason;
        }
        RuntimeBackendStatus::Error { code, message } => {
            entry.state = "error".into();
            entry.detail = format!("{code:?}: {message}");
        }
    }
    entry
}

pub async fn handle_runtime_status(
    daemon: &CoreDaemon,
    req_id: u64,
    req: RuntimeStatusRequest,
) -> ServerEnvelope {
    let mut backends = Vec::new();
    for kind in kinds_for_flavor(&req.flavor) {
        let name = kind.as_str();
        if matches!(kind, BackendKind::AvfLinux) {
            backends.push(entry_from_status(
                name,
                RuntimeBackendStatus::Unavailable {
                    reason: AVF_DEFERRED_REASON.to_string(),
                },
            ));
            continue;
        }
        let entry = match daemon.backend_router.resolve(*kind) {
            Ok(backend) => entry_from_status(name, backend.status().await),
            Err(err) => entry_from_status(
                name,
                RuntimeBackendStatus::Unavailable {
                    reason: err.to_string(),
                },
            ),
        };
        backends.push(entry);
    }
    let snap = daemon.supervisor.snapshot();
    ServerEnvelope {
        request_id: req_id,
        payload: Some(server_envelope::Payload::RuntimeStatus(
            RuntimeStatusResponse {
                backends,
                uid_process_count: u32::try_from(snap.last_uid_process_count).unwrap_or(u32::MAX),
                process_warn_threshold: u32::try_from(
                    crate::supervisor::PROCESS_COUNT_WARN_THRESHOLD,
                )
                .unwrap_or(u32::MAX),
                process_block_threshold: u32::try_from(
                    crate::supervisor::PROCESS_COUNT_BLOCK_THRESHOLD,
                )
                .unwrap_or(u32::MAX),
                external_kill_count: snap.external_kill_count,
            },
        )),
    }
}

/// Total size of regular files under `root` (symlinks are not followed). Returns `(bytes, exists)`.
fn dir_size(root: &Path) -> (u64, bool) {
    let Ok(meta) = std::fs::symlink_metadata(root) else {
        return (0, false);
    };
    if meta.is_file() {
        return (meta.len(), true);
    }
    if !meta.is_dir() {
        return (0, true);
    }
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if let Ok(m) = entry.metadata() {
                total = total.saturating_add(m.len());
            }
        }
    }
    (total, true)
}

#[cfg(unix)]
fn free_space(path: &Path) -> Option<(u64, u64)> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `st` is a plain-old-data struct fully written by statvfs on success; `c_path` is a
    // valid NUL-terminated string that outlives the call.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut st) };
    if rc != 0 {
        return None;
    }
    let frsize = u64::from(st.f_frsize);
    Some((
        u64::from(st.f_bavail).saturating_mul(frsize),
        u64::from(st.f_blocks).saturating_mul(frsize),
    ))
}

#[cfg(not(unix))]
fn free_space(_path: &Path) -> Option<(u64, u64)> {
    None
}

struct GroupSpec {
    id: &'static str,
    paths: Vec<PathBuf>,
    clearable: bool,
}

fn group_specs(daemon: &CoreDaemon) -> Vec<GroupSpec> {
    let files = &daemon.paths.files_dir;
    vec![
        GroupSpec {
            id: "rootfs",
            paths: vec![files.join("linux").join("distros")],
            clearable: false,
        },
        GroupSpec {
            id: "oci_image",
            paths: vec![
                files.join("linux").join("images"),
                files.join("linux").join("blobs"),
            ],
            clearable: false,
        },
        GroupSpec {
            id: "packs",
            paths: vec![
                daemon.paths.cache_dir.join("packs"),
                daemon.paths.prefix_dir(),
            ],
            clearable: false,
        },
        GroupSpec {
            id: "pnpm_store",
            paths: vec![daemon
                .paths
                .home_dir()
                .join(".local")
                .join("share")
                .join("pnpm")
                .join("store")],
            clearable: false,
        },
        GroupSpec {
            id: "esm_cache",
            paths: vec![daemon.esm_mirror.cache_dir().to_path_buf()],
            clearable: true,
        },
        GroupSpec {
            id: "projects",
            paths: vec![daemon.paths.projects_dir()],
            clearable: false,
        },
    ]
}

pub async fn handle_storage_usage(daemon: &CoreDaemon, req_id: u64) -> ServerEnvelope {
    let specs = group_specs(daemon);
    let files_dir = daemon.paths.files_dir.clone();
    let measured = tokio::task::spawn_blocking(move || {
        let groups: Vec<StorageGroupEntry> = specs
            .into_iter()
            .map(|spec| {
                let mut bytes = 0u64;
                let mut exists = false;
                for path in &spec.paths {
                    let (b, e) = dir_size(path);
                    bytes = bytes.saturating_add(b);
                    exists |= e;
                }
                StorageGroupEntry {
                    group_id: spec.id.to_string(),
                    bytes,
                    exists,
                    clearable: spec.clearable,
                }
            })
            .collect();
        (groups, free_space(&files_dir))
    })
    .await;
    let (groups, free) = match measured {
        Ok(v) => v,
        Err(e) => {
            return error_envelope(req_id, "STORAGE_SCAN_FAILED", e.to_string(), true);
        }
    };
    let (free_bytes, total_bytes, free_known) = match free {
        Some((f, t)) => (f, t, true),
        None => (0, 0, false),
    };
    ServerEnvelope {
        request_id: req_id,
        payload: Some(server_envelope::Payload::StorageUsage(
            StorageUsageResponse {
                groups,
                free_bytes,
                total_bytes,
                free_known,
            },
        )),
    }
}

pub fn handle_storage_clear(
    daemon: &CoreDaemon,
    req_id: u64,
    req: StorageClearRequest,
) -> ServerEnvelope {
    if req.group_id != "esm_cache" {
        return error_envelope(
            req_id,
            "NOT_CLEARABLE",
            format!(
                "storage group '{}' cannot be cleared from the UI",
                req.group_id
            ),
            false,
        );
    }
    match daemon.esm_mirror.clear_cache() {
        Ok(()) => ack_envelope(req_id, true, "esm_cache cleared"),
        Err(e) => error_envelope(req_id, "CLEAR_FAILED", e.to_string(), true),
    }
}
