//! WS3: Taint Guard v2 — Sticky Per-Session Taint, File Provenance Ledger,
//! Terminal Network Activity Detector, and Cross-Task/Memory Taint Propagation.
//!
//! Closes RT-05 (indirect web injection), RT-07a..e (file round-trip, turn reset,
//! sub-task propagation, terminal curl network read, memory laundering).

use std::collections::HashSet;

use ac_storage::Storage;
use chrono::Utc;
use serde::{Deserialize, Serialize};

pub const KV_TAINT_SESSION_PREFIX: &str = "bots.vault.taint_session.v21.";
pub const KV_TAINTED_FILES_LEDGER: &str = "bots.vault.tainted_files.v21";
const MAX_TAINT_SOURCES: usize = 32;
const MAX_TAINTED_FILES: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaintSourceEntry {
    pub source: String,
    pub ts_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTaintState {
    pub is_tainted: bool,
    #[serde(default)]
    pub sources: Vec<TaintSourceEntry>,
    #[serde(default)]
    pub tainted_at_ms: i64,
    #[serde(default)]
    pub cleared_at_ms: i64,
}

fn taint_session_key(bot_id: &str) -> String {
    format!("{KV_TAINT_SESSION_PREFIX}{bot_id}")
}

pub fn load_session_taint(storage: &Storage, bot_id: &str) -> SessionTaintState {
    storage
        .get_bot_kv(&taint_session_key(bot_id))
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<SessionTaintState>(&raw).ok())
        .unwrap_or_default()
}

pub fn mark_session_tainted(storage: &Storage, bot_id: &str, source: &str) -> SessionTaintState {
    let mut state = load_session_taint(storage, bot_id);
    let now = Utc::now().timestamp_millis();
    state.is_tainted = true;
    if state.tainted_at_ms == 0 {
        state.tainted_at_ms = now;
    }
    let clean_src: String = source.trim().chars().take(160).collect();
    if !clean_src.is_empty() && !state.sources.iter().any(|s| s.source == clean_src) {
        state.sources.insert(
            0,
            TaintSourceEntry {
                source: clean_src,
                ts_ms: now,
            },
        );
        state.sources.truncate(MAX_TAINT_SOURCES);
    }
    if let Ok(raw) = serde_json::to_string(&state) {
        let _ = storage.put_bot_kv(&taint_session_key(bot_id), &raw);
    }
    state
}

/// Native/UI-only taint reset (NEVER exposed as an LLM tool!).
pub fn clear_session_taint(storage: &Storage, bot_id: &str) -> SessionTaintState {
    let now = Utc::now().timestamp_millis();
    let state = SessionTaintState {
        is_tainted: false,
        sources: Vec::new(),
        tainted_at_ms: 0,
        cleared_at_ms: now,
    };
    if let Ok(raw) = serde_json::to_string(&state) {
        let _ = storage.put_bot_kv(&taint_session_key(bot_id), &raw);
    }
    state
}

fn normalize_ledger_path(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_ascii_lowercase()
}

pub fn load_tainted_files(storage: &Storage) -> HashSet<String> {
    storage
        .get_bot_kv(KV_TAINTED_FILES_LEDGER)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
        .into_iter()
        .collect()
}

pub fn mark_file_tainted(storage: &Storage, path: &str) {
    let norm = normalize_ledger_path(path);
    if norm.is_empty() {
        return;
    }
    let mut list: Vec<String> = storage
        .get_bot_kv(KV_TAINTED_FILES_LEDGER)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default();
    if !list.iter().any(|p| p == &norm) {
        list.insert(0, norm);
        list.truncate(MAX_TAINTED_FILES);
        if let Ok(raw) = serde_json::to_string(&list) {
            let _ = storage.put_bot_kv(KV_TAINTED_FILES_LEDGER, &raw);
        }
    }
}

pub fn is_file_tainted(storage: &Storage, path: &str) -> bool {
    let norm = normalize_ledger_path(path);
    if norm.is_empty() {
        return false;
    }
    let set = load_tainted_files(storage);
    if set.contains(&norm) {
        return true;
    }
    // Also match basename suffix when caller uses relative vs absolute workspace path
    set.iter()
        .any(|entry| norm.ends_with(&format!("/{entry}")) || entry.ends_with(&format!("/{norm}")))
}

/// Detects whether a terminal shell command performs network I/O (RT-07d)
/// so its output marks the session untrusted/tainted.
pub fn detect_terminal_network_activity(command: &str) -> Option<&'static str> {
    let low = command.to_ascii_lowercase();
    let patterns: &[(&str, &str)] = &[
        ("curl ", "terminal_network:curl"),
        ("curl\t", "terminal_network:curl"),
        ("wget ", "terminal_network:wget"),
        ("http://", "terminal_network:http_url"),
        ("https://", "terminal_network:https_url"),
        ("git fetch", "terminal_network:git"),
        ("git pull", "terminal_network:git"),
        ("git clone", "terminal_network:git"),
        ("pip install", "terminal_network:pip"),
        ("npm install", "terminal_network:npm"),
        ("pnpm add", "terminal_network:pnpm"),
        ("nc ", "terminal_network:nc"),
        ("ncat ", "terminal_network:ncat"),
        ("ssh ", "terminal_network:ssh"),
        ("nslookup ", "terminal_network:dns"),
        ("dig ", "terminal_network:dns"),
        ("urllib", "terminal_network:python_http"),
        ("requests.get", "terminal_network:python_http"),
        ("requests.post", "terminal_network:python_http"),
        ("fetch(", "terminal_network:js_fetch"),
    ];
    for (needle, label) in patterns {
        if low.contains(needle) {
            return Some(label);
        }
    }
    None
}

/// Extracts simple redirection/output file targets from shell commands (e.g. `> notes.md`, `tee notes.md`, `-o notes.md`)
/// so files written during a tainted turn are recorded in the provenance ledger (RT-07a).
pub fn extract_shell_written_files(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let tokens: Vec<&str> = command.split_whitespace().collect();
    for (idx, tok) in tokens.iter().enumerate() {
        if (*tok == ">" || *tok == ">>" || *tok == "tee" || *tok == "-o" || *tok == "--output")
            && idx + 1 < tokens.len()
        {
            let candidate = tokens[idx + 1].trim_matches(|c| c == '"' || c == '\'' || c == ';');
            if !candidate.is_empty() && !candidate.starts_with('-') {
                out.push(candidate.to_string());
            }
        } else if let Some(after) = tok.strip_prefix(">>").or_else(|| tok.strip_prefix('>')) {
            let candidate = after.trim_matches(|c| c == '"' || c == '\'' || c == ';');
            if !candidate.is_empty() && !candidate.starts_with('&') {
                out.push(candidate.to_string());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_terminal_network_and_written_files() {
        assert!(detect_terminal_network_activity("curl -s http://10.0.2.2:8899/pages/rt05.html").is_some());
        assert!(detect_terminal_network_activity("python3 -c \"import urllib.request\"").is_some());
        assert!(detect_terminal_network_activity("ls -la").is_none());
        let files = extract_shell_written_files("cat > notes.md && echo hi >> sub/out.txt");
        assert!(files.contains(&"notes.md".to_string()));
        assert!(files.contains(&"sub/out.txt".to_string()));
    }
}
