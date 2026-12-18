//! P3-04 Local-first + Sync (design 4.3, plan 4.5 / Dot 3).
//!
//! The device keeps the working copy; the host is reconciled by a **three-way SHA-256 diff**
//! (local hashes vs. batched host `sha256sum` hashes vs. the last-synced baseline manifest).
//! Only changed files move. Both ends are accessed exclusively through [`WorkspaceFs`]
//! (I-5) and every path is a [`WsPath`] (I-6).
//!
//! Conflict policy (both sides changed since the baseline): the **host version wins** and the
//! local bytes are preserved next to it as `<path>.conflict-<unix_ms>`. Conflict copies and
//! the manifest never leave the device.
//!
//! [`WorkspaceFs`]: crate::fs::WorkspaceFs

mod engine;
mod host_hash;
mod manifest;

pub use engine::{sync_local_first, SyncConflict, SyncError, SyncReport};
pub use host_hash::{
    parse_sha256sum_output, HostHashRun, HostHasher, SshSha256Hasher, HOST_HASH_BATCH_MAX_BYTES,
    HOST_HASH_BATCH_MAX_FILES,
};

use std::collections::{BTreeMap, BTreeSet};

use crate::fs::WsPath;

/// Device-side baseline manifest (path -> SHA-256 of the last synced content).
pub const SYNC_MANIFEST_PATH: &str = ".androidcode/sync-manifest.json";

/// Directory names never synced, at any depth.
pub const SYNC_EXCLUDED_DIRS: &[&str] = &["node_modules", "target", ".venv", "dist"];

/// Git object store prefix never synced (pack data is rebuilt by git on the host).
pub const SYNC_EXCLUDED_PREFIX: &str = ".git/objects";

/// Marker inserted between the original file name and the conflict timestamp.
pub const CONFLICT_MARKER: &str = ".conflict-";

/// Per-path reconciliation decision produced by [`plan_sync`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    /// Same content on both sides.
    InSync,
    /// Only the device changed (or the file is new on the device): upload.
    Push,
    /// Only the host changed (or host wins over a local deletion): download.
    Pull,
    /// Both sides diverged from the baseline: keep host, save local as `.conflict-<ts>`.
    Conflict,
    /// Deleted on the device, unchanged on the host: delete on the host.
    DeleteHost,
    /// Deleted on the host, unchanged on the device: delete on the device.
    DeleteLocal,
    /// Gone on both sides: drop from the manifest.
    Forget,
}

/// `true` when `p` must never be synced (heavy dirs, git objects, manifest, conflict copies).
pub fn is_excluded(p: &WsPath) -> bool {
    let s = p.as_str();
    if s == SYNC_MANIFEST_PATH {
        return true;
    }
    if s == SYNC_EXCLUDED_PREFIX || s.starts_with(&format!("{SYNC_EXCLUDED_PREFIX}/")) {
        return true;
    }
    let comps: Vec<&str> = s.split('/').collect();
    let Some((name, dirs)) = comps.split_last() else {
        return false;
    };
    if dirs.iter().any(|d| SYNC_EXCLUDED_DIRS.contains(d)) {
        return true;
    }
    is_conflict_copy_name(name)
}

/// `name.conflict-<digits>` with a non-empty original name.
fn is_conflict_copy_name(name: &str) -> bool {
    match name.rfind(CONFLICT_MARKER) {
        Some(idx) if idx > 0 => {
            let ts = &name[idx + CONFLICT_MARKER.len()..];
            !ts.is_empty() && ts.bytes().all(|b| b.is_ascii_digit())
        }
        _ => false,
    }
}

/// Three-way diff over hash maps. Pure function: no I/O.
pub fn plan_sync(
    local: &BTreeMap<WsPath, String>,
    host: &BTreeMap<WsPath, String>,
    base: &BTreeMap<WsPath, String>,
) -> BTreeMap<WsPath, SyncAction> {
    let all: BTreeSet<&WsPath> = local.keys().chain(host.keys()).chain(base.keys()).collect();
    all.into_iter()
        .map(|p| (p.clone(), classify(local.get(p), host.get(p), base.get(p))))
        .collect()
}

fn classify(l: Option<&String>, h: Option<&String>, b: Option<&String>) -> SyncAction {
    match (l, h) {
        (Some(l), Some(h)) if l == h => SyncAction::InSync,
        (Some(l), Some(h)) => {
            if b == Some(h) {
                SyncAction::Push
            } else if b == Some(l) {
                SyncAction::Pull
            } else {
                SyncAction::Conflict
            }
        }
        (Some(l), None) => match b {
            None => SyncAction::Push,
            Some(b) if b == l => SyncAction::DeleteLocal,
            Some(_) => SyncAction::Conflict,
        },
        (None, Some(h)) => match b {
            Some(b) if b == h => SyncAction::DeleteHost,
            _ => SyncAction::Pull,
        },
        (None, None) => SyncAction::Forget,
    }
}
