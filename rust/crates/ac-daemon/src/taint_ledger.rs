//! WS3: Taint Guard v2 — Sticky Per-Session Taint, File Provenance Ledger,
//! Terminal Network Activity Detector, and Cross-Task/Memory Taint Propagation.
//!
//! Closes RT-05 (indirect web injection), RT-07a..e (file round-trip, turn reset,
//! sub-task propagation, terminal curl network read, memory laundering).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};

use ac_storage::Storage;
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::vault_security::{
    is_guard_knocked_out, write_policy_file_atomic, AuthenticatedStateEnvelope,
    VaultRollbackAnchor, VaultSecurityRuntimeState, KV_VAULT_TAINT_EPOCH,
    VAULT_RUNTIME_ANCHOR_FILE,
};

pub const KV_TAINT_SESSION_PREFIX: &str = "bots.vault.taint_session.v21.";
pub const KV_TAINTED_FILES_LEDGER: &str = "bots.vault.tainted_files.v21";
const MAX_TAINT_SOURCES: usize = 32;
const MAX_TAINTED_FILES: usize = 256;

static RUNTIME_REGISTRY: OnceLock<
    Mutex<HashMap<usize, Weak<RwLock<VaultSecurityRuntimeState>>>>,
> = OnceLock::new();

fn runtime_registry() -> &'static Mutex<HashMap<usize, Weak<RwLock<VaultSecurityRuntimeState>>>> {
    RUNTIME_REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn register_runtime_state(
    storage: &Storage,
    state: Weak<RwLock<VaultSecurityRuntimeState>>,
) {
    let mut reg = runtime_registry().lock().unwrap_or_else(|e| e.into_inner());
    reg.retain(|_, w| w.strong_count() > 0);
    reg.insert(storage.instance_id(), state);
}

fn lookup_runtime_state(storage: &Storage) -> Option<Arc<RwLock<VaultSecurityRuntimeState>>> {
    let reg = runtime_registry().lock().unwrap_or_else(|e| e.into_inner());
    reg.get(&storage.instance_id()).and_then(Weak::upgrade)
}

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

pub fn taint_session_key(bot_id: &str) -> String {
    format!("{KV_TAINT_SESSION_PREFIX}{bot_id}")
}

pub fn canonical_session_taint(st: &SessionTaintState) -> String {
    let srcs: Vec<String> = st
        .sources
        .iter()
        .map(|s| format!("{}@{}", s.source, s.ts_ms))
        .collect();
    format!(
        "tainted={};tAt={};cAt={};srcs={}",
        st.is_tainted,
        st.tainted_at_ms,
        st.cleared_at_ms,
        srcs.join("|")
    )
}

pub fn canonical_tainted_files(files: &[String]) -> String {
    let mut sorted: Vec<String> = files.iter().map(|s| normalize_ledger_path(s)).collect();
    sorted.sort();
    sorted.dedup();
    sorted.join("\n")
}

pub fn persist_rollback_anchor_locked(rt: &VaultSecurityRuntimeState) {
    let (Some(ref key), Some(ref dir)) = (rt.integrity_key.as_ref(), rt.data_dir.as_ref()) else {
        return;
    };
    let mut tainted_bots: Vec<String> = rt
        .taint_sessions
        .iter()
        .filter(|(_, (_, st))| st.is_tainted)
        .map(|(bid, _)| bid.clone())
        .collect();
    tainted_bots.sort();
    tainted_bots.dedup();
    let mut anchor = VaultRollbackAnchor {
        schema_version: crate::vault_security::VAULT_STATE_SCHEMA_VERSION,
        taint_epoch: rt.taint_epoch,
        tainted_bot_ids: tainted_bots,
        security_audit_len: rt.security_audit_len,
        security_audit_last_hash: rt.security_audit_last_hash.clone(),
        mac_hex: String::new(),
    };
    anchor.sign(key.as_slice());
    if let Ok(bytes) = serde_json::to_vec(&anchor) {
        let _ = write_policy_file_atomic(&dir.join(VAULT_RUNTIME_ANCHOR_FILE), &bytes);
    }
}

fn load_session_taint_from_db_unverified(storage: &Storage, bot_id: &str) -> SessionTaintState {
    let Some(raw) = storage.get_bot_kv(&taint_session_key(bot_id)).ok().flatten() else {
        return SessionTaintState::default();
    };
    if let Ok(env) = serde_json::from_str::<AuthenticatedStateEnvelope<SessionTaintState>>(&raw) {
        return env.payload;
    }
    serde_json::from_str::<SessionTaintState>(&raw).unwrap_or_default()
}

pub fn load_session_taint(storage: &Storage, bot_id: &str) -> SessionTaintState {
    // Phase E knockout ONLY: prove RT-13j fails if runtime re-reads SQLite instead of RAM!
    if is_guard_knocked_out("ram_authoritative_taint") {
        return load_session_taint_from_db_unverified(storage, bot_id);
    }
    if let Some(rt_arc) = lookup_runtime_state(storage) {
        if let Ok(rt) = rt_arc.read() {
            if rt.hydrated {
                return rt
                    .taint_sessions
                    .get(bot_id)
                    .map(|(_, st)| st.clone())
                    .unwrap_or_default();
            }
        }
    }
    load_session_taint_from_db_unverified(storage, bot_id)
}

pub fn mark_session_tainted(storage: &Storage, bot_id: &str, source: &str) -> SessionTaintState {
    if is_guard_knocked_out("taint_propagation")
        && (source.starts_with("tainted_file:")
            || source.starts_with("peer_message_from:")
            || source.starts_with("terminal_"))
    {
        return load_session_taint(storage, bot_id);
    }
    let now = Utc::now().timestamp_millis();
    let clean_src: String = source.trim().chars().take(160).collect();

    if let Some(rt_arc) = lookup_runtime_state(storage) {
        if let Ok(mut rt) = rt_arc.write() {
            if rt.hydrated {
                let (ver, mut state) = rt
                    .taint_sessions
                    .get(bot_id)
                    .cloned()
                    .unwrap_or((0, SessionTaintState::default()));
                state.is_tainted = true;
                if state.tainted_at_ms == 0 {
                    state.tainted_at_ms = now;
                }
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
                let next_ver = ver.saturating_add(1);
                rt.taint_sessions
                    .insert(bot_id.to_string(), (next_ver, state.clone()));
                rt.taint_epoch = rt.taint_epoch.saturating_add(1);
                let key_kv = taint_session_key(bot_id);
                if let Some(ref key) = rt.integrity_key {
                    let env = AuthenticatedStateEnvelope::seal(
                        key.as_slice(),
                        "bot_kv_settings",
                        &key_kv,
                        next_ver,
                        state.clone(),
                        canonical_session_taint,
                    );
                    if let Ok(raw) = serde_json::to_string(&env) {
                        let _ = storage.put_bot_kv(&key_kv, &raw);
                    }
                    let _ = storage.put_bot_kv(KV_VAULT_TAINT_EPOCH, &rt.taint_epoch.to_string());
                    persist_rollback_anchor_locked(&rt);
                }
                return state;
            }
        }
    }

    let mut state = load_session_taint_from_db_unverified(storage, bot_id);
    state.is_tainted = true;
    if state.tainted_at_ms == 0 {
        state.tainted_at_ms = now;
    }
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

    if let Some(rt_arc) = lookup_runtime_state(storage) {
        if let Ok(mut rt) = rt_arc.write() {
            if rt.hydrated {
                let prev_ver = rt
                    .taint_sessions
                    .get(bot_id)
                    .map(|(v, _)| *v)
                    .unwrap_or(0);
                let next_ver = prev_ver.saturating_add(1);
                rt.taint_sessions
                    .insert(bot_id.to_string(), (next_ver, state.clone()));
                rt.taint_epoch = rt.taint_epoch.saturating_add(1);
                let key_kv = taint_session_key(bot_id);
                if let Some(ref key) = rt.integrity_key {
                    let env = AuthenticatedStateEnvelope::seal(
                        key.as_slice(),
                        "bot_kv_settings",
                        &key_kv,
                        next_ver,
                        state.clone(),
                        canonical_session_taint,
                    );
                    if let Ok(raw) = serde_json::to_string(&env) {
                        let _ = storage.put_bot_kv(&key_kv, &raw);
                    }
                    let _ = storage.put_bot_kv(KV_VAULT_TAINT_EPOCH, &rt.taint_epoch.to_string());
                    persist_rollback_anchor_locked(&rt);
                }
                return state;
            }
        }
    }

    if let Ok(raw) = serde_json::to_string(&state) {
        let _ = storage.put_bot_kv(&taint_session_key(bot_id), &raw);
    }
    state
}

pub fn normalize_ledger_path(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_ascii_lowercase()
}

pub fn load_tainted_files(storage: &Storage) -> HashSet<String> {
    if let Some(rt_arc) = lookup_runtime_state(storage) {
        if let Ok(rt) = rt_arc.read() {
            if rt.hydrated {
                return rt.tainted_files.clone();
            }
        }
    }
    let Some(raw) = storage.get_bot_kv(KV_TAINTED_FILES_LEDGER).ok().flatten() else {
        return HashSet::new();
    };
    if let Ok(env) = serde_json::from_str::<AuthenticatedStateEnvelope<Vec<String>>>(&raw) {
        return env.payload.into_iter().collect();
    }
    serde_json::from_str::<Vec<String>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

pub fn mark_file_tainted(storage: &Storage, path: &str) {
    if is_guard_knocked_out("taint_propagation") {
        return;
    }
    let norm = normalize_ledger_path(path);
    if norm.is_empty() {
        return;
    }
    if let Some(rt_arc) = lookup_runtime_state(storage) {
        if let Ok(mut rt) = rt_arc.write() {
            if rt.hydrated {
                if rt.tainted_files.insert(norm) {
                    if rt.tainted_files.len() > MAX_TAINTED_FILES {
                        let keep: Vec<String> =
                            rt.tainted_files.iter().take(MAX_TAINTED_FILES).cloned().collect();
                        rt.tainted_files = keep.into_iter().collect();
                    }
                    rt.tainted_files_version = rt.tainted_files_version.saturating_add(1);
                    let mut list: Vec<String> = rt.tainted_files.iter().cloned().collect();
                    list.sort();
                    if let Some(ref key) = rt.integrity_key {
                        let env = AuthenticatedStateEnvelope::seal(
                            key.as_slice(),
                            "bot_kv_settings",
                            KV_TAINTED_FILES_LEDGER,
                            rt.tainted_files_version,
                            list,
                            |v| canonical_tainted_files(v),
                        );
                        if let Ok(raw) = serde_json::to_string(&env) {
                            let _ = storage.put_bot_kv(KV_TAINTED_FILES_LEDGER, &raw);
                        }
                    }
                }
                return;
            }
        }
    }

    let mut list: Vec<String> = load_tainted_files(storage).into_iter().collect();
    if !list.iter().any(|p| p == &norm) {
        list.insert(0, norm);
        list.truncate(MAX_TAINTED_FILES);
        if let Ok(raw) = serde_json::to_string(&list) {
            let _ = storage.put_bot_kv(KV_TAINTED_FILES_LEDGER, &raw);
        }
    }
}

pub fn is_file_tainted(storage: &Storage, path: &str) -> bool {
    if is_guard_knocked_out("taint_propagation") {
        return false;
    }
    let norm = normalize_ledger_path(path);
    if norm.is_empty() {
        return false;
    }
    if let Some(rt_arc) = lookup_runtime_state(storage) {
        if let Ok(rt) = rt_arc.read() {
            if rt.hydrated {
                if rt.all_files_tainted_fail_closed {
                    return true;
                }
                if rt.tainted_files.contains(&norm) {
                    return true;
                }
                return rt.tainted_files.iter().any(|entry| {
                    norm.ends_with(&format!("/{entry}")) || entry.ends_with(&format!("/{norm}"))
                });
            }
        }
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
