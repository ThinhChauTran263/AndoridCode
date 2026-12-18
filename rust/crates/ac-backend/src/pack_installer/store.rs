//! On-disk state of the atomic pack installer: `db.json` (installed packs and
//! the file ownership refcounts derive from), `journal.json` and `txn/`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::types::{JournalPhase, PackInstallError};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct PackRecord {
    pub version: String,
    /// Prefix-relative path -> lowercase hex SHA-256 of the installed bytes.
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Db {
    pub packs: BTreeMap<String, PackRecord>,
}

impl Db {
    /// Number of installed packs that own `path`.
    pub fn refcount(&self, path: &str) -> usize {
        self.packs
            .values()
            .filter(|r| r.files.contains_key(path))
            .count()
    }

    /// First pack other than `except` that owns `path`, with its hash.
    pub fn other_owner(&self, path: &str, except: &str) -> Option<(&str, &str)> {
        self.packs
            .iter()
            .filter(|(name, _)| name.as_str() != except)
            .find_map(|(name, r)| r.files.get(path).map(|h| (name.as_str(), h.as_str())))
    }
}

/// File-level plan of one transaction, recorded in the journal at `Staged`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Plan {
    /// Staged files moved into the prefix at `Promoted`.
    pub promote: Vec<String>,
    /// Pre-existing prefix files moved to `txn/backup` (replaced or removed).
    pub backed_up: Vec<String>,
    /// Prefix files that did not exist before this transaction.
    pub created: Vec<String>,
    /// Database written to `db.json` at `DbUpdated`.
    pub new_db: Db,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Journal {
    pub format: u32,
    pub pack_name: String,
    pub phase: JournalPhase,
    pub db_existed: bool,
    pub plan: Option<Plan>,
}

pub(super) struct StatePaths {
    root: PathBuf,
}

impl StatePaths {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
        }
    }

    pub fn db(&self) -> PathBuf {
        self.root.join("db.json")
    }

    pub fn journal(&self) -> PathBuf {
        self.root.join("journal.json")
    }

    pub fn txn(&self) -> PathBuf {
        self.root.join("txn")
    }

    pub fn staging(&self) -> PathBuf {
        self.txn().join("staging")
    }

    pub fn backup(&self) -> PathBuf {
        self.txn().join("backup")
    }

    pub fn db_backup(&self) -> PathBuf {
        self.txn().join("db.json.bak")
    }
}

pub(super) fn state_err(e: impl std::fmt::Display) -> PackInstallError {
    PackInstallError::State(e.to_string())
}

pub(super) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, PackInstallError> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| state_err(format!("{}: {e}", path.display()))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), PackInstallError> {
    let bytes = serde_json::to_vec_pretty(value).map_err(state_err)?;
    write_atomic(path, &bytes)
}

/// Write-to-temp, fsync, rename: readers see either the old or new bytes.
pub(super) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), PackInstallError> {
    let parent = path
        .parent()
        .ok_or_else(|| state_err("state path has no parent"))?;
    fs::create_dir_all(parent)?;
    let tmp = path.with_extension("tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    sync_dir(parent);
    Ok(())
}

#[cfg(unix)]
fn sync_dir(dir: &Path) {
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_dir(_dir: &Path) {}

pub(super) fn load_db(paths: &StatePaths) -> Result<Db, PackInstallError> {
    Ok(read_json(&paths.db())?.unwrap_or_default())
}

/// Moves `from_root/rel` to `to_root/rel`, creating parent directories.
pub(super) fn move_rel(
    from_root: &Path,
    to_root: &Path,
    rel: &str,
) -> Result<(), PackInstallError> {
    let to = to_root.join(rel);
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(from_root.join(rel), to)?;
    Ok(())
}

pub(super) fn remove_file_if_exists(path: &Path) -> Result<(), PackInstallError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn remove_dir_all_if_exists(path: &Path) -> Result<(), PackInstallError> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Removes now-empty parent directories of `root/rel`, never `root` itself.
pub(super) fn prune_empty_parents(root: &Path, rel: &str) {
    let mut cur = root.join(rel);
    while let Some(parent) = cur.parent() {
        if parent == root || !parent.starts_with(root) || fs::remove_dir(parent).is_err() {
            break;
        }
        cur = parent.to_path_buf();
    }
}
