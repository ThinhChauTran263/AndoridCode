//! Tamper-evident hash-chained Security Event Log (SEL) ported from KiroCrew `sel.py` (Apache-2.0).

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::credential_gate::redact_secrets;

pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";
pub const DEFAULT_SEL_MAX_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ROTATED_ARCHIVES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityEventEntry {
    pub ts_ms: i64,
    pub event_kind: String,
    pub session_id: String,
    pub tool_name: String,
    pub summary: String,
    pub decision: String,
    pub prev_hash: String,
    pub entry_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelVerificationReport {
    pub valid: bool,
    pub total_entries: usize,
    pub verified_entries: usize,
    pub first_corrupt_line: Option<usize>,
    pub error: Option<String>,
    pub head_hash: String,
}

pub struct SecurityEventLog {
    path: PathBuf,
    hmac_key: [u8; 32],
    last_hash: String,
    max_bytes: u64,
}

impl SecurityEventLog {
    pub fn open(path: PathBuf, hmac_key: [u8; 32]) -> std::io::Result<Self> {
        Self::open_with_max_bytes(path, hmac_key, DEFAULT_SEL_MAX_BYTES)
    }

    pub fn open_with_max_bytes(
        path: PathBuf,
        hmac_key: [u8; 32],
        max_bytes: u64,
    ) -> std::io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let last_hash = if path.exists() {
            Self::read_last_hash(&path)?.unwrap_or_else(|| GENESIS_HASH.to_string())
        } else {
            GENESIS_HASH.to_string()
        };
        Ok(Self {
            path,
            hmac_key,
            last_hash,
            max_bytes,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    pub fn set_max_bytes(&mut self, max_bytes: u64) {
        self.max_bytes = max_bytes;
    }

    pub fn rotated_path(&self, index: usize) -> PathBuf {
        let mut os = self.path.as_os_str().to_os_string();
        os.push(format!(".{index}"));
        PathBuf::from(os)
    }

    fn read_last_hash(path: &Path) -> std::io::Result<Option<String>> {
        let file = File::open(path)?;
        let mut last = None;
        for line in BufReader::new(file).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(entry) = serde_json::from_str::<SecurityEventEntry>(&line) {
                last = Some(entry.entry_hash);
            }
        }
        Ok(last)
    }

    fn compute_chain_hash(key: &[u8; 32], entry: &SecurityEventEntry) -> String {
        let mut hasher = Sha256::new();
        hasher.update(b"androidcode-sel-v1\0");
        hasher.update(key);
        hasher.update(entry.ts_ms.to_be_bytes());
        hasher.update(entry.event_kind.as_bytes());
        hasher.update(b"\0");
        hasher.update(entry.session_id.as_bytes());
        hasher.update(b"\0");
        hasher.update(entry.tool_name.as_bytes());
        hasher.update(b"\0");
        hasher.update(entry.summary.as_bytes());
        hasher.update(b"\0");
        hasher.update(entry.decision.as_bytes());
        hasher.update(b"\0");
        hasher.update(entry.prev_hash.as_bytes());
        hex::encode(hasher.finalize())
    }

    /// Rotates the active log file when it meets or exceeds `max_bytes`, preserving bounded
    /// self-contained hash-chained archives (`.1`, `.2`, `.3`) and resetting the active chain
    /// back to `GENESIS_HASH`.
    fn maybe_rotate(&mut self) -> std::io::Result<bool> {
        if self.max_bytes == 0 || !self.path.exists() {
            return Ok(false);
        }
        let len = std::fs::metadata(&self.path)?.len();
        if len < self.max_bytes {
            return Ok(false);
        }

        let oldest = self.rotated_path(MAX_ROTATED_ARCHIVES);
        if oldest.exists() {
            let _ = std::fs::remove_file(&oldest);
        }
        for idx in (1..MAX_ROTATED_ARCHIVES).rev() {
            let src = self.rotated_path(idx);
            let dst = self.rotated_path(idx + 1);
            if src.exists() {
                let _ = std::fs::rename(&src, &dst);
            }
        }
        let first = self.rotated_path(1);
        std::fs::rename(&self.path, &first)?;
        self.last_hash = GENESIS_HASH.to_string();
        Ok(true)
    }

    /// Appends a redacted, hash-chained security event entry atomically to disk, rotating
    /// automatically when the active log reaches `max_bytes`.
    pub fn append(
        &mut self,
        event_kind: &str,
        session_id: &str,
        tool_name: &str,
        raw_summary: &str,
        decision: &str,
    ) -> std::io::Result<SecurityEventEntry> {
        self.maybe_rotate()?;
        let safe_summary = redact_secrets(raw_summary);
        let mut entry = SecurityEventEntry {
            ts_ms: Utc::now().timestamp_millis(),
            event_kind: event_kind.to_string(),
            session_id: session_id.to_string(),
            tool_name: tool_name.to_string(),
            summary: safe_summary,
            decision: decision.to_string(),
            prev_hash: self.last_hash.clone(),
            entry_hash: String::new(),
        };
        entry.entry_hash = Self::compute_chain_hash(&self.hmac_key, &entry);

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        let line = serde_json::to_string(&entry)
            .map_err(|e| std::io::Error::other(format!("serialize SEL entry: {e}")))?;
        writeln!(file, "{line}")?;
        file.flush()?;

        self.last_hash = entry.entry_hash.clone();
        Ok(entry)
    }

    /// Queries security event entries from the active log, returning the most recent `limit`
    /// matching entries (newest first). If `limit == 0`, returns all matching entries.
    pub fn query(
        &self,
        limit: usize,
        event_type_filter: Option<&str>,
    ) -> std::io::Result<Vec<SecurityEventEntry>> {
        if !self.path.exists() {
            return Ok(Vec::new());
        }
        let filter = event_type_filter
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let file = File::open(&self.path)?;
        let mut matched = Vec::new();
        for line in BufReader::new(file).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(entry) = serde_json::from_str::<SecurityEventEntry>(&line) {
                if let Some(kind) = filter {
                    if !entry.event_kind.eq_ignore_ascii_case(kind) {
                        continue;
                    }
                }
                matched.push(entry);
            }
        }
        matched.reverse();
        if limit > 0 && matched.len() > limit {
            matched.truncate(limit);
        }
        Ok(matched)
    }

    /// Verifies the full hash chain and returns a structured audit report instead of failing
    /// abruptly on malformed or tampered lines.
    pub fn verify_chain_report(&self) -> std::io::Result<SelVerificationReport> {
        Self::verify_file_chain(&self.path, &self.hmac_key)
    }

    pub fn verify_file_chain(
        path: &Path,
        hmac_key: &[u8; 32],
    ) -> std::io::Result<SelVerificationReport> {
        if !path.exists() {
            return Ok(SelVerificationReport {
                valid: true,
                total_entries: 0,
                verified_entries: 0,
                first_corrupt_line: None,
                error: None,
                head_hash: GENESIS_HASH.to_string(),
            });
        }
        let file = File::open(path)?;
        let mut expected_prev = GENESIS_HASH.to_string();
        let mut total_entries = 0usize;
        let mut verified_entries = 0usize;
        let mut first_corrupt_line: Option<usize> = None;
        let mut error: Option<String> = None;

        for (idx, line) in BufReader::new(file).lines().enumerate() {
            let line_no = idx + 1;
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            total_entries += 1;
            let entry: SecurityEventEntry = match serde_json::from_str(&line) {
                Ok(e) => e,
                Err(e) => {
                    if first_corrupt_line.is_none() {
                        first_corrupt_line = Some(line_no);
                        error = Some(format!("line {line_no}: corrupt JSON ({e})"));
                    }
                    continue;
                }
            };
            if first_corrupt_line.is_some() {
                continue;
            }
            if entry.prev_hash != expected_prev {
                first_corrupt_line = Some(line_no);
                error = Some(format!(
                    "line {line_no}: prev_hash mismatch (expected {}, found {})",
                    expected_prev, entry.prev_hash
                ));
                continue;
            }
            let recomputed = Self::compute_chain_hash(hmac_key, &entry);
            if recomputed != entry.entry_hash {
                first_corrupt_line = Some(line_no);
                error = Some(format!("line {line_no}: entry_hash tampering detected"));
                continue;
            }
            expected_prev = entry.entry_hash;
            verified_entries += 1;
        }

        Ok(SelVerificationReport {
            valid: first_corrupt_line.is_none(),
            total_entries,
            verified_entries,
            first_corrupt_line,
            error,
            head_hash: expected_prev,
        })
    }

    pub fn verify_chain(&self) -> std::io::Result<bool> {
        Ok(self.verify_chain_report()?.valid)
    }
}
