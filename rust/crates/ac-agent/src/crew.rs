#![forbid(unsafe_code)]
//! Live On-Device Crew & Multi-Agent Coordinator wrapping all 7 Wave C/D crew engines:
//! 1. `ac_ported_kirocrew::crew_pause::CrewPauseState` (`pause_all`, `resume_all`, `continue_worker`, `holds_turn`, `blocks_create`)
//! 2. `ac_ported_kirocrew::crew_timeline` (live Gantt swimlanes from session events)
//! 3. `ac_ported_kirocrew::work_ledger` (Conductor vs Worker disjoint ownership + compaction-surviving `SessionLedgerState`)
//! 4. `ac_ported_kirocrew::change_cards` (`propose_change` validator, preview, apply, undo)
//! 5. `ac_ported_kirocrew::adaptive_concurrency` (AIMD cap from RAM/thermal signals + smooth WRR lanes)
//! 6. `ac_ported_deepseek::agent_team` (CAS Task-Board DAG + write-scope overlap detector)
//! 7. `ac_ported_deepseek::timeline_tree` (weighted hierarchical task tree & interval rollups)
//!
//! Also provides recurring Cron/RRULE schedule store (`recurrence` + `automation_cron`) and Ralph loop state.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use ac_ported_kirocrew::adaptive_concurrency::{
    classify as classify_concurrency_pressure, health_telemetry, is_system_lane, lane_key_for,
    lane_weight, AdaptivePolicy, Decision as ConcurrencyDecision, HealthTelemetry,
    HealthThresholds, LaneCreditSnapshot, LaneScheduler, LastCut, PolicyParams, PolicySnapshot,
    PressureReport, Sample as ConcurrencySample, SpawnGateStats, Thresholds as ConcurrencyThresholds,
};
pub use ac_ported_kirocrew::change_cards::{
    build_preview as build_change_card_preview, build_undo as build_change_card_undo,
    check_editable as check_change_card_editable, list_kinds as list_change_card_kinds,
    offers_no_undo as change_card_offers_no_undo, result_summary as change_card_result_summary,
    setting_risk as change_card_setting_risk, undo_label as change_card_undo_label,
    validate_params as validate_change_card_params, CardCatalogError,
};
pub use ac_ported_kirocrew::crew_pause::{
    CrewPauseState, PauseRecord, ReleaseTaken, ResumeResult,
};
pub use ac_ported_kirocrew::crew_timeline::{
    derive_lane, derive_lane_typed, handoffs as derive_timeline_handoffs, parse_ts,
    redact_labels, summarize as summarize_crew_timeline, summarize_typed, ParsedTimestamp,
    TimelineHandoff, TimelineLane, TimelineMark, TimelineSegment, TimelineSummary, ToolRowKind,
};
pub use ac_ported_kirocrew::work_ledger::{
    build_session_entry_data, conductor_worker_fields_are_disjoint, is_acceptance_concrete,
    ledger_iso_local, ledger_key, may_conduct, render_session_snapshot, require_acceptance,
    require_artifacts, require_choice, require_text, session_ledger_fold, session_ledger_step,
    verdict_after_report, ConductorRecord, SessionEventEntry, SessionLedgerState,
    SessionTriedEntry, WorkEvent, WorkItem, WorkLedgerError, LEDGER_ENTRY_TYPE,
    WORK_ACTIONS, WORK_VERDICTS, WORK_WORKER_STATUSES,
};
use ac_protocol::v1::{session_event, SessionEvent};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use uuid::Uuid;

// =========================================================================
// 1. Adaptive Concurrency Controller (AIMD + Smooth WRR Lanes)
// =========================================================================

/// Thread-safe AIMD + smooth weighted round-robin controller feeding `SubagentRunner`.
#[derive(Clone)]
pub struct AdaptiveConcurrencyController {
    inner: Arc<Mutex<AdaptiveConcurrencyInner>>,
}

struct AdaptiveConcurrencyInner {
    policy: AdaptivePolicy,
    scheduler: LaneScheduler,
}

impl Default for AdaptiveConcurrencyController {
    fn default() -> Self {
        Self::new(PolicyParams::with_exec_ceiling(6), HashMap::new(), 2)
    }
}

impl AdaptiveConcurrencyController {
    pub fn new(
        params: PolicyParams,
        lane_weights: HashMap<String, i64>,
        system_weight: i64,
    ) -> Self {
        let policy = AdaptivePolicy::new(params).unwrap_or_else(|_| {
            AdaptivePolicy::new(PolicyParams::with_exec_ceiling(4)).unwrap_or_else(|_| unreachable!())
        });
        let scheduler = LaneScheduler::new(lane_weights, system_weight);
        Self {
            inner: Arc::new(Mutex::new(AdaptiveConcurrencyInner { policy, scheduler })),
        }
    }

    /// Observes a raw `ac_ported_kirocrew::adaptive_concurrency::Sample` and returns the AIMD decision.
    pub fn observe_sample(&self, sample: ConcurrencySample) -> ConcurrencyDecision {
        match self.inner.lock() {
            Ok(mut guard) => guard.policy.observe(sample),
            Err(poisoned) => poisoned.into_inner().policy.observe(sample),
        }
    }

    /// Convenience adapter observing on-device RAM, thermal/CPU, and event-loop lag signals.
    #[allow(clippy::too_many_arguments)]
    pub fn observe_host_signals(
        &self,
        now_mono: f64,
        rss_mb: f64,
        free_mem_mb: f64,
        cpu_pressure: f64,
        loop_lag_ms: f64,
        running: i64,
        queued: i64,
        completions: i64,
        attributable_timeouts: i64,
    ) -> ConcurrencyDecision {
        let sample = ConcurrencySample {
            t: now_mono,
            rss_mb,
            free_mem_mb,
            cpu_pressure: cpu_pressure.clamp(0.0, 1.0),
            loop_lag_ms: loop_lag_ms.max(0.0),
            running: running.max(0),
            queued: queued.max(0),
            completions: completions.max(0),
            attributable_timeouts: attributable_timeouts.max(0),
            ..ConcurrencySample::default()
        };
        self.observe_sample(sample)
    }

    /// Current active AIMD parallel subagent concurrency cap (always `>= 1`).
    pub fn exec_cap(&self) -> usize {
        let cap = match self.inner.lock() {
            Ok(g) => g.policy.exec_cap(),
            Err(p) => p.into_inner().policy.exec_cap(),
        };
        cap.max(1) as usize
    }

    pub fn gate_cap(&self) -> usize {
        let cap = match self.inner.lock() {
            Ok(g) => g.policy.gate_cap(),
            Err(p) => p.into_inner().policy.gate_cap(),
        };
        cap.max(1) as usize
    }

    pub fn paused(&self) -> bool {
        match self.inner.lock() {
            Ok(g) => g.policy.paused(),
            Err(p) => p.into_inner().policy.paused(),
        }
    }

    pub fn snapshot(&self) -> PolicySnapshot {
        match self.inner.lock() {
            Ok(g) => g.policy.snapshot(),
            Err(p) => p.into_inner().policy.snapshot(),
        }
    }

    /// Picks the next lane under smooth weighted round-robin fairness.
    pub fn pick_lane<S: AsRef<str>>(&self, contending: &[S]) -> Option<String> {
        match self.inner.lock() {
            Ok(mut g) => g.scheduler.pick(contending),
            Err(p) => p.into_inner().scheduler.pick(contending),
        }
    }

    /// Interleaves work items across contending lanes using smooth weighted round-robin.
    pub fn schedule_lanes<T: Clone>(
        &self,
        items: &[T],
        lane_of: impl Fn(&T) -> String,
    ) -> Vec<T> {
        let mut grouped: BTreeMap<String, Vec<T>> = BTreeMap::new();
        for item in items {
            let lane = lane_of(item);
            grouped.entry(lane).or_default().push(item.clone());
        }
        let by_lane: Vec<(String, Vec<T>)> = grouped.into_iter().collect();
        let limit = items.len();
        match self.inner.lock() {
            Ok(mut g) => g.scheduler.interleave(&by_lane, limit),
            Err(p) => p.into_inner().scheduler.interleave(&by_lane, limit),
        }
    }

    pub fn lane_credits(&self) -> BTreeMap<String, LaneCreditSnapshot> {
        match self.inner.lock() {
            Ok(g) => g.scheduler.snapshot(),
            Err(p) => p.into_inner().scheduler.snapshot(),
        }
    }
}

// =========================================================================
// 2. Crew Timeline Derivation from Live SessionEvents
// =========================================================================

fn ms_to_rfc3339(ts_ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ts_ms)
        .unwrap_or_else(Utc::now)
        .to_rfc3339()
}

/// Converts live `ac_protocol::v1::SessionEvent` entries into `crew_timeline` transcript rows
/// and derives Gantt swimlane bars (`turn`, `tool`, `waiting`) and `failed`/`refused` marks.
pub fn derive_swimlane_from_events(
    session_id: &str,
    events: &[SessionEvent],
    now_iso: &str,
    running: bool,
    waiting_now: bool,
) -> Result<Value, String> {
    let now_ts = parse_ts(now_iso).unwrap_or_else(|| {
        let iso = Utc::now().to_rfc3339();
        parse_ts(&iso).unwrap_or_else(ParsedTimestamp::min_utc)
    });

    let mut rows: Vec<Value> = Vec::with_capacity(events.len());
    for ev in events {
        let ts = ms_to_rfc3339(ev.timestamp_ms);
        match &ev.detail {
            Some(session_event::Detail::UserPrompt(u)) => {
                rows.push(json!({
                    "role": "user",
                    "ts": ts,
                    "content": u.text,
                    "meta": { "session_id": session_id, "turn_id": ev.turn_id }
                }));
            }
            Some(session_event::Detail::AssistantDelta(d)) if !d.text_chunk.is_empty() => {
                rows.push(json!({
                    "role": "assistant",
                    "ts": ts,
                    "content": d.text_chunk,
                    "meta": { "session_id": session_id, "turn_id": ev.turn_id }
                }));
            }
            Some(session_event::Detail::ToolStarted(ts_ev)) => {
                let body = if ts_ev.arguments_summary.is_empty() {
                    ts_ev.tool_name.clone()
                } else {
                    format!("{} {}", ts_ev.tool_name, ts_ev.arguments_summary)
                };
                rows.push(json!({
                    "role": "tool",
                    "ts": ts,
                    "content": ac_ported_kirocrew::crew_timeline::tool_row(ToolRowKind::Call, &body),
                    "meta": { "tool_call_id": ts_ev.call_id, "tool": ts_ev.tool_name }
                }));
            }
            Some(session_event::Detail::ToolCompleted(tc)) => {
                let is_error = tc.exit_code != 0;
                let kind = if is_error {
                    ToolRowKind::Refused
                } else {
                    ToolRowKind::Approved
                };
                rows.push(json!({
                    "role": "tool",
                    "ts": ts,
                    "content": ac_ported_kirocrew::crew_timeline::tool_row(kind, &tc.output_summary),
                    "meta": { "tool_call_id": tc.call_id, "error": is_error }
                }));
            }
            Some(session_event::Detail::ApprovalRequested(ar)) => {
                rows.push(json!({
                    "role": "system",
                    "ts": ts,
                    "content": format!("Waiting approval: {}", ar.tool_name),
                    "meta": { "waiting": true, "request_id": ar.request_id }
                }));
            }
            Some(session_event::Detail::Error(err)) => {
                rows.push(json!({
                    "role": "system",
                    "ts": ts,
                    "content": err.message,
                    "meta": { "failed": true, "code": err.code }
                }));
            }
            _ => {}
        }
    }

    let mut lane = derive_lane(&rows, now_ts, running, waiting_now)?;
    if let Some(obj) = lane.as_object_mut() {
        obj.insert("key".into(), Value::String(session_id.to_string()));
        obj.insert("slot".into(), Value::String(session_id.to_string()));
    }
    Ok(lane)
}

/// Derives multi-session Gantt swimlanes, cross-agent handoffs, and overall crew summary.
pub fn derive_gantt_swimlanes(
    session_lanes: &[(&str, Vec<Value>, bool, bool)],
    now_iso: &str,
    live: bool,
) -> Result<Value, String> {
    let now_ts = parse_ts(now_iso).unwrap_or_else(|| {
        let iso = Utc::now().to_rfc3339();
        parse_ts(&iso).unwrap_or_else(ParsedTimestamp::min_utc)
    });
    let mut lanes = Vec::with_capacity(session_lanes.len());
    for (slot, rows, running, waiting_now) in session_lanes {
        let mut lane = derive_lane(rows, now_ts, *running, *waiting_now)?;
        if let Some(obj) = lane.as_object_mut() {
            obj.insert("key".into(), Value::String((*slot).to_string()));
            obj.insert("slot".into(), Value::String((*slot).to_string()));
        }
        lanes.push(lane);
    }
    let lanes_val = Value::Array(lanes.clone());
    let handoffs = derive_timeline_handoffs(&lanes_val)?;
    let summary = summarize_crew_timeline(&lanes_val, now_ts, live)?;
    Ok(json!({
        "lanes": lanes,
        "handoffs": handoffs,
        "summary": summary,
    }))
}

// =========================================================================
// 3. Change Cards Store (propose_change validator / preview / apply / undo)
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeCardRecord {
    pub card_id: String,
    pub kind: String,
    pub params: Value,
    pub snapshot: Value,
    pub preview: Value,
    pub status: String,
    pub undo_plan: Option<Vec<Value>>,
    pub undo_unavailable_reason: Option<String>,
    pub result_summary: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChangeCardManager {
    pub cards: BTreeMap<String, ChangeCardRecord>,
}

impl ChangeCardManager {
    pub fn propose(
        &mut self,
        kind: &str,
        params: &Value,
        snapshot: &Value,
        context: &Value,
    ) -> Result<ChangeCardRecord, String> {
        let clean_params = validate_change_card_params(kind, params)
            .map_err(|e| format!("[{}] {}", e.code, e.message))?;
        let preview = build_change_card_preview(kind, &clean_params, snapshot, context)
            .map_err(|e| format!("[{}] {}", e.code, e.message))?;
        let card_id = format!("card-{}", Uuid::now_v7());
        let no_undo = change_card_offers_no_undo(kind, &clean_params);
        let rec = ChangeCardRecord {
            card_id: card_id.clone(),
            kind: kind.to_string(),
            params: clean_params,
            snapshot: snapshot.clone(),
            preview,
            status: "proposed".to_string(),
            undo_plan: None,
            undo_unavailable_reason: if no_undo {
                Some("no_undo_offered".to_string())
            } else {
                None
            },
            result_summary: None,
            created_at_ms: Utc::now().timestamp_millis(),
        };
        self.cards.insert(card_id, rec.clone());
        Ok(rec)
    }

    pub fn apply(&mut self, card_id: &str, evidence: Option<&Value>) -> Result<ChangeCardRecord, String> {
        let rec = self
            .cards
            .get_mut(card_id)
            .ok_or_else(|| format!("unknown change card '{card_id}'"))?;
        let apply_steps = rec
            .preview
            .get("apply")
            .and_then(Value::as_array)
            .map_or(1i64, |a| a.len().max(1) as i64);
        let ev_val = evidence.cloned().unwrap_or_else(|| json!([{}]));
        let (undo_plan, undo_reason) = build_change_card_undo(
            &rec.kind,
            &rec.params,
            &rec.snapshot,
            &ev_val,
            apply_steps,
            None,
        );
        let title = rec
            .preview
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(&rec.kind);
        let summary = change_card_result_summary(
            &rec.kind,
            &rec.params,
            "apply",
            title,
            Some(apply_steps),
        );
        rec.status = "applied".to_string();
        rec.undo_plan = undo_plan;
        rec.undo_unavailable_reason = undo_reason;
        rec.result_summary = Some(summary);
        Ok(rec.clone())
    }

    pub fn undo(&mut self, card_id: &str) -> Result<ChangeCardRecord, String> {
        let rec = self
            .cards
            .get_mut(card_id)
            .ok_or_else(|| format!("unknown change card '{card_id}'"))?;
        if rec.status != "applied" {
            return Err(format!(
                "change card '{card_id}' is '{}' and cannot be undone",
                rec.status
            ));
        }
        if rec.undo_plan.is_none() {
            let reason = rec
                .undo_unavailable_reason
                .as_deref()
                .unwrap_or("undo unavailable");
            return Err(format!("change card '{card_id}' has no undo plan ({reason})"));
        }
        let title = rec
            .preview
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(&rec.kind);
        let label = change_card_undo_label(&rec.kind);
        rec.status = "undone".to_string();
        rec.result_summary = Some(format!("{label}: {title}"));
        Ok(rec.clone())
    }
}

// =========================================================================
// 4. Work Ledger & Compaction-Surviving Session Ledger
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkLedgerManager {
    pub conductor_slot: String,
    pub goal: String,
    pub items: BTreeMap<String, Value>,
    pub session_ledger_entries: Vec<Value>,
}

impl Default for WorkLedgerManager {
    fn default() -> Self {
        Self {
            conductor_slot: "conductor".to_string(),
            goal: String::new(),
            items: BTreeMap::new(),
            session_ledger_entries: Vec::new(),
        }
    }
}

impl WorkLedgerManager {
    /// Recomputes the compaction-surviving `SessionLedgerState` by folding all recorded entries.
    pub fn session_ledger_state(&self) -> SessionLedgerState {
        session_ledger_fold(&self.session_ledger_entries)
    }

    /// Renders the compaction-surviving Markdown snapshot of the session ledger.
    pub fn render_session_snapshot(&self) -> String {
        let st = self.session_ledger_state();
        if !st.has_content() {
            return String::new();
        }
        render_session_snapshot(&st)
    }

    /// Conductor-only work ledger action (`work_brief`). Enforces disjoint field ownership!
    pub fn conductor_brief(&mut self, args: &Value, now_ms: i64) -> Result<Value, String> {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("list");
        let stamp = ledger_iso_local(now_ms);
        match action {
            "goal" => {
                let goal_text = require_text(
                    args.get("goal").unwrap_or(&Value::Null),
                    2000,
                    "goal",
                    true,
                )
                .map_err(|e| format!("[{}] {}", e.code, e.message))?;
                self.goal = goal_text.clone();
                self.append_session_entry(
                    &self.conductor_slot.clone(),
                    Some(&goal_text),
                    Some("briefing"),
                    None,
                    None,
                    None,
                    None,
                    Some(&format!("Conductor set goal: {goal_text}")),
                    Some("decision"),
                    now_ms,
                );
                Ok(json!({ "ok": true, "goal": self.goal, "disjoint_ownership": conductor_worker_fields_are_disjoint() }))
            }
            "create" => {
                let title = require_text(
                    args.get("title").unwrap_or(&Value::Null),
                    200,
                    "title",
                    true,
                )
                .map_err(|e| format!("[{}] {}", e.code, e.message))?;
                let acceptance = match args.get("acceptance") {
                    Some(v) if !v.is_null() => require_acceptance(v)
                        .map_err(|e| format!("[{}] {}", e.code, e.message))?,
                    _ => Map::new(),
                };
                let item_id = args
                    .get("item_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("wi-{}", self.items.len() + 1));
                if self.items.contains_key(&item_id) {
                    return Err(format!("duplicate work item '{item_id}'"));
                }
                let item = WorkItem::from_value(&json!({
                    "id": item_id,
                    "title": title,
                    "state": "open",
                    "acceptance": Value::Object(acceptance),
                    "created_at": stamp,
                    "updated_at": stamp,
                }));
                let val = item.to_value();
                self.items.insert(item_id.clone(), val.clone());
                Ok(json!({ "ok": true, "item": val, "concrete_acceptance": is_acceptance_concrete(&val["acceptance"]) }))
            }
            "bind" => {
                let item_id = args
                    .get("item_id")
                    .and_then(Value::as_str)
                    .ok_or("work_brief bind requires 'item_id'")?;
                let slot = require_text(
                    args.get("worker_slot").unwrap_or(&Value::Null),
                    512,
                    "worker_slot",
                    true,
                )
                .map_err(|e| format!("[{}] {}", e.code, e.message))?;
                let entry = self
                    .items
                    .get_mut(item_id)
                    .ok_or_else(|| format!("unknown work item '{item_id}'"))?;
                if let Some(obj) = entry.as_object_mut() {
                    obj.insert("worker_slot".into(), Value::String(slot));
                    obj.insert("updated_at".into(), Value::String(stamp));
                }
                Ok(json!({ "ok": true, "item": entry }))
            }
            "decide" => {
                let item_id = args
                    .get("item_id")
                    .and_then(Value::as_str)
                    .ok_or("work_brief decide requires 'item_id'")?;
                let decision = require_text(
                    args.get("decision").unwrap_or(&Value::Null),
                    2000,
                    "decision",
                    true,
                )
                .map_err(|e| format!("[{}] {}", e.code, e.message))?;
                let entry = self
                    .items
                    .get_mut(item_id)
                    .ok_or_else(|| format!("unknown work item '{item_id}'"))?;
                if let Some(obj) = entry.as_object_mut() {
                    obj.insert("decision".into(), Value::String(decision));
                    obj.insert("updated_at".into(), Value::String(stamp));
                }
                Ok(json!({ "ok": true, "item": entry }))
            }
            "verdict" => {
                let item_id = args
                    .get("item_id")
                    .and_then(Value::as_str)
                    .ok_or("work_brief verdict requires 'item_id'")?;
                let allowed: BTreeSet<String> =
                    WORK_VERDICTS.iter().map(|s| (*s).to_string()).collect();
                let verdict = require_choice(
                    args.get("verdict").unwrap_or(&Value::Null),
                    &allowed,
                    "verdict",
                    "invalid_value",
                )
                .map_err(|e| format!("[{}] {}", e.code, e.message))?;
                let entry = self
                    .items
                    .get_mut(item_id)
                    .ok_or_else(|| format!("unknown work item '{item_id}'"))?;
                if let Some(obj) = entry.as_object_mut() {
                    obj.insert("verdict".into(), Value::String(verdict));
                    obj.insert("updated_at".into(), Value::String(stamp));
                }
                Ok(json!({ "ok": true, "item": entry }))
            }
            "close" => {
                let item_id = args
                    .get("item_id")
                    .and_then(Value::as_str)
                    .ok_or("work_brief close requires 'item_id'")?;
                let allowed: BTreeSet<String> = ["accepted", "rejected", "abandoned"]
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect();
                let state = require_choice(
                    args.get("state").unwrap_or(&Value::String("accepted".into())),
                    &allowed,
                    "state",
                    "invalid_value",
                )
                .map_err(|e| format!("[{}] {}", e.code, e.message))?;
                let entry = self
                    .items
                    .get_mut(item_id)
                    .ok_or_else(|| format!("unknown work item '{item_id}'"))?;
                if let Some(obj) = entry.as_object_mut() {
                    obj.insert("state".into(), Value::String(state));
                    obj.insert("updated_at".into(), Value::String(stamp));
                }
                Ok(json!({ "ok": true, "item": entry }))
            }
            "snapshot" => Ok(json!({
                "ok": true,
                "goal": self.goal,
                "snapshot": self.render_session_snapshot(),
                "ledger": self.session_ledger_state().to_value(),
            })),
            "list" => Ok(json!({
                "ok": true,
                "goal": self.goal,
                "items": self.items.values().cloned().collect::<Vec<_>>(),
            })),
            other => Err(format!("invalid work_brief action '{other}'")),
        }
    }

    /// Worker-only work report (`work_report`) + session ledger recording.
    pub fn worker_report(&mut self, slot_key: &str, args: &Value, now_ms: i64) -> Result<Value, String> {
        let allowed_statuses: BTreeSet<String> = WORK_WORKER_STATUSES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let status = require_choice(
            args.get("status").unwrap_or(&Value::Null),
            &allowed_statuses,
            "status",
            "invalid_status",
        )
        .map_err(|e| format!("[{}] {}", e.code, e.message))?;
        let summary = require_text(
            args.get("summary").unwrap_or(&Value::Null),
            500,
            "summary",
            true,
        )
        .map_err(|e| format!("[{}] {}", e.code, e.message))?;
        let artifacts = match args.get("artifacts") {
            Some(v) if !v.is_null() => Some(
                require_artifacts(v).map_err(|e| format!("[{}] {}", e.code, e.message))?,
            ),
            _ => None,
        };

        let stamp = ledger_iso_local(now_ms);
        let mut updated_item = Value::Null;
        if let Some(item_id) = args.get("item_id").and_then(Value::as_str) {
            if let Some(entry) = self.items.get_mut(item_id) {
                let prev_verdict = entry
                    .get("verdict")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let next_verdict = verdict_after_report(Some(&status), prev_verdict.as_deref());
                if let Some(obj) = entry.as_object_mut() {
                    obj.insert("worker_status".into(), Value::String(status.clone()));
                    obj.insert("worker_summary".into(), Value::String(summary.clone()));
                    if let Some(ref arts) = artifacts {
                        obj.insert("artifacts".into(), Value::Object(arts.clone()));
                    }
                    if let Some(v) = next_verdict {
                        obj.insert("verdict".into(), Value::String(v));
                    }
                    obj.insert("updated_at".into(), Value::String(stamp));
                }
                updated_item = entry.clone();
            }
        }

        let phase = args.get("phase").and_then(Value::as_str).or(Some(status.as_str()));
        let goal = args.get("goal").and_then(Value::as_str);
        let next_step = args.get("next_step").and_then(Value::as_str);
        let tried = args.get("tried").and_then(Value::as_str);
        let event_kind = args.get("event_kind").and_then(Value::as_str).or(Some("note"));

        self.append_session_entry(
            slot_key,
            goal,
            phase,
            next_step,
            tried,
            None,
            artifacts.as_ref(),
            Some(&summary),
            event_kind,
            now_ms,
        );

        Ok(json!({
            "ok": true,
            "status": status,
            "summary": summary,
            "item": updated_item,
            "snapshot": self.render_session_snapshot(),
        }))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_session_entry(
        &mut self,
        slot_key: &str,
        goal: Option<&str>,
        phase: Option<&str>,
        next_step: Option<&str>,
        tried_approach: Option<&str>,
        tried_rejected_because: Option<&str>,
        artifacts: Option<&Map<String, Value>>,
        event: Option<&str>,
        event_kind: Option<&str>,
        now_ms: i64,
    ) {
        let data = build_session_entry_data(
            slot_key,
            goal,
            phase,
            next_step,
            tried_approach,
            tried_rejected_because,
            artifacts,
            event,
            event_kind,
        );
        self.session_ledger_entries.push(json!({
            "type": LEDGER_ENTRY_TYPE,
            "time": now_ms,
            "data": data,
        }));
    }
}

// =========================================================================
// 5. Agent Team CAS DAG Board (ac_ported_deepseek::agent_team)
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentTeamBoard {
    pub state: Value,
    pub max_tasks: usize,
}

impl Default for AgentTeamBoard {
    fn default() -> Self {
        Self {
            state: json!({
                "enabled": true,
                "id": "lead",
                "nextTaskNumber": 1,
                "tasks": []
            }),
            max_tasks: 128,
        }
    }
}

impl AgentTeamBoard {
    pub fn create_task(
        &mut self,
        subject: &str,
        description: &str,
        blocked_by: &[String],
        write_scopes: &[String],
    ) -> Result<Value, String> {
        let res = ac_ported_deepseek::agent_team::create_team_task(
            self.state.clone(),
            self.max_tasks as f64,
            json!({
                "subject": subject,
                "description": description,
                "blockedBy": blocked_by,
                "writeScopes": write_scopes,
            }),
        )?;
        if res.get("ok").and_then(Value::as_bool) == Some(true) {
            if let Some(task) = res.get("task").cloned() {
                self.state = ac_ported_deepseek::agent_team::apply_team_task_snapshot(
                    self.state.clone(),
                    task,
                )?;
            }
        }
        Ok(res)
    }

    pub fn get_task(&self, id: &str) -> Result<Value, String> {
        ac_ported_deepseek::agent_team::get_team_task(self.state.clone(), id.to_string())
    }

    pub fn list_tasks(&self) -> Result<Value, String> {
        ac_ported_deepseek::agent_team::list_team_tasks(self.state.clone())
    }

    pub fn update_task(
        &mut self,
        caller_id: &str,
        caller_name: &str,
        request: Value,
    ) -> Result<Value, String> {
        let res = ac_ported_deepseek::agent_team::update_team_task(
            self.state.clone(),
            caller_id.to_string(),
            caller_name.to_string(),
            caller_id.to_string(),
            caller_name.to_string(),
            request,
            json!([]),
        )?;
        if res.get("ok").and_then(Value::as_bool) == Some(true) {
            if let Some(task) = res.get("task").cloned() {
                self.state = ac_ported_deepseek::agent_team::apply_team_task_snapshot(
                    self.state.clone(),
                    task,
                )?;
            }
        }
        Ok(res)
    }
}

// =========================================================================
// 6. Timeline Task Tree (ac_ported_deepseek::timeline_tree)
// =========================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimelineTreeManager {
    pub tasks: Vec<Value>,
    pub history: Vec<Value>,
}

impl TimelineTreeManager {
    pub fn patch(&mut self, patches: Value, at_ms: i64, limit: usize) -> Result<Vec<Value>, String> {
        let mut requested_priorities: BTreeMap<String, Value> = BTreeMap::new();
        let cleaned_patches = match patches {
            Value::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    if let Value::Object(mut map) = item {
                        if let Some(prio) = map.remove("priority") {
                            if let Some(id) = map.get("id").and_then(Value::as_str) {
                                let valid = prio.is_null()
                                    || prio.as_str().is_some_and(|p| {
                                        ac_ported_deepseek::timeline_tree::PRIORITIES.contains(&p)
                                    });
                                if valid {
                                    requested_priorities.insert(id.to_string(), prio);
                                }
                            }
                        }
                        out.push(Value::Object(map));
                    } else {
                        out.push(item);
                    }
                }
                Value::Array(out)
            }
            other => other,
        };
        let mut next = ac_ported_deepseek::timeline_tree::patch_tasks(
            Value::Array(self.tasks.clone()),
            cleaned_patches,
            at_ms as f64,
            limit.clamp(1, 500) as f64,
            json!({ "$undefined": true }),
        )?;
        if !requested_priorities.is_empty() {
            for task in &mut next {
                if let Some(id) = task.get("id").and_then(Value::as_str).map(str::to_string) {
                    if let Some(prio) = requested_priorities.get(&id) {
                        if let Some(obj) = task.as_object_mut() {
                            obj.insert("priority".to_string(), prio.clone());
                        }
                    }
                }
            }
        }
        let next_history = ac_ported_deepseek::timeline_tree::record_task_history(
            Value::Array(self.history.clone()),
            Value::Array(next.clone()),
            at_ms as f64,
        )?;
        self.tasks = next.clone();
        self.history = next_history;
        Ok(next)
    }

    pub fn measure(&self, with_parts: bool) -> Result<Vec<Value>, String> {
        ac_ported_deepseek::timeline_tree::measure_all(
            Value::Array(self.tasks.clone()),
            Value::Bool(with_parts),
        )
    }

    pub fn prioritize(&self, limit: usize) -> Result<Vec<Value>, String> {
        let trees = json!([{
            "id": "session",
            "tasks": self.tasks,
        }]);
        ac_ported_deepseek::timeline_tree::prioritized_tasks(trees, json!(limit.clamp(1, 100)))
    }

    pub fn rollup_periods(&self) -> Result<Value, String> {
        let periods = ac_ported_deepseek::timeline_tree::report_periods(json!({
            "intervalMs": ac_ported_deepseek::timeline_tree::DEFAULT_REPORT_INTERVAL_MS,
            "rollupFactors": ac_ported_deepseek::timeline_tree::DEFAULT_REPORT_ROLLUP_FACTORS,
        }))?;
        let labels: Vec<String> = periods
            .iter()
            .filter_map(|&ms| ac_ported_deepseek::timeline_tree::format_period(ms).ok())
            .collect();
        Ok(json!({
            "periods_ms": periods,
            "labels": labels,
        }))
    }
}

// =========================================================================
// 7. Cron & RFC 5545 RRULE Schedule Store (recurrence + automation_cron)
// =========================================================================

/// Computes the next scheduled UTC occurrence (ISO-8601 + epoch ms) for EITHER a 5-field Cron
/// expression (with IANA timezone via `ac_ported_deepseek::recurrence::cron_next` + UTC fallback
/// via `ac_ported_zcode::gated::automation_cron::compute_next_run_at`) OR an RFC 5545 RRULE
/// (`ac_ported_deepseek::recurrence::rrule_next`).
pub fn next_schedule_occurrence(
    schedule_expr: &str,
    time_zone: &str,
    after_ms: i64,
) -> Result<Value, String> {
    let trimmed = schedule_expr.trim();
    if trimmed.is_empty() {
        return Err("schedule expression must not be empty".to_string());
    }
    let tz = if time_zone.trim().is_empty() {
        "UTC"
    } else {
        time_zone.trim()
    };

    let upper = trimmed.to_ascii_uppercase();
    if upper.contains("FREQ=") || upper.starts_with("RRULE:") || upper.contains("DTSTART") {
        // Normalize shorthand single-line `FREQ=...` / `RRULE:FREQ=...` into canonical two-line
        // `DTSTART:YYYYMMDDTHHMMSSZ\nRRULE:...` expected by DeepSeek's strict RFC 5545 parser.
        let rrule_input = if upper.contains("DTSTART") {
            trimmed.to_string()
        } else {
            let dt = DateTime::<Utc>::from_timestamp_millis(after_ms).unwrap_or_else(Utc::now);
            let dtstart = dt.format("%Y%m%dT%H%M%SZ");
            let rule_body = trimmed
                .strip_prefix("RRULE:")
                .or_else(|| trimmed.strip_prefix("rrule:"))
                .unwrap_or(trimmed);
            format!("DTSTART:{dtstart}\nRRULE:{rule_body}")
        };
        let parsed = ac_ported_deepseek::recurrence::rrule_parse(rrule_input.clone(), false)?;
        if parsed.get("kind").and_then(Value::as_str) != Some("accepted") {
            return Err(format!("invalid RRULE schedule: {parsed}"));
        }
        let next = ac_ported_deepseek::recurrence::rrule_next(rrule_input, after_ms as f64)?;
        if next.get("kind").and_then(Value::as_str) != Some("accepted") {
            return Err(format!("failed computing next RRULE occurrence: {next}"));
        }
        let next_iso = next
            .get("nextScheduledAt")
            .and_then(Value::as_str)
            .map(str::to_string);
        let next_ms = next_iso.as_deref().and_then(|s| {
            DateTime::parse_from_rfc3339(s)
                .ok()
                .map(|dt| dt.timestamp_millis())
        });
        return Ok(json!({
            "kind": "rrule",
            "expression": parsed.get("expression").and_then(Value::as_str).unwrap_or(trimmed),
            "time_zone": parsed.get("timeZone").and_then(Value::as_str).unwrap_or(tz),
            "next_iso": next_iso,
            "next_ms": next_ms,
        }));
    }

    // 5-field Cron with IANA TZ support via DeepSeek `recurrence` + ZCode `automation_cron` validation
    let parsed =
        ac_ported_deepseek::recurrence::cron_parse(trimmed.to_string(), tz.to_string())?;
    if parsed.get("kind").and_then(Value::as_str) == Some("accepted") {
        let next = ac_ported_deepseek::recurrence::cron_next(
            trimmed.to_string(),
            tz.to_string(),
            after_ms as f64,
        )?;
        let next_iso = next
            .get("nextScheduledAt")
            .and_then(Value::as_str)
            .map(str::to_string);
        let next_ms = next_iso.as_deref().and_then(|s| {
            DateTime::parse_from_rfc3339(s)
                .ok()
                .map(|dt| dt.timestamp_millis())
        });
        return Ok(json!({
            "kind": "cron",
            "expression": trimmed,
            "time_zone": parsed.get("timeZone").and_then(Value::as_str).unwrap_or(tz),
            "next_iso": next_iso,
            "next_ms": next_ms,
        }));
    }

    // Fallback to ZCode UTC 5-field cron evaluator if recurrence rejected a ZCode syntax variant
    if ac_ported_zcode::gated::automation_cron::is_valid_cron_expr(trimmed.to_string())? {
        let next_ms = ac_ported_zcode::gated::automation_cron::compute_next_run_at(
            trimmed.to_string(),
            after_ms as f64,
        )?
        .map(|f| f.round() as i64);
        let next_iso = next_ms.map(ms_to_rfc3339);
        return Ok(json!({
            "kind": "cron",
            "expression": trimmed,
            "time_zone": "UTC",
            "next_iso": next_iso,
            "next_ms": next_ms,
        }));
    }

    Err(format!("invalid cron/RRULE expression '{trimmed}': {parsed}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronScheduleEntry {
    pub id: String,
    pub name: String,
    pub schedule: String,
    pub schedule_kind: String,
    pub time_zone: String,
    pub prompt: String,
    pub next_run_iso: Option<String>,
    pub next_run_ms: Option<i64>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CronScheduleStore {
    pub entries: Vec<CronScheduleEntry>,
}

impl CronScheduleStore {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, &bytes).is_ok() {
                if path.exists() {
                    let _ = std::fs::remove_file(path);
                }
                if std::fs::rename(&tmp, path).is_err() {
                    let _ = std::fs::write(path, &bytes);
                    let _ = std::fs::remove_file(&tmp);
                }
            }
        }
    }

    pub fn create(
        &mut self,
        name: &str,
        schedule: &str,
        time_zone: &str,
        prompt: &str,
        now_ms: i64,
    ) -> Result<CronScheduleEntry, String> {
        let next = next_schedule_occurrence(schedule, time_zone, now_ms)?;
        let entry = CronScheduleEntry {
            id: format!("cron-{}", Uuid::now_v7()),
            name: name.trim().to_string(),
            schedule: next
                .get("expression")
                .and_then(Value::as_str)
                .unwrap_or(schedule)
                .to_string(),
            schedule_kind: next
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("cron")
                .to_string(),
            time_zone: next
                .get("time_zone")
                .and_then(Value::as_str)
                .unwrap_or("UTC")
                .to_string(),
            prompt: prompt.trim().to_string(),
            next_run_iso: next
                .get("next_iso")
                .and_then(Value::as_str)
                .map(str::to_string),
            next_run_ms: next.get("next_ms").and_then(Value::as_i64),
            created_at_ms: now_ms,
        };
        self.entries.push(entry.clone());
        Ok(entry)
    }

    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.id != id);
        self.entries.len() < before
    }
}

// =========================================================================
// 8. Ralph Iterative Verify-Fix Loop State
// =========================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RalphLoopState {
    pub active: bool,
    pub objective: String,
    pub verify_commands: Vec<String>,
    pub max_iterations: usize,
    pub current_iteration: usize,
    pub completion_promise: Option<String>,
    pub last_status: String,
    pub history: Vec<String>,
}

// =========================================================================
// 9. Unified On-Device CrewCoordinator
// =========================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct CrewDiskSnapshot {
    work_ledger: WorkLedgerManager,
    change_cards: ChangeCardManager,
    team_board: AgentTeamBoard,
    timeline_tree: TimelineTreeManager,
    ralph: RalphLoopState,
}

/// Unified thread-safe coordinator owning pause state, work/session ledger, change cards,
/// Agent Team CAS DAG board, Timeline Tree, Cron/RRULE store, Ralph loop, and AIMD concurrency.
#[derive(Clone)]
pub struct CrewCoordinator {
    pause_state: Arc<Mutex<CrewPauseState>>,
    disk: Arc<Mutex<CrewDiskSnapshot>>,
    cron_store: Arc<Mutex<CronScheduleStore>>,
    concurrency: AdaptiveConcurrencyController,
    state_path: Option<PathBuf>,
    cron_path: Option<PathBuf>,
}

impl Default for CrewCoordinator {
    fn default() -> Self {
        Self::new(None)
    }
}

impl CrewCoordinator {
    pub fn new(workspace_root: Option<&Path>) -> Self {
        let (state_path, cron_path) = match workspace_root {
            Some(root) => (
                Some(root.join(".androidcode").join("crew_state.json")),
                Some(root.join(".androidcode").join("cron_schedules.json")),
            ),
            None => (None, None),
        };
        let disk = state_path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<CrewDiskSnapshot>(&b).ok())
            .unwrap_or_default();
        let cron = cron_path
            .as_ref()
            .map(|p| CronScheduleStore::load(p))
            .unwrap_or_default();
        Self {
            pause_state: Arc::new(Mutex::new(CrewPauseState::new())),
            disk: Arc::new(Mutex::new(disk)),
            cron_store: Arc::new(Mutex::new(cron)),
            concurrency: AdaptiveConcurrencyController::default(),
            state_path,
            cron_path,
        }
    }

    pub fn concurrency(&self) -> &AdaptiveConcurrencyController {
        &self.concurrency
    }

    fn persist_disk_locked(&self, snapshot: &CrewDiskSnapshot) {
        let Some(ref path) = self.state_path else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(snapshot) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, &bytes).is_ok() {
                if path.exists() {
                    let _ = std::fs::remove_file(path);
                }
                if std::fs::rename(&tmp, path).is_err() {
                    let _ = std::fs::write(path, &bytes);
                    let _ = std::fs::remove_file(&tmp);
                }
            }
        }
    }

    // ── Crew Pause State Machine ──────────────────────────────────────────

    pub fn pause_all(
        &self,
        root: &str,
        tree: &[String],
        stopped: &[String],
        now_iso: &str,
    ) -> Result<PauseRecord, String> {
        let mut guard = self
            .pause_state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.pause(root, tree, stopped, now_iso)
    }

    pub fn resume_all(&self, now_iso: &str) -> Result<BTreeMap<String, ResumeResult>, String> {
        let mut guard = self
            .pause_state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.resume_all(now_iso)
    }

    pub fn continue_worker(
        &self,
        slot_key: &str,
        now_iso: &str,
    ) -> Result<BTreeMap<String, ReleaseTaken>, String> {
        let mut guard = self
            .pause_state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.release(slot_key, now_iso)
    }

    pub fn holds_turn(&self, slot_key: &str, still_root: Option<bool>) -> bool {
        let guard = self
            .pause_state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.holds_turn(slot_key, still_root)
    }

    pub fn blocks_create(&self, caller_key: &str, still_root: Option<bool>) -> bool {
        let guard = self
            .pause_state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.blocks_create(caller_key, still_root)
    }

    pub fn owe_turn(&self, slot_key: &str, now_iso: &str) -> bool {
        let mut guard = self
            .pause_state
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.owe_turn(slot_key, now_iso)
    }

    // ── Work Ledger & Session Ledger ──────────────────────────────────────

    pub fn work_brief(&self, args: &Value, now_ms: i64) -> Result<Value, String> {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        let out = guard.work_ledger.conductor_brief(args, now_ms)?;
        self.persist_disk_locked(&guard);
        Ok(out)
    }

    pub fn work_report(&self, slot_key: &str, args: &Value, now_ms: i64) -> Result<Value, String> {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        let out = guard.work_ledger.worker_report(slot_key, args, now_ms)?;
        self.persist_disk_locked(&guard);
        Ok(out)
    }

    pub fn session_ledger_snapshot(&self) -> String {
        let guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        guard.work_ledger.render_session_snapshot()
    }

    pub fn session_ledger_state(&self) -> SessionLedgerState {
        let guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        guard.work_ledger.session_ledger_state()
    }

    // ── Change Cards ──────────────────────────────────────────────────────

    pub fn propose_change(
        &self,
        kind: &str,
        params: &Value,
        snapshot: &Value,
        context: &Value,
    ) -> Result<ChangeCardRecord, String> {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        let rec = guard.change_cards.propose(kind, params, snapshot, context)?;
        self.persist_disk_locked(&guard);
        Ok(rec)
    }

    pub fn apply_change(
        &self,
        card_id: &str,
        evidence: Option<&Value>,
    ) -> Result<ChangeCardRecord, String> {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        let rec = guard.change_cards.apply(card_id, evidence)?;
        self.persist_disk_locked(&guard);
        Ok(rec)
    }

    pub fn undo_change(&self, card_id: &str) -> Result<ChangeCardRecord, String> {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        let rec = guard.change_cards.undo(card_id)?;
        self.persist_disk_locked(&guard);
        Ok(rec)
    }

    // ── Agent Team CAS DAG Board ──────────────────────────────────────────

    pub fn team_task_create(
        &self,
        subject: &str,
        description: &str,
        blocked_by: &[String],
        write_scopes: &[String],
    ) -> Result<Value, String> {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        let out = guard
            .team_board
            .create_task(subject, description, blocked_by, write_scopes)?;
        self.persist_disk_locked(&guard);
        Ok(out)
    }

    pub fn team_task_list(&self, task_id: Option<&str>) -> Result<Value, String> {
        let guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        match task_id.filter(|s| !s.trim().is_empty()) {
            Some(id) => guard.team_board.get_task(id),
            None => guard.team_board.list_tasks(),
        }
    }

    pub fn team_task_update(
        &self,
        caller_id: &str,
        caller_name: &str,
        request: Value,
    ) -> Result<Value, String> {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        let out = guard
            .team_board
            .update_task(caller_id, caller_name, request)?;
        self.persist_disk_locked(&guard);
        Ok(out)
    }

    // ── Timeline Tree ─────────────────────────────────────────────────────

    pub fn timeline_patch(
        &self,
        patches: Value,
        at_ms: i64,
        limit: usize,
    ) -> Result<Vec<Value>, String> {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        let out = guard.timeline_tree.patch(patches, at_ms, limit)?;
        self.persist_disk_locked(&guard);
        Ok(out)
    }

    pub fn timeline_measure(&self, with_parts: bool) -> Result<Vec<Value>, String> {
        let guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        guard.timeline_tree.measure(with_parts)
    }

    pub fn timeline_prioritize(&self, limit: usize) -> Result<Vec<Value>, String> {
        let guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        guard.timeline_tree.prioritize(limit)
    }

    pub fn timeline_history(&self) -> Vec<Value> {
        let guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        guard.timeline_tree.history.clone()
    }

    pub fn timeline_periods(&self) -> Result<Value, String> {
        let guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        guard.timeline_tree.rollup_periods()
    }

    // ── Cron / RRULE Store ────────────────────────────────────────────────

    pub fn cron_create(
        &self,
        name: &str,
        schedule: &str,
        time_zone: &str,
        prompt: &str,
        now_ms: i64,
    ) -> Result<CronScheduleEntry, String> {
        let mut guard = self.cron_store.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard.create(name, schedule, time_zone, prompt, now_ms)?;
        if let Some(ref p) = self.cron_path {
            guard.save(p);
        }
        Ok(entry)
    }

    pub fn cron_list(&self) -> Vec<CronScheduleEntry> {
        let guard = self.cron_store.lock().unwrap_or_else(|e| e.into_inner());
        guard.entries.clone()
    }

    pub fn cron_delete(&self, id: &str) -> bool {
        let mut guard = self.cron_store.lock().unwrap_or_else(|e| e.into_inner());
        let removed = guard.delete(id);
        if removed {
            if let Some(ref p) = self.cron_path {
                guard.save(p);
            }
        }
        removed
    }

    // ── Ralph Loop State ──────────────────────────────────────────────────

    pub fn ralph_state(&self) -> RalphLoopState {
        let guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        guard.ralph.clone()
    }

    pub fn ralph_update(&self, f: impl FnOnce(&mut RalphLoopState)) -> RalphLoopState {
        let mut guard = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard.ralph);
        let cloned = guard.ralph.clone();
        self.persist_disk_locked(&guard);
        cloned
    }
}
