//! Device-side baseline manifest (`.androidcode/sync-manifest.json`): path -> SHA-256 of the
//! content both ends agreed on at the end of the last sync pass. Never leaves the device.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::engine::SyncError;
use super::{is_excluded, SYNC_MANIFEST_PATH};
use crate::fs::{FsError, WorkspaceFs, WsPath};

const MANIFEST_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    files: BTreeMap<String, String>,
}

/// Loads the baseline; a missing manifest means "never synced" (empty baseline).
pub(super) async fn load_manifest<F: WorkspaceFs + ?Sized>(
    fs: &F,
) -> Result<BTreeMap<WsPath, String>, SyncError> {
    let raw = match fs.read(&WsPath::parse(SYNC_MANIFEST_PATH)?).await {
        Ok(raw) => raw,
        Err(FsError::NotFound(_)) => return Ok(BTreeMap::new()),
        Err(e) => return Err(e.into()),
    };
    let m: Manifest =
        serde_json::from_slice(&raw).map_err(|e| SyncError::Manifest(e.to_string()))?;
    if m.version != MANIFEST_VERSION {
        return Err(SyncError::Manifest(format!(
            "unsupported manifest version {}",
            m.version
        )));
    }
    let mut out = BTreeMap::new();
    for (k, v) in m.files {
        let p = WsPath::parse(&k)?;
        if !is_excluded(&p) {
            out.insert(p, v);
        }
    }
    Ok(out)
}

/// Atomically replaces the baseline with `files`.
pub(super) async fn save_manifest<F: WorkspaceFs + ?Sized>(
    fs: &F,
    files: &BTreeMap<WsPath, String>,
) -> Result<(), SyncError> {
    let m = Manifest {
        version: MANIFEST_VERSION,
        files: files
            .iter()
            .map(|(p, h)| (p.as_str().to_string(), h.clone()))
            .collect(),
    };
    let body = serde_json::to_vec_pretty(&m).map_err(|e| SyncError::Manifest(e.to_string()))?;
    fs.write_atomic(&WsPath::parse(SYNC_MANIFEST_PATH)?, &body)
        .await?;
    Ok(())
}
