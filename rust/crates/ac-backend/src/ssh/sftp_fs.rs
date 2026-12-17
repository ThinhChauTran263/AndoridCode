//! `SftpFs`: [`WorkspaceFs`] over a multiplexed [`SshCore`] SFTP session (`russh-sftp`).
//!
//! * File I/O (`read`, `write_atomic`, `list`, `stat`, `remove`, `rename`) uses SFTP only.
//! * `search_text` / `git_exec` run ON THE HOST via `SshCore::exec` (see [`super::sftp_remote_cmd`]).
//! * `watch` polls SFTP metadata (no `inotifywait` dependency on the host).
//! * I-6: every path is resolved against the canonical workspace root; the deepest existing
//!   ancestor is canonicalized by the server (`realpath`) and must stay inside the root, so
//!   symlinks escaping the workspace are refused with [`FsError::PathEscape`].

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use grep_regex::RegexMatcherBuilder;
use russh_sftp::client::error::Error as SftpError;
use russh_sftp::client::fs::Metadata;
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::StatusCode;
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Mutex as AsyncMutex, OnceCell};
use tokio_util::sync::CancellationToken;

use super::session::SshCore;
use super::sftp_remote_cmd::{
    build_git_command, build_search_command, parse_search_output, CD_FAILED_EXIT, GIT_MISSING_EXIT,
    GIT_MISSING_MARKER,
};
use crate::fs::{
    FsEntry, FsError, FsWatchEvent, FsWatchStream, SearchMatch, SearchQuery, WorkspaceFs, WsPath,
    DEFAULT_SKIP_DIRS,
};
use crate::CommandOutput;

static SFTP_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(2);
const DEFAULT_EXEC_TIMEOUT: Duration = Duration::from_secs(120);
const WATCH_MAX_DEPTH: u8 = 32;

/// Remote workspace filesystem backed by SFTP + host-side `rg`/`grep`/`git` over [`SshCore`].
#[derive(Clone)]
pub struct SftpFs {
    core: SshCore,
    root: String,
    canon_root: Arc<OnceCell<String>>,
    session: Arc<AsyncMutex<Option<Arc<SftpSession>>>>,
    poll_interval: Duration,
    exec_timeout: Duration,
}

impl fmt::Debug for SftpFs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SftpFs")
            .field("core", &self.core)
            .field("root", &self.root)
            .field("poll_interval", &self.poll_interval)
            .finish()
    }
}

fn join_abs(root: &str, rel: &str) -> String {
    if rel.is_empty() {
        root.to_string()
    } else if root == "/" {
        format!("/{rel}")
    } else {
        format!("{root}/{rel}")
    }
}

fn is_within(root: &str, real: &str) -> bool {
    root == "/" || real == root || real.starts_with(&format!("{root}/"))
}

fn parent_of(abs: &str) -> &str {
    match abs.rfind('/') {
        Some(0) => "/",
        Some(idx) => &abs[..idx],
        None => ".",
    }
}

fn is_not_found(err: &SftpError) -> bool {
    matches!(err, SftpError::Status(s) if s.status_code == StatusCode::NoSuchFile)
}

fn map_sftp_err(err: SftpError, path: &str) -> FsError {
    match err {
        SftpError::Status(s) => match s.status_code {
            StatusCode::NoSuchFile => FsError::NotFound(path.to_string()),
            StatusCode::PermissionDenied => FsError::Io(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{path}: {}", s.error_message),
            )),
            code => FsError::Io(io::Error::other(format!(
                "SFTP {code} on {path}: {}",
                s.error_message
            ))),
        },
        other => FsError::Io(io::Error::other(format!("SFTP error on {path}: {other}"))),
    }
}

fn entry_from_meta(path: WsPath, lmeta: &Metadata, meta: &Metadata) -> FsEntry {
    FsEntry {
        path,
        is_dir: meta.is_dir(),
        is_symlink: lmeta.file_type().is_symlink(),
        size: meta.size.unwrap_or(0),
        modified_unix_ms: u64::from(meta.mtime.unwrap_or(0)) * 1000,
    }
}

impl SftpFs {
    /// Creates a remote workspace FS rooted at `root` (absolute, or relative to the SSH user's home).
    pub fn new(core: SshCore, root: impl Into<String>) -> Self {
        Self {
            core,
            root: root.into(),
            canon_root: Arc::new(OnceCell::new()),
            session: Arc::new(AsyncMutex::new(None)),
            poll_interval: DEFAULT_POLL_INTERVAL,
            exec_timeout: DEFAULT_EXEC_TIMEOUT,
        }
    }

    /// Overrides the `watch` polling interval (default 2 s).
    pub fn with_poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = interval.max(Duration::from_millis(50));
        self
    }

    async fn sftp(&self) -> Result<Arc<SftpSession>, FsError> {
        let mut guard = self.session.lock().await;
        if let Some(s) = guard.as_ref() {
            return Ok(Arc::clone(s));
        }
        let session = self
            .core
            .open_sftp()
            .await
            .map_err(|e| FsError::Io(io::Error::other(format!("SFTP session: {e}"))))?;
        let session = Arc::new(session);
        *guard = Some(Arc::clone(&session));
        Ok(session)
    }

    /// Maps an SFTP error; transport-level failures drop the cached session so the next call
    /// reopens it over the (possibly reconnected) SSH connection.
    async fn fail(&self, err: SftpError, path: &str) -> FsError {
        if !matches!(err, SftpError::Status(_)) {
            *self.session.lock().await = None;
        }
        map_sftp_err(err, path)
    }

    async fn root_dir(&self) -> Result<String, FsError> {
        if let Some(r) = self.canon_root.get() {
            return Ok(r.clone());
        }
        let sftp = self.sftp().await?;
        let raw = if self.root.is_empty() {
            ".".to_string()
        } else {
            self.root.clone()
        };
        let canon = match sftp.canonicalize(raw.clone()).await {
            Ok(c) => c,
            Err(e) => return Err(self.fail(e, &raw).await),
        };
        let meta = match sftp.metadata(canon.clone()).await {
            Ok(m) => m,
            Err(e) => return Err(self.fail(e, &raw).await),
        };
        if !meta.is_dir() {
            return Err(FsError::InvalidPath {
                path: raw,
                reason: "workspace root is not a directory".into(),
            });
        }
        let canon = if canon.len() > 1 {
            canon.trim_end_matches('/').to_string()
        } else {
            canon
        };
        let _ = self.canon_root.set(canon.clone());
        Ok(canon)
    }

    /// Resolves `p` to an absolute remote path after verifying (via server `realpath` on the
    /// deepest existing ancestor) that it cannot escape the canonical workspace root (I-6).
    async fn guarded(&self, p: &WsPath) -> Result<(Arc<SftpSession>, String, String), FsError> {
        let root = self.root_dir().await?;
        let sftp = self.sftp().await?;
        let abs = join_abs(&root, p.as_str());
        let mut probe = abs.clone();
        loop {
            match sftp.canonicalize(probe.clone()).await {
                Ok(real) => {
                    if !is_within(&root, &real) {
                        return Err(FsError::PathEscape(p.as_str().to_string()));
                    }
                    break;
                }
                Err(e) if is_not_found(&e) => match probe.rfind('/') {
                    Some(idx) if idx >= root.len() && probe.len() > root.len() => {
                        probe.truncate(idx)
                    }
                    _ => break,
                },
                Err(e) => return Err(self.fail(e, &abs).await),
            }
        }
        Ok((sftp, root, abs))
    }

    async fn lstat(
        &self,
        sftp: &SftpSession,
        abs: &str,
        rel: &WsPath,
    ) -> Result<Metadata, FsError> {
        match sftp.symlink_metadata(abs.to_string()).await {
            Ok(m) => Ok(m),
            Err(e) if is_not_found(&e) => Err(FsError::NotFound(rel.as_str().to_string())),
            Err(e) => Err(self.fail(e, abs).await),
        }
    }

    /// `mkdir -p` for the parent directories of `p` (relative to the canonical root).
    async fn ensure_parent_dirs(
        &self,
        sftp: &SftpSession,
        root: &str,
        p: &WsPath,
    ) -> Result<(), FsError> {
        let segments: Vec<&str> = p.as_str().split('/').collect();
        let mut rel = String::new();
        for seg in segments.iter().take(segments.len().saturating_sub(1)) {
            if !rel.is_empty() {
                rel.push('/');
            }
            rel.push_str(seg);
            let abs = join_abs(root, &rel);
            match sftp.metadata(abs.clone()).await {
                Ok(m) if m.is_dir() => continue,
                Ok(_) => {
                    return Err(FsError::InvalidPath {
                        path: rel,
                        reason: "parent component is not a directory".into(),
                    })
                }
                Err(e) if is_not_found(&e) => {
                    if let Err(e) = sftp.create_dir(abs.clone()).await {
                        return Err(self.fail(e, &abs).await);
                    }
                }
                Err(e) => return Err(self.fail(e, &abs).await),
            }
        }
        Ok(())
    }

    /// Atomic replace: `posix-rename@openssh.com` when supported, else remove + rename.
    async fn replace(&self, sftp: &SftpSession, from: &str, to: &str) -> Result<(), FsError> {
        match sftp.posix_rename(from.to_string(), to.to_string()).await {
            Ok(true) => Ok(()),
            Ok(false) => {
                if let Ok(m) = sftp.symlink_metadata(to.to_string()).await {
                    if !m.is_dir() {
                        if let Err(e) = sftp.remove_file(to.to_string()).await {
                            return Err(self.fail(e, to).await);
                        }
                    }
                }
                match sftp.rename(from.to_string(), to.to_string()).await {
                    Ok(()) => Ok(()),
                    Err(e) => Err(self.fail(e, to).await),
                }
            }
            Err(e) => Err(self.fail(e, to).await),
        }
    }

    async fn write_tmp(&self, sftp: &SftpSession, tmp: &str, data: &[u8]) -> Result<(), FsError> {
        let mut file = match sftp.create(tmp.to_string()).await {
            Ok(f) => f,
            Err(e) => return Err(self.fail(e, tmp).await),
        };
        file.write_all(data).await?;
        if let Err(e) = file.sync_all().await {
            return Err(self.fail(e, tmp).await);
        }
        file.close().await?;
        Ok(())
    }

    async fn snapshot(&self, p: &WsPath) -> Result<BTreeMap<String, (u64, u64)>, FsError> {
        Ok(self
            .list(p, WATCH_MAX_DEPTH)
            .await?
            .into_iter()
            .filter(|e| !e.is_dir)
            .map(|e| (e.path.as_str().to_string(), (e.size, e.modified_unix_ms)))
            .collect())
    }

    async fn host_exec(&self, cmd: &str) -> Result<CommandOutput, String> {
        self.core
            .exec(
                cmd,
                &BTreeMap::new(),
                self.exec_timeout,
                CancellationToken::new(),
            )
            .await
            .map_err(|e| e.to_string())
    }
}

#[async_trait]
impl WorkspaceFs for SftpFs {
    async fn read(&self, p: &WsPath) -> Result<Vec<u8>, FsError> {
        let (sftp, _, abs) = self.guarded(p).await?;
        match sftp.read(abs.clone()).await {
            Ok(bytes) => Ok(bytes),
            Err(e) if is_not_found(&e) => Err(FsError::NotFound(p.as_str().to_string())),
            Err(e) => Err(self.fail(e, &abs).await),
        }
    }

    async fn write_atomic(&self, p: &WsPath, data: &[u8]) -> Result<(), FsError> {
        if p.is_root() {
            return Err(FsError::InvalidPath {
                path: p.as_str().to_string(),
                reason: "cannot write_atomic directly to workspace root".into(),
            });
        }
        let (sftp, root, abs) = self.guarded(p).await?;
        self.ensure_parent_dirs(&sftp, &root, p).await?;
        let name = abs.rsplit('/').next().unwrap_or("file");
        let seq = SFTP_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = join_abs(
            parent_of(&abs),
            &format!(".{name}.{}.{seq}.ac_tmp", std::process::id()),
        );
        let result = match self.write_tmp(&sftp, &tmp, data).await {
            Ok(()) => self.replace(&sftp, &tmp, &abs).await,
            Err(e) => Err(e),
        };
        if result.is_err() {
            let _ = sftp.remove_file(tmp).await;
        }
        result
    }

    async fn list(&self, p: &WsPath, depth: u8) -> Result<Vec<FsEntry>, FsError> {
        let (sftp, root, abs) = self.guarded(p).await?;
        let max_depth = depth.max(1);
        if !sftp
            .metadata(abs.clone())
            .await
            .map_err(|e| map_sftp_err(e, p.as_str()))?
            .is_dir()
        {
            return Ok(Vec::new());
        }
        let mut entries = Vec::new();
        let mut stack: Vec<(String, String, u8)> = vec![(abs, p.as_str().to_string(), 1)];
        while let Some((dir_abs, dir_rel, level)) = stack.pop() {
            let read_dir = match sftp.read_dir(dir_abs.clone()).await {
                Ok(rd) => rd,
                Err(e) => return Err(self.fail(e, &dir_abs).await),
            };
            for dent in read_dir {
                let name = dent.file_name();
                let lmeta = dent.metadata();
                let ltype = dent.file_type();
                if ltype.is_dir() && DEFAULT_SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                let rel = if dir_rel.is_empty() {
                    name.clone()
                } else {
                    format!("{dir_rel}/{name}")
                };
                let Ok(ws_path) = WsPath::parse(&rel) else {
                    continue;
                };
                let entry_abs = join_abs(&root, ws_path.as_str());
                let meta = if ltype.is_symlink() {
                    match sftp.canonicalize(entry_abs.clone()).await {
                        Ok(real) if is_within(&root, &real) => {}
                        _ => continue,
                    }
                    match sftp.metadata(entry_abs.clone()).await {
                        Ok(m) => m,
                        Err(_) => continue,
                    }
                } else {
                    lmeta.clone()
                };
                if ltype.is_dir() && level < max_depth {
                    stack.push((entry_abs, rel, level + 1));
                }
                entries.push(entry_from_meta(ws_path, &lmeta, &meta));
            }
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }

    async fn stat(&self, p: &WsPath) -> Result<FsEntry, FsError> {
        let (sftp, _, abs) = self.guarded(p).await?;
        let lmeta = self.lstat(&sftp, &abs, p).await?;
        let meta = sftp.metadata(abs).await.unwrap_or_else(|_| lmeta.clone());
        Ok(entry_from_meta(p.clone(), &lmeta, &meta))
    }

    async fn remove(&self, p: &WsPath, recursive: bool) -> Result<(), FsError> {
        if p.is_root() {
            return Err(FsError::InvalidPath {
                path: p.as_str().to_string(),
                reason: "cannot remove workspace root".into(),
            });
        }
        let (sftp, _, abs) = self.guarded(p).await?;
        let lmeta = self.lstat(&sftp, &abs, p).await?;
        if !lmeta.is_dir() {
            return match sftp.remove_file(abs.clone()).await {
                Ok(()) => Ok(()),
                Err(e) => Err(self.fail(e, &abs).await),
            };
        }
        if !recursive {
            return match sftp.remove_dir(abs.clone()).await {
                Ok(()) => Ok(()),
                Err(e) => Err(self.fail(e, &abs).await),
            };
        }
        // Iterative post-order delete; symlinks are unlinked, never followed.
        let mut dirs = vec![abs.clone()];
        let mut idx = 0;
        while idx < dirs.len() {
            let dir = dirs[idx].clone();
            idx += 1;
            let read_dir = match sftp.read_dir(dir.clone()).await {
                Ok(rd) => rd,
                Err(e) => return Err(self.fail(e, &dir).await),
            };
            for dent in read_dir {
                let child = join_abs(&dir, &dent.file_name());
                if dent.file_type().is_dir() {
                    dirs.push(child);
                } else if let Err(e) = sftp.remove_file(child.clone()).await {
                    return Err(self.fail(e, &child).await);
                }
            }
        }
        for dir in dirs.iter().rev() {
            if let Err(e) = sftp.remove_dir(dir.clone()).await {
                return Err(self.fail(e, dir).await);
            }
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
        let (sftp, root, from_abs) = self.guarded(from).await?;
        self.lstat(&sftp, &from_abs, from).await?;
        let (_, _, to_abs) = self.guarded(to).await?;
        self.ensure_parent_dirs(&sftp, &root, to).await?;
        self.replace(&sftp, &from_abs, &to_abs).await
    }

    async fn watch(&self, p: &WsPath) -> Result<FsWatchStream, FsError> {
        let (sftp, _, abs) = self.guarded(p).await?;
        self.lstat(&sftp, &abs, p).await?;
        let mut prev = self.snapshot(p).await?;
        let (tx, rx) = mpsc::channel(128);
        let cancel = CancellationToken::new();
        let cancel_bg = cancel.clone();
        let this = self.clone();
        let target = p.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(this.poll_interval);
            ticker.tick().await;
            loop {
                tokio::select! {
                    _ = cancel_bg.cancelled() => break,
                    _ = ticker.tick() => {
                        // A failed poll (e.g. transient network loss) keeps the previous snapshot
                        // and is retried on the next tick; no events are fabricated.
                        let Ok(next) = this.snapshot(&target).await else { continue };
                        let changed = next.iter().filter(|(k, v)| prev.get(*k) != Some(*v));
                        let removed = prev.keys().filter(|k| !next.contains_key(*k));
                        let events: Vec<FsWatchEvent> = changed
                            .filter_map(|(k, _)| WsPath::parse(k).ok().map(FsWatchEvent::Modified))
                            .chain(removed.filter_map(|k| WsPath::parse(k).ok().map(FsWatchEvent::Removed)))
                            .collect();
                        for ev in events {
                            if tx.send(ev).await.is_err() {
                                return;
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
        RegexMatcherBuilder::new()
            .case_insensitive(query.case_insensitive)
            .build(&query.pattern)
            .map_err(|e| FsError::Search(e.to_string()))?;
        let (_, root, _) = self.guarded(&query.root).await?;
        let max = query.max_results.max(1);
        let cmd = build_search_command(
            &root,
            &query.root,
            &query.pattern,
            query.case_insensitive,
            max,
        );
        let out = self.host_exec(&cmd).await.map_err(FsError::Search)?;
        if out.timed_out {
            return Err(FsError::Search("remote search timed out".into()));
        }
        if out.stdout.trim().is_empty() && !out.stderr.trim().is_empty() {
            let msg: String = out.stderr.trim().chars().take(500).collect();
            return Err(FsError::Search(msg));
        }
        Ok(parse_search_output(&out.stdout, max))
    }

    async fn git_exec(&self, args: &[String]) -> Result<CommandOutput, FsError> {
        let root = self.root_dir().await?;
        let out = self
            .host_exec(&build_git_command(&root, args))
            .await
            .map_err(FsError::Git)?;
        if out.exit_code == GIT_MISSING_EXIT && out.stderr.contains(GIT_MISSING_MARKER) {
            return Err(FsError::Git(
                "git is not installed on the remote host".into(),
            ));
        }
        if out.exit_code == CD_FAILED_EXIT && out.stdout.is_empty() {
            return Err(FsError::NotFound(root));
        }
        Ok(out)
    }

    fn content_hash_hint(&self) -> bool {
        false
    }
}
