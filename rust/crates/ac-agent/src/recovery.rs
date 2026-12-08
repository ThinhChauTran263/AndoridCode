//! Crash recovery for interrupted agent turns (`ToolCallRecovery`).
//!
//! Scans persisted `SessionEvent` logs and in-memory `CanonicalMessage` history for
//! tool calls interrupted mid-execution or while awaiting approval:
//! - In-flight tool calls that never completed are repaired with `TOOL_OUTCOME_UNKNOWN`.
//! - Tool calls blocked on unresolved approvals (never executed) are repaired with `TOOL_NOT_STARTED`.

use std::collections::{BTreeMap, BTreeSet};

use ac_protocol::v1::{
    session_event, SessionEvent, SessionState, SessionStateChanged, ToolCallCompleted,
};
use ac_providers::{CanonicalContentBlock, CanonicalMessage, CanonicalRole};
use ac_storage::Storage;
use chrono::Utc;
use prost::Message;

pub const MARKER_TOOL_OUTCOME_UNKNOWN: &str = "TOOL_OUTCOME_UNKNOWN";
pub const MARKER_TOOL_NOT_STARTED: &str = "TOOL_NOT_STARTED";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterruptedToolStatus {
    OutcomeUnknown {
        call_id: String,
        tool_name: String,
    },
    NotStarted {
        call_id: String,
        tool_name: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryReport {
    pub repaired_unknown: Vec<String>,
    pub repaired_not_started: Vec<String>,
    pub synthetic_events_recorded: usize,
}

impl RecoveryReport {
    pub fn had_repairs(&self) -> bool {
        !self.repaired_unknown.is_empty() || !self.repaired_not_started.is_empty()
    }
}

pub struct ToolCallRecovery;

impl ToolCallRecovery {
    /// Inspects a session's persisted SQLite event stream for orphaned tool calls and
    /// unresolved approval requests.
    pub fn inspect_events(events: &[SessionEvent]) -> Vec<InterruptedToolStatus> {
        let mut started: BTreeMap<String, String> = BTreeMap::new(); // call_id -> tool_name
        let mut completed: BTreeSet<String> = BTreeSet::new();
        let mut pending_approvals: BTreeMap<String, String> = BTreeMap::new(); // request_id -> tool_name
        let mut resolved_approvals: BTreeSet<String> = BTreeSet::new();

        for ev in events {
            let Some(ref detail) = ev.detail else {
                continue;
            };
            match detail {
                session_event::Detail::ToolStarted(ts) => {
                    started.insert(ts.call_id.clone(), ts.tool_name.clone());
                }
                session_event::Detail::ToolCompleted(tc) => {
                    completed.insert(tc.call_id.clone());
                }
                session_event::Detail::ApprovalRequested(ar) => {
                    pending_approvals.insert(ar.request_id.clone(), ar.tool_name.clone());
                }
                session_event::Detail::ApprovalResolved(res) => {
                    resolved_approvals.insert(res.request_id.clone());
                }
                _ => {}
            }
        }

        let mut findings = Vec::new();

        // Any tool waiting on an unresolved approval never began executing
        for (req_id, tool_name) in &pending_approvals {
            if !resolved_approvals.contains(req_id) {
                findings.push(InterruptedToolStatus::NotStarted {
                    call_id: req_id.clone(),
                    tool_name: tool_name.clone(),
                });
            }
        }

        // Any ToolCallStarted without a matching ToolCallCompleted (and not strictly an unresolved approval)
        for (call_id, tool_name) in started {
            if completed.contains(&call_id) {
                continue;
            }
            if pending_approvals.contains_key(&call_id) && !resolved_approvals.contains(&call_id) {
                continue;
            }
            findings.push(InterruptedToolStatus::OutcomeUnknown { call_id, tool_name });
        }

        findings
    }

    /// Repairs persisted SQLite session events and transitions an interrupted session cleanly
    /// back to `idle` after recording synthetic completion markers.
    pub fn recover_storage_session(
        storage: &Storage,
        session_id: &str,
    ) -> Result<RecoveryReport, String> {
        let rows = storage
            .replay_events(session_id, 0)
            .map_err(|e| format!("replay events for recovery: {e}"))?;

        let mut decoded = Vec::with_capacity(rows.len());
        let mut last_turn_id = String::from("recovery");
        for r in rows {
            if let Ok(mut ev) = SessionEvent::decode(r.payload_proto.as_slice()) {
                ev.seq_id = r.seq_id;
                if !ev.turn_id.is_empty() {
                    last_turn_id = ev.turn_id.clone();
                }
                decoded.push(ev);
            }
        }

        let findings = Self::inspect_events(&decoded);
        let mut report = RecoveryReport::default();

        for item in findings {
            let (call_id, tool_name, summary, is_unknown) = match item {
                InterruptedToolStatus::OutcomeUnknown { call_id, tool_name } => (
                    call_id,
                    tool_name,
                    format!(
                        "[{MARKER_TOOL_OUTCOME_UNKNOWN}] Core process crashed or restarted before tool completion. Inspect workspace state before retrying."
                    ),
                    true,
                ),
                InterruptedToolStatus::NotStarted { call_id, tool_name } => (
                    call_id,
                    tool_name,
                    format!(
                        "[{MARKER_TOOL_NOT_STARTED}] Tool execution never started because approval was interrupted."
                    ),
                    false,
                ),
            };

            let ev = SessionEvent {
                seq_id: 0,
                session_id: session_id.to_string(),
                turn_id: last_turn_id.clone(),
                timestamp_ms: Utc::now().timestamp_millis(),
                detail: Some(session_event::Detail::ToolCompleted(ToolCallCompleted {
                    call_id: call_id.clone(),
                    tool_name,
                    exit_code: -1,
                    truncated: false,
                    tokens_saved_by_economizer: 0,
                    output_summary: summary,
                })),
            };
            let bytes = ev.encode_to_vec();
            storage
                .append_event(session_id, &last_turn_id, "tool_completed", &bytes)
                .map_err(|e| format!("append recovery event: {e}"))?;

            if is_unknown {
                report.repaired_unknown.push(call_id);
            } else {
                let _ = storage.resolve_approval(&call_id, "expired");
                report.repaired_not_started.push(call_id);
            }
            report.synthetic_events_recorded += 1;
        }

        if report.had_repairs() {
            let _ = storage.update_session_state(session_id, "idle");
            let state_ev = SessionEvent {
                seq_id: 0,
                session_id: session_id.to_string(),
                turn_id: last_turn_id.clone(),
                timestamp_ms: Utc::now().timestamp_millis(),
                detail: Some(session_event::Detail::StateChanged(SessionStateChanged {
                    state: SessionState::Idle as i32,
                })),
            };
            let _ = storage.append_event(
                session_id,
                &last_turn_id,
                "state_changed",
                &state_ev.encode_to_vec(),
            );
        }

        Ok(report)
    }

    /// Repairs an in-memory `CanonicalMessage` conversation if an assistant `ToolCall` lacks a
    /// matching user `ToolResult` (required by Anthropic/OpenAI wire specs).
    pub fn repair_messages(
        messages: &mut Vec<CanonicalMessage>,
        not_started_ids: &BTreeSet<String>,
    ) -> RecoveryReport {
        let mut report = RecoveryReport::default();
        let mut repaired = Vec::with_capacity(messages.len() + 2);
        let mut idx = 0usize;

        while idx < messages.len() {
            let msg = messages[idx].clone();
            if msg.role == CanonicalRole::Assistant {
                let call_ids: Vec<(String, String)> = msg
                    .blocks
                    .iter()
                    .filter_map(|b| match b {
                        CanonicalContentBlock::ToolCall { id, name, .. } => {
                            Some((id.clone(), name.clone()))
                        }
                        _ => None,
                    })
                    .collect();

                repaired.push(msg);

                if !call_ids.is_empty() {
                    let next_has_results = messages
                        .get(idx + 1)
                        .is_some_and(|m| m.role == CanonicalRole::User);

                    let existing_results: BTreeSet<String> = if next_has_results {
                        messages[idx + 1]
                            .blocks
                            .iter()
                            .filter_map(|b| match b {
                                CanonicalContentBlock::ToolResult { tool_use_id, .. } => {
                                    Some(tool_use_id.clone())
                                }
                                _ => None,
                            })
                            .collect()
                    } else {
                        BTreeSet::new()
                    };

                    let mut missing_blocks = Vec::new();
                    for (cid, tool_name) in call_ids {
                        if existing_results.contains(&cid) {
                            continue;
                        }
                        if not_started_ids.contains(&cid) {
                            report.repaired_not_started.push(cid.clone());
                            missing_blocks.push(CanonicalContentBlock::ToolResult {
                                tool_use_id: cid,
                                content: format!(
                                    "[{MARKER_TOOL_NOT_STARTED}] Tool '{tool_name}' did not start before interruption."
                                ),
                                is_error: true,
                            });
                        } else {
                            report.repaired_unknown.push(cid.clone());
                            missing_blocks.push(CanonicalContentBlock::ToolResult {
                                tool_use_id: cid,
                                content: format!(
                                    "[{MARKER_TOOL_OUTCOME_UNKNOWN}] Tool '{tool_name}' was interrupted mid-execution; verify state before retrying."
                                ),
                                is_error: true,
                            });
                        }
                    }

                    if !missing_blocks.is_empty() {
                        if next_has_results {
                            let mut next_msg = messages[idx + 1].clone();
                            next_msg.blocks.extend(missing_blocks);
                            repaired.push(next_msg);
                            idx += 2;
                            continue;
                        } else {
                            repaired.push(CanonicalMessage {
                                role: CanonicalRole::User,
                                blocks: missing_blocks,
                            });
                        }
                    }
                }
            } else {
                repaired.push(msg);
            }
            idx += 1;
        }

        *messages = repaired;
        report
    }
}
