//! Local-first sync engine: hash both ends, three-way diff against the device manifest,
//! move only changed files, resolve conflicts host-first with `.conflict-<ts>` copies.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use super::manifest::{load_manifest, save_manifest};
use super::{is_excluded, plan_sync, HostHasher, SyncAction, CONFLICT_MARKER};
use crate::fs::{FsError, WorkspaceFs, WsPath};

const WALK_DEPTH: u8 = u8::MAX;

/// Errors raised by [`sync_local_first`].
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("workspace filesystem error: {0}")]
    Fs(#[from] FsError),
    #[error("host hashing failed: {0}")]
    HostHash(String),
    #[error("sync manifest error: {0}")]
    Manifest(String),
}

/// A path where both sides diverged; the host version was kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncConflict {
    pub path: WsPath,
    /// Device-only copy of the local bytes (`<path>.conflict-<unix_ms>`).
    pub conflict_copy: WsPath,
    /// `true` when the host had deleted the file (the device copy was removed too).
    pub host_deleted: bool,
}

/// Outcome of one sync pass (paths in sorted order).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub pushed: Vec<WsPath>,
    pub pulled: Vec<WsPath>,
    pub deleted_host: Vec<WsPath>,
    pub deleted_local: Vec<WsPath>,
    pub conflicts: Vec<SyncConflict>,
    pub unchanged: usize,
    /// Host hash tool used (`sha256sum` / `shasum`); empty when the host had no files.
    pub host_hasher: String,
    pub host_hash_batches: usize,
}

/// Runs one local-first sync pass between the device (`local`) and the host (`host`).
/// Both ends go through [`WorkspaceFs`]; host hashes come from `hasher` in batches.
pub async fn sync_local_first<L, H, X>(
    local: &L,
    host: &H,
    hasher: &X,
) -> Result<SyncReport, SyncError>
where
    L: WorkspaceFs + ?Sized,
    H: WorkspaceFs + ?Sized,
    X: HostHasher + ?Sized,
{
    let base = load_manifest(local).await?;
    let local_hashes = hash_local(local).await?;
    let host_files = list_files(host).await?;
    let run = hasher.hash_files(&host_files).await?;
    let mut report = SyncReport {
        host_hasher: run.tool.clone(),
        host_hash_batches: run.batches,
        ..SyncReport::default()
    };

    let mut next: BTreeMap<WsPath, String> = BTreeMap::new();
    for (p, action) in plan_sync(&local_hashes, &run.hashes, &base) {
        match action {
            SyncAction::InSync => {
                if let Some(h) = local_hashes.get(&p) {
                    next.insert(p.clone(), h.clone());
                }
                report.unchanged += 1;
            }
            SyncAction::Push => {
                let data = local.read(&p).await?;
                host.write_atomic(&p, &data).await?;
                next.insert(p.clone(), sha256_hex(&data));
                report.pushed.push(p);
            }
            SyncAction::Pull => {
                let data = host.read(&p).await?;
                local.write_atomic(&p, &data).await?;
                next.insert(p.clone(), sha256_hex(&data));
                report.pulled.push(p);
            }
            SyncAction::Conflict => {
                let host_present = run.hashes.contains_key(&p);
                let (conflict, kept) = resolve_conflict(local, host, &p, host_present).await?;
                if let Some(h) = kept {
                    next.insert(p.clone(), h);
                }
                report.conflicts.push(conflict);
            }
            SyncAction::DeleteHost => {
                remove_if_present(host, &p).await?;
                report.deleted_host.push(p);
            }
            SyncAction::DeleteLocal => {
                remove_if_present(local, &p).await?;
                report.deleted_local.push(p);
            }
            SyncAction::Forget => {}
        }
    }
    save_manifest(local, &next).await?;
    Ok(report)
}

/// Host wins: local bytes go to a device-only `.conflict-<ts>` copy, then the device takes
/// the host state (content, or deletion). Returns the new baseline hash, if any.
async fn resolve_conflict<L, H>(
    local: &L,
    host: &H,
    p: &WsPath,
    host_present: bool,
) -> Result<(SyncConflict, Option<String>), SyncError>
where
    L: WorkspaceFs + ?Sized,
    H: WorkspaceFs + ?Sized,
{
    let mine = local.read(p).await?;
    let copy = conflict_copy_path(local, p).await?;
    local.write_atomic(&copy, &mine).await?;
    let conflict = SyncConflict {
        path: p.clone(),
        conflict_copy: copy,
        host_deleted: !host_present,
    };
    if host_present {
        let theirs = host.read(p).await?;
        local.write_atomic(p, &theirs).await?;
        Ok((conflict, Some(sha256_hex(&theirs))))
    } else {
        remove_if_present(local, p).await?;
        Ok((conflict, None))
    }
}

async fn conflict_copy_path<L: WorkspaceFs + ?Sized>(
    local: &L,
    p: &WsPath,
) -> Result<WsPath, SyncError> {
    let mut ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    loop {
        let candidate = WsPath::parse(&format!("{}{CONFLICT_MARKER}{ts}", p.as_str()))?;
        match local.stat(&candidate).await {
            Err(FsError::NotFound(_)) => return Ok(candidate),
            Ok(_) => ts += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

async fn remove_if_present<F: WorkspaceFs + ?Sized>(fs: &F, p: &WsPath) -> Result<(), SyncError> {
    match fs.remove(p, false).await {
        Ok(()) | Err(FsError::NotFound(_)) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Regular, non-excluded files under the workspace root (heavy dirs are pruned by `list`).
async fn list_files<F: WorkspaceFs + ?Sized>(fs: &F) -> Result<Vec<WsPath>, SyncError> {
    match fs.list(&WsPath::root(), WALK_DEPTH).await {
        Ok(entries) => Ok(entries
            .into_iter()
            .filter(|e| !e.is_dir && !e.is_symlink && !is_excluded(&e.path))
            .map(|e| e.path)
            .collect()),
        Err(FsError::NotFound(_)) => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

async fn hash_local<F: WorkspaceFs + ?Sized>(
    fs: &F,
) -> Result<BTreeMap<WsPath, String>, SyncError> {
    let mut out = BTreeMap::new();
    for p in list_files(fs).await? {
        match fs.read(&p).await {
            Ok(data) => {
                out.insert(p, sha256_hex(&data));
            }
            Err(FsError::NotFound(_)) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(out)
}

fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}
