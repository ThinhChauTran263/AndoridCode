//! Streaming `.tar.zst` extraction into the staging dir with strict entry
//! validation (I-6): regular files and directories only, relative paths,
//! no `..`, no absolute or drive-qualified names, no duplicate entries.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use super::types::PackInstallError;

/// Normalizes a raw archive entry name to a `/`-separated relative path.
/// Returns `None` for the archive root (`./`).
pub(super) fn safe_rel_path(raw: &[u8]) -> Result<Option<String>, PackInstallError> {
    let shown = || String::from_utf8_lossy(raw).into_owned();
    let text = std::str::from_utf8(raw).map_err(|_| PackInstallError::UnsupportedEntry(shown()))?;
    if text.starts_with('/') || text.contains(['\\', ':', '\0']) {
        return Err(PackInstallError::PathTraversal(shown()));
    }
    let mut parts = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(PackInstallError::PathTraversal(shown())),
            other => parts.push(other),
        }
    }
    Ok((!parts.is_empty()).then(|| parts.join("/")))
}

/// Extracts every entry into `staging` and returns `rel path -> sha256`.
/// Any invalid entry aborts the whole extraction; the caller rolls back.
pub(super) fn extract_to_staging(
    archive: &Path,
    staging: &Path,
) -> Result<BTreeMap<String, String>, PackInstallError> {
    fs::create_dir_all(staging)?;
    let decoder = zstd::stream::read::Decoder::new(File::open(archive)?)?;
    let mut reader = tar::Archive::new(decoder);
    let mut files = BTreeMap::new();
    for entry in reader.entries()? {
        let mut entry = entry?;
        let raw = entry.path_bytes().into_owned();
        let shown = String::from_utf8_lossy(&raw).into_owned();
        let rel = safe_rel_path(&raw)?;
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            continue;
        }
        let Some(rel) = rel.filter(|_| kind.is_file()) else {
            return Err(PackInstallError::UnsupportedEntry(shown));
        };
        if files.contains_key(&rel) {
            return Err(PackInstallError::UnsupportedEntry(format!(
                "duplicate {shown}"
            )));
        }
        let mode = entry.header().mode().unwrap_or(0o644);
        let dest = staging.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let hash = copy_hashing(&mut entry, &dest)?;
        set_mode(&dest, mode)?;
        files.insert(rel, hash);
    }
    Ok(files)
}

fn copy_hashing(src: &mut impl Read, dest: &Path) -> Result<String, PackInstallError> {
    let mut out = File::create(dest)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    out.sync_all()?;
    Ok(hex::encode(hasher.finalize()))
}

/// Keeps the exec bits but drops setuid/setgid/sticky and group/other write.
#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode & 0o755))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}
