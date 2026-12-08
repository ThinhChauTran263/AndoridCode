//! Ring-buffered WebView runtime console/HTTP error feedback store for Agent self-healing.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

pub const MAX_PREVIEW_CONSOLE_ENTRIES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewConsoleEntry {
    pub level: String,
    pub message: String,
    pub source_url: String,
    pub line_number: u32,
    pub timestamp_ms: i64,
}

#[derive(Clone, Default)]
pub struct PreviewFeedbackStore {
    inner: Arc<Mutex<HashMap<String, VecDeque<PreviewConsoleEntry>>>>,
}

impl PreviewFeedbackStore {
    pub fn push(&self, workspace_id: &str, entry: PreviewConsoleEntry) {
        if let Ok(mut map) = self.inner.lock() {
            let queue = map
                .entry(workspace_id.to_string())
                .or_insert_with(|| VecDeque::with_capacity(64));
            if queue.len() >= MAX_PREVIEW_CONSOLE_ENTRIES {
                queue.pop_front();
            }
            queue.push_back(entry);
        }
    }

    pub fn recent(&self, workspace_id: &str, limit: usize) -> Vec<PreviewConsoleEntry> {
        let Ok(map) = self.inner.lock() else {
            return Vec::new();
        };
        let Some(queue) = map.get(workspace_id) else {
            return Vec::new();
        };
        let take = limit.clamp(1, MAX_PREVIEW_CONSOLE_ENTRIES);
        let skip = queue.len().saturating_sub(take);
        queue.iter().skip(skip).cloned().collect()
    }
}
