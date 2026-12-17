//! Public types for the journaled, atomic pack installer (P4-01).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Journal phases in execution order. `journal.json` always records the last
/// phase that fully completed. Recovery rolls back anything before
/// `Committed` and rolls forward (cleanup only) from `Committed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalPhase {
    /// Transaction dir created and `db.json` backed up.
    Prepared,
    /// Archive extracted into staging; file plan recorded in the journal.
    Staged,
    /// Every prefix file that will be replaced or removed moved to backup.
    BackedUp,
    /// Staged files moved into the prefix.
    Promoted,
    /// New `db.json` (source of the refcounts) written.
    DbUpdated,
    /// Commit point.
    Committed,
}

impl JournalPhase {
    pub const ALL: [JournalPhase; 6] = [
        JournalPhase::Prepared,
        JournalPhase::Staged,
        JournalPhase::BackedUp,
        JournalPhase::Promoted,
        JournalPhase::DbUpdated,
        JournalPhase::Committed,
    ];
}

/// Which trusted public key validated the manifest signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySlot {
    Current,
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryOutcome {
    /// No pending transaction.
    Clean,
    /// A pending transaction was undone; carries its last completed phase.
    RolledBack(JournalPhase),
    /// A committed transaction was finished (cleanup only).
    Completed,
}

#[derive(Debug, thiserror::Error)]
pub enum PackInstallError {
    #[error("pack io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid pack public key")]
    InvalidKey,
    #[error("pack signature does not verify against the current or next key")]
    Signature,
    #[error("pack sha256 mismatch: expected {expected}, actual {actual}")]
    Sha256Mismatch { expected: String, actual: String },
    #[error("pack prefix mismatch: expected {expected}, actual {actual}")]
    PrefixMismatch { expected: String, actual: String },
    #[error("packs can only be installed for the primary user, not user {user_id}")]
    SecondaryUser { user_id: u32 },
    #[error("archive entry escapes the install root: {0}")]
    PathTraversal(String),
    #[error("unsupported archive entry: {0}")]
    UnsupportedEntry(String),
    #[error("file {path} is owned by pack {owner} with different content")]
    SharedFileConflict { path: String, owner: String },
    #[error("pack is not installed: {0}")]
    NotInstalled(String),
    #[error("invalid pack manifest field: {0}")]
    InvalidManifest(String),
    #[error("invalid install layout: {0}")]
    InvalidLayout(String),
    #[error("pack installer state error: {0}")]
    State(String),
    #[error("pack install interrupted after phase {0:?}")]
    Interrupted(JournalPhase),
}

/// Called after each phase is durably recorded in the journal. Returning
/// `Interrupted` simulates a process kill: the installer stops immediately
/// and leaves the journal for `recover()`. Any other error rolls back inline.
pub trait InstallHooks {
    fn after_phase(&self, phase: JournalPhase) -> Result<(), PackInstallError>;
}

/// Production hooks: never interrupt.
pub struct NoHooks;

impl InstallHooks for NoHooks {
    fn after_phase(&self, _phase: JournalPhase) -> Result<(), PackInstallError> {
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct InstallLayout {
    /// Real directory the pack files land in.
    pub prefix_dir: PathBuf,
    /// Private directory holding `db.json`, `journal.json` and `txn/`.
    pub state_dir: PathBuf,
    /// Prefix the packs were built for (`/data/data/<sideload pkg>/files/usr`).
    pub expected_prefix: String,
    /// Android user id; only user 0 matches the hardcoded build prefix.
    pub android_user_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallReport {
    pub pack_name: String,
    pub version: String,
    pub files_written: usize,
    pub key_slot: KeySlot,
}

/// Signed pack manifest. The signature covers every other field, including
/// the build prefix, so a pack built for another package cannot be relabeled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackManifestV2 {
    pub pack_name: String,
    pub version: String,
    pub abi: String,
    pub prefix: String,
    pub sha256: String,
    pub signature_b64: String,
}

impl PackManifestV2 {
    pub fn signing_payload(&self) -> Vec<u8> {
        format!(
            "androidcode-pack-v2\n{}\n{}\n{}\n{}\n{}\n",
            self.pack_name,
            self.version,
            self.abi,
            self.prefix,
            self.sha256.to_ascii_lowercase()
        )
        .into_bytes()
    }
}
