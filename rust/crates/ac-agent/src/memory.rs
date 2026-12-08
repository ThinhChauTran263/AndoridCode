//! KiroCrew-style Lessons & Memory Store:
//! - Hard capacity cap of 200 entries per workspace (`MAX_MEMORY_ENTRIES = 200`)
//! - Tiered eviction (`fact` -> `lesson` -> `pitfall` -> `preference`, oldest first within tier)
//! - Token-set Jaccard deduplication (`JACCARD_DEDUP_THRESHOLD`)
//! - Mandatory secret redaction and prompt-injection neutralization on every write

use std::collections::HashSet;
use std::sync::{Arc, RwLock};

use ac_sandbox::{neutralize_prompt_injection_markers, redact_secrets};
use ac_storage::{MemoryRecord, Storage};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const MAX_MEMORY_ENTRIES: usize = 200;
pub const JACCARD_DEDUP_THRESHOLD: f64 = 0.70;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MemoryTier {
    Fact = 1,
    Lesson = 2,
    Pitfall = 3,
    Preference = 4,
}

impl MemoryTier {
    pub fn from_category(cat: &str) -> Self {
        match cat.trim().to_ascii_lowercase().as_str() {
            "preference" => Self::Preference,
            "pitfall" => Self::Pitfall,
            "lesson" => Self::Lesson,
            _ => Self::Fact,
        }
    }

    pub fn canonical_category(cat: &str) -> &'static str {
        match Self::from_category(cat) {
            Self::Fact => "fact",
            Self::Lesson => "lesson",
            Self::Pitfall => "pitfall",
            Self::Preference => "preference",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryItem {
    pub id: String,
    pub workspace_id: String,
    pub category: String,
    pub title: String,
    pub content: String,
    pub updated_at_ms: i64,
}

impl From<MemoryRecord> for MemoryItem {
    fn from(r: MemoryRecord) -> Self {
        Self {
            id: r.id,
            workspace_id: r.workspace_id,
            category: r.category,
            title: r.title,
            content: r.content,
            updated_at_ms: r.updated_at_ms,
        }
    }
}

impl From<&MemoryItem> for MemoryRecord {
    fn from(m: &MemoryItem) -> Self {
        Self {
            id: m.id.clone(),
            workspace_id: m.workspace_id.clone(),
            category: m.category.clone(),
            title: m.title.clone(),
            content: m.content.clone(),
            updated_at_ms: m.updated_at_ms,
        }
    }
}

pub fn tokenize_for_jaccard(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(|w| w.to_ascii_lowercase())
        .filter(|w| w.len() >= 2)
        .collect()
}

pub fn jaccard_similarity(a: &str, b: &str) -> f64 {
    let sa = tokenize_for_jaccard(a);
    let sb = tokenize_for_jaccard(b);
    if sa.is_empty() && sb.is_empty() {
        return 1.0;
    }
    if sa.is_empty() || sb.is_empty() {
        return 0.0;
    }
    let intersection = sa.intersection(&sb).count() as f64;
    let union = sa.union(&sb).count() as f64;
    intersection / union
}

#[derive(Debug, Clone)]
pub struct UpsertOutcome {
    pub item: MemoryItem,
    pub deduplicated: bool,
    pub evicted_ids: Vec<String>,
}

#[derive(Clone)]
pub struct MemoryStore {
    entries: Arc<RwLock<Vec<MemoryItem>>>,
    storage: Option<Storage>,
    max_entries: usize,
    dedup_threshold: f64,
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::new(None)
    }
}

impl MemoryStore {
    pub fn new(storage: Option<Storage>) -> Self {
        Self {
            entries: Arc::new(RwLock::new(Vec::new())),
            storage,
            max_entries: MAX_MEMORY_ENTRIES,
            dedup_threshold: JACCARD_DEDUP_THRESHOLD,
        }
    }

    pub fn with_limits(mut self, max_entries: usize, dedup_threshold: f64) -> Self {
        self.max_entries = max_entries.max(1);
        self.dedup_threshold = dedup_threshold.clamp(0.1, 1.0);
        self
    }

    /// Loads existing persisted entries for `workspace_id` from SQLite into memory cache.
    pub fn hydrate_workspace(&self, workspace_id: &str) {
        let Some(ref storage) = self.storage else {
            return;
        };
        let Ok(rows) = storage.query_memory(workspace_id, "", self.max_entries as u32) else {
            return;
        };
        if let Ok(mut guard) = self.entries.write() {
            for r in rows {
                if !guard.iter().any(|e| e.id == r.id) {
                    guard.push(MemoryItem::from(r));
                }
            }
        }
    }

    /// Upserts a memory item with mandatory secret redaction, injection neutralization,
    /// Jaccard deduplication, and tiered eviction capped at `max_entries` (default 200).
    pub fn upsert(
        &self,
        id: Option<String>,
        workspace_id: &str,
        category: &str,
        title: &str,
        content: &str,
        updated_at_ms: Option<i64>,
    ) -> UpsertOutcome {
        let safe_category = MemoryTier::canonical_category(category).to_string();
        let safe_title = neutralize_prompt_injection_markers(&redact_secrets(title.trim()));
        let safe_content = neutralize_prompt_injection_markers(&redact_secrets(content.trim()));
        let ts = updated_at_ms.unwrap_or_else(|| Utc::now().timestamp_millis());

        let incoming_text = format!("{safe_title} {safe_content}");
        let mut deduplicated = false;
        let mut evicted_ids = Vec::new();

        let item = {
            let mut guard = self
                .entries
                .write()
                .unwrap_or_else(|e| e.into_inner());

            // 1. Exact ID match update
            if let Some(ref explicit_id) = id {
                if !explicit_id.is_empty() {
                    if let Some(existing) = guard.iter_mut().find(|e| &e.id == explicit_id) {
                        existing.category = safe_category;
                        existing.title = safe_title;
                        existing.content = safe_content;
                        existing.updated_at_ms = ts;
                        let cloned = existing.clone();
                        drop(guard);
                        if let Some(ref st) = self.storage {
                            let _ = st.upsert_memory(&MemoryRecord::from(&cloned));
                        }
                        return UpsertOutcome {
                            item: cloned,
                            deduplicated: true,
                            evicted_ids,
                        };
                    }
                }
            }

            // 2. Jaccard deduplication within the same workspace
            let mut best_dup: Option<(usize, f64)> = None;
            for (idx, existing) in guard.iter().enumerate() {
                if existing.workspace_id != workspace_id {
                    continue;
                }
                let existing_text = format!("{} {}", existing.title, existing.content);
                let sim = jaccard_similarity(&incoming_text, &existing_text);
                if sim >= self.dedup_threshold
                    && best_dup.map(|(_, s)| sim > s).unwrap_or(true)
                {
                    best_dup = Some((idx, sim));
                }
            }

            let resulting = if let Some((idx, _)) = best_dup {
                deduplicated = true;
                let existing = &mut guard[idx];
                // Keep higher-priority tier on merge
                if MemoryTier::from_category(&safe_category)
                    > MemoryTier::from_category(&existing.category)
                {
                    existing.category = safe_category;
                }
                if safe_title.len() >= existing.title.len() {
                    existing.title = safe_title;
                }
                if safe_content.len() >= existing.content.len() {
                    existing.content = safe_content;
                }
                existing.updated_at_ms = ts.max(existing.updated_at_ms);
                existing.clone()
            } else {
                let new_item = MemoryItem {
                    id: id
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| Uuid::now_v7().to_string()),
                    workspace_id: workspace_id.to_string(),
                    category: safe_category,
                    title: safe_title,
                    content: safe_content,
                    updated_at_ms: ts,
                };
                guard.push(new_item.clone());
                new_item
            };

            // 3. Enforce per-workspace cap (200) via tiered eviction (lowest tier, oldest updated_at_ms)
            loop {
                let ws_indices: Vec<usize> = guard
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.workspace_id == workspace_id)
                    .map(|(i, _)| i)
                    .collect();
                if ws_indices.len() <= self.max_entries {
                    break;
                }
                let victim = ws_indices.into_iter().min_by_key(|&i| {
                    let e = &guard[i];
                    (MemoryTier::from_category(&e.category), e.updated_at_ms, e.id.clone())
                });
                if let Some(v_idx) = victim {
                    let removed = guard.remove(v_idx);
                    evicted_ids.push(removed.id);
                } else {
                    break;
                }
            }

            resulting
        };

        if let Some(ref st) = self.storage {
            let _ = st.upsert_memory(&MemoryRecord::from(&item));
            for evicted_id in &evicted_ids {
                let _ = st.delete_memory(evicted_id);
            }
        }

        UpsertOutcome {
            item,
            deduplicated,
            evicted_ids,
        }
    }

    pub fn count_for_workspace(&self, workspace_id: &str) -> usize {
        self.entries
            .read()
            .map(|g| g.iter().filter(|e| e.workspace_id == workspace_id).count())
            .unwrap_or(0)
    }

    pub fn query(&self, workspace_id: &str, query: &str, limit: usize) -> Vec<MemoryItem> {
        let cap = limit.clamp(1, self.max_entries);
        let q_tokens = tokenize_for_jaccard(query);
        let q_lower = query.trim().to_ascii_lowercase();

        let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());
        let mut scored: Vec<(i64, i64, MemoryItem)> = guard
            .iter()
            .filter(|e| e.workspace_id == workspace_id || e.workspace_id == "*")
            .filter_map(|e| {
                let tier_bonus = (MemoryTier::from_category(&e.category) as i64) * 10;
                if q_lower.is_empty() {
                    return Some((tier_bonus, e.updated_at_ms, e.clone()));
                }
                let hay = format!("{} {}", e.title, e.content);
                let hay_lower = hay.to_ascii_lowercase();
                let exact_sub = if hay_lower.contains(&q_lower) { 100 } else { 0 };
                let item_tokens = tokenize_for_jaccard(&hay);
                let overlap = q_tokens.intersection(&item_tokens).count() as i64 * 25;
                let score = exact_sub + overlap;
                if score > 0 {
                    Some((score + tier_bonus, e.updated_at_ms, e.clone()))
                } else {
                    None
                }
            })
            .collect();

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        scored.into_iter().take(cap).map(|(_, _, item)| item).collect()
    }

    pub fn render_prompt_block(&self, workspace_id: &str, query: &str, limit: usize) -> String {
        let items = self.query(workspace_id, query, limit);
        if items.is_empty() {
            return String::new();
        }
        let mut out = String::from("## Workspace Memory\n");
        for item in items {
            out.push_str(&format!(
                "- [{}] {}: {}\n",
                item.category, item.title, item.content
            ));
        }
        out
    }
}
