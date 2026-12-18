//! Structured Runtime EventBus (Schema v1 — Design Doc §0.7, P1-06).
//!
//! Normalizes build errors, preview runtime/console errors, process exits, external SIGKILL
//! (Phantom Process Killer / LMK), port open/close, backend status changes, and resource pressure
//! events with:
//! - 2-second deduplication by `(ws, type, message, file, line)` incrementing `count`
//! - Strict Agent context caps: max 20 events, max 15 stack lines, max 4 KB terminal tail
//! - Mandatory secret redaction (`ac_sandbox::redact_secrets`, Invariant I-4).

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use ac_sandbox::redact_secrets;
use chrono::{TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;

pub const RUNTIME_EVENT_SCHEMA_VERSION: u32 = 1;
pub const EVENT_DEDUP_WINDOW_MS: i64 = 2_000;
pub const MAX_AGENT_CONTEXT_EVENTS: usize = 20;
pub const MAX_STACK_LINES: usize = 15;
pub const MAX_TERMINAL_TAIL_BYTES: usize = 4_096;
const MAX_STORED_EVENTS_PER_WS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RuntimeEventKind {
    #[serde(rename = "build.error")]
    BuildError,
    #[serde(rename = "build.ok")]
    BuildOk,
    #[serde(rename = "preview.runtime_error")]
    PreviewRuntimeError,
    #[serde(rename = "preview.console")]
    PreviewConsole,
    #[serde(rename = "process.exit")]
    ProcessExit,
    #[serde(rename = "process.killed_externally")]
    ProcessKilledExternally,
    #[serde(rename = "port.opened")]
    PortOpened,
    #[serde(rename = "port.closed")]
    PortClosed,
    #[serde(rename = "backend.status_changed")]
    BackendStatusChanged,
    #[serde(rename = "resource.pressure")]
    ResourcePressure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventSeverity {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EventLocation {
    pub file: String,
    pub line: u32,
    pub col: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeEvent {
    pub v: u32,
    #[serde(rename = "type")]
    pub event_type: RuntimeEventKind,
    pub ws: String,
    pub backend: String,
    pub ts: String,
    pub severity: EventSeverity,
    pub message: String,
    pub location: Option<EventLocation>,
    pub stack: Option<String>,
    pub count: u32,
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal_tail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<Value>,
}

impl RuntimeEvent {
    pub fn new(
        event_type: RuntimeEventKind,
        ws: impl Into<String>,
        backend: impl Into<String>,
        severity: EventSeverity,
        message: impl Into<String>,
    ) -> Self {
        Self {
            v: RUNTIME_EVENT_SCHEMA_VERSION,
            event_type,
            ws: ws.into(),
            backend: backend.into(),
            ts: Utc::now().to_rfc3339(),
            severity,
            message: message.into(),
            location: None,
            stack: None,
            count: 1,
            hint: None,
            terminal_tail: None,
            meta: None,
        }
    }

    pub fn with_location(mut self, location: EventLocation) -> Self {
        self.location = Some(location);
        self
    }

    pub fn with_stack(mut self, stack: impl Into<String>) -> Self {
        self.stack = Some(stack.into());
        self
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_terminal_tail(mut self, tail: impl Into<String>) -> Self {
        self.terminal_tail = Some(tail.into());
        self
    }

    pub fn with_meta(mut self, meta: Value) -> Self {
        self.meta = Some(meta);
        self
    }

    fn dedup_key(&self) -> (RuntimeEventKind, String, String, u32) {
        let (file, line) = self
            .location
            .as_ref()
            .map(|l| (l.file.clone(), l.line))
            .unwrap_or_default();
        (self.event_type, self.message.clone(), file, line)
    }
}

/// Redacts secrets and trims a stack trace to at most `max_lines` lines (Design Doc §0.7: 15).
pub fn sanitize_stack(raw: &str, max_lines: usize) -> String {
    let redacted = redact_secrets(raw);
    let cap = max_lines.max(1);
    let mut lines = redacted.lines();
    let mut kept = Vec::with_capacity(cap + 1);
    for _ in 0..cap {
        if let Some(line) = lines.next() {
            kept.push(line.to_string());
        } else {
            break;
        }
    }
    let omitted = lines.count();
    if omitted > 0 {
        kept.push(format!("... (+{omitted} stack lines omitted)"));
    }
    kept.join("\n")
}

/// Redacts secrets and retains at most the final `max_bytes` UTF-8 bytes of terminal output (4 KB).
pub fn sanitize_terminal_tail(raw: &str, max_bytes: usize) -> String {
    let redacted = redact_secrets(raw);
    if redacted.len() <= max_bytes {
        return redacted;
    }
    let mut start = redacted.len().saturating_sub(max_bytes);
    while start < redacted.len() && !redacted.is_char_boundary(start) {
        start += 1;
    }
    redacted[start..].to_string()
}

fn sanitize_event(mut event: RuntimeEvent, now_ms: i64) -> RuntimeEvent {
    event.v = RUNTIME_EVENT_SCHEMA_VERSION;
    event.count = event.count.max(1);
    event.ts = Utc
        .timestamp_millis_opt(now_ms)
        .single()
        .unwrap_or_else(Utc::now)
        .to_rfc3339();
    event.message = redact_secrets(&event.message);
    event.stack = event
        .stack
        .as_deref()
        .map(|s| sanitize_stack(s, MAX_STACK_LINES));
    event.hint = event.hint.as_deref().map(redact_secrets);
    event.terminal_tail = event
        .terminal_tail
        .as_deref()
        .map(|t| sanitize_terminal_tail(t, MAX_TERMINAL_TAIL_BYTES));
    event
}

#[derive(Debug, Clone)]
struct StoredEvent {
    ts_ms: i64,
    event: RuntimeEvent,
}

pub struct EventBus {
    tx: broadcast::Sender<RuntimeEvent>,
    per_ws: Mutex<HashMap<String, VecDeque<StoredEvent>>>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}

impl EventBus {
    pub fn new(channel_capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(channel_capacity.max(16));
        Self {
            tx,
            per_ws: Mutex::new(HashMap::new()),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<RuntimeEvent> {
        self.tx.subscribe()
    }

    pub fn publish(&self, event: RuntimeEvent) -> RuntimeEvent {
        self.publish_at(event, Utc::now().timestamp_millis())
    }

    /// Deterministic timestamp variant used by tests and replay pipelines.
    pub fn publish_at(&self, raw_event: RuntimeEvent, now_ms: i64) -> RuntimeEvent {
        let sanitized = sanitize_event(raw_event, now_ms);
        let dedup_key = sanitized.dedup_key();
        let ws_key = sanitized.ws.clone();

        let final_event = if let Ok(mut guard) = self.per_ws.lock() {
            let queue = guard
                .entry(ws_key)
                .or_insert_with(|| VecDeque::with_capacity(64));

            if let Some(existing) = queue.iter_mut().rev().find(|entry| {
                now_ms.saturating_sub(entry.ts_ms) <= EVENT_DEDUP_WINDOW_MS
                    && entry.event.dedup_key() == dedup_key
            }) {
                existing.ts_ms = now_ms;
                existing.event.ts = sanitized.ts;
                existing.event.count = existing.event.count.saturating_add(1);
                if sanitized.stack.is_some() {
                    existing.event.stack = sanitized.stack;
                }
                if sanitized.terminal_tail.is_some() {
                    existing.event.terminal_tail = sanitized.terminal_tail;
                }
                existing.event.clone()
            } else {
                if queue.len() >= MAX_STORED_EVENTS_PER_WS {
                    queue.pop_front();
                }
                queue.push_back(StoredEvent {
                    ts_ms: now_ms,
                    event: sanitized.clone(),
                });
                sanitized
            }
        } else {
            sanitized
        };

        let _ = self.tx.send(final_event.clone());
        final_event
    }

    /// Returns up to `MAX_AGENT_CONTEXT_EVENTS` (20) newest events for `ws` since `since_ms`.
    pub fn recent_for_agent(&self, ws: &str, since_ms: Option<i64>) -> Vec<RuntimeEvent> {
        let Ok(guard) = self.per_ws.lock() else {
            return Vec::new();
        };
        let Some(queue) = guard.get(ws) else {
            return Vec::new();
        };
        let filtered: Vec<RuntimeEvent> = queue
            .iter()
            .filter(|entry| since_ms.map(|s| entry.ts_ms >= s).unwrap_or(true))
            .map(|entry| entry.event.clone())
            .collect();
        let skip = filtered.len().saturating_sub(MAX_AGENT_CONTEXT_EVENTS);
        filtered.into_iter().skip(skip).collect()
    }

    pub fn clear_workspace(&self, ws: &str) {
        if let Ok(mut guard) = self.per_ws.lock() {
            guard.remove(ws);
        }
    }
}
