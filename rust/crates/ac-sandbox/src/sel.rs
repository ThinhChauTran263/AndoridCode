//! Tamper-evident hash-chained Security Event Log (SEL) ported from KiroCrew `sel.py` (Apache-2.0).

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::credential_gate::redact_secrets;

pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, Serialize, Deserialize)]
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

pub struct SecurityEventLog {
    path: PathBuf,
    hmac_key: [u8; 32],
    last_hash: String,
}

impl SecurityEventLog {
    pub fn open(path: PathBuf, hmac_key: [u8; 32]) -> std::io::Result<Self> {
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
        })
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

    /// Appends a redacted, hash-chained security event entry atomically to disk.
    pub fn append(
        &mut self,
        event_kind: &str,
        session_id: &str,
        tool_name: &str,
        raw_summary: &str,
        decision: &str,
    ) -> std::io::Result<SecurityEventEntry> {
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

    pub fn verify_chain(&self) -> std::io::Result<bool> {
        if !self.path.exists() {
            return Ok(true);
        }
        let file = File::open(&self.path)?;
        let mut expected_prev = GENESIS_HASH.to_string();
        for line in BufReader::new(file).lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let entry: SecurityEventEntry = serde_json::from_str(&line)
                .map_err(|e| std::io::Error::other(format!("corrupt SEL line: {e}")))?;
            if entry.prev_hash != expected_prev {
                return Ok(false);
            }
            let recomputed = Self::compute_chain_hash(&self.hmac_key, &entry);
            if recomputed != entry.entry_hash {
                return Ok(false);
            }
            expected_prev = entry.entry_hash;
        }
        Ok(true)
    }
}
