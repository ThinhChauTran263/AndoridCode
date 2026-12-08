//! Pure-Rust port of ZCode compact-aware conversation rewind evaluation &
//! active-branch selection (`apps/zcode-cli/packages/contracts/src/rewind/index.ts`).
//!
//! Covers:
//! - [`select_active_conversation_branch`]: append-only transcript active-branch
//!   slicing across rewind target, kept message IDs, branch-cut cursor, and
//!   post-rewind created message IDs
//! - [`evaluate_rewind_target`]: compact-boundary-aware rewind strategy
//!   resolution (`ActiveChain`, `FileOnly`, `Unavailable`) and allowed scope
//!   computation (`Conversation`, `Workspace`, `Both`)

#![forbid(unsafe_code)]

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewindScope {
    Conversation,
    Workspace,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewindStrategy {
    ActiveChain,
    FileOnly,
    ForkRequired,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewindTargetStatus {
    ActiveChain,
    CoveredByCompact,
    Missing,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveConversationBranchOptions {
    pub branch_cut_after_message_id: Option<String>,
    pub rewind_created_message_id: Option<String>,
    pub rewind_kept_message_ids: Option<Vec<String>>,
    pub rewind_target_message_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewindItem {
    pub id: String,
    #[serde(default)]
    pub compact_boundary_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewindTargetEvaluation {
    pub allowed_scopes: Vec<RewindScope>,
    pub compact_boundary_id: Option<String>,
    pub reason: String,
    pub strategy: RewindStrategy,
    pub target_status: RewindTargetStatus,
}

/// Selects the active branch from an append-only conversation transcript using
/// rewind/branch-cut cursors (matching ZCode `selectActiveConversationBranch`).
pub fn select_active_conversation_branch<T: Clone>(
    messages: &[T],
    id_of: impl Fn(&T) -> &str,
    options: &ActiveConversationBranchOptions,
) -> Vec<T> {
    let Some(target_id) = options.rewind_target_message_id.as_deref() else {
        return messages.to_vec();
    };

    let by_id: HashMap<&str, &T> = messages.iter().map(|m| (id_of(m), m)).collect();
    let target_index = messages.iter().position(|m| id_of(m) == target_id);

    let mut kept: Vec<T> = match options.rewind_kept_message_ids.as_deref() {
        Some(ids) => ids
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).map(|m| (*m).clone()))
            .collect(),
        None => match target_index {
            Some(idx) => messages[..idx].to_vec(),
            None => messages.to_vec(),
        },
    };

    if let Some(cut_id) = options.branch_cut_after_message_id.as_deref() {
        if let Some(cut_idx) = messages.iter().position(|m| id_of(m) == cut_id) {
            kept.extend_from_slice(&messages[cut_idx + 1..]);
        }
        return kept;
    }

    if options.rewind_kept_message_ids.is_some() {
        if let Some(created_id) = options.rewind_created_message_id.as_deref()
            && let Some(created_idx) = messages.iter().position(|m| id_of(m) == created_id)
        {
            kept.extend_from_slice(&messages[created_idx..]);
        }
        return kept;
    }

    if target_index.is_none() {
        return messages.to_vec();
    }
    if let Some(created_id) = options.rewind_created_message_id.as_deref()
        && let Some(created_idx) = messages.iter().position(|m| id_of(m) == created_id)
    {
        kept.extend_from_slice(&messages[created_idx..]);
    }
    kept
}

fn active_chain_allowed_scopes(checkpoint_available: bool) -> Vec<RewindScope> {
    if checkpoint_available {
        vec![
            RewindScope::Conversation,
            RewindScope::Workspace,
            RewindScope::Both,
        ]
    } else {
        vec![RewindScope::Conversation]
    }
}

/// Evaluates whether a target message can be rewound under `scope`, taking into
/// account checkpoint availability and any subsequent compaction boundary.
pub fn evaluate_rewind_target(
    items: &[RewindItem],
    target_message_id: &str,
    scope: RewindScope,
    checkpoint_available: bool,
) -> RewindTargetEvaluation {
    let target_index = items.iter().position(|it| it.id == target_message_id);
    let boundary_index = items
        .iter()
        .rposition(|it| it.compact_boundary_id.is_some());
    let compact_boundary_id =
        boundary_index.and_then(|idx| items[idx].compact_boundary_id.clone());

    let Some(target_idx) = target_index else {
        return RewindTargetEvaluation {
            allowed_scopes: Vec::new(),
            compact_boundary_id,
            reason: "target_not_found".into(),
            strategy: RewindStrategy::Unavailable,
            target_status: RewindTargetStatus::Missing,
        };
    };

    let covered_by_compact = boundary_index.is_some_and(|b_idx| target_idx < b_idx);

    if !covered_by_compact {
        let allowed_scopes = active_chain_allowed_scopes(checkpoint_available);
        if !allowed_scopes.contains(&scope) {
            return RewindTargetEvaluation {
                allowed_scopes,
                compact_boundary_id,
                reason: "checkpoint_required_for_workspace_rewind".into(),
                strategy: RewindStrategy::Unavailable,
                target_status: RewindTargetStatus::ActiveChain,
            };
        }
        return RewindTargetEvaluation {
            allowed_scopes,
            compact_boundary_id,
            reason: "target_in_active_chain".into(),
            strategy: RewindStrategy::ActiveChain,
            target_status: RewindTargetStatus::ActiveChain,
        };
    }

    if scope == RewindScope::Workspace {
        if checkpoint_available {
            return RewindTargetEvaluation {
                allowed_scopes: vec![RewindScope::Workspace],
                compact_boundary_id,
                reason: "target_covered_by_compact_file_only_available".into(),
                strategy: RewindStrategy::FileOnly,
                target_status: RewindTargetStatus::CoveredByCompact,
            };
        }
        return RewindTargetEvaluation {
            allowed_scopes: Vec::new(),
            compact_boundary_id,
            reason: "target_covered_by_compact_without_checkpoint".into(),
            strategy: RewindStrategy::Unavailable,
            target_status: RewindTargetStatus::CoveredByCompact,
        };
    }

    let allowed_scopes = active_chain_allowed_scopes(checkpoint_available);
    if !allowed_scopes.contains(&scope) {
        return RewindTargetEvaluation {
            allowed_scopes,
            compact_boundary_id,
            reason: "checkpoint_required_for_workspace_rewind".into(),
            strategy: RewindStrategy::Unavailable,
            target_status: RewindTargetStatus::CoveredByCompact,
        };
    }

    RewindTargetEvaluation {
        allowed_scopes,
        compact_boundary_id,
        reason: "target_covered_by_compact_active_branch_rebuild".into(),
        strategy: RewindStrategy::ActiveChain,
        target_status: RewindTargetStatus::CoveredByCompact,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_branch_selection_handles_branch_cut_and_rewind_created() {
        let msgs: Vec<String> = vec!["m1", "m2", "m3", "m4", "m5"]
            .into_iter()
            .map(String::from)
            .collect();

        // Branch cut after m3 keeps [m1] (before target m2) + [m4, m5] (after cut m3)
        let opts = ActiveConversationBranchOptions {
            rewind_target_message_id: Some("m2".into()),
            branch_cut_after_message_id: Some("m3".into()),
            ..Default::default()
        };
        assert_eq!(
            select_active_conversation_branch(&msgs, |m| m.as_str(), &opts),
            vec!["m1", "m4", "m5"]
        );

        // Explicit kept IDs + created cursor
        let opts_kept = ActiveConversationBranchOptions {
            rewind_target_message_id: Some("m2".into()),
            rewind_kept_message_ids: Some(vec!["m1".into()]),
            rewind_created_message_id: Some("m5".into()),
            branch_cut_after_message_id: None,
        };
        assert_eq!(
            select_active_conversation_branch(&msgs, |m| m.as_str(), &opts_kept),
            vec!["m1", "m5"]
        );
    }

    #[test]
    fn evaluates_rewind_target_across_compact_boundaries_and_checkpoints() {
        let items = vec![
            RewindItem {
                id: "m1".into(),
                compact_boundary_id: None,
            },
            RewindItem {
                id: "m2".into(),
                compact_boundary_id: Some("cb-1".into()),
            },
            RewindItem {
                id: "m3".into(),
                compact_boundary_id: None,
            },
        ];

        // Target after compact boundary with checkpoint => ActiveChain for Both
        let active = evaluate_rewind_target(&items, "m3", RewindScope::Both, true);
        assert_eq!(active.strategy, RewindStrategy::ActiveChain);
        assert_eq!(active.target_status, RewindTargetStatus::ActiveChain);

        // Target after compact boundary without checkpoint => Unavailable for Both
        let no_cp = evaluate_rewind_target(&items, "m3", RewindScope::Both, false);
        assert_eq!(no_cp.strategy, RewindStrategy::Unavailable);
        assert_eq!(no_cp.reason, "checkpoint_required_for_workspace_rewind");

        // Target before compact boundary for Workspace with checkpoint => FileOnly
        let file_only = evaluate_rewind_target(&items, "m1", RewindScope::Workspace, true);
        assert_eq!(file_only.strategy, RewindStrategy::FileOnly);
        assert_eq!(file_only.target_status, RewindTargetStatus::CoveredByCompact);

        // Target before compact boundary for Conversation => ActiveChain rebuild
        let conv = evaluate_rewind_target(&items, "m1", RewindScope::Conversation, false);
        assert_eq!(conv.strategy, RewindStrategy::ActiveChain);
        assert_eq!(conv.reason, "target_covered_by_compact_active_branch_rebuild");

        // Missing target => Unavailable
        let missing = evaluate_rewind_target(&items, "m99", RewindScope::Conversation, true);
        assert_eq!(missing.target_status, RewindTargetStatus::Missing);
        assert_eq!(missing.strategy, RewindStrategy::Unavailable);
    }
}
