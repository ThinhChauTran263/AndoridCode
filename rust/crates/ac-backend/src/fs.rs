//! Unified workspace filesystem abstraction (`WorkspaceFs`), hardened relative paths (`WsPath`),
//! and local filesystem implementation (`LocalFs`) with `grep-searcher` + `ignore` search and
//! `git_exec`.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use grep_regex::RegexMatcherBuilder;
use grep_searcher::sinks::UTF8;
use grep_searcher::SearcherBuilder;
use ignore::WalkBuilder;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::CommandOutput;

static ATOMIC_FS_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Errors returned by [`WsPath`] validation and [`WorkspaceFs`] operations.
#[derive(Debug, Error)]
pub enum FsError {
    #[error("invalid workspace path '{path}': {reason}")]
    InvalidPath { path: String, reason: String },
    #[error("path escapes workspace root: {0}")]
    PathEscape(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("unsupported filesystem operation: {0}")]
    Unsupported(String),
    #[error("search failed: {0}")]
    Search(String),
    #[error("git execution failed: {0}")]
    Git(String),
}

/// Normalized, workspace-relative path guaranteed never to be absolute or traverse above root (I-6).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WsPath(String);

impl WsPath {
    /// Returns the workspace root relative path (`""`).
    pub fn root() -> Self {
        Self(String::new())
    }

    /// Parses and normalizes a workspace-relative path, rejecting absolute paths, drive prefixes,
    /// null bytes, control characters, and any `..` segment escaping above the workspace root.
    pub fn parse(raw: &str) -> Result<Self, FsError> {
        if raw.contains('\0') {
            return Err(FsError::InvalidPath {
                path: raw.to_string(),
                reason: "contains NUL byte".into(),
            });
        }
        let normalized_slashes = raw.replace('\\', "/");
        let trimmed = normalized_slashes.trim();

        if trimmed.is_empty() || trimmed == "." || trimmed == "./" {
            return Ok(Self::root());
        }

        // Reject POSIX absolute paths, UNC paths, and Windows drive-letter paths (e.g. "C:/foo", "C:foo")
        if trimmed.starts_with('/') {
            return Err(FsError::InvalidPath {
                path: raw.to_string(),
                reason: "absolute paths are forbidden".into(),
            });
        }
        let bytes = trimmed.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Err(FsError::InvalidPath {
                path: raw.to_string(),
                reason: "drive-prefixed paths are forbidden".into(),
            });
        }

        let mut segments: Vec<&str> = Vec::new();
        for seg in trimmed.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." {
                if segments.pop().is_none() {
                    return Err(FsError::PathEscape(raw.to_string()));
                }
                continue;
            }
            segments.push(seg);
        }

        Ok(Self(segments.join("/")))
    }

    /// Returns the normalized POSIX-style relative string (`""` for workspace root).
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns `true` when pointing at the workspace root.
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// Joins a child relative segment onto this path with full validation.
    pub fn join(&self, child: &str) -> Result<Self, FsError> {
        if self.0.is_empty() {
            Self::parse(child)
        } else {
            Self::parse(&format!("{}/{child}", self.0))
        }
    }

    /// Resolves this relative path inside `root` while verifying that no existing path component
    /// or symlink escapes `root` (I-6).
    pub fn resolve_within(&self, root: &Path) -> Result<PathBuf, FsError> {
        let canonical_root = std::fs::canonicalize(root).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                FsError::NotFound(root.display().to_string())
            } else {
                FsError::Io(e)
            }
        })?;

        if self.0.is_empty() {
            return Ok(canonical_root);
        }

        let mut candidate = canonical_root.clone();
        for seg in self.0.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." {
                return Err(FsError::PathEscape(self.0.clone()));
            }
            candidate.push(seg);
        }

        // Verify every existing prefix stays inside canonical_root (blocks symlink escapes)
        let mut probe = candidate.as_path();
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        loop {
            if probe.exists() || probe.symlink_metadata().is_ok() {
                // If the leaf itself is a dangling symlink, reject escape via symlink target
                if let Ok(meta) = std::fs::symlink_metadata(probe) {
                    if meta.file_type().is_symlink() {
                        let resolved = std::fs::canonicalize(probe).map_err(|_| {
                            FsError::PathEscape(format!(
                                "dangling or unresolvable symlink rejected: {}",
                                self.0
                            ))
                        })?;
                        if !resolved.starts_with(&canonical_root) {
                            return Err(FsError::PathEscape(self.0.clone()));
                        }
                    }
                }
                let canonical_existing = std::fs::canonicalize(probe).map_err(|e| {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        FsError::PathEscape(self.0.clone())
                    } else {
                        FsError::Io(e)
                    }
                })?;
                if !canonical_existing.starts_with(&canonical_root) {
                    return Err(FsError::PathEscape(self.0.clone()));
                }
                let mut rebuilt = canonical_existing;
                for seg in tail.into_iter().rev() {
                    let comp_path = Path::new(&seg);
                    for c in comp_path.components() {
                        if !matches!(c, Component::Normal(_)) {
                            return Err(FsError::PathEscape(self.0.clone()));
                        }
                    }
                    rebuilt.push(seg);
                }
                if !rebuilt.starts_with(&canonical_root) {
                    return Err(FsError::PathEscape(self.0.clone()));
                }
                return Ok(rebuilt);
            }
            match probe.file_name() {
                Some(name) => {
                    tail.push(name.to_os_string());
                    match probe.parent() {
                        Some(parent) => probe = parent,
                        None => return Err(FsError::PathEscape(self.0.clone())),
                    }
                }
                None => return Err(FsError::PathEscape(self.0.clone())),
            }
        }
    }
}

/// Metadata entry returned by [`WorkspaceFs::list`] and [`WorkspaceFs::stat`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FsEntry {
    pub path: WsPath,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub modified_unix_ms: u64,
}

/// Structured query for [`WorkspaceFs::search_text`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    pub pattern: String,
    pub root: WsPath,
    pub case_insensitive: bool,
    pub max_results: usize,
}

impl SearchQuery {
    pub fn new(pattern: impl Into<String>) -> Self {
        Self {
            pattern: pattern.into(),
            root: WsPath::root(),
            case_insensitive: false,
            max_results: 200,
        }
    }
}

/// Single content match returned by [`WorkspaceFs::search_text`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchMatch {
    pub path: WsPath,
    pub line: usize,
    pub text: String,
}

/// Event emitted by [`FsWatchStream`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FsWatchEvent {
    Modified(WsPath),
    Removed(WsPath),
}

/// Receiver stream for workspace file change notifications.
pub struct FsWatchStream {
    rx: mpsc::Receiver<FsWatchEvent>,
    cancel: tokio_util::sync::CancellationToken,
}

impl FsWatchStream {
    pub fn new(
        rx: mpsc::Receiver<FsWatchEvent>,
        cancel: tokio_util::sync::CancellationToken,
    ) -> Self {
        Self { rx, cancel }
    }

    pub async fn recv(&mut self) -> Option<FsWatchEvent> {
        self.rx.recv().await
    }

    pub fn stop(&self) {
        self.cancel.cancel();
    }
}

impl Drop for FsWatchStream {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Unified workspace filesystem interface shared by Code Agent, Bots, File Viewer, and Preview.
#[async_trait]
pub trait WorkspaceFs: Send + Sync {
    async fn read(&self, p: &WsPath) -> Result<Vec<u8>, FsError>;
    async fn write_atomic(&self, p: &WsPath, data: &[u8]) -> Result<(), FsError>;
    async fn list(&self, p: &WsPath, depth: u8) -> Result<Vec<FsEntry>, FsError>;
    async fn stat(&self, p: &WsPath) -> Result<FsEntry, FsError>;
    async fn remove(&self, p: &WsPath, recursive: bool) -> Result<(), FsError>;
    async fn rename(&self, from: &WsPath, to: &WsPath) -> Result<(), FsError>;
    async fn watch(&self, p: &WsPath) -> Result<FsWatchStream, FsError>;
    async fn search_text(&self, query: &SearchQuery) -> Result<Vec<SearchMatch>, FsError>;
    async fn git_exec(&self, args: &[String]) -> Result<CommandOutput, FsError>;
    fn content_hash_hint(&self) -> bool;
}

/// Directories skipped by default during workspace listing and watching.
pub(crate) const DEFAULT_SKIP_DIRS: &[&str] = &[".git", "node_modules", "target", ".venv", "dist"];

fn modified_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn is_atomic_staging_file(name: &str) -> bool {
    name.starts_with('.') && name.ends_with(".ac_tmp")
}

fn snapshot_tree(root: &Path, sub: &Path) -> BTreeMap<String, (u64, u64)> {
    let mut map = BTreeMap::new();
    let Ok(canon_root) = std::fs::canonicalize(root) else {
        return map;
    };
    let walker = WalkBuilder::new(sub)
        .hidden(false)
        .git_ignore(true)
        .max_depth(Some(8))
        .filter_entry(|e| {
            if let Some(name) = e.file_name().to_str() {
                if e.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                    return !DEFAULT_SKIP_DIRS.contains(&name);
                }
                if is_atomic_staging_file(name) {
                    return false;
                }
            }
            true
        })
        .build();

    for dent in walker.flatten() {
        if dent.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
            if let Ok(canon) = std::fs::canonicalize(dent.path()) {
                if let Ok(rel) = canon.strip_prefix(&canon_root) {
                    if let Ok(meta) = dent.metadata() {
                        let key = rel.to_string_lossy().replace('\\', "/");
                        map.insert(key, (meta.len(), modified_ms(&meta)));
                    }
                }
            }
        }
    }
    map
}

/// Local disk implementation of [`WorkspaceFs`] for Tầng 0, Tầng 1 (`LocalPack`), and Tầng 2A (`ProotLinux`).
#[derive(Debug, Clone)]
pub struct LocalFs {
    root: PathBuf,
    poll_interval: Duration,
}

impl LocalFs {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            poll_interval: Duration::from_millis(500),
        }
    }

    pub fn with_poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = interval;
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[async_trait]
impl WorkspaceFs for LocalFs {
    async fn read(&self, p: &WsPath) -> Result<Vec<u8>, FsError> {
        let resolved = p.resolve_within(&self.root)?;
        match tokio::fs::read(&resolved).await {
            Ok(bytes) => Ok(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(FsError::NotFound(p.as_str().to_string()))
            }
            Err(e) => Err(FsError::Io(e)),
        }
    }

    async fn write_atomic(&self, p: &WsPath, data: &[u8]) -> Result<(), FsError> {
        if p.is_root() {
            return Err(FsError::InvalidPath {
                path: p.as_str().to_string(),
                reason: "cannot write_atomic directly to workspace root".into(),
            });
        }
        let resolved = p.resolve_within(&self.root)?;
        if let Some(parent) = resolved.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let seq = ATOMIC_FS_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let file_name = resolved
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_string());
        let tmp_name = format!(".{file_name}.{pid}.{seq}.ac_tmp");
        let tmp_path = match resolved.parent() {
            Some(parent) => parent.join(tmp_name),
            None => PathBuf::from(tmp_name),
        };
        use tokio::io::AsyncWriteExt;
        let mut tmp_file = tokio::fs::File::create(&tmp_path).await?;
        if let Err(err) = tmp_file.write_all(data).await {
            drop(tmp_file);
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(FsError::Io(err));
        }
        if let Err(err) = tmp_file.sync_data().await {
            drop(tmp_file);
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(FsError::Io(err));
        }
        drop(tmp_file);
        if let Err(err) = tokio::fs::rename(&tmp_path, &resolved).await {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(FsError::Io(err));
        }
        Ok(())
    }

    async fn list(&self, p: &WsPath, depth: u8) -> Result<Vec<FsEntry>, FsError> {
        let root = self.root.clone();
        let target = p.resolve_within(&root)?;
        let max_depth = usize::from(depth.max(1));

        tokio::task::spawn_blocking(move || {
            let canon_root = std::fs::canonicalize(&root)?;
            if !target.exists() {
                return Err(FsError::NotFound(target.display().to_string()));
            }
            let walker = WalkBuilder::new(&target)
                .hidden(false)
                .git_ignore(false)
                .max_depth(Some(max_depth))
                .filter_entry(|e| {
                    if e.depth() > 0 {
                        if let Some(name) = e.file_name().to_str() {
                            if e.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                                return !DEFAULT_SKIP_DIRS.contains(&name);
                            }
                            if is_atomic_staging_file(name) {
                                return false;
                            }
                        }
                    }
                    true
                })
                .build();

            let mut entries = Vec::new();
            for dent in walker.flatten() {
                if dent.depth() == 0 {
                    continue;
                }
                let path = dent.path();
                let Ok(sym_meta) = std::fs::symlink_metadata(path) else {
                    continue;
                };
                let is_symlink = sym_meta.file_type().is_symlink();
                // Skip symlinks pointing outside workspace root
                if is_symlink {
                    match std::fs::canonicalize(path) {
                        Ok(target_canon) if target_canon.starts_with(&canon_root) => {}
                        _ => continue,
                    }
                }
                let Ok(rel) = path.strip_prefix(&canon_root) else {
                    continue;
                };
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                let Ok(ws_path) = WsPath::parse(&rel_str) else {
                    continue;
                };
                let meta = dent.metadata().unwrap_or(sym_meta);
                entries.push(FsEntry {
                    path: ws_path,
                    is_dir: meta.is_dir(),
                    is_symlink,
                    size: meta.len(),
                    modified_unix_ms: modified_ms(&meta),
                });
            }
            entries.sort_by(|a, b| a.path.cmp(&b.path));
            Ok(entries)
        })
        .await
        .map_err(|e| FsError::Io(std::io::Error::other(e.to_string())))?
    }

    async fn stat(&self, p: &WsPath) -> Result<FsEntry, FsError> {
        let resolved = p.resolve_within(&self.root)?;
        let sym_meta = tokio::fs::symlink_metadata(&resolved).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                FsError::NotFound(p.as_str().to_string())
            } else {
                FsError::Io(e)
            }
        })?;
        let is_symlink = sym_meta.file_type().is_symlink();
        let meta = tokio::fs::metadata(&resolved).await.unwrap_or(sym_meta);
        Ok(FsEntry {
            path: p.clone(),
            is_dir: meta.is_dir(),
            is_symlink,
            size: meta.len(),
            modified_unix_ms: modified_ms(&meta),
        })
    }

    async fn remove(&self, p: &WsPath, recursive: bool) -> Result<(), FsError> {
        if p.is_root() {
            return Err(FsError::InvalidPath {
                path: p.as_str().to_string(),
                reason: "cannot remove workspace root".into(),
            });
        }
        let resolved = p.resolve_within(&self.root)?;
        let meta = tokio::fs::symlink_metadata(&resolved).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                FsError::NotFound(p.as_str().to_string())
            } else {
                FsError::Io(e)
            }
        })?;
        if meta.is_dir() {
            if recursive {
                tokio::fs::remove_dir_all(&resolved).await?;
            } else {
                tokio::fs::remove_dir(&resolved).await?;
            }
        } else {
            tokio::fs::remove_file(&resolved).await?;
        }
        Ok(())
    }

    async fn rename(&self, from: &WsPath, to: &WsPath) -> Result<(), FsError> {
        if from.is_root() || to.is_root() {
            return Err(FsError::InvalidPath {
                path: from.as_str().to_string(),
                reason: "cannot rename workspace root".into(),
            });
        }
        let from_resolved = from.resolve_within(&self.root)?;
        let to_resolved = to.resolve_within(&self.root)?;
        if let Some(parent) = to_resolved.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::rename(&from_resolved, &to_resolved).await?;
        Ok(())
    }

    async fn watch(&self, p: &WsPath) -> Result<FsWatchStream, FsError> {
        let root = self.root.clone();
        let target = p.resolve_within(&root)?;
        let interval = self.poll_interval;
        let (tx, rx) = mpsc::channel(128);
        let cancel = tokio_util::sync::CancellationToken::new();
        let cancel_bg = cancel.clone();

        tokio::spawn(async move {
            let mut prev = snapshot_tree(&root, &target);
            let mut ticker = tokio::time::interval(interval);
            ticker.tick().await;
            loop {
                tokio::select! {
                    _ = cancel_bg.cancelled() => break,
                    _ = ticker.tick() => {
                        let root_c = root.clone();
                        let target_c = target.clone();
                        let next = match tokio::task::spawn_blocking(move || snapshot_tree(&root_c, &target_c)).await {
                            Ok(m) => m,
                            Err(_) => break,
                        };
                        for (path_str, sig) in &next {
                            if prev.get(path_str) != Some(sig) {
                                if let Ok(ws_p) = WsPath::parse(path_str) {
                                    if tx.send(FsWatchEvent::Modified(ws_p)).await.is_err() {
                                        return;
                                    }
                                }
                            }
                        }
                        for path_str in prev.keys() {
                            if !next.contains_key(path_str) {
                                if let Ok(ws_p) = WsPath::parse(path_str) {
                                    if tx.send(FsWatchEvent::Removed(ws_p)).await.is_err() {
                                        return;
                                    }
                                }
                            }
                        }
                        prev = next;
                    }
                }
            }
        });

        Ok(FsWatchStream::new(rx, cancel))
    }

    async fn search_text(&self, query: &SearchQuery) -> Result<Vec<SearchMatch>, FsError> {
        let root = self.root.clone();
        let search_dir = query.root.resolve_within(&root)?;
        let pattern = query.pattern.clone();
        let case_insensitive = query.case_insensitive;
        let max_results = query.max_results.max(1);

        tokio::task::spawn_blocking(move || {
            let canon_root = std::fs::canonicalize(&root)?;
            let matcher = RegexMatcherBuilder::new()
                .case_insensitive(case_insensitive)
                .build(&pattern)
                .map_err(|e| FsError::Search(e.to_string()))?;

            let mut searcher = SearcherBuilder::new().line_number(true).build();
            let walker = WalkBuilder::new(&search_dir)
                .hidden(false)
                .git_ignore(true)
                .filter_entry(|e| {
                    if e.depth() > 0 {
                        if let Some(name) = e.file_name().to_str() {
                            if e.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                                return !DEFAULT_SKIP_DIRS.contains(&name);
                            }
                            if is_atomic_staging_file(name) {
                                return false;
                            }
                        }
                    }
                    true
                })
                .build();

            let mut results: Vec<SearchMatch> = Vec::new();
            for dent in walker.flatten() {
                if results.len() >= max_results {
                    break;
                }
                if !dent.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
                    continue;
                }
                let Ok(canon_file) = std::fs::canonicalize(dent.path()) else {
                    continue;
                };
                if !canon_file.starts_with(&canon_root) {
                    continue;
                }
                let Ok(rel) = canon_file.strip_prefix(&canon_root) else {
                    continue;
                };
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                let Ok(ws_path) = WsPath::parse(&rel_str) else {
                    continue;
                };

                let remaining = max_results.saturating_sub(results.len());
                let mut file_hits: Vec<SearchMatch> = Vec::new();
                let _ = searcher.search_path(
                    &matcher,
                    &canon_file,
                    UTF8(|line_num, line| {
                        if file_hits.len() >= remaining {
                            return Ok(false);
                        }
                        file_hits.push(SearchMatch {
                            path: ws_path.clone(),
                            line: line_num as usize,
                            text: line.trim_end_matches(&['\r', '\n'][..]).to_string(),
                        });
                        Ok(true)
                    }),
                );
                results.extend(file_hits);
            }
            Ok(results)
        })
        .await
        .map_err(|e| FsError::Search(e.to_string()))?
    }

    async fn git_exec(&self, args: &[String]) -> Result<CommandOutput, FsError> {
        let canon_root = std::fs::canonicalize(&self.root)?;
        let mut cmd = Command::new("git");
        cmd.args(args)
            .current_dir(&canon_root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let out = cmd
            .output()
            .await
            .map_err(|e| FsError::Git(format!("failed to execute git: {e}")))?;
        Ok(CommandOutput {
            exit_code: out.status.code().unwrap_or(1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            timed_out: false,
            cancelled: false,
            suspected_phantom_kill: false,
        })
    }

    fn content_hash_hint(&self) -> bool {
        true
    }
}

/// Fail-closed [`WorkspaceFs`] returned by remote backends until SFTP/Cloud FS transport is
/// attached in Phase 2 (`P2-02`), preventing accidental local disk reads/writes on remote workspaces.
#[derive(Debug, Clone)]
pub struct UnavailableWorkspaceFs {
    reason: String,
}

impl UnavailableWorkspaceFs {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }

    fn err(&self) -> FsError {
        FsError::Unsupported(self.reason.clone())
    }
}

#[async_trait]
impl WorkspaceFs for UnavailableWorkspaceFs {
    async fn read(&self, _p: &WsPath) -> Result<Vec<u8>, FsError> {
        Err(self.err())
    }
    async fn write_atomic(&self, _p: &WsPath, _data: &[u8]) -> Result<(), FsError> {
        Err(self.err())
    }
    async fn list(&self, _p: &WsPath, _depth: u8) -> Result<Vec<FsEntry>, FsError> {
        Err(self.err())
    }
    async fn stat(&self, _p: &WsPath) -> Result<FsEntry, FsError> {
        Err(self.err())
    }
    async fn remove(&self, _p: &WsPath, _recursive: bool) -> Result<(), FsError> {
        Err(self.err())
    }
    async fn rename(&self, _from: &WsPath, _to: &WsPath) -> Result<(), FsError> {
        Err(self.err())
    }
    async fn watch(&self, _p: &WsPath) -> Result<FsWatchStream, FsError> {
        Err(self.err())
    }
    async fn search_text(&self, _query: &SearchQuery) -> Result<Vec<SearchMatch>, FsError> {
        Err(self.err())
    }
    async fn git_exec(&self, _args: &[String]) -> Result<CommandOutput, FsError> {
        Err(self.err())
    }
    fn content_hash_hint(&self) -> bool {
        false
    }
}

/// Reference helper for tests/callers verifying time monotonicity without depending on SystemTime.
pub fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
