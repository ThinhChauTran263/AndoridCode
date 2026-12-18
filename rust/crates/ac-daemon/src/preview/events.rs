//! Preview WebSocket console/runtime-error bridge & hot-reload broadcaster (`/__ac/events` —
//! Design Doc §1.8, P1-07 & P1-10).

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::events::{EventBus, EventLocation, EventSeverity, RuntimeEvent, RuntimeEventKind};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewClientEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub message: String,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub line: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
    #[serde(default)]
    pub stack: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum PreviewServerPush {
    Reload,
    CssUpdate { id: String, css: String },
}

/// Normalizes a raw `ac-preview-shim.js` JSON payload and publishes it into `EventBus`.
pub fn ingest_preview_client_event(
    event_bus: &EventBus,
    workspace_id: &str,
    raw_json: &str,
) -> Option<RuntimeEvent> {
    let parsed: PreviewClientEvent = serde_json::from_str(raw_json).ok()?;
    let (event_type, severity) = match parsed.kind.as_str() {
        "error" | "unhandledrejection" | "runtime_error" => {
            (RuntimeEventKind::PreviewRuntimeError, EventSeverity::Error)
        }
        "console.error" => (RuntimeEventKind::PreviewConsole, EventSeverity::Error),
        "console.warn" | "warn" => (RuntimeEventKind::PreviewConsole, EventSeverity::Warn),
        _ => (RuntimeEventKind::PreviewConsole, EventSeverity::Info),
    };

    let mut ev = RuntimeEvent::new(
        event_type,
        workspace_id,
        "instant",
        severity,
        parsed.message,
    )
    .with_meta(json!({ "shim_type": parsed.kind }));
    if let Some(file) = parsed.file {
        ev = ev.with_location(EventLocation {
            file,
            line: parsed.line.unwrap_or(0),
            col: parsed.col.unwrap_or(0),
        });
    }
    if let Some(stack) = parsed.stack {
        ev = ev.with_stack(stack);
    }
    Some(event_bus.publish(ev))
}
