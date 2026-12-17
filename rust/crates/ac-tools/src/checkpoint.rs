//! Isolated turn checkpoints & 1-tap rollback working identically on Git and non-Git workspaces
//! without ever modifying the user's `.git` repository history.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ac_backend::{FsError, WorkspaceFs, WsPath};
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Files larger than this are not captured in checkpoint snapshots (local and remote paths).
const CHECKPOINT_MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// Listing depth for the `WorkspaceFs` snapshot path (same as remote `glob`/`repo_map`).
const CHECKPOINT_FS_LIST_DEPTH: u8 = 32;

/// Directory names never captured in checkpoints (same set as the local walker's filter).
fn is_checkpoint_skipped_dir(name: &str) -> bool {
    matches!(
        name,
        ".git" | ".androidcode" | "node_modules" | "target" | ".venv" | "__pycache__"
    )
}

fn fs_to_io(e: FsError) -> std::io::Error {
    match e {
        FsError::Io(io) => io,
        FsError::NotFound(p) => std::io::Error::new(std::io::ErrorKind::NotFound, p),
        FsError::InvalidPath { .. } | FsError::PathEscape(_) => {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, e.to_string())
        }
        other => std::io::Error::other(other.to_string()),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileDiffStat {
    pub relative_path: String,
    pub status: String, // "A", "M", "D"
    pub lines_added: u32,
    pub lines_removed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointManifest {
    pub checkpoint_id: String,
    pub turn_id: String,
    pub files: BTreeMap<String, String>, // relative_path -> sha256 blob key
}

#[derive(Debug, Clone)]
pub struct CheckpointDiffReport {
    pub files: Vec<FileDiffStat>,
    pub total_added: u32,
    pub total_removed: u32,
    pub unified_diff: String,
}

pub struct CheckpointStore {
    store_root: PathBuf,
}

impl CheckpointStore {
    pub fn new(store_root: PathBuf) -> Self {
        Self { store_root }
    }

    fn blobs_dir(&self) -> PathBuf {
        self.store_root.join("blobs")
    }

    fn manifests_dir(&self) -> PathBuf {
        self.store_root.join("manifests")
    }

    fn collect_workspace_files(
        workspace_root: &Path,
    ) -> std::io::Result<BTreeMap<String, Vec<u8>>> {
        let mut map = BTreeMap::new();
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
        let walker = WalkBuilder::new(workspace_root)
            .hidden(false)
            .git_ignore(true)
            .filter_entry(|e| {
                !e.file_name()
                    .to_str()
                    .is_some_and(is_checkpoint_skipped_dir)
            })
            .build();

        for dent_res in walker {
            let Ok(dent) = dent_res else { continue };
            if !dent.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            let meta = dent.metadata().ok();
            // Skip huge binary artifacts > 4 MiB in checkpoint snapshots
            if meta.map(|m| m.len()).unwrap_or(0) > CHECKPOINT_MAX_FILE_BYTES {
                continue;
            }
            let rel = dent
                .path()
                .strip_prefix(workspace_root)
                .unwrap_or(dent.path())
                .to_string_lossy()
                .replace('\\', "/");
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
            if let Ok(bytes) = std::fs::read(dent.path()) {
                map.insert(rel, bytes);
            }
        }
        Ok(map)
    }

    /// P2-03 lát 4: the same file set as [`Self::collect_workspace_files`], read through
    /// `WorkspaceFs` (remote workspaces without `LOCAL_FS`). Symlinks are skipped like the local
    /// walker (which does not follow links); `.gitignore` is not consulted (see D-011).
    async fn collect_workspace_files_fs(
        fs: &dyn WorkspaceFs,
    ) -> std::io::Result<BTreeMap<String, Vec<u8>>> {
        let entries = fs
            .list(&WsPath::root(), CHECKPOINT_FS_LIST_DEPTH)
            .await
            .map_err(fs_to_io)?;
        let mut map = BTreeMap::new();
        for entry in entries {
            let rel = entry.path.as_str();
            if entry.is_dir
                || entry.is_symlink
                || entry.size > CHECKPOINT_MAX_FILE_BYTES
                || rel.split('/').any(is_checkpoint_skipped_dir)
            {
                continue;
            }
            if let Ok(bytes) = fs.read(&entry.path).await {
                map.insert(rel.to_string(), bytes);
            }
        }
        Ok(map)
    }

    /// Captures a content-addressed snapshot of the workspace before an agent turn mutates files.
    pub fn create_snapshot(
        &self,
        workspace_root: &Path,
        turn_id: &str,
    ) -> std::io::Result<CheckpointManifest> {
        let files = Self::collect_workspace_files(workspace_root)?;
        self.store_snapshot(files, turn_id)
    }

    /// P2-03 lát 4: [`Self::create_snapshot`] for a workspace reached through `WorkspaceFs`.
    /// Blobs and manifests still live in the app-private checkpoint store (allowlist (b)).
    pub async fn create_snapshot_fs(
        &self,
        fs: &dyn WorkspaceFs,
        turn_id: &str,
    ) -> std::io::Result<CheckpointManifest> {
        let files = Self::collect_workspace_files_fs(fs).await?;
        self.store_snapshot(files, turn_id)
    }

    fn store_snapshot(
        &self,
        files: BTreeMap<String, Vec<u8>>,
        turn_id: &str,
    ) -> std::io::Result<CheckpointManifest> {
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt store
        {
            std::fs::create_dir_all(self.blobs_dir())?;
            std::fs::create_dir_all(self.manifests_dir())?;
        }

        let mut index = BTreeMap::new();

        for (rel, bytes) in files {
            let oid = hex::encode(Sha256::digest(&bytes));
            let blob_path = self.blobs_dir().join(&oid);
            if !blob_path.exists() {
                #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt blobs
                std::fs::write(&blob_path, &bytes)?;
            }
            index.insert(rel, oid);
        }

        let manifest = CheckpointManifest {
            checkpoint_id: Uuid::now_v7().to_string(),
            turn_id: turn_id.to_string(),
            files: index,
        };
        let manifest_path = self
            .manifests_dir()
            .join(format!("{}.json", manifest.checkpoint_id));
        let json = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| std::io::Error::other(format!("serialize manifest: {e}")))?;
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt manifests
        std::fs::write(manifest_path, json)?;
        Ok(manifest)
    }

    pub fn load_manifest(&self, checkpoint_id: &str) -> std::io::Result<CheckpointManifest> {
        let path = self.manifests_dir().join(format!("{checkpoint_id}.json"));
        #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt manifests
        let bytes = std::fs::read(path)?;
        serde_json::from_slice(&bytes)
            .map_err(|e| std::io::Error::other(format!("parse manifest: {e}")))
    }

    /// Computes line-level diff stats and unified diff between saved checkpoint and current workspace.
    pub fn diff_against_workspace(
        &self,
        checkpoint_id: &str,
        workspace_root: &Path,
    ) -> std::io::Result<CheckpointDiffReport> {
        let before = self.load_manifest(checkpoint_id)?;
        let current = Self::collect_workspace_files(workspace_root)?;
        Ok(self.diff_report(&before, &current))
    }

    /// P2-03 lát 4: [`Self::diff_against_workspace`] for a workspace reached through `WorkspaceFs`.
    pub async fn diff_against_fs(
        &self,
        checkpoint_id: &str,
        fs: &dyn WorkspaceFs,
    ) -> std::io::Result<CheckpointDiffReport> {
        let before = self.load_manifest(checkpoint_id)?;
        let current = Self::collect_workspace_files_fs(fs).await?;
        Ok(self.diff_report(&before, &current))
    }

    fn diff_report(
        &self,
        before: &CheckpointManifest,
        current: &BTreeMap<String, Vec<u8>>,
    ) -> CheckpointDiffReport {
        let mut all_paths: BTreeSet<String> = before.files.keys().cloned().collect();
        for k in current.keys() {
            all_paths.insert(k.clone());
        }

        let mut stats = Vec::new();
        let mut total_added = 0u32;
        let mut total_removed = 0u32;
        let mut unified = String::new();

        for rel in all_paths {
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt blobs
            let old_bytes = before
                .files
                .get(&rel)
                .and_then(|oid| std::fs::read(self.blobs_dir().join(oid)).ok());
            let new_bytes = current.get(&rel);

            match (old_bytes, new_bytes) {
                (None, Some(nb)) => {
                    let text = String::from_utf8_lossy(nb);
                    let added = text.lines().count() as u32;
                    total_added += added;
                    stats.push(FileDiffStat {
                        relative_path: rel.clone(),
                        status: "A".into(),
                        lines_added: added,
                        lines_removed: 0,
                    });
                    unified.push_str(&format!("--- /dev/null\n+++ b/{rel}\n"));
                    for l in text.lines() {
                        unified.push_str(&format!("+{l}\n"));
                    }
                }
                (Some(ob), None) => {
                    let text = String::from_utf8_lossy(&ob);
                    let removed = text.lines().count() as u32;
                    total_removed += removed;
                    stats.push(FileDiffStat {
                        relative_path: rel.clone(),
                        status: "D".into(),
                        lines_added: 0,
                        lines_removed: removed,
                    });
                    unified.push_str(&format!("--- a/{rel}\n+++ /dev/null\n"));
                    for l in text.lines() {
                        unified.push_str(&format!("-{l}\n"));
                    }
                }
                (Some(ob), Some(nb)) if ob != *nb => {
                    let old_s = String::from_utf8_lossy(&ob);
                    let new_s = String::from_utf8_lossy(nb);
                    let old_lines: Vec<&str> = old_s.lines().collect();
                    let new_lines: Vec<&str> = new_s.lines().collect();
                    let (added, removed, hunk) = simple_line_diff(&rel, &old_lines, &new_lines);
                    total_added += added;
                    total_removed += removed;
                    stats.push(FileDiffStat {
                        relative_path: rel,
                        status: "M".into(),
                        lines_added: added,
                        lines_removed: removed,
                    });
                    unified.push_str(&hunk);
                }
                _ => {}
            }
        }

        CheckpointDiffReport {
            files: stats,
            total_added,
            total_removed,
            unified_diff: unified,
        }
    }

    /// P2-03 lát 4: [`Self::rollback`] for a workspace reached through `WorkspaceFs`: files added
    /// since the checkpoint are removed, modified/deleted ones are rewritten (`write_atomic`).
    pub async fn rollback_fs(
        &self,
        checkpoint_id: &str,
        fs: &dyn WorkspaceFs,
    ) -> std::io::Result<u32> {
        let before = self.load_manifest(checkpoint_id)?;
        let current = Self::collect_workspace_files_fs(fs).await?;
        let mut restored_count = 0u32;

        for rel in current.keys() {
            if !before.files.contains_key(rel) {
                let p = WsPath::parse(rel).map_err(fs_to_io)?;
                fs.remove(&p, false).await.map_err(fs_to_io)?;
                restored_count += 1;
            }
        }

        for (rel, oid) in &before.files {
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt blobs
            let blob = std::fs::read(self.blobs_dir().join(oid))?;
            let needs_write = current.get(rel).map(|cur| cur != &blob).unwrap_or(true);
            if needs_write {
                let p = WsPath::parse(rel).map_err(fs_to_io)?;
                fs.write_atomic(&p, &blob).await.map_err(fs_to_io)?;
                restored_count += 1;
            }
        }

        Ok(restored_count)
    }

    /// P2-03 lát 4: [`Self::restore_file`] for a workspace reached through `WorkspaceFs`.
    /// `relative_path` must be a valid `WsPath` (no `..` escape, not absolute — I-6).
    pub async fn restore_file_fs(
        &self,
        checkpoint_id: &str,
        relative_path: &str,
        fs: &dyn WorkspaceFs,
    ) -> std::io::Result<bool> {
        let normalized = relative_path.replace('\\', "/");
        let manifest = self.load_manifest(checkpoint_id)?;
        let target = WsPath::parse(&normalized).map_err(fs_to_io)?;
        if let Some(oid) = manifest.files.get(&normalized) {
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt blobs
            let blob = std::fs::read(self.blobs_dir().join(oid))?;
            fs.write_atomic(&target, &blob).await.map_err(fs_to_io)?;
            return Ok(true);
        }
        match fs.stat(&target).await {
            Ok(_) => {
                fs.remove(&target, false).await.map_err(fs_to_io)?;
                Ok(true)
            }
            Err(FsError::NotFound(_)) => Ok(false),
            Err(e) => Err(fs_to_io(e)),
        }
    }

    /// 1-Tap Rollback: restores the exact pre-turn file tree (reverting edits, restoring deleted
    /// files, and deleting newly added files) without touching `.git`.
    pub fn rollback(&self, checkpoint_id: &str, workspace_root: &Path) -> std::io::Result<u32> {
        let before = self.load_manifest(checkpoint_id)?;
        let current = Self::collect_workspace_files(workspace_root)?;
        let mut restored_count = 0u32;

        // Remove files added during the turn
        for rel in current.keys() {
            if !before.files.contains_key(rel) {
                let p = workspace_root.join(rel);
                if p.exists() {
                    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
                    std::fs::remove_file(&p)?;
                    restored_count += 1;
                }
            }
        }

        // Restore modified or deleted files to exact pre-turn bytes
        for (rel, oid) in &before.files {
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt blobs
            let blob = std::fs::read(self.blobs_dir().join(oid))?;
            let needs_write = current.get(rel).map(|cur| cur != &blob).unwrap_or(true);
            if needs_write {
                let p = workspace_root.join(rel);
                if let Some(parent) = p.parent() {
                    #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
                    std::fs::create_dir_all(parent)?;
                }
                #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
                std::fs::write(&p, &blob)?;
                restored_count += 1;
            }
        }

        Ok(restored_count)
    }

    /// Restores a single workspace-relative file to its exact state in `checkpoint_id`
    /// (writing via temp-file + rename if present in snapshot, or deleting if absent in snapshot).
    pub fn restore_file(
        &self,
        checkpoint_id: &str,
        relative_path: &str,
        workspace_root: &Path,
    ) -> std::io::Result<bool> {
        let normalized = relative_path.replace('\\', "/");
        let manifest = self.load_manifest(checkpoint_id)?;
        let target = workspace_root.join(&normalized);
        if let Some(oid) = manifest.files.get(&normalized) {
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (b) ckpt blobs
            let blob = std::fs::read(self.blobs_dir().join(oid))?;
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
            {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let tmp = target.with_extension("ac_restore.tmp");
                std::fs::write(&tmp, &blob)?;
                if target.exists() {
                    let _ = std::fs::remove_file(&target);
                }
                if std::fs::rename(&tmp, &target).is_err() {
                    std::fs::write(&target, &blob)?;
                    let _ = std::fs::remove_file(&tmp);
                }
            }
            Ok(true)
        } else if target.exists() {
            #[allow(clippy::disallowed_methods)] // ALLOWLIST(runtime-4-tier): (a) P2-03 fs
            std::fs::remove_file(&target)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

fn simple_line_diff(rel: &str, old_lines: &[&str], new_lines: &[&str]) -> (u32, u32, String) {
    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < (old_lines.len() - prefix)
        && suffix < (new_lines.len() - prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let removed_slice = &old_lines[prefix..old_lines.len() - suffix];
    let added_slice = &new_lines[prefix..new_lines.len() - suffix];
    let mut out = format!(
        "--- a/{rel}\n+++ b/{rel}\n@@ -{},{} +{},{} @@\n",
        prefix + 1,
        removed_slice.len(),
        prefix + 1,
        added_slice.len()
    );
    for l in removed_slice {
        out.push_str(&format!("-{l}\n"));
    }
    for l in added_slice {
        out.push_str(&format!("+{l}\n"));
    }
    (added_slice.len() as u32, removed_slice.len() as u32, out)
}
