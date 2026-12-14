//! Pure-Rust port of KiroCrew's conductor work ledger & append-only session ledger
//! (`work_vocab.py`, `work_ledger_records.py`, `work_ledger_rules.py`,
//! `session_ledger_layout.py`, `session_ledger.py`, and `crew_log/projection_ledger.py`).
//!
//! Covers:
//! 1. Disjoint conductor vs. worker vocabularies, ownership tables, coercers, and content-addressed event IDs.
//! 2. Work ledger record types, field validation rules, conducting depth guards, and derived read predicates.
//! 3. Append-only session ledger key folding, entry construction, state folding, and snapshot rendering.

#![forbid(unsafe_code)]

use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Weekday};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

// ── Part A: Work Vocabularies & Writer Ownership Rules ───────────────────────

pub const WORK_FOLD_NAME: &str = "work";
pub const WORK_ACTORS: &[&str] = &["conductor", "worker", "person"];
pub const WORK_ACTIONS: &[&str] = &[
    "create", "goal", "bind", "decide", "verdict", "close", "accept", "ask", "report", "steer",
    "retire", "destroy", "release",
];
pub const WORK_ITEM_STATES: &[&str] = &["open", "accepted", "rejected", "abandoned"];
pub const TERMINAL_ITEM_STATES: &[&str] = &["accepted", "rejected", "abandoned"];
pub const WORK_VERDICTS: &[&str] = &["pass", "fail", "pending", "refused", "error"];
pub const WORK_WORKER_STATUSES: &[&str] = &["progress", "done", "blocked", "question", "reply"];
pub const WORK_WAKE_STATUSES: &[&str] = &["done", "blocked", "question", "reply"];
pub const WORK_REMOTE_DISPATCH_STATUSES: &[&str] = &["reply"];
pub const WORK_REMOTE_DISPATCH_SETTING: &str = "work_ledger.remote_dispatch";
pub const WORK_BLOCKED_REASONS: &[&str] = &["approval", "needs_human"];
pub const WORK_REASON_STATUSES: &[&str] = &["blocked", "question"];
pub const STALE_ELIGIBLE_STATUSES: &[&str] = &["progress"];
pub const WAITING_STATUSES: &[&str] = &["blocked", "question"];
pub const WORK_EVENT_KINDS: &[&str] = &[
    "create", "bind", "report", "decision", "verdict", "close", "steer", "retire", "destroy",
    "ask", "release",
];
pub const CONDUCTOR_ACTIONS: &[&str] = &["create", "bind", "decide", "verdict", "close", "goal"];
pub const WORK_CONDUCTOR_RETIRE_REASONS: &[&str] = &["login_blocked", "wrong_crew"];
pub const RETIRED_BINDING_STATES: &[&str] = &["retired", "destroyed"];
pub const WORK_DISCUSSION_PHASES: &[&str] = &["talking", "checking", "asking", "done"];

/// Conductor action -> exclusive fields owned by that action.
pub const WORK_CONDUCTOR_FIELDS: &[(&str, &[&str])] = &[
    ("create", &["title", "acceptance", "round"]),
    ("bind", &["worker_session_key", "worker_instance_id"]),
    ("decide", &["decision", "round"]),
    ("verdict", &["verdict", "fails"]),
    ("close", &["state", "decision"]),
    ("accept", &["acceptance"]),
    ("ask", &["ask"]),
    (
        "retire",
        &[
            "worker_session_key",
            "worker_instance_id",
            "retired_bindings",
        ],
    ),
    ("destroy", &["retired_bindings"]),
    ("release", &["worker_session_key"]),
];

/// Worker-owned fields on a work item (disjoint from conductor-owned fields).
pub const WORK_WORKER_FIELDS: &[&str] = &[
    "status",
    "reason",
    "wake_at",
    "summary",
    "artifacts",
    "pr",
    "discussion",
    "last_report_at",
    "received_at",
];

/// Acceptance kinds and the fields evaluated for concreteness.
pub const ACCEPTANCE_READ_FIELDS: &[(&str, &[&str])] = &[
    ("pr_checks", &["pr", "repo"]),
    ("pr_merged", &["pr", "repo"]),
    ("file", &["path", "exists"]),
    ("human_approval", &[]),
    ("cmd", &[]),
    ("edition_check", &["check", "ref"]),
    ("git_commit", &["repo", "branch", "base"]),
];

pub const SCHEMA_VERSION: i64 = 1;
pub const WORK_STORED_ITEM_LIMIT: usize = 256;
pub const WORK_CLOSED_WINDOW: usize = 32;
pub const WORK_TOMBSTONE_LIMIT: usize = 4096;
pub const WORK_MAX_DEPTH_DEFAULT: i64 = 2;
pub const WORK_MAX_DEPTH_MIN: i64 = 2;
pub const WORK_MAX_DEPTH_MAX: i64 = 10;
pub const WORK_MAX_DEPTH_SETTING: &str = "work_ledger.max_depth";
pub const MAX_DISPATCH_TAG_LEN: usize = 32;
pub const MAX_DISPATCH_TAGS: usize = 16;
pub const MAX_RETIRED_BINDINGS: usize = 8;
pub const WORK_MAX_PEER_SLOT_CHARS: usize = 512;
pub const WORK_MAX_INSTANCE_ID_CHARS: usize = 128;
pub const WORK_MAX_ARTIFACT_VALUE_CHARS: usize = 512;
pub const WORK_MAX_RETIRE_REASON_CHARS: usize = 64;
pub const WORK_MAX_STAMP_CHARS: usize = 64;
pub const WORK_ASK_WHAT_CHARS: usize = 200;
pub const WORK_ASK_WHY_CHARS: usize = 600;
pub const WORK_ASK_LABEL_CHARS: usize = 120;
pub const WORK_ASK_OUTCOME_CHARS: usize = 300;
pub const WORK_ASK_MAX_OPTIONS: usize = 6;

pub const MAX_ITEMS_PER_CONDUCTOR: i64 = 32;
pub const DEFAULT_GOAL_CONCURRENCY_CAP: i64 = MAX_ITEMS_PER_CONDUCTOR;
pub const MAX_GOAL_CONCURRENCY_CAP: i64 = MAX_ITEMS_PER_CONDUCTOR;
pub const MAX_EVENTS_PER_ITEM: usize = 200;
pub const MAX_DEPTH: i64 = WORK_MAX_DEPTH_DEFAULT;
pub const MAX_GOAL_CHARS: usize = 2000;
pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_DECISION_CHARS: usize = 2000;
pub const MAX_SUMMARY_CHARS: usize = 500;
pub const MAX_EVENT_TEXT_CHARS: usize = 500;
pub const MAX_ARTIFACT_KEYS: usize = 16;
pub const MAX_ARTIFACT_KEY_CHARS: usize = 64;
pub const MAX_ARTIFACT_VALUE_CHARS: usize = WORK_MAX_ARTIFACT_VALUE_CHARS;
pub const MIN_PR: i64 = 1;
pub const MAX_PR: i64 = 1_000_000_000;
pub const MAX_RECORD_BYTES: usize = 1_000_000;
pub const DEFAULT_STALE_WINDOW_SECS: f64 = 900.0;
pub const MAX_WAKE_AT_SECS: f64 = 24.0 * 60.0 * 60.0;
pub const PENDING_BUDGET_SECS: f64 = 24.0 * 60.0 * 60.0;
pub const LEGACY_GOAL_BASE: i64 = -1;

pub const CODE_NO_LEDGER: &str = "no_ledger";
pub const CODE_UNKNOWN_ITEM: &str = "unknown_item";
pub const CODE_ALREADY_BOUND: &str = "already_bound";
pub const CODE_DUPLICATE_ITEM: &str = "duplicate_item";
pub const CODE_ITEM_CLOSED: &str = "item_closed";
pub const CODE_ITEM_CAP_EXCEEDED: &str = "item_cap_exceeded";
pub const CODE_GOAL_CONCURRENCY_CAP_REACHED: &str = "goal_concurrency_cap_reached";
pub const CODE_HOST_MEMORY_CRITICAL: &str = "host_memory_critical";
pub const CODE_CREW_LOG_INCOMPLETE: &str = "crew_log_incomplete";
pub const CODE_CACHE_DIRTY: &str = "cache_dirty";
pub const CODE_DEPTH_EXCEEDED: &str = "depth_exceeded";
pub const CODE_FIELD_TOO_LONG: &str = "field_too_long";
pub const CODE_INVALID_ACTION: &str = "invalid_action";
pub const CODE_INVALID_STATUS: &str = "invalid_status";
pub const CODE_INVALID_VALUE: &str = "invalid_value";
pub const CODE_LEDGER_NOT_FINISHED: &str = "ledger_not_finished";
pub const CODE_WAKE_AT_REQUIRES_PROGRESS: &str = "wake_at_requires_progress";
pub const CODE_WAKE_AT_INVALID: &str = "wake_at_invalid";
pub const CODE_WAKE_AT_IN_PAST: &str = "wake_at_in_past";
pub const CODE_WAKE_AT_TOO_FAR: &str = "wake_at_too_far";

// ── Part C: Session Ledger Constants ─────────────────────────────────────────

pub const LEDGER_ENTRY_TYPE: &str = "ledger/recorded";
pub const SESSION_TERMINAL_PHASES: &[&str] = &["done", "abandoned"];
pub const SESSION_EVENT_KINDS: &[&str] = &[
    "progress",
    "decision",
    "tried",
    "blocked",
    "unblocked",
    "phase",
    "note",
];
pub const SESSION_MAX_TEXT: usize = 2000;
pub const SESSION_MAX_PHASE: usize = 128;
pub const SESSION_MAX_ARTIFACT_KEY: usize = 128;
pub const SESSION_MAX_TRIED: usize = 50;
pub const SESSION_MAX_ARTIFACTS: usize = 32;
pub const SESSION_MAX_EVENTS: usize = 100;
pub const SESSION_MAX_EVENT_TAIL: usize = 20;
const STORE_NAME_READABLE_MAX: usize = 80;
const SNAPSHOT_MAX_CHARS: usize = 1600;
const SNAPSHOT_FIELD_MAX: usize = 300;
const SNAPSHOT_TRIED_TAIL: usize = 3;
const SNAPSHOT_HEADER: &str =
    "[work ledger — durable state for this session; authoritative over memory of prior cycles]";

static DISCUSSION_THREAD_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^(?:https?://|/(?:artifacts|chat|schedule|capabilities|settings)\b)").ok()
});
static ACCEPTANCE_GH_REPO_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9._-]{1,100}\z").ok());
static ACCEPTANCE_CHECK_NAME_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\A[a-z][a-z0-9-]{0,31}\z").ok());
static ACCEPTANCE_CHECK_REF_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9._-]{0,127}\z").ok());
static ACCEPTANCE_GIT_BRANCH_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\A[A-Za-z0-9][A-Za-z0-9._/-]{0,199}\z").ok());
static ACCEPTANCE_GIT_BASE_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\A[0-9a-f]{7,64}\z").ok());

/// Structured error raised when a work ledger invariant or field cap is violated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkLedgerError {
    pub message: String,
    pub code: String,
    pub field: Option<String>,
}

impl WorkLedgerError {
    pub fn new(message: impl Into<String>, code: impl Into<String>, field: Option<String>) -> Self {
        Self {
            message: message.into(),
            code: code.into(),
            field,
        }
    }
}

/// Conductor ledger header record (`ConductorRecord`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConductorRecord {
    pub schema: i64,
    pub slot_key: String,
    pub goal: String,
    pub round: i64,
    pub depth: i64,
    pub parent_item: Option<String>,
    pub created_at: String,
    pub generation: String,
    pub goal_version: i64,
    pub recorded_at: String,
    pub created_total: i64,
    pub concurrency_cap: i64,
    pub goal_items_base: i64,
    pub goal_id: String,
    pub round_started_at: String,
}

impl Default for ConductorRecord {
    fn default() -> Self {
        Self {
            schema: SCHEMA_VERSION,
            slot_key: String::new(),
            goal: String::new(),
            round: 0,
            depth: 0,
            parent_item: None,
            created_at: String::new(),
            generation: String::new(),
            goal_version: 0,
            recorded_at: String::new(),
            created_total: 0,
            concurrency_cap: DEFAULT_GOAL_CONCURRENCY_CAP,
            goal_items_base: 0,
            goal_id: String::new(),
            round_started_at: String::new(),
        }
    }
}

impl ConductorRecord {
    pub fn goal_items_used(&self) -> i64 {
        if self.goal_items_base == LEGACY_GOAL_BASE {
            0
        } else {
            (self.created_total - self.goal_items_base).max(0)
        }
    }

    pub fn from_value(raw: &Value) -> Self {
        let Some(m) = raw.as_object() else {
            return Self::default();
        };
        let cap = m
            .get("concurrency_cap")
            .and_then(finite_int)
            .filter(|&n| (1..=MAX_GOAL_CONCURRENCY_CAP).contains(&n))
            .unwrap_or(DEFAULT_GOAL_CONCURRENCY_CAP);
        let goal_items_base = if m.contains_key("goal_items_base") {
            m.get("goal_items_base")
                .and_then(finite_int)
                .unwrap_or(0)
                .max(0)
        } else {
            LEGACY_GOAL_BASE
        };
        Self {
            schema: m
                .get("schema")
                .and_then(finite_int)
                .unwrap_or(SCHEMA_VERSION),
            slot_key: as_str(m.get("slot_key")),
            goal: as_str(m.get("goal")),
            round: m.get("round").and_then(finite_int).unwrap_or(0),
            depth: m.get("depth").and_then(finite_int).unwrap_or(0),
            parent_item: as_opt_str(m.get("parent_item")),
            created_at: as_str(m.get("created_at")),
            generation: as_str(m.get("generation")),
            goal_version: m.get("goal_version").and_then(finite_int).unwrap_or(0),
            recorded_at: as_str(m.get("recorded_at")),
            created_total: m
                .get("created_total")
                .and_then(finite_int)
                .unwrap_or(0)
                .max(0),
            concurrency_cap: cap,
            goal_items_base,
            goal_id: as_str(m.get("goal_id")),
            round_started_at: as_str(m.get("round_started_at")),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "schema": self.schema,
            "slot_key": self.slot_key,
            "goal": self.goal,
            "round": self.round,
            "depth": self.depth,
            "parent_item": self.parent_item,
            "created_at": self.created_at,
            "generation": self.generation,
            "goal_version": self.goal_version,
            "recorded_at": self.recorded_at,
            "created_total": self.created_total,
            "concurrency_cap": self.concurrency_cap,
            "goal_items_base": self.goal_items_base,
            "goal_id": self.goal_id,
            "round_started_at": self.round_started_at,
        })
    }
}

/// One dispatched work item with disjoint conductor, worker, and server fields.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkItem {
    pub item_id: String,
    pub title: String,
    pub acceptance: Map<String, Value>,
    pub state: String,
    pub verdict: Option<String>,
    pub decision: String,
    pub worker_session_key: Option<String>,
    pub worker_instance_id: Option<String>,
    pub retired_bindings: Vec<Value>,
    pub round: i64,
    pub fails: i64,
    pub status: Option<String>,
    pub reason: Option<String>,
    pub wake_at: Option<String>,
    pub summary: String,
    pub artifacts: Vec<(String, String)>,
    pub pr: Option<i64>,
    pub last_report_at: Option<String>,
    pub received_at: Option<String>,
    pub created_at: String,
    pub closed_at: Option<String>,
    pub decided_at: Option<String>,
    pub pending_since: Option<String>,
    pub pending_wake_at: Option<String>,
    pub ask: Option<Value>,
    pub discussion: Option<Value>,
    pub schema: i64,
    pub recorded_at: String,
}

impl Default for WorkItem {
    fn default() -> Self {
        Self {
            item_id: String::new(),
            title: String::new(),
            acceptance: Map::new(),
            state: "open".into(),
            verdict: None,
            decision: String::new(),
            worker_session_key: None,
            worker_instance_id: None,
            retired_bindings: Vec::new(),
            round: 0,
            fails: 0,
            status: None,
            reason: None,
            wake_at: None,
            summary: String::new(),
            artifacts: Vec::new(),
            pr: None,
            last_report_at: None,
            received_at: None,
            created_at: String::new(),
            closed_at: None,
            decided_at: None,
            pending_since: None,
            pending_wake_at: None,
            ask: None,
            discussion: None,
            schema: SCHEMA_VERSION,
            recorded_at: String::new(),
        }
    }
}

impl WorkItem {
    pub fn is_terminal(&self) -> bool {
        TERMINAL_ITEM_STATES.contains(&self.state.as_str())
    }

    pub fn from_value(raw: &Value) -> Self {
        let Some(m) = raw.as_object() else {
            return Self::default();
        };
        let state = as_str(m.get("state"));
        let status =
            as_opt_str(m.get("status")).filter(|s| WORK_WORKER_STATUSES.contains(&s.as_str()));
        let reason =
            as_opt_str(m.get("reason")).filter(|s| WORK_BLOCKED_REASONS.contains(&s.as_str()));
        let verdict = as_opt_str(m.get("verdict")).filter(|s| WORK_VERDICTS.contains(&s.as_str()));
        let artifacts = m
            .get("artifacts")
            .and_then(Value::as_object)
            .map(|am| {
                am.iter()
                    .filter_map(|(k, v)| v.as_str().map(|vs| (k.clone(), vs.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        let non_empty = |k: &str| as_opt_str(m.get(k)).filter(|s| !s.is_empty());
        Self {
            item_id: as_str(m.get("item_id")),
            title: as_str(m.get("title")),
            acceptance: m
                .get("acceptance")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
            state: if WORK_ITEM_STATES.contains(&state.as_str()) {
                state
            } else {
                "open".into()
            },
            verdict,
            decision: as_str(m.get("decision")),
            worker_session_key: as_opt_str(m.get("worker_session_key")),
            worker_instance_id: non_empty("worker_instance_id"),
            retired_bindings: m
                .get("retired_bindings")
                .map(coerce_retired_bindings)
                .unwrap_or_default(),
            round: m.get("round").and_then(finite_int).unwrap_or(0),
            fails: m.get("fails").and_then(finite_int).unwrap_or(0),
            status,
            reason,
            wake_at: non_empty("wake_at"),
            summary: as_str(m.get("summary")),
            artifacts,
            pr: m.get("pr").and_then(finite_int),
            last_report_at: as_opt_str(m.get("last_report_at")),
            received_at: non_empty("received_at"),
            created_at: as_str(m.get("created_at")),
            closed_at: as_opt_str(m.get("closed_at")),
            decided_at: as_opt_str(m.get("decided_at")),
            pending_since: as_opt_str(m.get("pending_since")),
            pending_wake_at: non_empty("pending_wake_at"),
            ask: m.get("ask").and_then(coerce_ask),
            discussion: m.get("discussion").and_then(coerce_discussion),
            recorded_at: as_str(m.get("recorded_at")),
            schema: m
                .get("schema")
                .and_then(finite_int)
                .unwrap_or(SCHEMA_VERSION),
        }
    }

    pub fn to_value(&self) -> Value {
        let mut art = Map::new();
        for (k, v) in &self.artifacts {
            art.insert(k.clone(), Value::String(v.clone()));
        }
        let mut out = Map::new();
        out.insert("schema".into(), json!(self.schema));
        out.insert("item_id".into(), json!(self.item_id));
        out.insert("title".into(), json!(self.title));
        out.insert("acceptance".into(), Value::Object(self.acceptance.clone()));
        out.insert("state".into(), json!(self.state));
        out.insert("verdict".into(), json!(self.verdict));
        out.insert("decision".into(), json!(self.decision));
        out.insert("worker_session_key".into(), json!(self.worker_session_key));
        out.insert("round".into(), json!(self.round));
        out.insert("fails".into(), json!(self.fails));
        out.insert("status".into(), json!(self.status));
        out.insert("reason".into(), json!(self.reason));
        out.insert("summary".into(), json!(self.summary));
        out.insert("artifacts".into(), Value::Object(art));
        out.insert("pr".into(), json!(self.pr));
        out.insert("last_report_at".into(), json!(self.last_report_at));
        out.insert("created_at".into(), json!(self.created_at));
        out.insert("closed_at".into(), json!(self.closed_at));
        out.insert("decided_at".into(), json!(self.decided_at));
        out.insert("pending_since".into(), json!(self.pending_since));
        out.insert("recorded_at".into(), json!(self.recorded_at));
        if let Some(v) = self.worker_instance_id.as_deref().filter(|s| !s.is_empty()) {
            out.insert("worker_instance_id".into(), json!(v));
        }
        if let Some(v) = self.wake_at.as_deref().filter(|s| !s.is_empty()) {
            out.insert("wake_at".into(), json!(v));
        }
        if let Some(v) = self.pending_wake_at.as_deref().filter(|s| !s.is_empty()) {
            out.insert("pending_wake_at".into(), json!(v));
        }
        if let Some(v) = self.received_at.as_deref().filter(|s| !s.is_empty()) {
            out.insert("received_at".into(), json!(v));
        }
        if !self.retired_bindings.is_empty() {
            out.insert(
                "retired_bindings".into(),
                Value::Array(self.retired_bindings.clone()),
            );
        }
        if let Some(v) = &self.ask {
            out.insert("ask".into(), v.clone());
        }
        if let Some(v) = &self.discussion {
            out.insert("discussion".into(), v.clone());
        }
        Value::Object(out)
    }
}

/// One event line in a work item's append-only log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkEvent {
    pub id: String,
    pub ts: String,
    pub item_id: String,
    pub kind: String,
    pub status: Option<String>,
    pub text: String,
}

impl WorkEvent {
    pub fn is_progress_report(&self) -> bool {
        self.kind == "report" && self.status.as_deref() == Some("progress")
    }

    pub fn from_value(raw: &Value) -> Option<Self> {
        let m = raw.as_object()?;
        let kind = as_str(m.get("kind"));
        if !WORK_EVENT_KINDS.contains(&kind.as_str()) {
            return None;
        }
        let status =
            as_opt_str(m.get("status")).filter(|s| WORK_WORKER_STATUSES.contains(&s.as_str()));
        Some(Self {
            id: as_str(m.get("id")),
            ts: as_str(m.get("ts")),
            item_id: as_str(m.get("item_id")),
            kind,
            status,
            text: as_str(m.get("text")),
        })
    }

    pub fn to_value(&self) -> Value {
        json!({
            "id": self.id,
            "ts": self.ts,
            "item_id": self.item_id,
            "kind": self.kind,
            "status": self.status,
            "text": self.text,
        })
    }
}

/// Append-only session ledger state produced by folding `ledger/recorded` entries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionLedgerState {
    pub goal: String,
    pub phase: String,
    pub next: String,
    pub tried: Vec<SessionTriedEntry>,
    pub artifacts: Vec<(String, String)>,
    pub events: Vec<SessionEventEntry>,
    pub created_at: String,
    pub last_progress_at: String,
    pub finished_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTriedEntry {
    pub approach: String,
    pub rejected_because: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionEventEntry {
    pub ts: String,
    pub kind: String,
    pub text: String,
}

impl SessionLedgerState {
    pub fn has_content(&self) -> bool {
        !self.goal.is_empty()
            || !self.phase.is_empty()
            || !self.next.is_empty()
            || !self.tried.is_empty()
            || !self.artifacts.is_empty()
    }

    pub fn to_value(&self) -> Value {
        let mut art = Map::new();
        for (k, v) in &self.artifacts {
            art.insert(k.clone(), Value::String(v.clone()));
        }
        json!({
            "schema": SCHEMA_VERSION,
            "goal": self.goal,
            "phase": self.phase,
            "next": self.next,
            "tried": self.tried,
            "artifacts": Value::Object(art),
            "events": self.events,
            "created_at": self.created_at,
            "last_progress_at": self.last_progress_at,
            "finished_at": self.finished_at,
        })
    }
}

// ── Helper utilities ─────────────────────────────────────────────────────────

fn as_str(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}

fn as_opt_str(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str).map(str::to_string)
}

fn py_is_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(py_is_space)
}

fn take_chars(s: &str, limit: usize) -> String {
    s.chars().take(limit).collect()
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Coerces a JSON value to a finite exact integer (rejecting bools, NaN/Inf, and fractional floats).
pub fn finite_int(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(i)
            } else if let Some(u) = n.as_u64() {
                i64::try_from(u).ok()
            } else if let Some(f) = n.as_f64() {
                if !f.is_finite()
                    || f.fract() != 0.0
                    || f < (i64::MIN as f64)
                    || f > (i64::MAX as f64)
                {
                    None
                } else {
                    Some(f as i64)
                }
            } else {
                None
            }
        }
        _ => None,
    }
}

fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || (c as u32) == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(s) => py_repr_str(s),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 1e16 {
                    format!("{f:.1}")
                } else {
                    format!("{f}")
                }
            } else {
                n.to_string()
            }
        }
        Value::Array(arr) => {
            let parts: Vec<String> = arr.iter().map(py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(m) => {
            if m.len() == 1 {
                if let Some(Value::String(s)) = m.get("$float") {
                    if s == "inf" || s.ends_with("inity") && !s.starts_with('-') {
                        return "inf".into();
                    }
                    if s == "-inf" || s.ends_with("inity") && s.starts_with('-') {
                        return "-inf".into();
                    }
                    if s.eq_ignore_ascii_case("nan") {
                        return "nan".into();
                    }
                }
                if let Some(Value::String(s)) = m.get("$int") {
                    return s.clone();
                }
            }
            let parts: Vec<String> = m
                .iter()
                .map(|(k, val)| format!("{}: {}", py_repr_str(k), py_repr(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn contains_non_finite_json(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_f64().is_some_and(|f| !f.is_finite()),
        Value::Array(a) => a.iter().any(contains_non_finite_json),
        Value::Object(m) => {
            if m.len() == 1
                && m.get("$float").and_then(Value::as_str).is_some_and(|s| {
                    s == "inf"
                        || s == "-inf"
                        || s.ends_with("inity")
                        || s.eq_ignore_ascii_case("nan")
                })
            {
                return true;
            }
            m.values().any(contains_non_finite_json)
        }
        _ => false,
    }
}

fn py_json_bytes_utf8(v: &Value) -> usize {
    fn write_val(v: &Value, out: &mut String) {
        match v {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Number(n) => out.push_str(&n.to_string()),
            Value::String(s) => {
                out.push('"');
                for ch in s.chars() {
                    match ch {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\x08' => out.push_str("\\b"),
                        '\x0c' => out.push_str("\\f"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Value::Array(arr) => {
                out.push('[');
                for (i, item) in arr.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_val(item, out);
                }
                out.push(']');
            }
            Value::Object(m) => {
                out.push('{');
                for (i, (k, val)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write_val(&Value::String(k.clone()), out);
                    out.push_str(": ");
                    write_val(val, out);
                }
                out.push('}');
            }
        }
    }
    let mut s = String::new();
    write_val(v, &mut s);
    s.len()
}

// ── ISO-8601 & Timestamp Parsing (Python 3.12 parity) ────────────────────────

#[derive(Debug, Clone, Copy)]
struct ParsedIso {
    local: NaiveDateTime,
    offset_us: Option<i64>,
}

fn parse_digits(bytes: &[u8]) -> Option<u32> {
    bytes.iter().try_fold(0_u32, |acc, &b| {
        b.is_ascii_digit().then(|| acc * 10 + u32::from(b - b'0'))
    })
}

fn parse_iso_date(b: &[u8]) -> Option<(NaiveDate, usize)> {
    if b.len() < 7 {
        return None;
    }
    let year = parse_digits(&b[0..4])? as i32;
    if !(1..=9999).contains(&year) {
        return None;
    }
    if b[4] == b'-' && b.get(5) == Some(&b'W') {
        let week = parse_digits(b.get(6..8)?)?;
        let (dow, end) = if b.get(8) == Some(&b'-') && b.get(9).is_some_and(u8::is_ascii_digit) {
            (u32::from(b[9] - b'0'), 10)
        } else {
            (1, 8)
        };
        let wd = Weekday::try_from((dow.checked_sub(1)?) as u8).ok()?;
        let d = NaiveDate::from_isoywd_opt(year, week, wd)?;
        return (1..=9999).contains(&d.year()).then_some((d, end));
    }
    if b[4] == b'W' {
        let week = parse_digits(b.get(5..7)?)?;
        let (dow, end) = if b.get(7).is_some_and(u8::is_ascii_digit) {
            (u32::from(b[7] - b'0'), 8)
        } else {
            (1, 7)
        };
        let wd = Weekday::try_from((dow.checked_sub(1)?) as u8).ok()?;
        let d = NaiveDate::from_isoywd_opt(year, week, wd)?;
        return (1..=9999).contains(&d.year()).then_some((d, end));
    }
    let (m, d, end) = if b[4] == b'-' {
        if b.len() < 10 || b[7] != b'-' {
            return None;
        }
        (parse_digits(&b[5..7])?, parse_digits(&b[8..10])?, 10)
    } else {
        (parse_digits(b.get(4..6)?)?, parse_digits(b.get(6..8)?)?, 8)
    };
    Some((NaiveDate::from_ymd_opt(year, m, d)?, end))
}

fn parse_hms_and_frac(b: &[u8], pos: &mut usize) -> Option<(u32, u32, u32, u32)> {
    let hh = parse_digits(b.get(*pos..*pos + 2)?)?;
    if hh >= 24 {
        return None;
    }
    *pos += 2;
    let (mut mm, mut ss, mut us) = (0, 0, 0);
    if *pos < b.len() && (b[*pos] == b':' || b[*pos].is_ascii_digit()) {
        let ext = b[*pos] == b':';
        if ext {
            *pos += 1;
        }
        mm = parse_digits(b.get(*pos..*pos + 2)?)?;
        if mm >= 60 {
            return None;
        }
        *pos += 2;
        if *pos < b.len() && (b[*pos] == b':' || b[*pos].is_ascii_digit()) {
            if ext {
                if b[*pos] != b':' {
                    return None;
                }
                *pos += 1;
            } else if b[*pos] == b':' {
                return None;
            }
            ss = parse_digits(b.get(*pos..*pos + 2)?)?;
            if ss >= 60 {
                return None;
            }
            *pos += 2;
        }
    }
    if matches!(b.get(*pos), Some(b'.' | b',')) {
        *pos += 1;
        let start = *pos;
        while *pos < b.len() && b[*pos].is_ascii_digit() {
            *pos += 1;
        }
        let mut scale = 100_000_u32;
        for &d in b[start..*pos].iter().take(6) {
            us += u32::from(d - b'0') * scale;
            scale /= 10;
        }
    }
    Some((hh, mm, ss, us))
}

fn parse_iso_raw(value: &str) -> Option<ParsedIso> {
    if value.is_empty() {
        return None;
    }
    let (date, date_end) = parse_iso_date(value.as_bytes())?;
    let rest = &value[date_end..];
    if rest.is_empty() {
        return Some(ParsedIso {
            local: date.and_time(NaiveTime::MIN),
            offset_us: None,
        });
    }
    let sep = rest.chars().next()?;
    let tb = &rest.as_bytes()[sep.len_utf8()..];
    let mut pos = 0;
    let (hh, mm, ss, us) = parse_hms_and_frac(tb, &mut pos)?;
    let tz = &tb[pos..];
    let offset_us = if tz.is_empty() {
        None
    } else if tz == b"Z" {
        Some(0)
    } else {
        let sign: i64 = match tz[0] {
            b'+' => 1,
            b'-' => -1,
            _ => return None,
        };
        let mut tpos = 1;
        let (oh, om, os, ous) = parse_hms_and_frac(tz, &mut tpos)?;
        if tpos != tz.len() {
            return None;
        }
        let mag = (i64::from(oh) * 3600 + i64::from(om) * 60 + i64::from(os)) * 1_000_000
            + i64::from(ous);
        if mag >= 24 * 3600 * 1_000_000 {
            return None;
        }
        Some(sign * mag)
    };
    let time = NaiveTime::from_hms_micro_opt(hh, mm, ss, us)?;
    Some(ParsedIso {
        local: date.and_time(time),
        offset_us,
    })
}

/// Parses an ISO-8601 stamp into UTC microseconds (mirroring `work_ledger_records.parse_stamp`).
/// Naive stamps adopt the local timezone when representable, else fall back to UTC.
pub fn parse_stamp_utc_us(value: &str) -> Option<i128> {
    let parsed = parse_iso_raw(value)?;
    if let Some(off_us) = parsed.offset_us {
        return Some(i128::from(parsed.local.and_utc().timestamp_micros()) - i128::from(off_us));
    }
    // Naive stamp: adopt local timezone if within host range, else UTC fallback
    let local_res = Local.from_local_datetime(&parsed.local).earliest();
    if let Some(local_dt) = local_res {
        let utc_secs = local_dt.timestamp();
        #[cfg(windows)]
        let ok = (86_400..=32_536_713_599).contains(&utc_secs);
        #[cfg(not(windows))]
        let ok = (1..=9999).contains(&local_dt.year());
        if ok {
            return Some(i128::from(local_dt.timestamp_micros()));
        }
    }
    Some(i128::from(parsed.local.and_utc().timestamp_micros()))
}

fn format_utc_seconds_from_us(utc_us: i128) -> Option<String> {
    let secs = utc_us.div_euclid(1_000_000);
    let secs_i64 = i64::try_from(secs).ok()?;
    let dt = chrono::DateTime::from_timestamp(secs_i64, 0)?;
    if !(1..=9999).contains(&dt.year()) {
        return None;
    }
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        dt.year(),
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second()
    ))
}

/// Formats an epoch-millisecond timestamp into local ISO-8601 at seconds precision,
/// returning `""` for out-of-range stamps (mirroring `projection_ledger._ledger_iso`).
pub fn ledger_iso_local(stamp_ms: i64) -> String {
    #[cfg(windows)]
    if !(86_400_000..=32_536_713_599_999).contains(&stamp_ms) {
        return String::new();
    }
    let Some(utc_dt) = chrono::DateTime::from_timestamp_millis(stamp_ms) else {
        return String::new();
    };
    let local_dt = utc_dt.with_timezone(&Local);
    if !(1..=9999).contains(&local_dt.year()) {
        return String::new();
    }
    let off = local_dt.offset().local_minus_utc();
    let sign = if off < 0 { '-' } else { '+' };
    let abs = off.unsigned_abs();
    let oh = abs / 3600;
    let om = (abs % 3600) / 60;
    let os = abs % 60;
    let base = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{sign}{oh:02}:{om:02}",
        local_dt.year(),
        local_dt.month(),
        local_dt.day(),
        local_dt.hour(),
        local_dt.minute(),
        local_dt.second()
    );
    if os != 0 {
        format!("{base}:{os:02}")
    } else {
        base
    }
}

// ── Part A Functions: work_vocab ─────────────────────────────────────────────

pub fn waits_on_person(
    status: Option<&str>,
    reason: Option<&str>,
    answered: bool,
    running: bool,
) -> bool {
    !running
        && !answered
        && status.is_some_and(|s| WORK_REASON_STATUSES.contains(&s))
        && reason.is_some_and(|r| WORK_BLOCKED_REASONS.contains(&r))
}

pub fn verdict_after_report(status: Option<&str>, verdict: Option<&str>) -> Option<String> {
    if status == Some("done") && verdict == Some("fail") {
        None
    } else {
        verdict.map(str::to_string)
    }
}

pub fn ask_is_current(events: &[Value]) -> bool {
    for ev in events.iter().rev() {
        let Some(m) = ev.as_object() else {
            continue;
        };
        match m.get("kind").and_then(Value::as_str) {
            Some("ask") => return true,
            Some("report") => return false,
            _ => {}
        }
    }
    true
}

pub fn is_dispatch_tag(tag: &str) -> bool {
    let bytes = tag.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_DISPATCH_TAG_LEN {
        return false;
    }
    if !(bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit()) {
        return false;
    }
    let mut has_letter = false;
    for &b in bytes {
        if b.is_ascii_lowercase() {
            has_letter = true;
        } else if !(b.is_ascii_digit() || b == b'_' || b == b'-') {
            return false;
        }
    }
    has_letter
}

pub fn coerce_dispatch_tags(raw: &Value) -> Vec<String> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        if let Some(tag) = item.as_str()
            && is_dispatch_tag(tag)
            && !out.iter().any(|existing| existing == tag)
        {
            out.push(tag.to_string());
            if out.len() == MAX_DISPATCH_TAGS {
                break;
            }
        }
    }
    out
}

pub fn coerce_retired_bindings(raw: &Value) -> Vec<Value> {
    let Some(items) = raw.as_array() else {
        return Vec::new();
    };
    let start = items.len().saturating_sub(MAX_RETIRED_BINDINGS);
    let mut out = Vec::new();
    for entry in &items[start..] {
        let Some(em) = entry.as_object() else {
            continue;
        };
        let Some(state) = em.get("state").and_then(Value::as_str) else {
            continue;
        };
        if !RETIRED_BINDING_STATES.contains(&state) {
            continue;
        }
        let field = |name: &str, cap: usize| -> Value {
            match em.get(name).and_then(Value::as_str) {
                Some(s) if !s.is_empty() => Value::String(take_chars(s, cap)),
                _ => Value::Null,
            }
        };
        let wsk = field("worker_session_key", WORK_MAX_PEER_SLOT_CHARS);
        let wid = field("worker_instance_id", WORK_MAX_INSTANCE_ID_CHARS);
        if wsk.is_null() || wid.is_null() {
            continue;
        }
        out.push(json!({
            "state": state,
            "worker_session_key": wsk,
            "worker_instance_id": wid,
            "branch": field("branch", WORK_MAX_ARTIFACT_VALUE_CHARS),
            "reason": field("reason", WORK_MAX_RETIRE_REASON_CHARS),
            "retired_at": field("retired_at", WORK_MAX_STAMP_CHARS),
            "destroyed_at": field("destroyed_at", WORK_MAX_STAMP_CHARS),
        }));
    }
    out
}

pub fn coerce_ask(raw: &Value) -> Option<Value> {
    let m = raw.as_object()?;
    let text = |name: &str, cap: usize| -> String {
        m.get(name)
            .and_then(Value::as_str)
            .map_or_else(String::new, |s| take_chars(s, cap))
    };
    let what = text("what", WORK_ASK_WHAT_CHARS);
    let written_at = text("written_at", WORK_MAX_STAMP_CHARS);
    if what.is_empty() || written_at.is_empty() {
        return None;
    }
    let mut options = Vec::new();
    if let Some(raw_opts) = m.get("options").and_then(Value::as_array) {
        for opt in raw_opts {
            let Some(om) = opt.as_object() else {
                continue;
            };
            if let Some(label) = om.get("label").and_then(Value::as_str)
                && !label.is_empty()
            {
                let outcome = om
                    .get("outcome")
                    .and_then(Value::as_str)
                    .map_or_else(String::new, |s| take_chars(s, WORK_ASK_OUTCOME_CHARS));
                options.push((take_chars(label, WORK_ASK_LABEL_CHARS), outcome));
                if options.len() == WORK_ASK_MAX_OPTIONS {
                    break;
                }
            }
        }
    }
    let raw_pick = text("pick", WORK_ASK_LABEL_CHARS);
    let pick = if options.iter().any(|(l, _)| l == &raw_pick) {
        raw_pick
    } else {
        String::new()
    };
    let pick_why = if pick.is_empty() {
        String::new()
    } else {
        text("pick_why", WORK_ASK_OUTCOME_CHARS)
    };
    let opts_json: Vec<Value> = options
        .into_iter()
        .map(|(l, o)| json!({"label": l, "outcome": o}))
        .collect();
    Some(json!({
        "what": what,
        "why": text("why", WORK_ASK_WHY_CHARS),
        "options": opts_json,
        "pick": pick,
        "pick_why": pick_why,
        "written_at": written_at,
    }))
}

fn check_disc_text(
    val: Option<&Value>,
    cap: usize,
    where_str: &str,
) -> Option<(String, String, String)> {
    let Some(Value::String(s)) = val else {
        return Some((
            "invalid".into(),
            where_str.into(),
            format!("{where_str} must be a string"),
        ));
    };
    let len = char_len(s);
    if len > cap {
        return Some((
            "too_long".into(),
            where_str.into(),
            format!("{where_str} is {len} chars; the cap is {cap}"),
        ));
    }
    None
}

fn is_strict_int_in(val: &Value, lo: i64, hi: i64) -> bool {
    match val {
        Value::Number(n) => {
            n.as_i64().is_some_and(|i| i >= lo && i <= hi)
                || n.as_u64()
                    .and_then(|u| i64::try_from(u).ok())
                    .is_some_and(|i| i >= lo && i <= hi)
        }
        _ => false,
    }
}

pub fn discussion_problem(raw: &Value) -> Option<(String, String, String)> {
    let Some(m) = raw.as_object() else {
        return Some((
            "invalid".into(),
            "discussion".into(),
            "discussion must be an object".into(),
        ));
    };
    const KNOWN: &[&str] = &[
        "phase",
        "direction",
        "thread",
        "agreed",
        "checking",
        "disputed",
        "recent",
        "round",
        "minutes",
        "rounds",
    ];
    for key in m.keys() {
        if !KNOWN.contains(&key.as_str()) {
            return Some((
                "invalid".into(),
                format!("discussion.{key}"),
                format!("discussion has no field {}", py_repr_str(key)),
            ));
        }
    }
    if m.get("phase")
        .and_then(Value::as_str)
        .is_none_or(|p| !WORK_DISCUSSION_PHASES.contains(&p))
    {
        return Some((
            "invalid".into(),
            "discussion.phase".into(),
            format!(
                "discussion.phase must be one of {}",
                WORK_DISCUSSION_PHASES.join(", ")
            ),
        ));
    }
    for (name, cap) in [("direction", 200usize), ("thread", 512usize)] {
        if let Some(val) = m.get(name)
            && let Some(bad) = check_disc_text(Some(val), cap, &format!("discussion.{name}"))
        {
            return Some(bad);
        }
    }
    if let Some(Value::String(thread)) = m.get("thread")
        && !thread.is_empty()
        && DISCUSSION_THREAD_RE
            .as_ref()
            .is_some_and(|re| !re.is_match(thread))
    {
        return Some((
            "invalid".into(),
            "discussion.thread".into(),
            "discussion.thread must be an http(s) URL or a /artifacts, /chat, /schedule, /capabilities or /settings path".into(),
        ));
    }
    for (name, cap) in [("round", 99i64), ("minutes", 1440i64)] {
        if let Some(val) = m.get(name)
            && !is_strict_int_in(val, 0, cap)
        {
            return Some((
                "invalid".into(),
                format!("discussion.{name}"),
                format!("discussion.{name} must be 0..{cap}"),
            ));
        }
    }
    for (name, most, cap) in [("agreed", 8usize, 120usize), ("checking", 3usize, 120usize)] {
        if let Some(val) = m.get(name) {
            let where_s = format!("discussion.{name}");
            let Some(arr) = val.as_array() else {
                return Some((
                    "invalid".into(),
                    where_s.clone(),
                    format!("{where_s} must be a list"),
                ));
            };
            if arr.len() > most {
                return Some((
                    "too_long".into(),
                    where_s.clone(),
                    format!("{where_s} has {} entries; the cap is {most}", arr.len()),
                ));
            }
            for (i, entry) in arr.iter().enumerate() {
                if let Some(bad) = check_disc_text(Some(entry), cap, &format!("{where_s}[{i}]")) {
                    return Some(bad);
                }
            }
        }
    }
    type ObjSpec = (&'static str, usize, &'static [(&'static str, usize)]);
    let obj_specs: &[ObjSpec] = &[
        ("disputed", 5, &[("point", 120), ("sides", 160)]),
        ("recent", 6, &[("who", 20), ("text", 200)]),
    ];
    for &(name, most, shape) in obj_specs {
        if let Some(val) = m.get(name) {
            let where_s = format!("discussion.{name}");
            let Some(arr) = val.as_array() else {
                return Some((
                    "invalid".into(),
                    where_s.clone(),
                    format!("{where_s} must be a list"),
                ));
            };
            if arr.len() > most {
                return Some((
                    "too_long".into(),
                    where_s.clone(),
                    format!("{where_s} has {} entries; the cap is {most}", arr.len()),
                ));
            }
            for (i, entry) in arr.iter().enumerate() {
                let at = format!("{where_s}[{i}]");
                let Some(em) = entry.as_object() else {
                    return Some((
                        "invalid".into(),
                        at.clone(),
                        format!("{at} must be an object"),
                    ));
                };
                for k in em.keys() {
                    if !shape.iter().any(|&(sk, _)| sk == k.as_str()) {
                        return Some((
                            "invalid".into(),
                            format!("{at}.{k}"),
                            format!("{at} has no field {}", py_repr_str(k)),
                        ));
                    }
                }
                for &(sk, cap) in shape {
                    if let Some(bad) = check_disc_text(em.get(sk), cap, &format!("{at}.{sk}")) {
                        return Some(bad);
                    }
                }
            }
        }
    }
    if let Some(val) = m.get("rounds") {
        let (most_rounds, most_lines, round_cap) = (6usize, 4usize, 99i64);
        let where_s = "discussion.rounds";
        let Some(arr) = val.as_array() else {
            return Some((
                "invalid".into(),
                where_s.into(),
                format!("{where_s} must be a list"),
            ));
        };
        if arr.len() > most_rounds {
            return Some((
                "too_long".into(),
                where_s.into(),
                format!(
                    "{where_s} has {} entries; the cap is {most_rounds}",
                    arr.len()
                ),
            ));
        }
        for (i, entry) in arr.iter().enumerate() {
            let at = format!("{where_s}[{i}]");
            let Some(em) = entry.as_object() else {
                return Some((
                    "invalid".into(),
                    at.clone(),
                    format!("{at} must be an object"),
                ));
            };
            for k in em.keys() {
                if k != "round" && k != "lines" {
                    return Some((
                        "invalid".into(),
                        format!("{at}.{k}"),
                        format!("{at} has no field {}", py_repr_str(k)),
                    ));
                }
            }
            if em
                .get("round")
                .is_none_or(|n| !is_strict_int_in(n, 1, round_cap))
            {
                return Some((
                    "invalid".into(),
                    format!("{at}.round"),
                    format!("{at}.round must be 1..{round_cap}"),
                ));
            }
            let Some(lines) = em.get("lines").and_then(Value::as_array) else {
                return Some((
                    "invalid".into(),
                    format!("{at}.lines"),
                    format!("{at}.lines must be a list"),
                ));
            };
            if lines.len() > most_lines {
                return Some((
                    "too_long".into(),
                    format!("{at}.lines"),
                    format!(
                        "{at}.lines has {} entries; the cap is {most_lines}",
                        lines.len()
                    ),
                ));
            }
            for (j, line) in lines.iter().enumerate() {
                let line_at = format!("{at}.lines[{j}]");
                let Some(lm) = line.as_object() else {
                    return Some((
                        "invalid".into(),
                        line_at.clone(),
                        format!("{line_at} must be an object"),
                    ));
                };
                for k in lm.keys() {
                    if k != "who" && k != "text" {
                        return Some((
                            "invalid".into(),
                            format!("{line_at}.{k}"),
                            format!("{line_at} has no field {}", py_repr_str(k)),
                        ));
                    }
                }
                for (sk, cap) in [("who", 20usize), ("text", 120usize)] {
                    if let Some(bad) = check_disc_text(lm.get(sk), cap, &format!("{line_at}.{sk}"))
                    {
                        return Some(bad);
                    }
                }
            }
        }
    }
    None
}

pub fn coerce_discussion(raw: &Value) -> Option<Value> {
    if discussion_problem(raw).is_some() {
        return None;
    }
    let m = raw.as_object()?;
    let mut out = Map::new();
    out.insert(
        "phase".into(),
        m.get("phase").cloned().unwrap_or(Value::Null),
    );
    out.insert(
        "round".into(),
        m.get("round").cloned().unwrap_or_else(|| json!(0)),
    );
    out.insert(
        "minutes".into(),
        m.get("minutes").cloned().unwrap_or_else(|| json!(0)),
    );
    out.insert(
        "direction".into(),
        m.get("direction").cloned().unwrap_or_else(|| json!("")),
    );
    out.insert(
        "thread".into(),
        m.get("thread").cloned().unwrap_or_else(|| json!("")),
    );
    out.insert(
        "agreed".into(),
        m.get("agreed").cloned().unwrap_or_else(|| json!([])),
    );
    out.insert(
        "checking".into(),
        m.get("checking").cloned().unwrap_or_else(|| json!([])),
    );
    out.insert(
        "disputed".into(),
        m.get("disputed").cloned().unwrap_or_else(|| json!([])),
    );
    out.insert(
        "recent".into(),
        m.get("recent").cloned().unwrap_or_else(|| json!([])),
    );
    if let Some(rounds) = m.get("rounds").and_then(Value::as_array) {
        let cleaned: Vec<Value> = rounds
            .iter()
            .filter_map(|e| {
                let em = e.as_object()?;
                Some(json!({
                    "round": em.get("round").cloned().unwrap_or(Value::Null),
                    "lines": em.get("lines").cloned().unwrap_or_else(|| json!([])),
                }))
            })
            .collect();
        out.insert("rounds".into(), Value::Array(cleaned));
    }
    Some(Value::Object(out))
}

pub fn worker_statuses(remote_dispatch: bool) -> Vec<&'static str> {
    if remote_dispatch {
        WORK_WORKER_STATUSES.to_vec()
    } else {
        WORK_WORKER_STATUSES
            .iter()
            .copied()
            .filter(|s| !WORK_REMOTE_DISPATCH_STATUSES.contains(s))
            .collect()
    }
}

pub fn wake_statuses(remote_dispatch: bool) -> Vec<&'static str> {
    if remote_dispatch {
        WORK_WAKE_STATUSES.to_vec()
    } else {
        WORK_WAKE_STATUSES
            .iter()
            .copied()
            .filter(|s| !WORK_REMOTE_DISPATCH_STATUSES.contains(s))
            .collect()
    }
}

/// Content-addressed work event id: first 16 lowercase hex chars of SHA-256 of
/// `"{ts}|{item_id}|{kind}|{status or ''}|{text}"`.
pub fn work_event_id(
    ts: &str,
    item_id: &str,
    kind: &str,
    text: &str,
    status: Option<&str>,
) -> String {
    let raw = format!("{ts}|{item_id}|{kind}|{}|{text}", status.unwrap_or(""));
    let digest = Sha256::digest(raw.as_bytes());
    hex::encode(&digest[..8])
}

// ── Part B Functions: work_ledger_rules ──────────────────────────────────────

pub fn require_text(
    value: &Value,
    cap: usize,
    name: &str,
    required: bool,
) -> Result<String, WorkLedgerError> {
    if value.is_null() {
        if required {
            return Err(WorkLedgerError::new(
                format!("{name} is required"),
                CODE_INVALID_VALUE,
                Some(name.into()),
            ));
        }
        return Ok(String::new());
    }
    let Some(s) = value.as_str() else {
        return Err(WorkLedgerError::new(
            format!("{name} must be a string"),
            CODE_INVALID_VALUE,
            Some(name.into()),
        ));
    };
    let len = char_len(s);
    if len > cap {
        return Err(WorkLedgerError::new(
            format!("{name} is {len} chars; the cap is {cap}"),
            CODE_FIELD_TOO_LONG,
            Some(name.into()),
        ));
    }
    Ok(s.to_string())
}

pub fn require_choice(
    value: &Value,
    allowed: &BTreeSet<String>,
    name: &str,
    code: &str,
) -> Result<String, WorkLedgerError> {
    if let Some(s) = value.as_str()
        && allowed.contains(s)
    {
        return Ok(s.to_string());
    }
    let sorted_repr: Vec<String> = allowed.iter().map(|s| py_repr_str(s)).collect();
    Err(WorkLedgerError::new(
        format!(
            "{name} must be one of [{}]; got {}",
            sorted_repr.join(", "),
            py_repr(value)
        ),
        code,
        Some(name.into()),
    ))
}

pub fn require_acceptance(value: &Value) -> Result<Map<String, Value>, WorkLedgerError> {
    if value.is_null() {
        return Ok(Map::new());
    }
    let Some(map) = value.as_object() else {
        return Err(WorkLedgerError::new(
            "acceptance must be an object",
            CODE_INVALID_VALUE,
            Some("acceptance".into()),
        ));
    };
    if contains_non_finite_json(value) {
        return Err(WorkLedgerError::new(
            "acceptance must be JSON-serialisable: Out of range float values are not JSON compliant",
            CODE_INVALID_VALUE,
            Some("acceptance".into()),
        ));
    }
    if py_json_bytes_utf8(value) > MAX_RECORD_BYTES / 2 {
        return Err(WorkLedgerError::new(
            "acceptance is too large to store",
            CODE_FIELD_TOO_LONG,
            Some("acceptance".into()),
        ));
    }
    Ok(map.clone())
}

pub fn require_artifacts(value: &Value) -> Result<Map<String, Value>, WorkLedgerError> {
    if value.is_null() {
        return Ok(Map::new());
    }
    let Some(map) = value.as_object() else {
        return Err(WorkLedgerError::new(
            "artifacts must be an object",
            CODE_INVALID_VALUE,
            Some("artifacts".into()),
        ));
    };
    if map.len() > MAX_ARTIFACT_KEYS {
        return Err(WorkLedgerError::new(
            format!(
                "artifacts has {} keys; the cap is {MAX_ARTIFACT_KEYS}",
                map.len()
            ),
            CODE_FIELD_TOO_LONG,
            Some("artifacts".into()),
        ));
    }
    let mut out = Map::new();
    for (k, v) in map {
        let Some(vs) = v.as_str() else {
            return Err(WorkLedgerError::new(
                "artifacts must map strings to strings",
                CODE_INVALID_VALUE,
                Some("artifacts".into()),
            ));
        };
        let klen = char_len(k);
        if klen > MAX_ARTIFACT_KEY_CHARS {
            return Err(WorkLedgerError::new(
                format!("artifacts key is {klen} chars; the cap is {MAX_ARTIFACT_KEY_CHARS}"),
                CODE_FIELD_TOO_LONG,
                Some("artifacts".into()),
            ));
        }
        let vlen = char_len(vs);
        if vlen > MAX_ARTIFACT_VALUE_CHARS {
            return Err(WorkLedgerError::new(
                format!("artifacts value is {vlen} chars; the cap is {MAX_ARTIFACT_VALUE_CHARS}"),
                CODE_FIELD_TOO_LONG,
                Some("artifacts".into()),
            ));
        }
        out.insert(k.clone(), Value::String(vs.to_string()));
    }
    Ok(out)
}

pub fn require_pr(value: &Value) -> Result<Option<i64>, WorkLedgerError> {
    if value.is_null() {
        return Ok(None);
    }
    let Some(n) = finite_int(value).filter(|&n| (MIN_PR..=MAX_PR).contains(&n)) else {
        return Err(WorkLedgerError::new(
            format!(
                "pr must be an integer in {MIN_PR}..{MAX_PR}; got {}",
                py_repr(value)
            ),
            CODE_INVALID_VALUE,
            Some("pr".into()),
        ));
    };
    Ok(Some(n))
}

pub fn require_wake_time(
    value: &Value,
    name: &str,
    too_far: &str,
    now_utc_us: i128,
) -> Result<String, WorkLedgerError> {
    let parsed = value.as_str().and_then(parse_iso_raw);
    let Some(iso) = parsed.filter(|p| p.offset_us.is_some()) else {
        return Err(WorkLedgerError::new(
            format!(
                "{name} must be an ISO-8601 time with a zone; got {}",
                py_repr(value)
            ),
            CODE_WAKE_AT_INVALID,
            Some(name.into()),
        ));
    };
    let off = iso.offset_us.unwrap_or(0);
    let parsed_utc_us = i128::from(iso.local.and_utc().timestamp_micros()) - i128::from(off);
    let ahead = ((parsed_utc_us - now_utc_us) as f64) / 1_000_000.0;
    if ahead <= 0.0 {
        return Err(WorkLedgerError::new(
            format!("{name} {} is not in the future", py_repr(value)),
            CODE_WAKE_AT_IN_PAST,
            Some(name.into()),
        ));
    }
    if ahead > MAX_WAKE_AT_SECS {
        let suffix = if too_far.is_empty() {
            String::new()
        } else {
            format!("; {too_far}")
        };
        return Err(WorkLedgerError::new(
            format!("{name} {} is more than a day ahead{suffix}", py_repr(value)),
            CODE_WAKE_AT_TOO_FAR,
            Some(name.into()),
        ));
    }
    format_utc_seconds_from_us(parsed_utc_us).ok_or_else(|| {
        WorkLedgerError::new(
            format!(
                "{name} must be an ISO-8601 time with a zone; got {}",
                py_repr(value)
            ),
            CODE_WAKE_AT_INVALID,
            Some(name.into()),
        )
    })
}

pub fn require_wake_at(
    value: &Value,
    status: &str,
    now_utc_us: i128,
) -> Result<Option<String>, WorkLedgerError> {
    if value.is_null() {
        return Ok(None);
    }
    if status != "progress" {
        return Err(WorkLedgerError::new(
            "wake_at is allowed only with status progress; a longer wait is 'blocked'",
            CODE_WAKE_AT_REQUIRES_PROGRESS,
            Some("wake_at".into()),
        ));
    }
    require_wake_time(
        value,
        "wake_at",
        "a longer wait is a 'blocked' report",
        now_utc_us,
    )
    .map(Some)
}

pub fn require_discussion(value: &Value) -> Result<Option<Value>, WorkLedgerError> {
    if value.is_null() {
        return Ok(None);
    }
    if let Some((kind, where_s, msg)) = discussion_problem(value) {
        let code = if kind == "too_long" {
            CODE_FIELD_TOO_LONG
        } else {
            CODE_INVALID_VALUE
        };
        return Err(WorkLedgerError::new(msg, code, Some(where_s)));
    }
    Ok(coerce_discussion(value))
}

pub fn require_count(value: &Value, name: &str) -> Result<i64, WorkLedgerError> {
    let Some(n) = finite_int(value).filter(|&n| n >= 0) else {
        return Err(WorkLedgerError::new(
            format!(
                "{name} must be a non-negative integer; got {}",
                py_repr(value)
            ),
            CODE_INVALID_VALUE,
            Some(name.into()),
        ));
    };
    Ok(n)
}

pub fn may_conduct(depth: i64, configured_max_depth: i64) -> bool {
    depth < configured_max_depth
}

pub fn child_depth(
    parent_depth: &Value,
    configured_max_depth: i64,
) -> Result<i64, WorkLedgerError> {
    let depth = require_count(parent_depth, "depth")?;
    let child = depth.saturating_add(1);
    if !may_conduct(child, configured_max_depth) {
        let hint = format!(
            "the cap is {configured_max_depth} levels; raise it with {WORK_MAX_DEPTH_SETTING} (allowed {WORK_MAX_DEPTH_MIN}-{WORK_MAX_DEPTH_MAX})"
        );
        return Err(WorkLedgerError::new(
            format!(
                "depth {depth} is the last conducting level ({hint}); this session may not dispatch a conductor"
            ),
            CODE_DEPTH_EXCEEDED,
            Some("depth".into()),
        ));
    }
    Ok(child)
}

pub fn is_orphaned(item: &WorkItem, conductor_slot_exists: bool) -> bool {
    !conductor_slot_exists && !item.is_terminal()
}

fn report_clock(item: &WorkItem) -> Option<&str> {
    item.received_at
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| item.last_report_at.as_deref().filter(|s| !s.is_empty()))
}

fn decided_after_report(item: &WorkItem) -> Option<&str> {
    let decided_str = item.decided_at.as_deref().filter(|s| !s.is_empty())?;
    let decided = parse_stamp_utc_us(decided_str)?;
    let Some(last) = report_clock(item) else {
        return Some(decided_str);
    };
    let reported = parse_stamp_utc_us(last)?;
    (decided >= reported).then_some(decided_str)
}

fn worker_owns_next_move(item: &WorkItem) -> bool {
    match item.status.as_deref() {
        None => true,
        Some(s) if STALE_ELIGIBLE_STATUSES.contains(&s) => true,
        Some(s) if WAITING_STATUSES.contains(&s) => decided_after_report(item).is_some(),
        Some("done") => item.verdict.as_deref() == Some("fail"),
        _ => false,
    }
}

pub fn quiet_since(item: &WorkItem, wake: bool) -> String {
    let handed_back = if item
        .status
        .as_deref()
        .is_some_and(|s| WAITING_STATUSES.contains(&s))
    {
        decided_after_report(item)
    } else {
        None
    };
    let since = handed_back
        .or_else(|| report_clock(item))
        .or_else(|| (!item.created_at.is_empty()).then_some(item.created_at.as_str()))
        .unwrap_or("");
    if wake
        && let Some(wake_at) = item.wake_at.as_deref().filter(|s| !s.is_empty())
        && let Some(due) = parse_stamp_utc_us(wake_at)
        && !since.is_empty()
        && let Some(start) = parse_stamp_utc_us(since)
        && due > start
    {
        return wake_at.to_string();
    }
    since.to_string()
}

pub fn is_stale(
    item: &WorkItem,
    worker_running: bool,
    worker_closed: bool,
    worker_looping: bool,
    worker_loop_held: bool,
    now_utc_us: i128,
    window_secs: f64,
) -> bool {
    if item.is_terminal() || worker_running {
        return false;
    }
    let has_report = item
        .last_report_at
        .as_deref()
        .is_some_and(|s| !s.is_empty());
    if worker_closed
        && has_report
        && item
            .status
            .as_deref()
            .is_some_and(|s| WAITING_STATUSES.contains(&s))
    {
        return true;
    }
    if !worker_owns_next_move(item) {
        return false;
    }
    if worker_looping && !worker_closed {
        return false;
    }
    if worker_closed && has_report {
        return true;
    }
    let reference = quiet_since(item, !worker_loop_held);
    if reference.is_empty() {
        return true;
    }
    let Some(stamped) = parse_stamp_utc_us(&reference) else {
        return true;
    };
    let win_us = (window_secs.max(0.0) * 1_000_000.0).round_ties_even() as i128;
    (now_utc_us - stamped) > win_us
}

pub fn is_pending_overdue(item: &WorkItem, now_utc_us: i128) -> bool {
    if item.is_terminal() || item.verdict.as_deref() != Some("pending") {
        return false;
    }
    let Some(since) = item.pending_since.as_deref().filter(|s| !s.is_empty()) else {
        return false;
    };
    if item.acceptance.get("kind").and_then(Value::as_str) == Some("human_approval") {
        return false;
    }
    let Some(started) = parse_stamp_utc_us(since) else {
        return true;
    };
    (now_utc_us - started) > ((PENDING_BUDGET_SECS as i128) * 1_000_000)
}

pub fn is_recheck_due(item: &WorkItem, now_utc_us: i128) -> bool {
    if item.is_terminal()
        || item.status.as_deref() != Some("done")
        || item.verdict.as_deref() != Some("pending")
    {
        return false;
    }
    let Some(due) = item
        .pending_wake_at
        .as_deref()
        .filter(|s| !s.is_empty())
        .and_then(parse_stamp_utc_us)
    else {
        return false;
    };
    now_utc_us >= due
}

fn is_placeholder(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| matches!(py_strip(s).to_ascii_lowercase().as_str(), "tbd" | ""))
}

fn is_zoned_instant(v: &Value) -> bool {
    let Some(raw) = v.as_str() else {
        return false;
    };
    let trimmed = py_strip(raw);
    let owned;
    let text = if let Some(prefix) = trimmed.strip_suffix(['Z', 'z']) {
        owned = format!("{prefix}+00:00");
        owned.as_str()
    } else {
        trimmed
    };
    parse_iso_raw(text).is_some_and(|iso| iso.offset_us.is_some())
}

pub fn is_acceptance_concrete(acceptance: &Value) -> bool {
    let Some(m) = acceptance.as_object() else {
        return false;
    };
    if m.is_empty() {
        return false;
    }
    let Some(kind) = m.get("kind").and_then(Value::as_str) else {
        return false;
    };
    let Some(&(_, read_fields)) = ACCEPTANCE_READ_FIELDS.iter().find(|&&(k, _)| k == kind) else {
        return false;
    };
    for &field in read_fields {
        if let Some(val) = m.get(field)
            && is_placeholder(val)
        {
            return false;
        }
    }
    match kind {
        "pr_checks" => m
            .get("pr")
            .is_some_and(|v| is_strict_int_in(v, MIN_PR, i64::MAX)),
        "pr_merged" => {
            if !m
                .get("pr")
                .is_some_and(|v| is_strict_int_in(v, MIN_PR, i64::MAX))
            {
                return false;
            }
            let Some(repo) = m.get("repo").and_then(Value::as_str) else {
                return false;
            };
            if !ACCEPTANCE_GH_REPO_RE
                .as_ref()
                .is_some_and(|re| re.is_match(repo))
            {
                return false;
            }
            if let Some(head) = m.get("head")
                && !head.is_null()
            {
                let Some(hs) = head.as_str() else {
                    return false;
                };
                if !ACCEPTANCE_GIT_BASE_RE
                    .as_ref()
                    .is_some_and(|re| re.is_match(hs))
                {
                    return false;
                }
            }
            true
        }
        "edition_check" => {
            let check_ok = m.get("check").and_then(Value::as_str).is_some_and(|c| {
                ACCEPTANCE_CHECK_NAME_RE
                    .as_ref()
                    .is_some_and(|re| re.is_match(c))
            });
            let ref_ok = m.get("ref").and_then(Value::as_str).is_some_and(|r| {
                ACCEPTANCE_CHECK_REF_RE
                    .as_ref()
                    .is_some_and(|re| re.is_match(r))
            });
            check_ok && ref_ok
        }
        "git_commit" => {
            let repo_ok = m
                .get("repo")
                .and_then(Value::as_str)
                .is_some_and(|r| !r.contains('\0'));
            let branch_ok = m.get("branch").and_then(Value::as_str).is_some_and(|b| {
                !b.contains("..")
                    && ACCEPTANCE_GIT_BRANCH_RE
                        .as_ref()
                        .is_some_and(|re| re.is_match(b))
            });
            let base_ok = m.get("base").and_then(Value::as_str).is_some_and(|b| {
                ACCEPTANCE_GIT_BASE_RE
                    .as_ref()
                    .is_some_and(|re| re.is_match(b))
            });
            repo_ok && branch_ok && base_ok
        }
        "file" => {
            if !m.get("path").is_some_and(Value::is_string) {
                return false;
            }
            let exists = match m.get("exists") {
                None => true,
                Some(Value::Bool(b)) => *b,
                Some(_) => return false,
            };
            let min_bytes = m.get("min_bytes").filter(|v| !v.is_null());
            let newer_than = m.get("newer_than").filter(|v| !v.is_null());
            if min_bytes.is_none() && newer_than.is_none() {
                return true;
            }
            if !exists {
                return false;
            }
            if let Some(mb) = min_bytes
                && !is_strict_int_in(mb, 0, i64::MAX)
            {
                return false;
            }
            newer_than.is_none_or(is_zoned_instant)
        }
        _ => true,
    }
}

// ── Part C Functions: session_ledger & projection_ledger ─────────────────────

/// Losslessly normalizes a session/slot key by stripping `dashboard:` once and `dashboard_` repeatedly.
pub fn ledger_key(session_key: &str) -> String {
    let mut key = session_key;
    if let Some(rest) = key.strip_prefix("dashboard:") {
        key = rest;
    }
    while let Some(rest) = key.strip_prefix("dashboard_") {
        key = rest;
    }
    key.to_string()
}

/// Computes the filesystem-safe unique store directory name for `slot_key` (`<readable>-<sha256[:8]>`).
pub fn store_name(slot_key: &str) -> String {
    let mut readable = String::new();
    for ch in slot_key.chars().take(STORE_NAME_READABLE_MAX) {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-') {
            readable.push(ch);
        } else {
            readable.push('_');
        }
    }
    let digest = Sha256::digest(slot_key.as_bytes());
    let short_hex = hex::encode(&digest[..4]);
    format!("{readable}-{short_hex}")
}

pub fn clamp_str(value: &str, limit: usize) -> String {
    take_chars(value, limit)
}

/// Validates session ledger update preconditions (phase requires non-empty event + valid event_kind).
pub fn validate_session_update(
    slot_key: &str,
    phase: Option<&str>,
    event: Option<&str>,
    event_kind: Option<&str>,
) -> Result<(), String> {
    if phase.is_some() {
        if !event.is_some_and(|e| !py_strip(e).is_empty()) {
            return Err(
                "ValueError: phase change requires an event: pass event + event_kind".into(),
            );
        }
        let kind = event_kind.map_or("", py_strip);
        if !SESSION_EVENT_KINDS.contains(&kind) {
            let mut sorted: Vec<&str> = SESSION_EVENT_KINDS.to_vec();
            sorted.sort_unstable();
            return Err(format!(
                "ValueError: phase change requires event_kind (one of: {})",
                sorted.join(", ")
            ));
        }
    }
    if slot_key.is_empty() || slot_key.contains('\0') {
        return Err(format!(
            "ValueError: Invalid slot key for ledger: {}",
            py_repr_str(slot_key)
        ));
    }
    Ok(())
}

/// Builds a clamped `ledger/recorded` entry payload (`session_ledger._entry_data`).
#[allow(clippy::too_many_arguments)]
pub fn build_session_entry_data(
    slot_key: &str,
    goal: Option<&str>,
    phase: Option<&str>,
    next_step: Option<&str>,
    tried_approach: Option<&str>,
    tried_rejected_because: Option<&str>,
    artifacts: Option<&Map<String, Value>>,
    event: Option<&str>,
    event_kind: Option<&str>,
) -> Value {
    let mut data = Map::new();
    data.insert(
        "slot".into(),
        Value::String(take_chars(slot_key, SESSION_MAX_TEXT)),
    );
    if let Some(g) = goal {
        data.insert(
            "goal".into(),
            Value::String(take_chars(g, SESSION_MAX_TEXT)),
        );
    }
    if let Some(p) = phase {
        data.insert(
            "phase".into(),
            Value::String(take_chars(p, SESSION_MAX_PHASE)),
        );
    }
    if let Some(n) = next_step {
        data.insert(
            "next".into(),
            Value::String(take_chars(n, SESSION_MAX_TEXT)),
        );
    }
    if let Some(ta) = tried_approach.filter(|s| !s.is_empty()) {
        data.insert(
            "tried".into(),
            json!({
                "approach": take_chars(ta, SESSION_MAX_TEXT),
                "rejected_because": take_chars(tried_rejected_because.unwrap_or(""), SESSION_MAX_TEXT),
            }),
        );
    }
    if let Some(art_map) = artifacts
        && !art_map.is_empty()
    {
        let mut pointers = Map::new();
        for (k, v) in art_map.iter().take(SESSION_MAX_ARTIFACTS) {
            if let Some(vs) = v.as_str() {
                pointers.insert(
                    take_chars(k, SESSION_MAX_ARTIFACT_KEY),
                    Value::String(take_chars(vs, SESSION_MAX_TEXT)),
                );
            }
        }
        if !pointers.is_empty() {
            data.insert("artifacts".into(), Value::Object(pointers));
        }
    }
    if let Some(ev) = event {
        let trimmed = py_strip(ev);
        if !trimmed.is_empty() {
            let kind = event_kind.map_or("", py_strip);
            let final_kind = if SESSION_EVENT_KINDS.contains(&kind) {
                kind
            } else {
                "note"
            };
            data.insert(
                "event".into(),
                Value::String(take_chars(trimmed, SESSION_MAX_TEXT)),
            );
            data.insert("event_kind".into(), Value::String(final_kind.into()));
        }
    }
    Value::Object(data)
}

/// Applies one crew log entry to `state` in place (`projection_ledger._ledger_step`).
pub fn session_ledger_step(
    state: &mut SessionLedgerState,
    entry_type: &str,
    time_ms: i64,
    data: &Map<String, Value>,
) {
    if entry_type != LEDGER_ENTRY_TYPE {
        return;
    }
    let stamp = ledger_iso_local(time_ms);
    if state.created_at.is_empty() {
        state.created_at = stamp.clone();
    }
    if let Some(g) = data.get("goal").and_then(Value::as_str) {
        state.goal = take_chars(g, SESSION_MAX_TEXT);
    }
    if let Some(p) = data.get("phase").and_then(Value::as_str) {
        state.phase = take_chars(p, SESSION_MAX_PHASE);
        state.finished_at = if SESSION_TERMINAL_PHASES.contains(&state.phase.as_str()) {
            stamp.clone()
        } else {
            String::new()
        };
    }
    if let Some(n) = data.get("next").and_then(Value::as_str) {
        state.next = take_chars(n, SESSION_MAX_TEXT);
    }
    if let Some(tm) = data.get("tried").and_then(Value::as_object)
        && let Some(app) = tm.get("approach").and_then(Value::as_str)
    {
        let rej = tm
            .get("rejected_because")
            .and_then(Value::as_str)
            .map_or_else(String::new, |s| take_chars(s, SESSION_MAX_TEXT));
        state.tried.push(SessionTriedEntry {
            approach: take_chars(app, SESSION_MAX_TEXT),
            rejected_because: rej,
            at: stamp.clone(),
        });
        if state.tried.len() > SESSION_MAX_TRIED {
            let excess = state.tried.len() - SESSION_MAX_TRIED;
            state.tried.drain(0..excess);
        }
    }
    if let Some(am) = data.get("artifacts").and_then(Value::as_object) {
        for (k, v) in am {
            let Some(vs) = v.as_str() else {
                continue;
            };
            let folded = take_chars(k, SESSION_MAX_ARTIFACT_KEY);
            // Pop before re-inserting so an updated key moves to newest position (LRU age-out).
            if let Some(pos) = state.artifacts.iter().position(|(ek, _)| ek == &folded) {
                state.artifacts.remove(pos);
            }
            state
                .artifacts
                .push((folded, take_chars(vs, SESSION_MAX_TEXT)));
        }
        if state.artifacts.len() > SESSION_MAX_ARTIFACTS {
            let excess = state.artifacts.len() - SESSION_MAX_ARTIFACTS;
            state.artifacts.drain(0..excess);
        }
    }
    if let Some(ev) = data.get("event").and_then(Value::as_str) {
        let trimmed = py_strip(ev);
        if !trimmed.is_empty() {
            let kind = data
                .get("event_kind")
                .and_then(Value::as_str)
                .filter(|k| SESSION_EVENT_KINDS.contains(k))
                .unwrap_or("note");
            state.events.push(SessionEventEntry {
                ts: stamp.clone(),
                kind: kind.to_string(),
                text: take_chars(trimmed, SESSION_MAX_TEXT),
            });
            if state.events.len() > SESSION_MAX_EVENTS {
                let excess = state.events.len() - SESSION_MAX_EVENTS;
                state.events.drain(0..excess);
            }
        }
    }
    state.last_progress_at = stamp;
}

/// Renders the compact `[work ledger]` snapshot block from a folded [`SessionLedgerState`].
pub fn render_session_snapshot(state: &SessionLedgerState) -> String {
    if !state.has_content() || SESSION_TERMINAL_PHASES.contains(&state.phase.as_str()) {
        return String::new();
    }
    let collapse = |s: &str| -> String {
        let parts: Vec<&str> = s.split(py_is_space).filter(|p| !p.is_empty()).collect();
        take_chars(&parts.join(" "), SNAPSHOT_FIELD_MAX)
    };
    let mut lines = vec![SNAPSHOT_HEADER.to_string()];
    if !state.goal.is_empty() {
        lines.push(format!("goal: {}", collapse(&state.goal)));
    }
    if !state.phase.is_empty() {
        lines.push(format!("phase: {}", collapse(&state.phase)));
    }
    if !state.next.is_empty() {
        lines.push(format!("next: {}", collapse(&state.next)));
    }
    let tail_start = state.tried.len().saturating_sub(SNAPSHOT_TRIED_TAIL);
    for item in &state.tried[tail_start..] {
        let why = if item.rejected_because.is_empty() {
            String::new()
        } else {
            format!(" (rejected: {})", collapse(&item.rejected_because))
        };
        lines.push(format!("tried: {}{why}", collapse(&item.approach)));
    }
    for (k, v) in &state.artifacts {
        lines.push(format!("artifact {k}: {}", collapse(v)));
    }
    let block = lines.join("\n");
    if char_len(&block) > SNAPSHOT_MAX_CHARS {
        let mut cut = take_chars(&block, SNAPSHOT_MAX_CHARS - 1);
        cut.push('\u{2026}');
        cut
    } else {
        block
    }
}

/// Folds a slice of JSON crew log entries into a [`SessionLedgerState`].
pub fn session_ledger_fold(entries: &[Value]) -> SessionLedgerState {
    let mut state = SessionLedgerState::default();
    for raw in entries {
        let Some(m) = raw.as_object() else {
            continue;
        };
        let etype = m.get("type").and_then(Value::as_str).unwrap_or("");
        let t_ms = m
            .get("time")
            .and_then(|v| match v {
                Value::Number(n) => n.as_i64().filter(|i| i.abs() < 1_000_000_000_000_000_000),
                _ => None,
            })
            .unwrap_or(0);
        let empty = Map::new();
        let data = m.get("data").and_then(Value::as_object).unwrap_or(&empty);
        session_ledger_step(&mut state, etype, t_ms, data);
    }
    state
}

/// Dispatches validation by rule name (`"text"`, `"choice"`, `"acceptance"`, `"artifacts"`, `"pr"`,
/// `"wake_at"`, `"wake_time"`, `"discussion"`, `"count"`, `"child_depth"`).
pub fn validate_field(kind: &str, value: &Value, extra: &Value, now_utc_us: i128) -> Value {
    let wrap = |r: Result<Value, WorkLedgerError>| -> Value {
        match r {
            Ok(v) => json!({"ok": true, "value": v}),
            Err(e) => json!({"ok": false, "code": e.code, "field": e.field, "message": e.message}),
        }
    };
    match kind {
        "text" => {
            let cfg = extra.as_object();
            let cap = cfg
                .and_then(|m| m.get("cap"))
                .and_then(|v| match v {
                    Value::Number(n) => n
                        .as_i64()
                        .filter(|&i| i >= 0)
                        .and_then(|i| usize::try_from(i).ok()),
                    _ => None,
                })
                .unwrap_or(200);
            let name = cfg
                .and_then(|m| m.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("title");
            let required = cfg
                .and_then(|m| m.get("required"))
                .is_none_or(|v| !matches!(v, Value::Bool(false)));
            wrap(require_text(value, cap, name, required).map(Value::String))
        }
        "choice" => {
            let cfg = extra.as_object();
            let allowed: BTreeSet<String> = cfg
                .and_then(|m| m.get("allowed"))
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_else(|| WORK_ITEM_STATES.iter().map(|s| (*s).to_string()).collect());
            let name = cfg
                .and_then(|m| m.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("state");
            let code = cfg
                .and_then(|m| m.get("code"))
                .and_then(Value::as_str)
                .unwrap_or(CODE_INVALID_VALUE);
            wrap(require_choice(value, &allowed, name, code).map(Value::String))
        }
        "acceptance" => wrap(require_acceptance(value).map(Value::Object)),
        "artifacts" => wrap(require_artifacts(value).map(Value::Object)),
        "pr" => wrap(require_pr(value).map(|o| o.map_or(Value::Null, |n| json!(n)))),
        "wake_at" => {
            let status = extra.as_str().unwrap_or("progress");
            wrap(
                require_wake_at(value, status, now_utc_us)
                    .map(|o| o.map_or(Value::Null, Value::String)),
            )
        }
        "wake_time" => {
            let cfg = extra.as_object();
            let name = cfg
                .and_then(|m| m.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("pending_wake_at");
            let too_far = cfg
                .and_then(|m| m.get("too_far"))
                .and_then(Value::as_str)
                .unwrap_or("");
            wrap(require_wake_time(value, name, too_far, now_utc_us).map(Value::String))
        }
        "discussion" => wrap(require_discussion(value).map(|o| o.unwrap_or(Value::Null))),
        "count" => {
            let name = extra.as_str().unwrap_or("round");
            wrap(require_count(value, name).map(|n| json!(n)))
        }
        "child_depth" => {
            let md = match extra {
                Value::Number(n) => n
                    .as_i64()
                    .filter(|&i| (WORK_MAX_DEPTH_MIN..=WORK_MAX_DEPTH_MAX).contains(&i))
                    .unwrap_or(MAX_DEPTH),
                _ => MAX_DEPTH,
            };
            wrap(child_depth(value, md).map(|n| json!(n)))
        }
        _ => {
            json!({"ok": false, "code": CODE_INVALID_ACTION, "field": "kind", "message": "unknown validator"})
        }
    }
}

/// Checks whether conductor and worker field ownership sets are strictly disjoint.
pub fn conductor_worker_fields_are_disjoint() -> bool {
    let worker_set: HashSet<&str> = WORK_WORKER_FIELDS.iter().copied().collect();
    WORK_CONDUCTOR_FIELDS
        .iter()
        .flat_map(|(_, fields)| fields.iter().copied())
        .all(|f| !worker_set.contains(f))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn writer_ownership_and_work_vocab_rules() {
        assert!(conductor_worker_fields_are_disjoint());
        assert!(waits_on_person(
            Some("blocked"),
            Some("approval"),
            false,
            false
        ));
        assert!(!waits_on_person(
            Some("blocked"),
            Some("approval"),
            true,
            false
        ));
        assert!(!waits_on_person(
            Some("blocked"),
            Some("approval"),
            false,
            true
        ));
        assert_eq!(verdict_after_report(Some("done"), Some("fail")), None);
        assert_eq!(
            verdict_after_report(Some("progress"), Some("fail")),
            Some("fail".to_string())
        );
        assert!(is_dispatch_tag("linux-arm64"));
        assert!(!is_dispatch_tag("12345"));
        assert!(!is_dispatch_tag("_bad"));
        let eid = work_event_id(
            "2026-05-01T10:00:00Z",
            "item-1",
            "report",
            "ok",
            Some("done"),
        );
        assert_eq!(eid.len(), 16);
    }

    #[test]
    fn acceptance_concreteness_and_predicates() {
        assert!(is_acceptance_concrete(
            &json!({"kind": "pr_checks", "pr": 42})
        ));
        assert!(!is_acceptance_concrete(
            &json!({"kind": "pr_checks", "pr": 42, "repo": "TBD"})
        ));
        assert!(is_acceptance_concrete(
            &json!({"kind": "pr_merged", "pr": 7, "repo": "a/b", "head": "0123456"})
        ));
        assert!(!is_acceptance_concrete(
            &json!({"kind": "git_commit", "repo": "/r", "branch": "a..b", "base": "0123456"})
        ));
        assert!(is_acceptance_concrete(
            &json!({"kind": "file", "path": "/a", "exists": true, "newer_than": "2026-05-01T10:00:00z"})
        ));
        assert!(!is_acceptance_concrete(
            &json!({"kind": "file", "path": "/a", "exists": false, "min_bytes": 1})
        ));

        let now = parse_stamp_utc_us("2026-05-01T12:00:00Z").unwrap();
        let item = WorkItem::from_value(&json!({
            "state": "open",
            "status": "progress",
            "created_at": "2026-05-01T10:00:00Z",
            "last_report_at": "2026-05-01T11:30:00Z",
            "wake_at": "2026-05-01T12:30:00Z"
        }));
        assert!(!is_stale(&item, false, false, false, false, now, 900.0));
        assert!(is_stale(&item, false, false, false, true, now, 900.0));
        assert!(is_orphaned(&item, false));
        assert!(!is_orphaned(&item, true));
    }

    #[test]
    fn session_ledger_fold_lru_artifacts_and_snapshot() {
        assert_eq!(ledger_key("dashboard:dashboard_dashboard_chat-1"), "chat-1");
        assert!(store_name("a/b:c").starts_with("a_b_c-"));

        let mut entries = vec![json!({
            "type": LEDGER_ENTRY_TYPE,
            "time": 1714560000000_i64,
            "data": {
                "goal": "Ship Rust ledger",
                "phase": "impl",
                "next": "verify gate",
                "artifacts": (0..34).map(|i| (format!("k{i}"), Value::String(format!("v{i}")))).collect::<Map<_, _>>(),
                "event": "started",
                "event_kind": "phase"
            }
        })];
        // Refresh oldest surviving key k2 and insert k99 -> k3 should evict, k2 survives
        entries.push(json!({
            "type": LEDGER_ENTRY_TYPE,
            "time": 1714560060000_i64,
            "data": {
                "artifacts": {"k2": "refreshed", "k99": "new"},
                "event": "refreshed",
                "event_kind": "progress"
            }
        }));
        let folded = session_ledger_fold(&entries);
        assert_eq!(folded.artifacts.len(), SESSION_MAX_ARTIFACTS);
        assert!(
            folded
                .artifacts
                .iter()
                .any(|(k, v)| k == "k2" && v == "refreshed")
        );
        assert!(!folded.artifacts.iter().any(|(k, _)| k == "k3"));
        let snap = render_session_snapshot(&folded);
        assert!(snap.contains("goal: Ship Rust ledger"));
        assert!(snap.contains("artifact k2: refreshed"));
    }
}
