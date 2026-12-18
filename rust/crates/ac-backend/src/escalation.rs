//! P4-04: confirmed escalation T1 (`LocalPack`) -> T2A (`ProotLinux`) by stderr signature
//! (Design 0.5 / 2.4).
//!
//! `propose_escalation` only inspects a finished command and never touches disk or the network, so
//! the UI can show "Re-run in Debian (T2A)?" safely. Only `confirm_escalation` (user said yes)
//! writes `.androidcode/compat.json`; `BackendRouter::route` then tries `ProotLinux` first for that
//! directory (P1-04). The proposal carries the matched signature constant, never raw stderr (I-4).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::{
    detect_t1_escalation_signature, BackendError, BackendKind, CommandOutput, CompatStore,
    DistributionFlavor, WorkspaceFs, WsPath,
};

/// A pending, not yet confirmed, suggestion to re-run a failed T1 command inside Debian (T2A).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscalationProposal {
    pub from: BackendKind,
    pub to: BackendKind,
    /// Workspace directory the command ran in; the compat entry is scoped to it and its children.
    pub cwd: WsPath,
    /// Matched entry of `T1_ESCALATION_SIGNATURES`.
    pub signature: &'static str,
    /// Question shown to the user.
    pub prompt: String,
}

/// Proposes T2A when a `LocalPack` command failed with a known Design 2.4 signature.
///
/// `None` for: success, cancellation, a backend other than T1, the Play flavor (T2A is sideload
/// only, I-1) or an unknown error.
pub fn propose_escalation(
    flavor: DistributionFlavor,
    backend: BackendKind,
    cwd: &WsPath,
    output: &CommandOutput,
) -> Option<EscalationProposal> {
    if flavor != DistributionFlavor::Sideload
        || backend != BackendKind::LocalPack
        || output.exit_code == 0
        || output.cancelled
    {
        return None;
    }
    let signature = detect_t1_escalation_signature(&output.stderr)?;
    Some(EscalationProposal {
        from: BackendKind::LocalPack,
        to: BackendKind::ProotLinux,
        cwd: cwd.clone(),
        signature,
        prompt: format!(
            "The command failed with a known Android-native error ('{signature}'). Re-run in Debian (T2A)?"
        ),
    })
}

/// An unconfirmed proposal together with the workspace it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingEscalation {
    pub workspace_root: PathBuf,
    pub proposal: EscalationProposal,
}

/// C14 / P4-04: proposals recorded by the routed backend until the user confirms or dismisses them.
/// Holding a proposal never touches disk; only [`EscalationInbox::confirm`] writes `compat.json`.
#[derive(Debug, Default)]
pub struct EscalationInbox {
    pending: Mutex<Vec<PendingEscalation>>,
}

impl EscalationInbox {
    /// Records `proposal` for `workspace_root`; a newer proposal for the same directory replaces the old one.
    pub fn record(&self, workspace_root: &Path, proposal: EscalationProposal) {
        let mut guard = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = PendingEscalation {
            workspace_root: workspace_root.to_path_buf(),
            proposal,
        };
        match guard.iter_mut().find(|p| {
            p.workspace_root == entry.workspace_root && p.proposal.cwd == entry.proposal.cwd
        }) {
            Some(existing) => *existing = entry,
            None => guard.push(entry),
        }
    }

    pub fn pending(&self) -> Vec<PendingEscalation> {
        self.pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Confirms the proposal for `cwd` in `workspace_root`: writes `compat.json` through `fs`, then removes it.
    pub async fn confirm(
        &self,
        fs: &dyn WorkspaceFs,
        workspace_root: &Path,
        cwd: &str,
    ) -> Result<EscalationProposal, BackendError> {
        let found = self
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|p| p.workspace_root == workspace_root && p.proposal.cwd.as_str() == cwd)
            .cloned();
        let Some(found) = found else {
            return Err(BackendError::Exec(format!(
                "no pending escalation for `{cwd}`"
            )));
        };
        confirm_escalation(fs, &found.proposal).await?;
        self.remove(workspace_root, cwd);
        Ok(found.proposal)
    }

    /// Drops the proposal without writing anything. Returns whether one existed.
    pub fn dismiss(&self, workspace_root: &Path, cwd: &str) -> bool {
        self.remove(workspace_root, cwd)
    }

    fn remove(&self, workspace_root: &Path, cwd: &str) -> bool {
        let mut guard = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let before = guard.len();
        guard.retain(|p| !(p.workspace_root == workspace_root && p.proposal.cwd.as_str() == cwd));
        guard.len() != before
    }
}

/// Persists a confirmed proposal in `.androidcode/compat.json` (updates the entry for the same
/// directory, keeps every other entry and setting).
pub async fn confirm_escalation(
    fs: &dyn WorkspaceFs,
    proposal: &EscalationProposal,
) -> Result<(), BackendError> {
    let mut store = CompatStore::load(fs).await;
    store.record_escalation(proposal.cwd.as_str(), proposal.to, proposal.signature);
    store.save(fs).await
}
