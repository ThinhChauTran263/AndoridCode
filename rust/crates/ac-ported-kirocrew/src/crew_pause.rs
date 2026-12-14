//! Pure-Rust port of KiroCrew's durable Crew Mode pause state machine
//! (`crew_pause.py`).
//!
//! Tracks paused conductor roots, held crew members, stopped/owed turns,
//! in-flight `resuming` hand-backs, `continuing` undo guards, memory-only
//! overflow fallback when writes exceed [`MAX_FILE_BYTES`] or fail on disk,
//! and restart folding.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value, json};

/// Insertion-ordered string map matching Python `dict` order and equality semantics.
#[derive(Debug, Clone, Default)]
struct OrderedMap<V>(Vec<(String, V)>);

impl<V: Serialize> Serialize for OrderedMap<V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

impl<V> OrderedMap<V> {
    fn get_mut(&mut self, key: &str) -> Option<&mut V> {
        self.0.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn insert(&mut self, key: String, value: V) {
        if let Some((_, v)) = self.0.iter_mut().find(|(k, _)| k == &key) {
            *v = value;
        } else {
            self.0.push((key, value));
        }
    }
}

fn serialize_mem_opt<S: Serializer>(
    opt: &Option<BTreeMap<String, Vec<String>>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match opt {
        None => serializer.serialize_none(),
        Some(map) => {
            let mut m = serializer.serialize_map(Some(map.len()))?;
            for f in ["held", "stopped", "owed"] {
                if let Some(v) = map.get(f) {
                    m.serialize_entry(f, v)?;
                }
            }
            for (k, v) in map {
                if !matches!(k.as_str(), "held" | "stopped" | "owed") {
                    m.serialize_entry(k, v)?;
                }
            }
            m.end()
        }
    }
}

/// Largest pause file read back or written; bigger files are rejected/ignored as damaged.
pub const MAX_FILE_BYTES: usize = 256 * 1024;

const DEFAULT_NOW_ISO: &str = "2026-05-01T10:00:00+00:00";

/// One paused root's durable record.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PauseRecord {
    pub tree: Vec<String>,
    pub held: Vec<String>,
    pub stopped: Vec<String>,
    pub owed: Vec<String>,
    pub paused_at: String,
    pub root_released: bool,
}

impl PauseRecord {
    fn field_slice(&self, field: &str) -> &[String] {
        match field {
            "tree" => &self.tree,
            "held" => &self.held,
            "stopped" => &self.stopped,
            "owed" => &self.owed,
            _ => &[],
        }
    }

    fn field_mut(&mut self, field: &str) -> Option<&mut Vec<String>> {
        match field {
            "tree" => Some(&mut self.tree),
            "held" => Some(&mut self.held),
            "stopped" => Some(&mut self.stopped),
            "owed" => Some(&mut self.owed),
            _ => None,
        }
    }

    fn to_json_value(&self) -> Value {
        json!({
            "tree": self.tree,
            "held": self.held,
            "stopped": self.stopped,
            "owed": self.owed,
            "paused_at": self.paused_at,
            "root_released": self.root_released,
        })
    }
}

/// Undo record returned by [`CrewPauseState::release`] so a refused Continue can [`CrewPauseState::rehold`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ReleaseTaken {
    pub fields: Vec<String>,
    pub dropped: Option<PauseRecord>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_mem_opt"
    )]
    pub memory_only: Option<BTreeMap<String, Vec<String>>>,
}

/// Record returned by [`CrewPauseState::resume`], optionally naming memory-only stopped turns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeResult {
    pub tree: Vec<String>,
    pub held: Vec<String>,
    pub stopped: Vec<String>,
    pub owed: Vec<String>,
    pub paused_at: String,
    pub root_released: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_only: Option<Vec<String>>,
}

/// Pure, lock-free durable state machine mirroring `crew_pause.py`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrewPauseState {
    stored: BTreeMap<String, PauseRecord>,
    records: BTreeMap<String, PauseRecord>,
    memory_only: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    resuming: BTreeMap<String, Vec<String>>,
    continuing: BTreeSet<String>,
    loaded: bool,
    unsaved: bool,
    max_file_bytes: usize,
    file_bytes: Option<Vec<u8>>,
    fail_disk: bool,
}

impl Default for CrewPauseState {
    fn default() -> Self {
        Self::new()
    }
}

fn sorted_unique(iter: impl IntoIterator<Item = String>) -> Vec<String> {
    iter.into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn clean_keys(value: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    let mut set = BTreeSet::new();
    for item in items {
        if let Value::String(s) = item
            && !s.is_empty()
        {
            set.insert(s.clone());
        }
    }
    set.into_iter().collect()
}

/// Sanitizes a raw JSON `paused` map into clean [`PauseRecord`] entries.
pub fn clean_paused(raw: &Value) -> BTreeMap<String, PauseRecord> {
    let mut out = BTreeMap::new();
    let Some(map) = raw.as_object() else {
        return out;
    };
    for (root, rec) in map {
        if root.is_empty() {
            continue;
        }
        let Some(rec_map) = rec.as_object() else {
            continue;
        };
        let paused_at = rec_map
            .get("paused_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let root_released = matches!(rec_map.get("root_released"), Some(Value::Bool(true)));
        out.insert(
            root.clone(),
            PauseRecord {
                tree: clean_keys(rec_map.get("tree")),
                held: clean_keys(rec_map.get("held")),
                stopped: clean_keys(rec_map.get("stopped")),
                owed: clean_keys(rec_map.get("owed")),
                paused_at,
                root_released,
            },
        );
    }
    out
}

/// Sanitizes a raw JSON `resuming` map into sorted unique key lists, omitting empty roots.
pub fn clean_resuming(raw: &Value) -> BTreeMap<String, Vec<String>> {
    let mut out = BTreeMap::new();
    let Some(map) = raw.as_object() else {
        return out;
    };
    for (root, keys) in map {
        if root.is_empty() {
            continue;
        }
        let cleaned = clean_keys(Some(keys));
        if !cleaned.is_empty() {
            out.insert(root.clone(), cleaned);
        }
    }
    out
}

fn hold_pending_in_place(
    records: &mut BTreeMap<String, PauseRecord>,
    root: &str,
    keys: &[String],
    root_pending: bool,
    now_iso: &str,
) {
    if let Some(old) = records.get_mut(root) {
        old.held = sorted_unique(old.held.iter().chain(keys.iter()).cloned());
        old.tree = sorted_unique(old.tree.iter().chain(keys.iter()).cloned());
        let extra = root_pending.then(|| root.to_string());
        old.stopped = sorted_unique(old.stopped.iter().chain(keys.iter()).cloned().chain(extra));
    } else {
        let mut sorted_keys = keys.to_vec();
        sorted_keys.sort();
        let mut stopped = keys.to_vec();
        if root_pending {
            stopped.push(root.to_string());
        }
        stopped.sort();
        records.insert(
            root.to_string(),
            PauseRecord {
                tree: sorted_keys.clone(),
                held: sorted_keys,
                stopped,
                owed: Vec::new(),
                paused_at: now_iso.to_string(),
                root_released: !root_pending,
            },
        );
    }
}

/// Insertion-order preserving JSON version of [`clean_paused`].
pub fn clean_paused_json(raw: &Value) -> Value {
    let mut out = Map::new();
    let Some(map) = raw.as_object() else {
        return Value::Object(out);
    };
    for (root, rec) in map {
        if root.is_empty() {
            continue;
        }
        let Some(rec_map) = rec.as_object() else {
            continue;
        };
        let paused_at = rec_map
            .get("paused_at")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let root_released = matches!(rec_map.get("root_released"), Some(Value::Bool(true)));
        let pr = PauseRecord {
            tree: clean_keys(rec_map.get("tree")),
            held: clean_keys(rec_map.get("held")),
            stopped: clean_keys(rec_map.get("stopped")),
            owed: clean_keys(rec_map.get("owed")),
            paused_at,
            root_released,
        };
        out.insert(root.clone(), pr.to_json_value());
    }
    Value::Object(out)
}

/// Insertion-order preserving JSON version of [`clean_resuming`].
pub fn clean_resuming_json(raw: &Value) -> Value {
    let mut out = Map::new();
    let Some(map) = raw.as_object() else {
        return Value::Object(out);
    };
    for (root, keys) in map {
        if root.is_empty() {
            continue;
        }
        let cleaned = clean_keys(Some(keys));
        if !cleaned.is_empty() {
            out.insert(root.clone(), json!(cleaned));
        }
    }
    Value::Object(out)
}

/// Insertion-order preserving JSON version of [`fold_resuming`].
pub fn fold_resuming_json(records_raw: &Value, resuming_raw: &Value, now_iso: &str) -> Value {
    let mut recs: OrderedMap<PauseRecord> = OrderedMap::default();
    if let Value::Object(map) = clean_paused_json(records_raw) {
        for (root, val) in map {
            if let Ok(pr) = serde_json::from_value::<PauseRecord>(val) {
                recs.insert(root, pr);
            }
        }
    }
    if let Value::Object(res_map) = clean_resuming_json(resuming_raw) {
        for (root, keys_val) in res_map {
            let keys = str_list(Some(&keys_val));
            let non_root: Vec<String> = keys
                .iter()
                .filter(|k| k.as_str() != root.as_str())
                .cloned()
                .collect();
            let root_pending = keys.iter().any(|k| k.as_str() == root.as_str());
            if let Some(old) = recs.get_mut(&root) {
                old.held = sorted_unique(old.held.iter().chain(non_root.iter()).cloned());
                old.tree = sorted_unique(old.tree.iter().chain(non_root.iter()).cloned());
                let extra = root_pending.then(|| root.clone());
                old.stopped = sorted_unique(
                    old.stopped
                        .iter()
                        .chain(non_root.iter())
                        .cloned()
                        .chain(extra),
                );
            } else {
                let mut sorted_keys = non_root.clone();
                sorted_keys.sort();
                let mut stopped = non_root;
                if root_pending {
                    stopped.push(root.clone());
                }
                stopped.sort();
                recs.insert(
                    root,
                    PauseRecord {
                        tree: sorted_keys.clone(),
                        held: sorted_keys,
                        stopped,
                        owed: Vec::new(),
                        paused_at: now_iso.to_string(),
                        root_released: !root_pending,
                    },
                );
            }
        }
    }
    json!(recs)
}

/// Folds unfinished `resuming` hand-backs back into `records` after a restart.
pub fn fold_resuming(
    mut records: BTreeMap<String, PauseRecord>,
    resuming: &BTreeMap<String, Vec<String>>,
    now_iso: &str,
) -> BTreeMap<String, PauseRecord> {
    for (root, keys) in resuming {
        let non_root: Vec<String> = keys
            .iter()
            .filter(|k| k.as_str() != root.as_str())
            .cloned()
            .collect();
        let root_pending = keys.iter().any(|k| k.as_str() == root.as_str());
        hold_pending_in_place(&mut records, root, &non_root, root_pending, now_iso);
    }
    records
}

/// Removes memory-only entries already stored in `records`, empty fields, and dropped roots.
pub fn prune_memory_only(
    memory_only: &BTreeMap<String, BTreeMap<String, Vec<String>>>,
    records: &BTreeMap<String, PauseRecord>,
) -> BTreeMap<String, BTreeMap<String, Vec<String>>> {
    let mut out = BTreeMap::new();
    for (root, fields) in memory_only {
        let Some(stored) = records.get(root) else {
            continue;
        };
        let mut kept = BTreeMap::new();
        for (field, keys) in fields {
            let stored_set: BTreeSet<&str> = stored
                .field_slice(field)
                .iter()
                .map(String::as_str)
                .collect();
            let left: Vec<String> = keys
                .iter()
                .filter(|k| !stored_set.contains(k.as_str()))
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            if !left.is_empty() {
                kept.insert(field.clone(), left);
            }
        }
        if !kept.is_empty() {
            out.insert(root.clone(), kept);
        }
    }
    out
}

/// Merges `memory_only` owed/stopped turns into a clone of `records`.
pub fn merge_memory_only(
    records: &BTreeMap<String, PauseRecord>,
    memory_only: &BTreeMap<String, BTreeMap<String, Vec<String>>>,
) -> BTreeMap<String, PauseRecord> {
    let mut out = records.clone();
    for (root, fields) in memory_only {
        let Some(rec) = out.get_mut(root) else {
            continue;
        };
        for (field, keys) in fields {
            if let Some(target) = rec.field_mut(field) {
                *target = sorted_unique(target.iter().chain(keys.iter()).cloned());
            }
        }
    }
    out
}

fn py_escape_json_str(s: &str, out: &mut String) {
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
            c if (c as u32) <= 0x7f => out.push(c),
            c if (c as u32) <= 0xffff => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => {
                let u = (c as u32) - 0x1_0000;
                let hi = 0xd800 + (u >> 10);
                let lo = 0xdc00 + (u & 0x3ff);
                out.push_str(&format!("\\u{hi:04x}\\u{lo:04x}"));
            }
        }
    }
    out.push('"');
}

fn write_py_json_indent1(val: &Value, depth: usize, out: &mut String) {
    match val {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => py_escape_json_str(s, out),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (idx, item) in items.iter().enumerate() {
                for _ in 0..(depth + 1) {
                    out.push(' ');
                }
                write_py_json_indent1(item, depth + 1, out);
                if idx + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            for _ in 0..depth {
                out.push(' ');
            }
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push_str("{\n");
            for (idx, k) in keys.iter().enumerate() {
                for _ in 0..(depth + 1) {
                    out.push(' ');
                }
                py_escape_json_str(k, out);
                out.push_str(": ");
                if let Some(v) = map.get(*k) {
                    write_py_json_indent1(v, depth + 1, out);
                }
                if idx + 1 < keys.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            for _ in 0..depth {
                out.push(' ');
            }
            out.push('}');
        }
    }
}

/// Serializes `records` and `resuming` exactly like `crew_pause._body`, returning `None` past `max_file_bytes`.
pub fn serialize_body(
    records: &BTreeMap<String, PauseRecord>,
    resuming: &BTreeMap<String, Vec<String>>,
    max_file_bytes: usize,
) -> Option<String> {
    let mut paused_map = Map::new();
    for (k, v) in records {
        paused_map.insert(k.clone(), v.to_json_value());
    }
    let mut doc = Map::new();
    doc.insert("paused".into(), Value::Object(paused_map));
    if !resuming.is_empty() {
        let mut res_map = Map::new();
        for (k, v) in resuming {
            res_map.insert(k.clone(), json!(v));
        }
        doc.insert("resuming".into(), Value::Object(res_map));
    }
    let mut body = String::new();
    write_py_json_indent1(&Value::Object(doc), 0, &mut body);
    body.push('\n');
    (body.len() <= max_file_bytes).then_some(body)
}

fn is_root_of(key: &str, root: &str, rec: &PauseRecord) -> bool {
    key == root && !rec.root_released
}

impl CrewPauseState {
    pub fn new() -> Self {
        Self::with_max_file_bytes(MAX_FILE_BYTES)
    }

    pub fn with_max_file_bytes(max_file_bytes: usize) -> Self {
        Self {
            stored: BTreeMap::new(),
            records: BTreeMap::new(),
            memory_only: BTreeMap::new(),
            resuming: BTreeMap::new(),
            continuing: BTreeSet::new(),
            loaded: false,
            unsaved: false,
            max_file_bytes: if max_file_bytes == 0 {
                MAX_FILE_BYTES
            } else {
                max_file_bytes
            },
            file_bytes: None,
            fail_disk: false,
        }
    }

    pub fn set_fail_disk(&mut self, fail: bool) {
        self.fail_disk = fail;
    }

    pub fn records(&self) -> &BTreeMap<String, PauseRecord> {
        &self.records
    }

    pub fn stored(&self) -> &BTreeMap<String, PauseRecord> {
        &self.stored
    }

    pub fn memory_only(&self) -> &BTreeMap<String, BTreeMap<String, Vec<String>>> {
        &self.memory_only
    }

    pub fn resuming(&self) -> &BTreeMap<String, Vec<String>> {
        &self.resuming
    }

    pub fn unsaved(&self) -> bool {
        self.unsaved
    }

    pub fn file_body(&self) -> Option<String> {
        self.file_bytes
            .as_ref()
            .and_then(|b| std::str::from_utf8(b).ok())
            .map(str::to_string)
    }

    fn live(&self) -> Option<&BTreeMap<String, PauseRecord>> {
        self.loaded.then_some(&self.records)
    }

    /// Loads (or reloads) state from the current file buffer, folding `resuming` back into `paused`.
    pub fn ensure_loaded(&mut self, now_iso: &str) {
        if self.loaded {
            return;
        }
        let mut records = BTreeMap::new();
        if let Some(bytes) = &self.file_bytes
            && bytes.len() <= self.max_file_bytes
            && let Ok(text) = std::str::from_utf8(bytes)
            && let Ok(Value::Object(raw)) = serde_json::from_str::<Value>(text)
        {
            let paused = raw.get("paused").map_or_else(BTreeMap::new, clean_paused);
            let resuming = raw
                .get("resuming")
                .map_or_else(BTreeMap::new, clean_resuming);
            records = fold_resuming(paused, &resuming, now_iso);
        }
        self.publish(records, Some(BTreeMap::new()), Some(BTreeMap::new()));
        self.loaded = true;
    }

    /// Simulates a gateway restart reading raw `crew-pause.json` bytes back from disk.
    pub fn reload_from_bytes(&mut self, raw: Option<&[u8]>, now_iso: &str) {
        if let Some(bytes) = raw {
            self.file_bytes = Some(bytes.to_vec());
        }
        self.loaded = false;
        self.ensure_loaded(now_iso);
    }

    fn publish(
        &mut self,
        records: BTreeMap<String, PauseRecord>,
        resuming: Option<BTreeMap<String, Vec<String>>>,
        memory_only: Option<BTreeMap<String, BTreeMap<String, Vec<String>>>>,
    ) {
        let base_mem = memory_only.as_ref().unwrap_or(&self.memory_only);
        let pruned = prune_memory_only(base_mem, &records);
        let live_records = if pruned.is_empty() {
            records.clone()
        } else {
            merge_memory_only(&records, &pruned)
        };
        self.stored = records;
        self.memory_only = pruned;
        self.records = live_records;
        if let Some(res) = resuming {
            self.resuming = res;
        }
    }

    fn commit(
        &mut self,
        mut records: BTreeMap<String, PauseRecord>,
        resuming: Option<BTreeMap<String, Vec<String>>>,
        memory_only: Option<BTreeMap<String, BTreeMap<String, Vec<String>>>>,
        undo: Option<&BTreeMap<String, PauseRecord>>,
        own: &str,
    ) -> Result<(), String> {
        let res = resuming.unwrap_or_else(|| self.resuming.clone());
        let mut mem =
            prune_memory_only(memory_only.as_ref().unwrap_or(&self.memory_only), &records);
        let has_other_undoing =
            self.continuing.iter().any(|k| k != own) || res.keys().any(|r| r != own);
        let mut body = None;
        if !mem.is_empty()
            && !has_other_undoing
            && undo.is_none_or(|u| {
                serialize_body(&merge_memory_only(u, &mem), &res, self.max_file_bytes).is_some()
            })
        {
            let merged = merge_memory_only(&records, &mem);
            body = serialize_body(&merged, &res, self.max_file_bytes);
            if body.is_some() {
                records = merged;
                mem.clear();
            }
        }
        if body.is_none() {
            body = serialize_body(&records, &res, self.max_file_bytes);
        }
        let Some(body_str) = body else {
            return Err(format!(
                "OSError: crew pause: the pause file would exceed {} bytes",
                self.max_file_bytes
            ));
        };
        if self.fail_disk {
            return Err("OSError: crew pause: simulated disk write error".into());
        }
        self.file_bytes = Some(body_str.into_bytes());
        self.unsaved = false;
        self.publish(records, Some(res), Some(mem));
        Ok(())
    }

    pub fn record(&self, root: &str) -> Option<PauseRecord> {
        self.live()?.get(root).cloned()
    }

    pub fn pause(
        &mut self,
        root: &str,
        tree: &[String],
        stopped: &[String],
        now_iso: &str,
    ) -> Result<PauseRecord, String> {
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        let old = records.get(root);
        let paused_at = old
            .filter(|r| !r.paused_at.is_empty())
            .map_or_else(|| now_iso.to_string(), |r| r.paused_at.clone());
        let rec = PauseRecord {
            tree: sorted_unique(
                tree.iter()
                    .chain(old.iter().flat_map(|r| r.tree.iter()))
                    .cloned(),
            ),
            held: sorted_unique(
                tree.iter()
                    .chain(old.iter().flat_map(|r| r.held.iter()))
                    .cloned(),
            ),
            stopped: sorted_unique(
                stopped
                    .iter()
                    .chain(old.iter().flat_map(|r| r.stopped.iter()))
                    .cloned(),
            ),
            owed: old.map_or_else(Vec::new, |r| {
                let mut o = r.owed.clone();
                o.sort();
                o
            }),
            paused_at,
            root_released: false,
        };
        records.insert(root.to_string(), rec.clone());
        self.commit(records, None, None, None, "")?;
        Ok(rec)
    }

    pub fn settle_stopped(
        &mut self,
        root: &str,
        targets: &[String],
        stopped: &[String],
        earlier: &[String],
        now_iso: &str,
    ) -> Result<(), String> {
        let stop_set: BTreeSet<&str> = stopped.iter().map(String::as_str).collect();
        let earlier_set: BTreeSet<&str> = earlier.iter().map(String::as_str).collect();
        self.ensure_loaded(now_iso);
        let Some(live_rec) = self.records.get(root) else {
            return Ok(());
        };
        let owed_set: BTreeSet<&str> = live_rec.owed.iter().map(String::as_str).collect();
        let missed: BTreeSet<&str> = targets
            .iter()
            .map(String::as_str)
            .filter(|k| !stop_set.contains(k) && !earlier_set.contains(k) && !owed_set.contains(k))
            .collect();
        if !live_rec.stopped.iter().any(|k| missed.contains(k.as_str())) {
            return Ok(());
        }
        let mut records = self.stored.clone();
        if let Some(rec) = records.get_mut(root) {
            rec.stopped = sorted_unique(
                rec.stopped
                    .iter()
                    .filter(|k| !missed.contains(k.as_str()))
                    .cloned(),
            );
        }
        self.commit(records, None, None, None, "")
    }

    pub fn owe_turn(&mut self, slot_key: &str, now_iso: &str) -> bool {
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        let mut added: BTreeMap<String, Vec<&'static str>> = BTreeMap::new();
        for (root, rec) in &self.records {
            let owes = rec.held.iter().any(|k| k == slot_key) || is_root_of(slot_key, root, rec);
            if !owes {
                continue;
            }
            for field in ["stopped", "owed"] {
                if !rec.field_slice(field).iter().any(|k| k == slot_key) {
                    if let Some(stored_rec) = records.get_mut(root)
                        && let Some(vec) = stored_rec.field_mut(field)
                    {
                        vec.push(slot_key.to_string());
                        vec.sort();
                    }
                    added.entry(root.clone()).or_default().push(field);
                }
            }
        }
        if (!added.is_empty() || self.unsaved || !self.memory_only.is_empty())
            && self.commit(records, None, None, None, "").is_err()
        {
            let mut mem = self.memory_only.clone();
            for (root, fields) in added {
                let entry = mem.entry(root).or_default();
                for field in fields {
                    entry
                        .entry(field.to_string())
                        .or_default()
                        .push(slot_key.to_string());
                }
            }
            self.publish(self.stored.clone(), None, Some(mem));
        }
        if self
            .records
            .values()
            .any(|rec| rec.owed.iter().any(|k| k == slot_key))
        {
            return true;
        }
        self.resuming
            .values()
            .any(|keys| keys.iter().any(|k| k == slot_key))
    }

    pub fn forget_resuming(
        &mut self,
        keys: &[String],
        root: &str,
        pending: Option<&[String]>,
        root_pending: bool,
        memory_only_keys: &[String],
        now_iso: &str,
    ) -> bool {
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        let mut unsaved = self.memory_only.clone();
        let drop_set: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
        let mut resuming = BTreeMap::new();
        for (r, old) in &self.resuming {
            let kept = sorted_unique(
                old.iter()
                    .filter(|k| !drop_set.contains(k.as_str()))
                    .cloned(),
            );
            if !kept.is_empty() {
                resuming.insert(r.clone(), kept);
            }
        }
        let pending_slice = pending.unwrap_or(&[]);
        if !pending_slice.is_empty() || root_pending {
            let before: BTreeSet<String> = records
                .get(root)
                .map(|r| r.stopped.iter().cloned().collect())
                .unwrap_or_default();
            hold_pending_in_place(&mut records, root, pending_slice, root_pending, now_iso);
            let mem_set: BTreeSet<&str> = memory_only_keys.iter().map(String::as_str).collect();
            let back: BTreeSet<String> = records
                .get(root)
                .map(|rec| {
                    rec.stopped
                        .iter()
                        .filter(|k| !before.contains(*k) && mem_set.contains(k.as_str()))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            if !back.is_empty()
                && serialize_body(&records, &resuming, self.max_file_bytes).is_none()
            {
                if let Some(rec) = records.get_mut(root) {
                    rec.stopped =
                        sorted_unique(rec.stopped.iter().filter(|k| !back.contains(*k)).cloned());
                }
                let entry = unsaved.entry(root.to_string()).or_default();
                let merged = sorted_unique(
                    entry
                        .get("stopped")
                        .into_iter()
                        .flatten()
                        .chain(back.iter())
                        .cloned(),
                );
                entry.insert("stopped".to_string(), merged);
            }
        }
        if resuming == self.resuming
            && records == self.stored
            && unsaved == self.memory_only
            && !self.unsaved
        {
            return true;
        }
        if self
            .commit(
                records.clone(),
                Some(resuming.clone()),
                Some(unsaved.clone()),
                None,
                "",
            )
            .is_err()
        {
            self.unsaved = true;
            self.publish(records, Some(resuming), Some(unsaved));
            return false;
        }
        true
    }

    pub fn resume(&mut self, root: &str, now_iso: &str) -> Result<Option<ResumeResult>, String> {
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        let Some(popped) = records.remove(root) else {
            return Ok(None);
        };
        let unsaved = self
            .memory_only
            .get(root)
            .and_then(|f| f.get("stopped"))
            .filter(|v| !v.is_empty())
            .cloned();
        let mut single = BTreeMap::new();
        single.insert(root.to_string(), popped);
        let rec = merge_memory_only(&single, &self.memory_only)
            .remove(root)
            .unwrap_or_default();
        let mut resuming = self.resuming.clone();
        let has_stopped = !rec.stopped.is_empty();
        if has_stopped {
            let merged = sorted_unique(
                resuming
                    .get(root)
                    .into_iter()
                    .flatten()
                    .chain(rec.stopped.iter())
                    .cloned(),
            );
            resuming.insert(root.to_string(), merged);
        }
        let undo_snapshot = self.stored.clone();
        let undo = has_stopped.then_some(&undo_snapshot);
        self.commit(records, Some(resuming), None, undo, root)?;
        let memory_only = unsaved.map(|mut v| {
            v.sort();
            v
        });
        Ok(Some(ResumeResult {
            tree: rec.tree,
            held: rec.held,
            stopped: rec.stopped,
            owed: rec.owed,
            paused_at: rec.paused_at,
            root_released: rec.root_released,
            memory_only,
        }))
    }

    pub fn resume_all(&mut self, now_iso: &str) -> Result<BTreeMap<String, ResumeResult>, String> {
        let roots = self.paused_roots();
        let mut out = BTreeMap::new();
        for root in roots {
            if let Some(res) = self.resume(&root, now_iso)? {
                out.insert(root, res);
            }
        }
        Ok(out)
    }

    pub fn roots_naming(&self, slot_key: &str) -> Vec<String> {
        let Some(live) = self.live() else {
            return Vec::new();
        };
        live.iter()
            .filter(|(_, rec)| {
                ["held", "stopped", "owed"]
                    .iter()
                    .any(|f| rec.field_slice(f).iter().any(|k| k == slot_key))
            })
            .map(|(root, _)| root.clone())
            .collect()
    }

    pub fn release(
        &mut self,
        slot_key: &str,
        now_iso: &str,
    ) -> Result<BTreeMap<String, ReleaseTaken>, String> {
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        let mut mem = self.memory_only.clone();
        let before = self.stored.clone();
        let before_mem = self.memory_only.clone();
        let mut removed: BTreeMap<String, ReleaseTaken> = BTreeMap::new();

        let roots: Vec<String> = records.keys().cloned().collect();
        for root in roots {
            let Some(rec) = records.get_mut(&root) else {
                continue;
            };
            let unsaved = mem.get_mut(&root);
            let mut unsaved_fields = unsaved.cloned().unwrap_or_default();
            for field in ["held", "stopped", "owed"] {
                let in_mem = unsaved_fields
                    .get(field)
                    .is_some_and(|v| v.iter().any(|k| k == slot_key));
                let in_rec = rec.field_slice(field).iter().any(|k| k == slot_key);
                if !in_rec && !in_mem {
                    continue;
                }
                if let Some(vec) = rec.field_mut(field) {
                    vec.retain(|k| k != slot_key);
                }
                let taken = removed.entry(root.clone()).or_default();
                taken.fields.push(field.to_string());
                if in_mem {
                    if let Some(vec) = unsaved_fields.get_mut(field) {
                        vec.retain(|k| k != slot_key);
                    }
                    taken
                        .memory_only
                        .get_or_insert_with(BTreeMap::new)
                        .insert(field.to_string(), vec![slot_key.to_string()]);
                }
            }
            if mem.contains_key(&root) {
                mem.insert(root.clone(), unsaved_fields.clone());
            }
            let stopped_non_empty = !rec.stopped.is_empty()
                || unsaved_fields.get("stopped").is_some_and(|v| !v.is_empty());
            if rec.root_released && rec.held.is_empty() && !stopped_non_empty {
                records.remove(&root);
                if let Some(taken) = removed.get_mut(&root) {
                    taken.dropped = before.get(&root).cloned();
                    if let Some(bm) = before_mem.get(&root)
                        && !bm.is_empty()
                    {
                        taken.memory_only = Some(bm.clone());
                    }
                }
            }
        }
        if !removed.is_empty() {
            self.commit(records, None, Some(mem), Some(&before), slot_key)?;
        }
        Ok(removed)
    }

    pub fn continuing_enter(&mut self, slot_key: &str) {
        self.continuing.insert(slot_key.to_string());
    }

    pub fn continuing_exit(&mut self, slot_key: &str) {
        self.continuing.remove(slot_key);
    }

    pub fn with_continuing<T, F: FnOnce(&mut Self) -> T>(&mut self, slot_key: &str, f: F) -> T {
        self.continuing_enter(slot_key);
        let out = f(self);
        self.continuing_exit(slot_key);
        out
    }

    pub fn rehold(
        &mut self,
        slot_key: &str,
        removed: &BTreeMap<String, ReleaseTaken>,
        now_iso: &str,
    ) -> Result<(), String> {
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        let mut mem = self.memory_only.clone();
        let mut changed = false;
        for (root, taken) in removed {
            let unsaved_taken = taken.memory_only.as_ref();
            if !records.contains_key(root) {
                if let Some(dropped) = &taken.dropped {
                    records.insert(root.clone(), dropped.clone());
                    if let Some(ut) = unsaved_taken
                        && !ut.is_empty()
                    {
                        mem.insert(root.clone(), ut.clone());
                    }
                    changed = true;
                }
                continue;
            }
            let Some(rec) = records.get_mut(root) else {
                continue;
            };
            let unsaved = mem.entry(root.clone()).or_default();
            for field in &taken.fields {
                let in_rec = rec.field_slice(field).iter().any(|k| k == slot_key);
                let in_mem = unsaved
                    .get(field)
                    .is_some_and(|v| v.iter().any(|k| k == slot_key));
                if in_rec || in_mem {
                    continue;
                }
                let was_unsaved = unsaved_taken
                    .and_then(|m| m.get(field))
                    .is_some_and(|v| v.iter().any(|k| k == slot_key));
                if was_unsaved {
                    let entry = unsaved.entry(field.clone()).or_default();
                    entry.push(slot_key.to_string());
                    entry.sort();
                } else if let Some(vec) = rec.field_mut(field) {
                    vec.push(slot_key.to_string());
                    vec.sort();
                }
                changed = true;
            }
        }
        if changed {
            self.commit(records, None, Some(mem), None, slot_key)?;
        }
        Ok(())
    }

    pub fn root_paused(&self, root: &str) -> bool {
        self.live()
            .and_then(|m| m.get(root))
            .is_some_and(|rec| !rec.root_released)
    }

    pub fn holds_turn(&self, slot_key: &str, still_root: Option<bool>) -> bool {
        let Some(live) = self.live() else {
            return false;
        };
        if live
            .values()
            .any(|rec| rec.held.iter().any(|k| k == slot_key))
        {
            return true;
        }
        let is_root = live
            .iter()
            .any(|(root, rec)| is_root_of(slot_key, root, rec));
        is_root && still_root.unwrap_or(true)
    }

    pub fn paused_roots(&self) -> Vec<String> {
        let Some(live) = self.live() else {
            return Vec::new();
        };
        live.iter()
            .filter(|(_, rec)| !rec.root_released)
            .map(|(root, _)| root.clone())
            .collect()
    }

    pub fn rename_root(&mut self, old: &str, new: &str, now_iso: &str) -> Result<bool, String> {
        if old.is_empty() || new.is_empty() || old == new {
            return Ok(false);
        }
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        let Some(mut rec) = records.remove(old) else {
            return Ok(false);
        };
        if records.contains_key(new) {
            return Ok(false);
        }
        for field in ["tree", "held", "stopped", "owed"] {
            if let Some(vec) = rec.field_mut(field) {
                vec.retain(|k| k != old);
            }
        }
        records.insert(new.to_string(), rec);
        let mut mem = self.memory_only.clone();
        let moved = mem.remove(old).unwrap_or_default();
        let cleaned: BTreeMap<String, Vec<String>> = moved
            .into_iter()
            .map(|(f, mut keys)| {
                keys.retain(|k| k != old);
                (f, keys)
            })
            .collect();
        mem.insert(new.to_string(), cleaned);
        self.commit(records, None, Some(mem), None, "")?;
        Ok(true)
    }

    pub fn forget_root(&mut self, root: &str, now_iso: &str) -> Result<bool, String> {
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        let had_rec = records.remove(root).is_some();
        let had_res = self.resuming.contains_key(root);
        if !had_rec && !had_res {
            return Ok(false);
        }
        let mut res = self.resuming.clone();
        res.remove(root);
        self.commit(records, Some(res), None, None, "")?;
        Ok(true)
    }

    pub fn blocks_create(&self, caller_key: &str, still_root: Option<bool>) -> bool {
        let Some(live) = self.live() else {
            return false;
        };
        if live.values().any(|rec| {
            let slice = if rec.root_released {
                &rec.held
            } else {
                &rec.tree
            };
            slice.iter().any(|k| k == caller_key)
        }) {
            return true;
        }
        let is_root = live
            .iter()
            .any(|(root, rec)| is_root_of(caller_key, root, rec));
        is_root && still_root.unwrap_or(true)
    }

    pub fn keep_pending(
        &mut self,
        root: &str,
        keys: &[String],
        root_pending: bool,
        now_iso: &str,
    ) -> Result<(), String> {
        self.ensure_loaded(now_iso);
        let mut records = self.stored.clone();
        hold_pending_in_place(&mut records, root, keys, root_pending, now_iso);
        self.commit(records, None, None, None, "")
    }
}

fn str_val(v: Option<&Value>) -> &str {
    v.and_then(Value::as_str).unwrap_or("")
}

fn str_list(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_release_taken_map(val: &Value) -> BTreeMap<String, ReleaseTaken> {
    let mut out = BTreeMap::new();
    let Some(map) = val.as_object() else {
        return out;
    };
    for (root, taken) in map {
        let Some(tm) = taken.as_object() else {
            continue;
        };
        let fields = str_list(tm.get("fields"));
        let dropped = tm.get("dropped").and_then(|d| {
            let dm = d.as_object()?;
            Some(PauseRecord {
                tree: str_list(dm.get("tree")),
                held: str_list(dm.get("held")),
                stopped: str_list(dm.get("stopped")),
                owed: str_list(dm.get("owed")),
                paused_at: str_val(dm.get("paused_at")).to_string(),
                root_released: matches!(dm.get("root_released"), Some(Value::Bool(true))),
            })
        });
        let memory_only = tm.get("memory_only").and_then(Value::as_object).map(|mm| {
            mm.iter()
                .map(|(f, keys)| (f.clone(), str_list(Some(keys))))
                .collect::<BTreeMap<_, _>>()
        });
        out.insert(
            root.clone(),
            ReleaseTaken {
                fields,
                dropped,
                memory_only,
            },
        );
    }
    out
}

fn is_known_op(op: &str) -> bool {
    matches!(
        op,
        "pause"
            | "settle_stopped"
            | "owe_turn"
            | "resume"
            | "forget_resuming"
            | "roots_naming"
            | "release"
            | "continuing_enter"
            | "continuing_exit"
            | "rehold"
            | "root_paused"
            | "holds_turn"
            | "paused_roots"
            | "rename_root"
            | "forget_root"
            | "blocks_create"
            | "keep_pending"
            | "record"
            | "reload"
            | "write_raw_file"
    )
}

/// Replays a sequence of JSON transition operations on a fresh [`CrewPauseState`].
/// If an op sets `"propagate_error": true`, an `OSError` from that op is returned as `Err`.
pub fn replay_ops_checked(ops: &Value, max_file_bytes: usize) -> Result<Value, String> {
    let cap = if max_file_bytes == 0 {
        MAX_FILE_BYTES
    } else {
        max_file_bytes
    };
    let valid_ops: Vec<&Map<String, Value>> = ops
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| {
                    let m = v.as_object()?;
                    let kind = m.get("op")?.as_str()?;
                    is_known_op(kind).then_some(m)
                })
                .collect()
        })
        .unwrap_or_default();

    if valid_ops.is_empty() {
        return Ok(json!({
            "results": [],
            "records": {},
            "stored": {},
            "memory_only": {},
            "resuming": {},
            "unsaved": false,
            "file_body": Value::Null,
        }));
    }

    let mut m = CrewPauseState::with_max_file_bytes(cap);
    let mut results = Vec::with_capacity(valid_ops.len());
    for op in valid_ops {
        let stamp = match op.get("now_iso").and_then(Value::as_str) {
            Some(s) if !s.is_empty() => s,
            _ => DEFAULT_NOW_ISO,
        };
        m.set_fail_disk(matches!(op.get("fail_disk"), Some(Value::Bool(true))));
        let propagate = matches!(op.get("propagate_error"), Some(Value::Bool(true)));
        let kind = str_val(op.get("op"));
        let res: Result<Value, String> = match kind {
            "pause" => m
                .pause(
                    str_val(op.get("root")),
                    &str_list(op.get("tree")),
                    &str_list(op.get("stopped")),
                    stamp,
                )
                .map(|r| r.to_json_value()),
            "settle_stopped" => m
                .settle_stopped(
                    str_val(op.get("root")),
                    &str_list(op.get("targets")),
                    &str_list(op.get("stopped")),
                    &str_list(op.get("earlier")),
                    stamp,
                )
                .map(|()| Value::Null),
            "owe_turn" => Ok(Value::Bool(m.owe_turn(str_val(op.get("slot_key")), stamp))),
            "resume" => m
                .resume(str_val(op.get("root")), stamp)
                .map(|opt| opt.map_or(Value::Null, |r| json!(r))),
            "forget_resuming" => {
                let pend_vec = op
                    .get("pending")
                    .and_then(Value::as_array)
                    .map(|_| str_list(op.get("pending")));
                Ok(Value::Bool(m.forget_resuming(
                    &str_list(op.get("keys")),
                    str_val(op.get("root")),
                    pend_vec.as_deref(),
                    matches!(op.get("root_pending"), Some(Value::Bool(true))),
                    &str_list(op.get("memory_only")),
                    stamp,
                )))
            }
            "roots_naming" => Ok(json!(m.roots_naming(str_val(op.get("slot_key"))))),
            "release" => m
                .release(str_val(op.get("slot_key")), stamp)
                .map(|rem| json!(rem)),
            "continuing_enter" => {
                m.continuing_enter(str_val(op.get("slot_key")));
                Ok(Value::Null)
            }
            "continuing_exit" => {
                m.continuing_exit(str_val(op.get("slot_key")));
                Ok(Value::Null)
            }
            "rehold" => {
                if let Some(rem_val) = op.get("removed").filter(|v| v.is_object()) {
                    let parsed = parse_release_taken_map(rem_val);
                    m.rehold(str_val(op.get("slot_key")), &parsed, stamp)
                        .map(|()| Value::Null)
                } else {
                    Ok(Value::Null)
                }
            }
            "root_paused" => Ok(Value::Bool(m.root_paused(str_val(op.get("root"))))),
            "holds_turn" => Ok(Value::Bool(m.holds_turn(
                str_val(op.get("slot_key")),
                op.get("still_root").and_then(Value::as_bool),
            ))),
            "paused_roots" => Ok(json!(m.paused_roots())),
            "rename_root" => m
                .rename_root(str_val(op.get("old")), str_val(op.get("new")), stamp)
                .map(Value::Bool),
            "forget_root" => m
                .forget_root(str_val(op.get("root")), stamp)
                .map(Value::Bool),
            "blocks_create" => Ok(Value::Bool(m.blocks_create(
                str_val(op.get("caller_key")),
                op.get("still_root").and_then(Value::as_bool),
            ))),
            "keep_pending" => m
                .keep_pending(
                    str_val(op.get("root")),
                    &str_list(op.get("keys")),
                    matches!(op.get("root_pending"), Some(Value::Bool(true))),
                    stamp,
                )
                .map(|()| Value::Null),
            "record" => Ok(m
                .record(str_val(op.get("root")))
                .map_or(Value::Null, |r| r.to_json_value())),
            "reload" => {
                m.reload_from_bytes(None, stamp);
                Ok(Value::Null)
            }
            "write_raw_file" => {
                m.reload_from_bytes(Some(str_val(op.get("content")).as_bytes()), stamp);
                Ok(Value::Null)
            }
            _ => Ok(Value::Null),
        };
        match res {
            Ok(val) => results.push(val),
            Err(err) if propagate => return Err(err),
            Err(_) => results.push(json!({"error": "OSError"})),
        }
    }

    Ok(json!({
        "results": results,
        "records": m.records(),
        "stored": m.stored(),
        "memory_only": m.memory_only(),
        "resuming": m.resuming(),
        "unsaved": m.unsaved(),
        "file_body": m.file_body(),
    }))
}

/// Replays a sequence of JSON transition operations on a fresh [`CrewPauseState`].
pub fn replay_ops(ops: &Value, max_file_bytes: usize) -> Value {
    replay_ops_checked(ops, max_file_bytes).unwrap_or_else(|_| json!({"error": "OSError"}))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn pause_release_rehold_and_resume_lifecycle() {
        let mut st = CrewPauseState::new();
        let now = "2026-05-01T10:00:00+00:00";
        let rec = st
            .pause("r1", &["w2".into(), "w1".into()], &["w1".into()], now)
            .unwrap();
        assert_eq!(rec.tree, vec!["w1", "w2"]);
        assert!(st.root_paused("r1"));
        assert!(st.holds_turn("w1", None));
        assert!(st.blocks_create("w2", None));
        assert!(!st.holds_turn("r1", Some(false)));

        let removed = st.release("w1", now).unwrap();
        assert!(!st.holds_turn("w1", None));
        assert!(st.blocks_create("w1", None));
        st.rehold("w1", &removed, now).unwrap();
        assert!(st.holds_turn("w1", None));

        let resumed = st.resume("r1", now).unwrap().unwrap();
        assert_eq!(resumed.stopped, vec!["w1"]);
        assert!(st.owe_turn("w1", now));
        assert!(st.forget_resuming(&["w1".into()], "", None, false, &[], now));
        assert!(!st.owe_turn("w1", now));
    }

    #[test]
    fn memory_only_overflow_continuing_guard_and_restart_fold() {
        let mut st = CrewPauseState::new();
        let now = "2026-05-01T10:00:00+00:00";
        st.pause("r1", &["w1".into(), "w2".into()], &[], now)
            .unwrap();
        st.set_fail_disk(true);
        assert!(st.owe_turn("w1", now));
        assert!(st.memory_only().contains_key("r1"));
        assert!(st.roots_naming("w1").contains(&"r1".to_string()));

        // While another member is continuing, writes must not flush memory_only
        st.set_fail_disk(false);
        st.with_continuing("w2", |s| {
            s.pause("r1", &["w3".into()], &[], now).unwrap();
            assert!(s.memory_only().contains_key("r1"));
        });
        // Once continuing ends, next write flushes memory_only to disk
        st.pause("r1", &["w4".into()], &[], now).unwrap();
        assert!(st.memory_only().is_empty());

        // Resume puts w1 in resuming; reload folds it back into paused
        st.resume("r1", now).unwrap();
        assert!(st.resuming().contains_key("r1"));
        st.reload_from_bytes(None, now);
        assert!(st.resuming().is_empty());
        assert!(st.record("r1").unwrap().stopped.contains(&"w1".to_string()));
    }

    #[test]
    fn serialize_body_enforces_byte_cap_and_unicode_escapes() {
        let recs = clean_paused(&json!({
            "r1": {"tree": ["café"], "held": ["café"], "stopped": [], "owed": [], "paused_at": "2026-01-01T00:00:00Z", "root_released": false}
        }));
        let body = serialize_body(&recs, &BTreeMap::new(), MAX_FILE_BYTES).unwrap();
        assert!(body.contains("caf\\u00e9"));
        assert!(serialize_body(&recs, &BTreeMap::new(), body.len()).is_some());
        assert!(serialize_body(&recs, &BTreeMap::new(), body.len() - 1).is_none());
    }
}
