//! Applies one OCI layer tarball onto a rootfs directory (Design Appendix C.3, step 5).
//!
//! Rules (I-6 style hardening, every entry is untrusted):
//! * entry and hard-link names must be relative with no `..`; otherwise `PathTraversal`;
//! * no write ever goes through a symlink that a lower layer planted (`PathTraversal`);
//! * `.wh.<name>` deletes `<name>`, `.wh..wh..opq` empties the directory's lower content;
//! * hard links become independent copies; devices/FIFOs are skipped; setuid/setgid are dropped;
//! * owner rwx/rw is forced on dirs/files so later layers and `remove_dir_all` keep working under
//!   a non-root Android uid (PRoot fakes root for the guest only).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use tar::EntryType;

use super::OciError;

const WH_PREFIX: &str = ".wh.";
const WH_OPAQUE: &str = ".wh..wh..opq";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LayerStats {
    pub files: usize,
    pub dirs: usize,
    pub symlinks: usize,
    pub hardlinks: usize,
    pub whiteouts: usize,
    pub skipped_special: usize,
}

/// Opens `blob` and transparently decodes gzip / zstd / plain tar by magic bytes.
fn open_decoded(blob: &Path) -> Result<Box<dyn Read>, OciError> {
    let mut magic = Vec::with_capacity(4);
    File::open(blob)?.take(4).read_to_end(&mut magic)?;
    let file = File::open(blob)?;
    if magic.starts_with(&[0x1f, 0x8b]) {
        Ok(Box::new(flate2::read::MultiGzDecoder::new(
            io::BufReader::new(file),
        )))
    } else if magic.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Ok(Box::new(zstd::stream::read::Decoder::new(file)?))
    } else {
        Ok(Box::new(io::BufReader::new(file)))
    }
}

/// Normalizes a raw archive name to path components (`.`/empty dropped, `..`/absolute rejected).
fn rel_parts(raw: &[u8]) -> Result<Vec<String>, OciError> {
    let shown = || String::from_utf8_lossy(raw).into_owned();
    let text = std::str::from_utf8(raw)
        .map_err(|_| OciError::Layer(format!("non UTF-8 entry name {}", shown())))?;
    if text.starts_with('/') || text.contains('\0') || (cfg!(windows) && text.contains(['\\', ':']))
    {
        return Err(OciError::PathTraversal(shown()));
    }
    let mut parts = Vec::new();
    for part in text.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(OciError::PathTraversal(shown())),
            other => parts.push(other.to_string()),
        }
    }
    Ok(parts)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

fn is_not_found(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

struct Applier<'a> {
    root: &'a Path,
    /// Directories already proven to be real directories (no symlink) in this layer.
    verified: HashSet<PathBuf>,
    /// Relative paths (and their ancestors) written by this layer; shielded from `.wh..wh..opq`.
    created: HashSet<String>,
    stats: LayerStats,
}

/// Applies the layer at `blob` onto `root` and returns what was done.
pub fn apply_layer(blob: &Path, root: &Path) -> Result<LayerStats, OciError> {
    fs::create_dir_all(root)?;
    let mut archive = tar::Archive::new(open_decoded(blob)?);
    let mut ap = Applier {
        root,
        verified: HashSet::new(),
        created: HashSet::new(),
        stats: LayerStats::default(),
    };
    for entry in archive.entries()? {
        let mut entry = entry?;
        ap.apply(&mut entry)?;
    }
    Ok(ap.stats)
}

impl Applier<'_> {
    fn apply<R: Read>(&mut self, entry: &mut tar::Entry<'_, R>) -> Result<(), OciError> {
        let raw = entry.path_bytes().into_owned();
        let parts = rel_parts(&raw)?;
        let Some((name, parent)) = parts.split_last() else {
            return Ok(()); // archive root
        };
        let kind = entry.header().entry_type();
        let mode = entry.header().mode().unwrap_or(0o644);
        if !kind.is_dir() && name.starts_with(WH_PREFIX) {
            return self.whiteout(name, parent);
        }
        match kind {
            k if k.is_dir() => self.dir(&parts, mode),
            k if k.is_file() => self.file(entry, &parts, mode),
            EntryType::Symlink => self.symlink(entry, &parts),
            EntryType::Link => self.hardlink(entry, &parts),
            _ => {
                self.stats.skipped_special += 1;
                Ok(())
            }
        }
    }

    /// Walks `parts` below the root. Rejects symlinks; creates missing dirs when `create`.
    fn parent_dir(&mut self, parts: &[String], create: bool) -> Result<Option<PathBuf>, OciError> {
        let mut cur = self.root.to_path_buf();
        for part in parts {
            cur.push(part);
            if self.verified.contains(&cur) {
                continue;
            }
            match fs::symlink_metadata(&cur) {
                Ok(m) if m.is_dir() => {}
                Ok(m) if m.file_type().is_symlink() => {
                    return Err(OciError::PathTraversal(parts.join("/")));
                }
                Ok(_) => {
                    if !create {
                        return Ok(None);
                    }
                    fs::remove_file(&cur)?;
                    fs::create_dir(&cur)?;
                }
                Err(e) if is_not_found(&e) => {
                    if !create {
                        return Ok(None);
                    }
                    fs::create_dir(&cur)?;
                }
                Err(e) => return Err(e.into()),
            }
            self.verified.insert(cur.clone());
        }
        Ok(Some(cur))
    }

    fn ensure_parent(&mut self, parent: &[String]) -> Result<PathBuf, OciError> {
        self.parent_dir(parent, true)?
            .ok_or_else(|| OciError::Layer("parent directory could not be created".into()))
    }

    fn mark(&mut self, parts: &[String]) {
        let mut acc = String::new();
        for p in parts {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(p);
            self.created.insert(acc.clone());
        }
    }

    /// Removes whatever sits at `path` (never follows a symlink).
    fn remove_target(&mut self, path: &Path) -> Result<(), OciError> {
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_dir() => fs::remove_dir_all(path)?,
            Ok(_) => fs::remove_file(path)?,
            Err(e) if is_not_found(&e) => {}
            Err(e) => return Err(e.into()),
        }
        self.verified.clear();
        Ok(())
    }

    fn whiteout(&mut self, name: &str, parent: &[String]) -> Result<(), OciError> {
        let victim = name.strip_prefix(WH_PREFIX).unwrap_or_default();
        self.stats.whiteouts += 1;
        if victim.is_empty() || (victim.starts_with(WH_PREFIX) && name != WH_OPAQUE) {
            return Ok(()); // aufs bookkeeping markers carry no content
        }
        let Some(dir) = self.parent_dir(parent, false)? else {
            return Ok(()); // nothing below to delete
        };
        if name == WH_OPAQUE {
            let prefix = parent.join("/");
            for child in fs::read_dir(&dir)? {
                let child = child?;
                let child_name = child.file_name().to_string_lossy().into_owned();
                let rel = if prefix.is_empty() {
                    child_name
                } else {
                    format!("{prefix}/{child_name}")
                };
                if !self.created.contains(&rel) {
                    self.remove_target(&child.path())?;
                }
            }
        } else {
            self.remove_target(&dir.join(victim))?;
        }
        Ok(())
    }

    fn dir(&mut self, parts: &[String], mode: u32) -> Result<(), OciError> {
        let Some((name, parent)) = parts.split_last() else {
            return Ok(());
        };
        let path = self.ensure_parent(parent)?.join(name);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => {}
            Ok(_) => {
                self.remove_target(&path)?;
                fs::create_dir(&path)?;
            }
            Err(e) if is_not_found(&e) => fs::create_dir(&path)?,
            Err(e) => return Err(e.into()),
        }
        set_mode(&path, (mode & 0o1777) | 0o700)?;
        self.verified.insert(path);
        self.mark(parts);
        self.stats.dirs += 1;
        Ok(())
    }

    fn file<R: Read>(
        &mut self,
        entry: &mut tar::Entry<'_, R>,
        parts: &[String],
        mode: u32,
    ) -> Result<(), OciError> {
        let Some((name, parent)) = parts.split_last() else {
            return Ok(());
        };
        let path = self.ensure_parent(parent)?.join(name);
        self.remove_target(&path)?;
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        io::copy(entry, &mut out)?;
        drop(out);
        set_mode(&path, (mode & 0o777) | 0o600)?;
        self.mark(parts);
        self.stats.files += 1;
        Ok(())
    }

    #[cfg(unix)]
    fn symlink<R: Read>(
        &mut self,
        entry: &mut tar::Entry<'_, R>,
        parts: &[String],
    ) -> Result<(), OciError> {
        use std::os::unix::ffi::OsStrExt;
        let Some((name, parent)) = parts.split_last() else {
            return Ok(());
        };
        let target = entry
            .link_name_bytes()
            .ok_or_else(|| OciError::Layer("symlink entry without a target".into()))?
            .into_owned();
        let path = self.ensure_parent(parent)?.join(name);
        self.remove_target(&path)?;
        std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(&target), &path)?;
        self.mark(parts);
        self.stats.symlinks += 1;
        Ok(())
    }

    /// Symlinks only exist on Android/Linux targets; on the Windows dev host they are skipped.
    #[cfg(not(unix))]
    fn symlink<R: Read>(
        &mut self,
        _entry: &mut tar::Entry<'_, R>,
        _parts: &[String],
    ) -> Result<(), OciError> {
        self.stats.skipped_special += 1;
        Ok(())
    }

    fn hardlink<R: Read>(
        &mut self,
        entry: &mut tar::Entry<'_, R>,
        parts: &[String],
    ) -> Result<(), OciError> {
        let Some((name, parent)) = parts.split_last() else {
            return Ok(());
        };
        let link = entry
            .link_name_bytes()
            .ok_or_else(|| OciError::Layer("hard link entry without a target".into()))?
            .into_owned();
        let target_parts = rel_parts(&link)?;
        let Some((target_name, target_parent)) = target_parts.split_last() else {
            return Err(OciError::Layer("hard link to the archive root".into()));
        };
        let missing = || {
            OciError::Layer(format!(
                "hard link target {} is missing",
                target_parts.join("/")
            ))
        };
        let source = self
            .parent_dir(target_parent, false)?
            .ok_or_else(missing)?
            .join(target_name);
        let meta = fs::symlink_metadata(&source).map_err(|_| missing())?;
        if !meta.is_file() {
            return Err(OciError::Layer(format!(
                "hard link target {} is not a regular file",
                target_parts.join("/")
            )));
        }
        let path = self.ensure_parent(parent)?.join(name);
        if path == source {
            return Ok(());
        }
        self.remove_target(&path)?;
        fs::copy(&source, &path)?;
        self.mark(parts);
        self.stats.hardlinks += 1;
        Ok(())
    }
}
