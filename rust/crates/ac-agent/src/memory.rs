//! KiroCrew-style Lessons & Memory Store:
//! - Hard capacity cap of 200 entries per workspace (`MAX_MEMORY_ENTRIES = 200`)
//! - Tiered eviction (`fact` -> `lesson` -> `pitfall` -> `preference`, oldest first within tier)
//! - Token-set Jaccard deduplication (`JACCARD_DEDUP_THRESHOLD`)
//! - Mandatory secret redaction and prompt-injection neutralization on every write

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

pub use ac_ported_kirocrew::memory_decay::{
    days_to_line, decay_band, decay_rule_for_tags, episodic_relevance_threshold, fade_line,
    kind_of_key, recall_score, record_decay_snapshot, render_pinned_block, settle_and_select_pins,
    strip_privacy_tokens, DecayBand, MemoryPin, MemoryPrivacyMode, PinnedRecordState,
    PrivacyPermissions, RecordDecaySnapshot, SettledPins, BAND_FADED, BAND_FADING, BAND_STRONG,
    DEFAULT_IMPORTANCE, MODE_INCOGNITO, MODE_PERSISTENT, MODE_TEMPORARY, PINNED_HARD_CHARS,
    PINNED_MEMORY_END, PINNED_MEMORY_PREFIX,
};
use ac_sandbox::{neutralize_prompt_injection_markers, redact_secrets};
use ac_storage::{MemoryRecord, Storage};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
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
    privacy_mode: Arc<RwLock<MemoryPrivacyMode>>,
    pins: Arc<RwLock<Vec<MemoryPin>>>,
    incarnations: Arc<RwLock<HashMap<String, i64>>>,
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
            privacy_mode: Arc::new(RwLock::new(MemoryPrivacyMode::Persistent)),
            pins: Arc::new(RwLock::new(Vec::new())),
            incarnations: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Sets the session memory privacy mode (`persistent | incognito | temporary`).
    pub fn set_privacy_mode(&self, mode: MemoryPrivacyMode) {
        if let Ok(mut guard) = self.privacy_mode.write() {
            *guard = mode;
        }
    }

    /// Returns the active memory privacy mode.
    pub fn privacy_mode(&self) -> MemoryPrivacyMode {
        self.privacy_mode
            .read()
            .map(|g| *g)
            .unwrap_or(MemoryPrivacyMode::Persistent)
    }

    /// Returns the KiroCrew privacy permissions matrix for the active privacy mode.
    pub fn privacy_permissions(&self) -> PrivacyPermissions {
        self.privacy_mode().permissions()
    }

    /// Upserts a memory item honoring the `persistent | incognito | temporary` privacy matrix
    /// and stripping any inline privacy directive tokens from title/content.
    /// Returns `None` when the effective privacy mode disallows durable memory writes.
    pub fn upsert_respecting_privacy(
        &self,
        id: Option<String>,
        workspace_id: &str,
        category: &str,
        title: &str,
        content: &str,
        updated_at_ms: Option<i64>,
    ) -> Option<UpsertOutcome> {
        let (clean_title, mut modes) = strip_privacy_tokens(title);
        let (clean_content, content_modes) = strip_privacy_tokens(content);
        modes.push(self.privacy_mode());
        modes.extend(content_modes);
        let effective =
            MemoryPrivacyMode::strictest_of(&modes).unwrap_or(MemoryPrivacyMode::Persistent);
        let perms = effective.permissions();
        if !perms.can_write_memory {
            return None;
        }
        let outcome = self.upsert(
            id,
            workspace_id,
            category,
            &clean_title,
            &clean_content,
            updated_at_ms,
        );
        if let Ok(mut incs) = self.incarnations.write() {
            let entry = incs.entry(outcome.item.id.clone()).or_insert(0);
            *entry = entry.saturating_add(1);
        }
        Some(outcome)
    }

    /// Pins a memory item with incarnation verification so it survives Phase 2 context compaction.
    pub fn pin_memory(&self, item: &MemoryItem, now_ms: i64) -> MemoryPin {
        let incarnation = self
            .incarnations
            .read()
            .ok()
            .and_then(|m| m.get(&item.id).copied())
            .unwrap_or(1);
        let pin = MemoryPin {
            kind: item.category.clone(),
            id: item.id.clone(),
            incarnation: format!("inc-{incarnation}"),
            pinned_at: now_ms as f64 / 1000.0,
            said: Vec::new(),
            by: String::new(),
        };
        if let Ok(mut guard) = self.pins.write() {
            guard.retain(|p| p.id != item.id);
            guard.push(pin.clone());
        }
        pin
    }

    /// Removes a pinned memory entry by ID.
    pub fn unpin_memory(&self, record_id: &str) -> bool {
        if let Ok(mut guard) = self.pins.write() {
            let before = guard.len();
            guard.retain(|p| p.id != record_id);
            guard.len() < before
        } else {
            false
        }
    }

    /// Returns all currently registered pinned memory handles.
    pub fn pinned_memories(&self) -> Vec<MemoryPin> {
        self.pins.read().map(|g| g.clone()).unwrap_or_default()
    }

    /// Verifies pinned memory incarnations against live store entries via
    /// `ac_ported_kirocrew::memory_decay::settle_and_select_pins` and renders the
    /// compaction-surviving `[Kiro Crew pinned memory]` block within `max_chars`.
    pub fn render_settled_pinned_block(
        &self,
        workspace_id: &str,
        max_chars: usize,
    ) -> (String, SettledPins) {
        let pins = self.pinned_memories();
        let entries = self.entries.read().unwrap_or_else(|e| e.into_inner());
        let incs = self.incarnations.read().unwrap_or_else(|e| e.into_inner());
        let mut live_records: HashMap<(String, String), PinnedRecordState> = HashMap::new();
        for item in entries.iter() {
            if item.workspace_id == workspace_id || item.workspace_id == "*" {
                let inc = incs.get(&item.id).copied().unwrap_or(1);
                live_records.insert(
                    (item.category.clone(), item.id.clone()),
                    PinnedRecordState {
                        live: true,
                        incarnation: format!("inc-{inc}"),
                        text: format!("{}: {}", item.title, item.content),
                        expired: false,
                        successor: String::new(),
                        minted_life: String::new(),
                    },
                );
            }
        }
        drop(incs);
        drop(entries);

        let allowed_kinds: HashSet<&str> =
            HashSet::from(["fact", "lesson", "pitfall", "preference", "directive", "note"]);
        let now_s = Utc::now().timestamp_millis() as f64 / 1000.0;
        let settled = settle_and_select_pins(
            &pins,
            &live_records,
            now_s,
            &allowed_kinds,
            max_chars.clamp(256, PINNED_HARD_CHARS),
        );
        if let Ok(mut guard) = self.pins.write() {
            *guard = settled.after.clone();
        }
        let block = if settled.rendered.is_empty() {
            render_pinned_block(&settled.entries, &settled.left_out)
        } else {
            settled.rendered.clone()
        };
        (block, settled)
    }

    /// Queries memories ranked by token relevance combined with KiroCrew's episodic decay
    /// strength scoring (`recall_score`, `record_decay_snapshot`, `fade_line`, `decay_band`).
    pub fn query_with_decay(
        &self,
        workspace_id: &str,
        query: &str,
        limit: usize,
        now_ms: i64,
        decay_rate: f64,
    ) -> Vec<(MemoryItem, RecordDecaySnapshot)> {
        if !self.privacy_permissions().can_read_memory {
            return Vec::new();
        }
        let cap = limit.clamp(1, self.max_entries);
        let q_tokens = tokenize_for_jaccard(query);
        let q_lower = query.trim().to_ascii_lowercase();
        let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());
        let empty_tag_rates: HashMap<String, f64> = HashMap::new();
        let empty_tags: Vec<String> = Vec::new();

        let mut scored: Vec<(f64, MemoryItem, RecordDecaySnapshot)> = guard
            .iter()
            .filter(|e| e.workspace_id == workspace_id || e.workspace_id == "*")
            .filter_map(|e| {
                let hay = format!("{} {}", e.title, e.content);
                let cosine = if q_lower.is_empty() {
                    0.85
                } else {
                    let exact = if hay.to_ascii_lowercase().contains(&q_lower) {
                        0.45
                    } else {
                        0.0
                    };
                    let item_tokens = tokenize_for_jaccard(&hay);
                    let overlap = if q_tokens.is_empty() {
                        0.0
                    } else {
                        (q_tokens.intersection(&item_tokens).count() as f64)
                            / (q_tokens.len() as f64)
                    };
                    (exact + overlap * 0.6).min(1.0)
                };
                if !q_lower.is_empty() && cosine <= 0.0 {
                    return None;
                }
                let importance = match MemoryTier::from_category(&e.category) {
                    MemoryTier::Preference => 0.9,
                    MemoryTier::Pitfall => 0.8,
                    MemoryTier::Lesson => 0.65,
                    MemoryTier::Fact => DEFAULT_IMPORTANCE,
                };
                let days_old = ((now_ms.saturating_sub(e.updated_at_ms)).max(0)) / 86_400_000;
                let score = recall_score(cosine, importance, decay_rate, days_old);
                let snap = record_decay_snapshot(
                    decay_rate,
                    &empty_tag_rates,
                    &empty_tags,
                    Some(importance),
                    days_old,
                );
                Some((score, e.clone(), snap))
            })
            .collect();

        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        scored
            .into_iter()
            .take(cap)
            .map(|(_, item, snap)| (item, snap))
            .collect()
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

    pub fn delete_memory(&self, id: &str) -> bool {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return false;
        }
        let mut removed_mem = false;
        if let Ok(mut guard) = self.entries.write() {
            let before = guard.len();
            guard.retain(|e| e.id != trimmed);
            removed_mem = guard.len() < before;
        }
        let removed_db = self
            .storage
            .as_ref()
            .and_then(|st| st.delete_memory(trimmed).ok())
            .unwrap_or(false);
        removed_mem || removed_db
    }

    pub fn delete_matching(&self, workspace_id: &str, query: &str) -> Vec<String> {
        let matches = self.query(workspace_id, query, 10);
        let mut deleted = Vec::new();
        for item in matches {
            if self.delete_memory(&item.id) {
                deleted.push(item.id);
            }
        }
        deleted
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

// =========================================================================
// ZCode Memory Automation Bridges (Extraction & Auto-Dream Eligibility)
// =========================================================================

/// Checks whether a memory file relative path contains a sensitive path segment (`.ssh`, `.aws`, etc.).
pub fn is_sensitive_memory_path(relative_path: &str) -> bool {
    ac_ported_zcode::gated::memory_automation::contains_sensitive_memory_path_segment(
        relative_path.to_string(),
    )
    .unwrap_or(true)
}

/// Resolves and validates a safe memory file path strictly contained inside the memory root.
pub fn resolve_safe_memory_path(input: Value) -> Result<Value, String> {
    ac_ported_zcode::gated::memory_automation::resolve_safe_memory_file_path(input)
}

/// Returns true iff `file_path` is a valid Markdown memory candidate file.
pub fn is_memory_file_candidate(file_path: &str) -> bool {
    ac_ported_zcode::gated::memory_automation::is_memory_candidate(file_path.to_string())
        .unwrap_or(false)
}

/// Evaluates whether a durable session snapshot is eligible for automatic memory extraction.
pub fn evaluate_memory_extraction_eligibility(
    snapshot: Value,
    cursor: Option<&str>,
) -> Result<Value, String> {
    ac_ported_zcode::gated::memory_automation::evaluate_memory_extraction(
        snapshot,
        cursor.map(str::to_string),
    )
}

/// Advances the automatic memory extraction cursor past processed messages.
pub fn advance_memory_extraction_cursor(
    cursor: Value,
    boundary_message_id: Value,
    decision: &str,
    status: &str,
    shutting_down: bool,
) -> Result<Value, String> {
    ac_ported_zcode::gated::memory_automation::advance_extraction_cursor(
        cursor,
        boundary_message_id,
        decision.to_string(),
        status.to_string(),
        shutting_down,
    )
}

/// Builds the ZCode memory extraction prompt from existing memory manifest and recent turns.
pub fn build_memory_extraction_prompt(input: Value) -> Result<String, String> {
    ac_ported_zcode::gated::memory_automation::build_memory_extraction_prompt(input)
}

/// Evaluates whether auto-dream memory consolidation timing gates allow a scan (`scan` vs `skip`).
pub fn evaluate_auto_dream_eligibility(
    now_ms: i64,
    last_consolidated_at_ms: i64,
    last_scan_at_ms: i64,
) -> Result<Value, String> {
    ac_ported_zcode::gated::memory_automation::evaluate_auto_dream_timing(json!({
        "nowMs": now_ms as f64,
        "lastConsolidatedAtMs": last_consolidated_at_ms as f64,
        "lastScanAtMs": last_scan_at_ms as f64,
    }))
}

/// Evaluates PID/mtime auto-dream lock acquisition policy.
pub fn evaluate_dream_lock(input: Value) -> Result<Value, String> {
    ac_ported_zcode::gated::memory_automation::evaluate_dream_lock_acquisition(input)
}

/// Builds the ZCode auto-dream consolidation prompt.
pub fn build_memory_dream_prompt(input: Value) -> Result<String, String> {
    ac_ported_zcode::gated::memory_automation::build_memory_dream_prompt(input)
}

/// Collects memory file paths touched during an auto-dream pass.
pub fn collect_dream_touched_paths(
    existing_paths: Vec<String>,
    input: Value,
) -> Result<Vec<String>, String> {
    ac_ported_zcode::gated::memory_automation::collect_dream_touched_paths(existing_paths, input)
}
