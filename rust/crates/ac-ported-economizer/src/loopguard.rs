use std::collections::HashMap;

use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const ENVELOPE_HISTORY_CAP: usize = 500;
pub const RECENT_ACTION_CAP: usize = 40;
pub const DIGEST_ACTION_CAP: usize = 24;
pub const RESULT_CAP_CHARS: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopGuardLevel {
    Conservative,
    Default,
    Aggressive,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoopGuardThresholds {
    pub min_turns: u32,
    pub gate_min_turns: u32,
    pub edit_churn: u32,
    pub distinct_edit_files: u32,
    pub error_outputs: u32,
    pub gate_error_outputs: u32,
    pub stagnation: f64,
    pub envelope_pct: f64,
    pub envelope_margin: f64,
    pub envelope_min_samples: usize,
    pub judge_confidence: f64,
    pub backstop_mult: f64,
    pub nudge_on_ambiguous: bool,
}

impl LoopGuardThresholds {
    pub fn for_level(level: LoopGuardLevel) -> Self {
        match level {
            LoopGuardLevel::Conservative => Self {
                min_turns: 28,
                gate_min_turns: 24,
                edit_churn: 5,
                distinct_edit_files: 3,
                error_outputs: 8,
                gate_error_outputs: 8,
                stagnation: 0.30,
                envelope_pct: 90.0,
                envelope_margin: 1.5,
                envelope_min_samples: 7,
                judge_confidence: 0.85,
                backstop_mult: 3.5,
                nudge_on_ambiguous: false,
            },
            LoopGuardLevel::Default => Self {
                min_turns: 20,
                gate_min_turns: 18,
                edit_churn: 4,
                distinct_edit_files: 3,
                error_outputs: 6,
                gate_error_outputs: 8,
                stagnation: 0.20,
                envelope_pct: 90.0,
                envelope_margin: 1.25,
                envelope_min_samples: 5,
                judge_confidence: 0.70,
                backstop_mult: 2.5,
                nudge_on_ambiguous: false,
            },
            LoopGuardLevel::Aggressive => Self {
                min_turns: 14,
                gate_min_turns: 12,
                edit_churn: 3,
                distinct_edit_files: 3,
                error_outputs: 4,
                gate_error_outputs: 8,
                stagnation: 0.12,
                envelope_pct: 90.0,
                envelope_margin: 1.0,
                envelope_min_samples: 3,
                judge_confidence: 0.55,
                backstop_mult: 1.8,
                nudge_on_ambiguous: true,
            },
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpiralSnapshot {
    pub edit_churn: u32,
    pub distinct_edit_files: u32,
    pub error_outputs: u32,
    pub stagnation: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpiralState {
    pub turns: u32,
    pub edit_counts: HashMap<String, u32>,
    pub error_outputs: u32,
    pub test_runs: u32,
    pub fail_sigs: HashMap<String, u32>,
    pub repeated_fail_sigs: u32,
    pub recent: Vec<String>,
}

impl SpiralState {
    pub fn edit_churn(&self) -> u32 {
        self.edit_counts.values().copied().max().unwrap_or(0)
    }

    pub fn distinct_edit_files(&self) -> u32 {
        self.edit_counts.len() as u32
    }

    pub fn stagnation(&self) -> f64 {
        let total: u32 = self.fail_sigs.values().sum();
        if total == 0 {
            0.0
        } else {
            f64::from(self.repeated_fail_sigs) / f64::from(total)
        }
    }

    pub fn snapshot(&self) -> SpiralSnapshot {
        SpiralSnapshot {
            edit_churn: self.edit_churn(),
            distinct_edit_files: self.distinct_edit_files(),
            error_outputs: self.error_outputs,
            stagnation: self.stagnation(),
        }
    }

    pub fn record_call(
        &mut self,
        tool_name: &str,
        target_summary: &str,
        edited_basename: Option<&str>,
        failed: Option<bool>,
        result_text: &str,
        is_verify_cmd: bool,
    ) {
        self.turns += 1;
        if is_verify_cmd {
            self.test_runs += 1;
        }
        if let Some(base) = edited_basename {
            *self.edit_counts.entry(base.to_string()).or_insert(0) += 1;
        }

        let canonical = canonical_tool(tool_name);
        let is_content_tool = matches!(canonical, "view" | "grep" | "glob");
        let clipped = if result_text.len() > RESULT_CAP_CHARS {
            &result_text[..RESULT_CAP_CHARS]
        } else {
            result_text
        };

        let counted_err = if is_content_tool {
            failed == Some(true)
        } else {
            failed != Some(false) && matches_error_pattern(clipped)
        };

        let mut err_tag = String::new();
        if counted_err {
            self.error_outputs += 1;
            if let Some(sig) = failure_signature(clipped) {
                let count = self.fail_sigs.entry(sig.clone()).or_insert(0);
                *count += 1;
                if *count > 1 {
                    self.repeated_fail_sigs += 1;
                }
                err_tag = format!(" [err#{sig}]");
            }
        }

        let short_target: String = target_summary.chars().take(90).collect();
        self.recent
            .push(format!("{canonical}({short_target}){err_tag}"));
        if self.recent.len() > RECENT_ACTION_CAP {
            let drain = self.recent.len() - RECENT_ACTION_CAP;
            self.recent.drain(..drain);
        }
    }

    pub fn recent_digest(&self) -> String {
        let start = self.recent.len().saturating_sub(DIGEST_ACTION_CAP);
        let tail = self.recent[start..].join("\n");
        format!(
            "turns={} edit_churn={} distinct_files={} errors={} stagnation={:.2}\n{}",
            self.turns,
            self.edit_churn(),
            self.distinct_edit_files(),
            self.error_outputs,
            self.stagnation(),
            tail
        )
    }
}

pub fn canonical_tool(name: &str) -> &str {
    match name.to_ascii_lowercase().as_str() {
        "bash" | "shell" | "shell_exec" | "powershell" => "bash",
        "read" | "read_file" | "view" => "view",
        "grep" => "grep",
        "glob" | "list_dir" => "glob",
        "edit" | "multiedit" | "str_replace" | "apply_patch" => "edit",
        "write" | "write_file" | "create" => "create",
        _ => name,
    }
}

pub fn matches_error_pattern(text: &str) -> bool {
    let re = Regex::new(
        r"(?m)(Traceback \(most recent call last\)|\w*Error:|FAILED\b|AssertionError|Exception:|--- FAIL:|FAIL\t|\d+ failing|Failures: [1-9]|^not ok \d)",
    )
    .unwrap_or_else(|_| unreachable!("static regex"));
    re.is_match(text)
}

pub fn is_verify_command(cmd: &str) -> bool {
    let non_run = Regex::new(r"(--help|-h\b|--version|--collect-only|--co\b|--list)")
        .unwrap_or_else(|_| unreachable!("static regex"));
    if non_run.is_match(cmd) {
        return false;
    }
    let verify = Regex::new(
        r"\b(pytest|py\.test|vitest|jest|mocha|playwright\s+test|npm\s+test|pnpm\s+test|yarn\s+test|bun\s+test|go\s+test|cargo\s+test|cargo\s+nextest|make\s+test|ctest|rspec|phpunit|dotnet\s+test|unittest)\b",
    )
    .unwrap_or_else(|_| unreachable!("static regex"));
    verify.is_match(cmd)
}

pub fn failure_signature(text: &str) -> Option<String> {
    let err_re = Regex::new(
        r"(?m)(Traceback|\w*Error:|FAILED\b|AssertionError|Exception:|--- FAIL:|Failures: [1-9]|^not ok \d)",
    )
    .unwrap_or_else(|_| unreachable!("static regex"));
    let norm_re = Regex::new(r"0x[0-9a-fA-F]+|\d+|/\S+").unwrap_or_else(|_| unreachable!("static"));
    let line = text.lines().find(|l| err_re.is_match(l))?;
    let normalized = norm_re.replace_all(line.trim(), "");
    let digest = hex::encode(Sha256::digest(normalized.as_bytes()));
    Some(digest[..10].to_string())
}

pub fn is_stuck(st: &SpiralState, thr: &LoopGuardThresholds) -> bool {
    st.turns >= thr.min_turns
        && (st.edit_churn() >= thr.edit_churn
            || st.distinct_edit_files() >= thr.distinct_edit_files)
        && st.error_outputs >= thr.error_outputs
        && st.stagnation() >= thr.stagnation
}

pub fn gate_for_judge(st: &SpiralState, thr: &LoopGuardThresholds) -> bool {
    st.turns >= thr.gate_min_turns
        && (st.repeated_fail_sigs >= 1 || st.error_outputs >= thr.gate_error_outputs)
}

pub fn percentile_linear(xs: &[f64], p: f64) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    let mut sorted = xs.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    if sorted.len() == 1 {
        return Some(sorted[0]);
    }
    let pos = (p / 100.0) * ((sorted.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(sorted.len() - 1);
    let frac = pos - (lo as f64);
    Some(sorted[lo] + frac * (sorted[hi] - sorted[lo]))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvelopeTracker {
    pub level: LoopGuardLevel,
    pub resolved_turns: Vec<u32>,
    pub resolved_snaps: Vec<SpiralSnapshot>,
}

impl EnvelopeTracker {
    pub fn new(level: LoopGuardLevel) -> Self {
        Self {
            level,
            resolved_turns: Vec::new(),
            resolved_snaps: Vec::new(),
        }
    }

    pub fn record_resolved(&mut self, cum_turns: u32, snap: SpiralSnapshot) {
        if cum_turns == 0 {
            return;
        }
        self.resolved_turns.push(cum_turns);
        self.resolved_snaps.push(snap);
        if self.resolved_turns.len() > ENVELOPE_HISTORY_CAP {
            let drain = self.resolved_turns.len() - ENVELOPE_HISTORY_CAP;
            self.resolved_turns.drain(..drain);
            self.resolved_snaps.drain(..drain);
        }
    }

    pub fn effective_thresholds(&self) -> (LoopGuardThresholds, Option<f64>, Option<f64>) {
        let base = LoopGuardThresholds::for_level(self.level);
        if self.resolved_turns.len() < base.envelope_min_samples {
            return (base, None, None);
        }
        let turns_f: Vec<f64> = self.resolved_turns.iter().map(|&x| f64::from(x)).collect();
        let p90_turns = percentile_linear(&turns_f, base.envelope_pct).unwrap_or(0.0);
        let envelope = p90_turns * base.envelope_margin;
        let backstop = envelope * base.backstop_mult;

        let mut eff = base.clone();
        eff.gate_min_turns = ((0.6 * p90_turns).round() as u32).clamp(6, base.gate_min_turns);
        eff.min_turns = ((0.6 * p90_turns).round() as u32).clamp(8, base.min_turns);

        let churns: Vec<f64> = self.resolved_snaps.iter().map(|s| f64::from(s.edit_churn)).collect();
        let files: Vec<f64> = self
            .resolved_snaps
            .iter()
            .map(|s| f64::from(s.distinct_edit_files))
            .collect();
        let errs: Vec<f64> = self.resolved_snaps.iter().map(|s| f64::from(s.error_outputs)).collect();
        let stags: Vec<f64> = self.resolved_snaps.iter().map(|s| s.stagnation).collect();

        if let Some(p) = percentile_linear(&churns, base.envelope_pct) {
            eff.edit_churn = base.edit_churn.max((p + 1.0).ceil() as u32);
        }
        if let Some(p) = percentile_linear(&files, base.envelope_pct) {
            eff.distinct_edit_files = base.distinct_edit_files.max((p + 1.0).ceil() as u32);
        }
        if let Some(p) = percentile_linear(&errs, base.envelope_pct) {
            eff.error_outputs = base.error_outputs.max((p + 1.0).ceil() as u32);
            eff.gate_error_outputs = base.gate_error_outputs.max(eff.error_outputs);
        }
        if let Some(p) = percentile_linear(&stags, base.envelope_pct) {
            eff.stagnation = base.stagnation.max((p * 1000.0).round() / 1000.0);
        }

        (eff, Some(envelope), Some(backstop))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardAction {
    Continue,
    Nudge { reason: String, prompt: String },
    NoticeStillStuck { reason: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnGuard {
    pub st: SpiralState,
    pub whole: SpiralState,
    pub nudges_done: u32,
    pub nudge_budget: u32,
}

impl TurnGuard {
    pub fn new(nudge_budget: u32) -> Self {
        Self {
            st: SpiralState::default(),
            whole: SpiralState::default(),
            nudges_done: 0,
            nudge_budget: nudge_budget.max(1),
        }
    }

    pub fn fold_tool_call(
        &mut self,
        tool_name: &str,
        target_summary: &str,
        edited_basename: Option<&str>,
        failed: Option<bool>,
        result_text: &str,
        tracker: &EnvelopeTracker,
    ) -> GuardAction {
        let verify = canonical_tool(tool_name) == "bash" && is_verify_command(target_summary);
        self.st
            .record_call(tool_name, target_summary, edited_basename, failed, result_text, verify);
        self.whole
            .record_call(tool_name, target_summary, edited_basename, failed, result_text, verify);

        let (mut thr, envelope, backstop) = tracker.effective_thresholds();
        // Interactive live override: never wake judge before min_turns
        thr.gate_min_turns = thr.gate_min_turns.max(thr.min_turns);

        let cum_turns = f64::from(self.whole.turns);
        if let Some(bt) = backstop {
            if cum_turns >= bt && is_stuck(&self.st, &thr) {
                return self.emit_intervention(format!(
                    "cum-backstop: turns={} errors={} churn={}",
                    self.whole.turns,
                    self.st.error_outputs,
                    self.st.edit_churn()
                ));
            }
        }

        if let Some(env) = envelope {
            if is_stuck(&self.st, &thr) && f64::from(self.st.turns) >= env {
                return self.emit_intervention(format!(
                    "envelope-stuck: turns={} stagnation={:.2}",
                    self.st.turns,
                    self.st.stagnation()
                ));
            }
        } else if is_stuck(&self.st, &thr) && gate_for_judge(&self.st, &thr) {
            return self.emit_intervention(format!(
                "cold-start-stuck: turns={} repeated_fails={}",
                self.st.turns, self.st.repeated_fail_sigs
            ));
        }

        GuardAction::Continue
    }

    fn emit_intervention(&mut self, reason: String) -> GuardAction {
        if self.nudges_done < self.nudge_budget {
            let prompt = format!(
                "Loop Guard Notice ({reason}): You appear to be repeating failing edits or commands \
                 (turns={}, errors={}, repeated_failures={}). Stop repeating the same hypothesis, \
                 state the root premise explicitly, inspect the actual error output, and try a genuinely different approach.",
                self.st.turns, self.st.error_outputs, self.st.repeated_fail_sigs
            );
            self.nudges_done += 1;
            self.st = SpiralState::default();
            GuardAction::Nudge { reason, prompt }
        } else {
            GuardAction::NoticeStillStuck { reason }
        }
    }
}
