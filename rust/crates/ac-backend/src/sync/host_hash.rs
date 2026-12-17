//! Host-side batched SHA-256 hashing: one remote `sha256sum` (or `shasum -a 256`) command per
//! batch over the multiplexed [`SshCore`] exec channel, every argument `shell_escape`d.

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

use super::engine::SyncError;
use crate::fs::WsPath;
use crate::ssh::{shell_escape, SshCore};
use crate::CommandOutput;

/// Maximum files per remote hash command.
pub const HOST_HASH_BATCH_MAX_FILES: usize = 256;
/// Maximum escaped-argument bytes per remote hash command (stays far below `ARG_MAX`).
pub const HOST_HASH_BATCH_MAX_BYTES: usize = 64 * 1024;

const TOOL_MISSING_EXIT: i32 = 97;
const CD_FAILED_EXIT: i32 = 98;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
const STDERR_SNIPPET: usize = 240;

/// Result of hashing a set of host files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostHashRun {
    /// Hex SHA-256 per path; files that vanished mid-run are simply absent.
    pub hashes: BTreeMap<WsPath, String>,
    /// Number of remote commands issued (excluding the tool probe).
    pub batches: usize,
    /// Hash tool detected on the host (`sha256sum` or `shasum`); empty when nothing was hashed.
    pub tool: String,
}

/// Computes SHA-256 hashes of host workspace files.
#[async_trait]
pub trait HostHasher: Send + Sync {
    async fn hash_files(&self, paths: &[WsPath]) -> Result<HostHashRun, SyncError>;
}

/// [`HostHasher`] running batched hash commands over SSH, rooted at the same workspace root
/// as the matching `SftpFs` (absolute, or relative to the login directory).
#[derive(Clone)]
pub struct SshSha256Hasher {
    core: SshCore,
    root: String,
    timeout: Duration,
}

impl SshSha256Hasher {
    pub fn new(core: SshCore, root: impl Into<String>) -> Self {
        Self {
            core,
            root: root.into(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Verifies a SHA-256 tool exists on the host before relying on it.
    pub async fn probe_tool(&self) -> Result<String, SyncError> {
        let cmd = format!(
            "if command -v sha256sum >/dev/null 2>&1; then echo sha256sum; \
             elif command -v shasum >/dev/null 2>&1; then echo shasum; \
             else exit {TOOL_MISSING_EXIT}; fi"
        );
        let out = self.run(&cmd).await?;
        let tool = out.stdout.trim();
        match out.exit_code {
            0 if tool == "sha256sum" || tool == "shasum" => Ok(tool.to_string()),
            TOOL_MISSING_EXIT => Err(SyncError::HostHash(
                "neither sha256sum nor shasum is available on the host".into(),
            )),
            code => Err(SyncError::HostHash(format!(
                "hash tool probe failed (exit {code}): {}",
                snippet(&out.stderr)
            ))),
        }
    }

    async fn run(&self, cmd: &str) -> Result<CommandOutput, SyncError> {
        let out = self
            .core
            .exec(
                cmd,
                &BTreeMap::new(),
                self.timeout,
                CancellationToken::new(),
            )
            .await
            .map_err(|e| SyncError::HostHash(e.to_string()))?;
        if out.timed_out || out.cancelled {
            return Err(SyncError::HostHash(format!(
                "host hash command did not finish (timed_out={}, cancelled={})",
                out.timed_out, out.cancelled
            )));
        }
        Ok(out)
    }
}

#[async_trait]
impl HostHasher for SshSha256Hasher {
    async fn hash_files(&self, paths: &[WsPath]) -> Result<HostHashRun, SyncError> {
        if paths.is_empty() {
            return Ok(HostHashRun::default());
        }
        let tool = self.probe_tool().await?;
        let invocation = if tool == "shasum" {
            "shasum -a 256"
        } else {
            "sha256sum"
        };
        let mut run = HostHashRun {
            tool,
            ..HostHashRun::default()
        };
        for batch in batch_args(paths) {
            let cmd = format!(
                "cd {} || exit {CD_FAILED_EXIT}; {invocation} {}",
                shell_escape(&self.root),
                batch.join(" ")
            );
            let out = self.run(&cmd).await?;
            match out.exit_code {
                // 1: a listed file vanished before hashing; it is treated as absent.
                0 | 1 => {}
                CD_FAILED_EXIT => {
                    return Err(SyncError::HostHash(format!(
                        "cannot enter host workspace root '{}'",
                        self.root
                    )))
                }
                code => {
                    return Err(SyncError::HostHash(format!(
                        "{invocation} exited {code}: {}",
                        snippet(&out.stderr)
                    )))
                }
            }
            for (name, hash) in parse_sha256sum_output(&out.stdout) {
                let rel = name.strip_prefix("./").unwrap_or(&name);
                if let Ok(p) = WsPath::parse(rel) {
                    run.hashes.insert(p, hash);
                }
            }
            run.batches += 1;
        }
        Ok(run)
    }
}

/// Splits paths into escaped `./rel` argument lists bounded by count and byte size.
/// The `./` prefix keeps names starting with `-` from being parsed as options.
fn batch_args(paths: &[WsPath]) -> Vec<Vec<String>> {
    let mut batches = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut cur_bytes = 0usize;
    for p in paths {
        let arg = shell_escape(&format!("./{}", p.as_str()));
        if !cur.is_empty()
            && (cur.len() >= HOST_HASH_BATCH_MAX_FILES
                || cur_bytes + arg.len() + 1 > HOST_HASH_BATCH_MAX_BYTES)
        {
            batches.push(std::mem::take(&mut cur));
            cur_bytes = 0;
        }
        cur_bytes += arg.len() + 1;
        cur.push(arg);
    }
    if !cur.is_empty() {
        batches.push(cur);
    }
    batches
}

/// Parses `sha256sum` / `shasum -a 256` output (text `  ` or binary ` *` separator, and the
/// GNU `\`-prefixed escaped form for names containing `\`, `\n` or `\r`).
pub fn parse_sha256sum_output(out: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for raw in out.lines() {
        let (escaped, line) = match raw.strip_prefix('\\') {
            Some(rest) => (true, rest),
            None => (false, raw),
        };
        if line.len() < 67 || !line.is_char_boundary(64) {
            continue;
        }
        let (hash, rest) = line.split_at(64);
        if !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let Some(name) = rest.strip_prefix("  ").or_else(|| rest.strip_prefix(" *")) else {
            continue;
        };
        let name = if escaped {
            unescape(name)
        } else {
            name.to_string()
        };
        map.insert(name, hash.to_ascii_lowercase());
    }
    map
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn snippet(s: &str) -> String {
    s.trim().chars().take(STDERR_SNIPPET).collect()
}
