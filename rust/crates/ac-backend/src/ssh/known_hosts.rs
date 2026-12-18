//! Dedicated TOFU `known_hosts` store with hard-block on `HostKeyMismatch` (Design Doc §4.1, I-8).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::{BackendError, BackendErrorCode};

/// Policy for encountering a host whose key is not yet pinned in `known_hosts`.
///
/// Regardless of policy, a **changed** host key ALWAYS fails with [`HostKeyVerification::Mismatch`]
/// and maps to [`BackendErrorCode::HostKeyMismatch`] (Invariant I-8: no default bypass).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKeyPolicy {
    /// Reject unknown hosts until the user explicitly confirms the TOFU fingerprint.
    Strict,
    /// Accept and atomically pin the server's key on first connection (TOFU).
    TrustOnFirstUse,
}

/// Pinned host key entry stored in `files/config/known_hosts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownHostEntry {
    pub host: String,
    pub port: u16,
    pub key_type: String,
    pub fingerprint_sha256: String,
}

impl KnownHostEntry {
    pub fn host_key_id(host: &str, port: u16) -> String {
        format!("{}:{}", host.trim().to_ascii_lowercase(), port)
    }
}

/// Result of verifying a server's presented SSH public key against [`KnownHostsStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyVerification {
    Matched,
    TrustedOnFirstUse {
        fingerprint_sha256: String,
    },
    Unknown {
        host: String,
        port: u16,
        key_type: String,
        fingerprint_sha256: String,
    },
    Mismatch {
        host: String,
        port: u16,
        expected_fingerprint: String,
        actual_fingerprint: String,
    },
}

/// Thread-safe, atomic-write `known_hosts` file store.
#[derive(Debug)]
pub struct KnownHostsStore {
    path: PathBuf,
    entries: Mutex<BTreeMap<String, KnownHostEntry>>,
}

impl KnownHostsStore {
    pub fn open(path: PathBuf) -> Result<Self, BackendError> {
        let entries = if path.is_file() {
            parse_known_hosts_file(&path)?
        } else {
            BTreeMap::new()
        };
        Ok(Self {
            path,
            entries: Mutex::new(entries),
        })
    }

    /// Ephemeral in-memory store backed by a path (used when file does not exist yet).
    pub fn new_empty(path: PathBuf) -> Self {
        Self {
            path,
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn list_entries(&self) -> Vec<KnownHostEntry> {
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.values().cloned().collect()
    }

    pub fn get(&self, host: &str, port: u16) -> Option<KnownHostEntry> {
        let key = KnownHostEntry::host_key_id(host, port);
        let guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.get(&key).cloned()
    }

    /// Verifies `(host, port)` against pinned entries.
    ///
    /// - Matching fingerprint → `Matched`
    /// - Different fingerprint → **ALWAYS** `Mismatch` (hard block per I-8, never overwritten)
    /// - Not yet pinned:
    ///   - `TrustOnFirstUse` → atomically pins and returns `TrustedOnFirstUse`
    ///   - `Strict` → returns `Unknown` so UI can prompt user with fingerprint
    pub fn verify_or_record(
        &self,
        host: &str,
        port: u16,
        key_type: &str,
        fingerprint_sha256: &str,
        policy: HostKeyPolicy,
    ) -> Result<HostKeyVerification, BackendError> {
        let id = KnownHostEntry::host_key_id(host, port);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());

        if let Some(existing) = guard.get(&id) {
            if existing.fingerprint_sha256 == fingerprint_sha256 {
                return Ok(HostKeyVerification::Matched);
            }
            return Ok(HostKeyVerification::Mismatch {
                host: host.to_string(),
                port,
                expected_fingerprint: existing.fingerprint_sha256.clone(),
                actual_fingerprint: fingerprint_sha256.to_string(),
            });
        }

        match policy {
            HostKeyPolicy::Strict => Ok(HostKeyVerification::Unknown {
                host: host.to_string(),
                port,
                key_type: key_type.to_string(),
                fingerprint_sha256: fingerprint_sha256.to_string(),
            }),
            HostKeyPolicy::TrustOnFirstUse => {
                guard.insert(
                    id,
                    KnownHostEntry {
                        host: host.trim().to_ascii_lowercase(),
                        port,
                        key_type: key_type.to_string(),
                        fingerprint_sha256: fingerprint_sha256.to_string(),
                    },
                );
                self.persist_locked(&guard)?;
                Ok(HostKeyVerification::TrustedOnFirstUse {
                    fingerprint_sha256: fingerprint_sha256.to_string(),
                })
            }
        }
    }

    /// Explicitly pins a host key after user confirmation in the TOFU dialog.
    /// Refuses to overwrite a conflicting existing entry unless [`Self::remove_host`] was called
    /// explicitly by the user (Invariant I-8).
    pub fn pin_host_key(
        &self,
        host: &str,
        port: u16,
        key_type: &str,
        fingerprint_sha256: &str,
    ) -> Result<(), BackendError> {
        let id = KnownHostEntry::host_key_id(host, port);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(&id) {
            if existing.fingerprint_sha256 != fingerprint_sha256 {
                return Err(BackendError::coded(
                    BackendErrorCode::HostKeyMismatch,
                    format!(
                        "host key mismatch for {host}:{port}: expected {}, got {}",
                        existing.fingerprint_sha256, fingerprint_sha256
                    ),
                ));
            }
            return Ok(());
        }
        guard.insert(
            id,
            KnownHostEntry {
                host: host.trim().to_ascii_lowercase(),
                port,
                key_type: key_type.to_string(),
                fingerprint_sha256: fingerprint_sha256.to_string(),
            },
        );
        self.persist_locked(&guard)
    }

    /// Explicitly removes a pinned entry (only triggered by deliberate user action).
    pub fn remove_host(&self, host: &str, port: u16) -> Result<bool, BackendError> {
        let id = KnownHostEntry::host_key_id(host, port);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let existed = guard.remove(&id).is_some();
        if existed {
            self.persist_locked(&guard)?;
        }
        Ok(existed)
    }

    fn persist_locked(
        &self,
        entries: &BTreeMap<String, KnownHostEntry>,
    ) -> Result<(), BackendError> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut content =
            String::from("# AndroidCode pinned SSH host keys (TOFU — do not bypass mismatch)\n");
        for entry in entries.values() {
            content.push_str(&format!(
                "{}:{} {} {}\n",
                entry.host, entry.port, entry.key_type, entry.fingerprint_sha256
            ));
        }
        let tmp = self.path.with_extension("known_hosts.tmp");
        std::fs::write(&tmp, content.as_bytes())?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

fn parse_known_hosts_file(path: &Path) -> Result<BTreeMap<String, KnownHostEntry>, BackendError> {
    let raw = std::fs::read_to_string(path)?;
    let mut map = BTreeMap::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let Some((host, port_str)) = parts[0].rsplit_once(':') else {
            continue;
        };
        let Ok(port) = port_str.parse::<u16>() else {
            continue;
        };
        let entry = KnownHostEntry {
            host: host.to_ascii_lowercase(),
            port,
            key_type: parts[1].to_string(),
            fingerprint_sha256: parts[2].to_string(),
        };
        map.insert(KnownHostEntry::host_key_id(host, port), entry);
    }
    Ok(map)
}
