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

/// C1 (D-021): AVF is deferred in v1; the row stays listed but is always `unavailable` with this reason.
const AVF_DEFERRED_REASON: &str = "AVF Linux: hoãn v1 — Tầng 3 SSH thay thế";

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

/// Official Debian image the PRoot rootfs is built from (Design 3.1); `OciPuller` selects linux/arm64/v8.
const PROOT_IMAGE_REPOSITORY: &str = "library/debian";
const PROOT_IMAGE_TAG: &str = "trixie-slim";

/// C14 / P2-07: `proot.provision { flavor }` (extensions channel). Sideload only (I-1): any other flavor is
/// refused before the network or the disk is touched. Reports the real backend state afterwards, which
/// stays `needs_setup` until `ac-setup-debian` has run inside the guest.
pub async fn proot_provision(
    daemon: &CoreDaemon,
    param: &serde_json::Value,
) -> Result<serde_json::Value, ac_zcode_bridge::RpcError> {
    let flavor = param
        .get("flavor")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    if !flavor.trim().eq_ignore_ascii_case("sideload") {
        return Err(ac_zcode_bridge::RpcError::with_code(
            "RuntimeError",
            "PRoot Linux is only available in the sideload flavor (I-1)",
            "NOT_AVAILABLE_ON_PLAY",
        ));
    }
    daemon
        .provision_proot(
            std::sync::Arc::new(ac_backend::oci::HttpRegistry::docker_hub()),
            PROOT_IMAGE_REPOSITORY,
            PROOT_IMAGE_TAG,
        )
        .await
        .map_err(crate::hosts_rpc::map_err)?;
    let state = match daemon.backend_router.resolve(BackendKind::ProotLinux) {
        Ok(backend) => {
            entry_from_status(BackendKind::ProotLinux.as_str(), backend.status().await).state
        }
        Err(err) => format!("unavailable: {err}"),
    };
    Ok(serde_json::json!({ "provisioned": true, "state": state }))
}

fn workspace_root_of(
    daemon: &CoreDaemon,
    workspace_id: &str,
) -> Result<PathBuf, ac_zcode_bridge::RpcError> {
    let ws = daemon
        .storage
        .get_workspace(workspace_id)
        .map_err(|e| ac_zcode_bridge::RpcError::internal(e.to_string()))?
        .ok_or_else(|| {
            ac_zcode_bridge::RpcError::invalid_params(format!("unknown workspace `{workspace_id}`"))
        })?;
    Ok(PathBuf::from(ws.root_path))
}

fn rpc_str<'a>(param: &'a serde_json::Value, key: &str) -> &'a str {
    param
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
}

/// C14 / P4-04: `escalation.list | escalation.confirm | escalation.dismiss` (extensions channel).
/// Proposals come from real failed T1 commands recorded by the routed backend; only `confirm` writes
/// `.androidcode/compat.json` (Design 2.4). The play flavor never records any, so its list is empty.
pub async fn escalation_call(
    daemon: &CoreDaemon,
    method: &str,
    param: &serde_json::Value,
) -> Result<serde_json::Value, ac_zcode_bridge::RpcError> {
    let inbox = daemon.backend_router.escalations();
    match method {
        "escalation.list" => {
            let workspaces = daemon.storage.list_workspaces().unwrap_or_default();
            let pending: Vec<serde_json::Value> = inbox
                .pending()
                .into_iter()
                .map(|p| {
                    let workspace_id = workspaces
                        .iter()
                        .find(|w| Path::new(&w.root_path) == p.workspace_root)
                        .map(|w| w.id.clone());
                    serde_json::json!({
                        "workspaceId": workspace_id,
                        "cwd": p.proposal.cwd.as_str(),
                        "from": p.proposal.from.as_str(),
                        "to": p.proposal.to.as_str(),
                        "signature": p.proposal.signature,
                        "prompt": p.proposal.prompt,
                    })
                })
                .collect();
            Ok(serde_json::json!({ "pending": pending }))
        }
        "escalation.confirm" => {
            let root = workspace_root_of(daemon, rpc_str(param, "workspaceId"))?;
            let fs = ac_backend::LocalFs::new(root.clone());
            let done = inbox
                .confirm(&fs, &root, rpc_str(param, "cwd"))
                .await
                .map_err(crate::hosts_rpc::map_err)?;
            Ok(serde_json::json!({
                "confirmed": true,
                "cwd": done.cwd.as_str(),
                "to": done.to.as_str(),
            }))
        }
        "escalation.dismiss" => {
            let root = workspace_root_of(daemon, rpc_str(param, "workspaceId"))?;
            let dismissed = inbox.dismiss(&root, rpc_str(param, "cwd"));
            Ok(serde_json::json!({ "dismissed": dismissed }))
        }
        other => Err(ac_zcode_bridge::RpcError::method_not_found(other)),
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
