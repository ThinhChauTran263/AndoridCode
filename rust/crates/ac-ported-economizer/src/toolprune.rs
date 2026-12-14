use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub const HIGH_RISK_FACTOR: u32 = 3;
pub const PENDING_MAX_SECONDS: i64 = 24 * 3600;

/// Interactive work-surface tools that are NEVER pruned (per TokenEconomizer `PROTECTED_TOOLS | INTERACTIVE_PROTECTED`).
pub const PROTECTED_TOOLS: &[&str] = &[
    "read_file",
    "write_file",
    "apply_patch",
    "multi_edit",
    "list_dir",
    "glob",
    "grep",
    "repo_map",
    "shell_exec",
    "git_status",
    "git_diff",
    "git_commit",
    "preview_console_logs",
    "preview_screenshot",
    "lsp_diagnostics",
    "webfetch",
    "websearch",
    "todowrite",
    "todoread",
    "task",
    "skill",
    "use_skill",
    "ask_user",
    "delegate_subagent",
    "memory_query",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolPruneConfig {
    pub evidence_prompts: u32,
    pub min_sessions: u32,
    pub fallback_sessions: u32,
    pub quiet_minutes: i64,
    pub high_risk_tools: BTreeSet<String>,
    pub user_protected: BTreeSet<String>,
}

impl Default for ToolPruneConfig {
    fn default() -> Self {
        let mut high_risk = BTreeSet::new();
        high_risk.insert("NotebookEdit".to_string());
        high_risk.insert("image_media".to_string());
        Self {
            evidence_prompts: 10,
            min_sessions: 2,
            fallback_sessions: 5,
            quiet_minutes: 60,
            high_risk_tools: high_risk,
            user_protected: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ToolPruneState {
    pub used_tools: BTreeSet<String>,
    pub unused_session_streaks: BTreeMap<String, u32>,
    pub unused_prompt_streaks: BTreeMap<String, u32>,
    pub applied_pruned: BTreeSet<String>,
    pub user_kept: BTreeSet<String>,
    pub pending_items: BTreeSet<String>,
    pub pending_since_epoch_s: Option<i64>,
    pub last_activity_epoch_s: i64,
}

impl ToolPruneState {
    pub fn enough_evidence(
        unused_sessions: u32,
        unused_prompts: u32,
        cfg: &ToolPruneConfig,
        high_risk: bool,
    ) -> bool {
        let k = if high_risk { HIGH_RISK_FACTOR } else { 1 };
        (unused_sessions >= cfg.min_sessions && unused_prompts >= cfg.evidence_prompts * k)
            || (unused_sessions >= cfg.fallback_sessions * k)
    }

    pub fn is_protected(&self, tool: &str, cfg: &ToolPruneConfig) -> bool {
        PROTECTED_TOOLS.contains(&tool)
            || self.used_tools.contains(tool)
            || self.user_kept.contains(tool)
            || cfg.user_protected.contains(tool)
    }

    /// Folds one completed session into streak counters and stages eligible unused tools
    /// without mutating active tool definitions mid-session (protecting prompt cache).
    pub fn fold_session(
        &mut self,
        catalog_tools: &[String],
        used_in_session: &BTreeSet<String>,
        prompts_in_session: u32,
        now_epoch_s: i64,
        cfg: &ToolPruneConfig,
    ) {
        let prompt_count = prompts_in_session.max(1);
        for t in used_in_session {
            self.used_tools.insert(t.clone());
            self.unused_session_streaks.insert(t.clone(), 0);
            self.unused_prompt_streaks.insert(t.clone(), 0);
            self.applied_pruned.remove(t);
            self.pending_items.remove(t);
        }

        // Auto-restore invariant: if a previously pruned tool becomes protected, restore immediately.
        let to_restore: Vec<String> = self
            .applied_pruned
            .iter()
            .filter(|t| self.is_protected(t, cfg))
            .cloned()
            .collect();
        for t in to_restore {
            self.applied_pruned.remove(&t);
        }

        for tool in catalog_tools {
            if self.is_protected(tool, cfg) || self.applied_pruned.contains(tool) {
                continue;
            }
            if !used_in_session.contains(tool) {
                let s = self
                    .unused_session_streaks
                    .entry(tool.clone())
                    .and_modify(|v| *v += 1)
                    .or_insert(1);
                let p = self
                    .unused_prompt_streaks
                    .entry(tool.clone())
                    .and_modify(|v| *v += prompt_count)
                    .or_insert(prompt_count);

                let high_risk = cfg.high_risk_tools.contains(tool);
                if Self::enough_evidence(*s, *p, cfg, high_risk)
                    && self.pending_items.insert(tool.clone())
                    && self.pending_since_epoch_s.is_none()
                {
                    self.pending_since_epoch_s = Some(now_epoch_s);
                }
            }
        }

        self.last_activity_epoch_s = now_epoch_s;
    }

    /// Applies staged exclusions ONLY after quiet window (>= quiet_minutes idle) or 24h max wait
    /// so we never bust an active prompt cache.
    pub fn maybe_commit_pending(&mut self, now_epoch_s: i64, cfg: &ToolPruneConfig) -> Vec<String> {
        if self.pending_items.is_empty() {
            return Vec::new();
        }
        let idle_s = now_epoch_s.saturating_sub(self.last_activity_epoch_s);
        let pending_age_s = self
            .pending_since_epoch_s
            .map(|since| now_epoch_s.saturating_sub(since))
            .unwrap_or(0);

        if idle_s >= cfg.quiet_minutes * 60 || pending_age_s >= PENDING_MAX_SECONDS {
            let committed: Vec<String> = self.pending_items.iter().cloned().collect();
            for t in &committed {
                if !self.is_protected(t, cfg) {
                    self.applied_pruned.insert(t.clone());
                }
            }
            self.pending_items.clear();
            self.pending_since_epoch_s = None;
            committed
        } else {
            Vec::new()
        }
    }

    pub fn restore_tool(&mut self, tool: &str) {
        self.applied_pruned.remove(tool);
        self.pending_items.remove(tool);
        self.user_kept.insert(tool.to_string());
    }
}
