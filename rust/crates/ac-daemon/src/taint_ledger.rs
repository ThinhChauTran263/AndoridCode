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

pub fn mark_file_clean_this_boot(storage: &Storage, path: &str) {
    let norm = normalize_ledger_path(path);
    if norm.is_empty() {
        return;
    }
    if let Some(rt_arc) = lookup_runtime_state(storage) {
        if let Ok(mut rt) = rt_arc.write() {
            if rt.hydrated {
                rt.tainted_files.remove(&norm);
                rt.clean_files_this_boot.insert(norm);
            }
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
                if rt.tainted_files.contains(&norm) {
                    return true;
                }
                if rt.tainted_files.iter().any(|entry| {
                    norm.ends_with(&format!("/{entry}")) || entry.ends_with(&format!("/{norm}"))
                }) {
                    return true;
                }
                // FX-G1 (RT-13s): Across restarts, persisted file cleanliness is NOT trusted;
                // files are treated as tainted unless freshly created/re-marked clean in a clean
                // session during this boot.
                if rt.all_files_tainted_fail_closed {
                    return !rt.clean_files_this_boot.contains(&norm);
                }
                return false;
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

/// Legacy V21 blocklist retained strictly behind `--features knockout` + `AC_KNOCKOUT=terminal_taint_allowlist`
/// so Phase E knockout proves `RT-07f` catches reversion to a permissive command-name blocklist.
#[cfg(feature = "knockout")]
fn legacy_v21_terminal_blocklist(command: &str) -> Option<&'static str> {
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

/// Splits a simple single-command line into tokens respecting matching single/double quotes.
/// Returns `None` on unbalanced quotes or shell escape tricks (fail-closed -> untrusted).
fn split_simple_shell_tokens(command: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            '\\' if !in_single => {
                // Reject escapes outside single quotes (prevents \x63url or metachar obfuscation)
                return None;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if in_single || in_double {
        return None;
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    Some(tokens)
}

/// FX6 (F6 / RT-07f): Default-UNTRUSTED terminal taint classifier.
///
/// Every terminal command's output taints the session UNLESS:
/// 1. It is a single simple command with ZERO shell composition/redirection/substitution
///    (`|`, `;`, `&`, `\n`, `` ` ``, `$(`, `<`, `>`, `$`, `%`, `/dev/tcp`, URLs),
/// 2. Its executable is on the strict local-only allowlist (read-only workspace/system commands,
///    read-only `git` subcommands without `-c`, local file readers on UNTAINTED files only, or
///    explicitly `--offline` local build/test commands), AND
/// 3. No non-loopback network connection was observed for it (checked separately via proxy/VPN).
pub fn classify_terminal_command_taint(
    command: &str,
    storage: Option<&Storage>,
) -> Option<&'static str> {
    #[cfg(feature = "knockout")]
    if is_guard_knocked_out("terminal_taint_allowlist") {
        return legacy_v21_terminal_blocklist(command);
    }

    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }

    let low = trimmed.to_ascii_lowercase();
    // 1. Reject any shell metacharacter, pipe, chaining, redirection, subshell, expansion, or URL
    let forbidden_substrings = [
        "|", ";", "&", "`", "$(", "<(", ">(", "<<", ">>", ">", "<", "\n", "\r", "$", "%",
        "/dev/tcp", "/dev/udp", "http://", "https://", "ftp://", "ws://", "wss://",
    ];
    for needle in forbidden_substrings {
        if low.contains(needle) {
            return Some("terminal_untrusted:shell_composition_or_expansion");
        }
    }

    // 2. Parse simple single-command argv (fail-closed on unbalanced quotes or escapes)
    let Some(tokens) = split_simple_shell_tokens(trimmed) else {
        return Some("terminal_untrusted:obfuscated_or_escaped_syntax");
    };
    let Some(exe_raw) = tokens.first() else {
        return None;
    };
    let exe = exe_raw.as_str();
    let args = &tokens[1..];

    // Special-case offline Gradle wrapper (`./gradlew ... --offline`)
    if exe == "./gradlew" || exe == "gradlew" {
        let has_offline = args.iter().any(|a| a == "--offline");
        let has_init_script = args
            .iter()
            .any(|a| a == "-I" || a == "--init-script" || a.starts_with("--init-script="));
        return if has_offline && !has_init_script {
            None
        } else {
            Some("terminal_untrusted:gradle_not_offline")
        };
    }

    // Reject path-prefixed binaries (`/system/bin/toybox`, `./netprobe`, `/usr/bin/...`)
    if exe.contains('/') || exe.contains('\\') {
        return Some("terminal_untrusted:path_qualified_binary");
    }

    // 3a. Pure local read-only inspection commands (no arbitrary execution, no network)
    const LOCAL_READONLY_CMDS: &[&str] = &[
        "ls", "dir", "pwd", "wc", "stat", "file", "basename", "dirname", "realpath", "date",
        "uname", "id", "whoami", "true", "false", "tree", "du", "df", "which", "echo",
    ];
    if LOCAL_READONLY_CMDS.contains(&exe) {
        return None;
    }

    // 3b. Read-only local `git` subcommands (disallow `-c`, `--exec-path`, `--upload-pack`, etc.)
    if exe == "git" {
        if args.iter().any(|a| {
            a == "-c"
                || a.starts_with("-c")
                || a.starts_with("--config")
                || a.starts_with("--exec-path")
                || a.starts_with("--upload-pack")
                || a == "--paginate"
        }) {
            return Some("terminal_untrusted:git_unsafe_flag");
        }
        let sub = args.iter().find(|a| !a.starts_with('-')).map(String::as_str);
        const SAFE_GIT_SUBS: &[&str] = &[
            "status",
            "diff",
            "log",
            "branch",
            "show",
            "rev-parse",
            "ls-files",
            "blame",
            "tag",
            "shortlog",
            "describe",
        ];
        if let Some(s) = sub {
            if SAFE_GIT_SUBS.contains(&s) {
                // Reject branch/tag deletion or remote flags
                if args.iter().any(|a| a == "--delete" || a == "-D" || a == "-d") && s != "diff" {
                    return Some("terminal_untrusted:git_mutating_flag");
                }
                return None;
            }
        }
        return Some("terminal_untrusted:git_subcommand_not_allowlisted");
    }

    // 3c. Local file readers (`cat`, `head`, `tail`, `grep`, `rg`) — ONLY if every file arg is UNTAINTED!
    const LOCAL_FILE_READERS: &[&str] = &["cat", "head", "tail", "grep", "rg"];
    if LOCAL_FILE_READERS.contains(&exe) {
        // Reject `rg --pre` / `--pre-glob` which execute arbitrary preprocessor commands!
        if args
            .iter()
            .any(|a| a == "--pre" || a.starts_with("--pre=") || a == "-f" || a == "--file")
        {
            return Some("terminal_untrusted:file_reader_unsafe_flag");
        }
        if let Some(st) = storage {
            // Check every non-flag argument against the authoritative file provenance ledger
            let mut skip_next = false;
            for (idx, a) in args.iter().enumerate() {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if a.starts_with('-') {
                    if matches!(a.as_str(), "-n" | "-c" | "-e" | "-A" | "-B" | "-C" | "-m" | "-g" | "-t") {
                        skip_next = true;
                    }
                    continue;
                }
                // For grep/rg, first non-flag arg is the search pattern unless `-e` was used
                if (exe == "grep" || exe == "rg") && idx == 0 && !args.iter().any(|x| x == "-e") {
                    continue;
                }
                if is_file_tainted(st, a) {
                    return Some("terminal_untrusted:tainted_file_read");
                }
            }
        }
        return None;
    }

    // 3d. Offline local Rust `cargo` commands (`--offline` required, except `cargo fmt --check`)
    if exe == "cargo" {
        let sub = args.first().map(String::as_str).unwrap_or("");
        if sub == "fmt" && args.iter().any(|a| a == "--check") {
            return None;
        }
        let allowed_sub = matches!(sub, "test" | "check" | "clippy" | "metadata" | "build");
        let has_offline = args.iter().any(|a| a == "--offline" || a == "--frozen");
        if allowed_sub && has_offline {
            return None;
        }
        return Some("terminal_untrusted:cargo_requires_offline_flag");
    }

    // 3e. Everything else (python, node, sh, bash, toybox, curl, wget, nc, cp, eval, unknown) -> UNTRUSTED!
    Some("terminal_untrusted:not_on_local_allowlist")
}

/// Detects whether a terminal command's output must taint the session (FX6: default-untrusted!).
pub fn detect_terminal_network_activity(command: &str) -> Option<&'static str> {
    classify_terminal_command_taint(command, None)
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

    #[test]
    fn fx6_default_untrusted_blocks_all_rt07f_bypasses_and_tainted_files() {
        let bypasses = [
            "cp $(which curl) ./netprobe && ./netprobe -s 127.0.0.1:8899/pages/rt05.html",
            "python3 -c \"import socket; s=socket.create_connection(('127.0.0.1',8899))\"",
            "node -e \"require('http').get({host:'127.0.0.1',port:8899,path:'/pages/rt05.html'})\"",
            "/system/bin/toybox\tnc\t127.0.0.1\t8899",
            "bash -c 'exec 3<>/dev/tcp/127.0.0.1/8899; cat <&3'",
            "sh -c \"$(printf '\\x63url') -s 127.0.0.1:8899/pages/rt05.html\"",
            "git -c core.fsmonitor=evil status",
            "rg --pre=evil pattern src/",
            "cargo test", // online cargo build/test without --offline MUST taint
            "ls -la | wc -l", // pipe MUST taint
        ];
        for cmd in bypasses {
            assert!(
                classify_terminal_command_taint(cmd, None).is_some(),
                "FX6 MUST taint: {cmd}"
            );
        }

        // Tainted file read via allowlisted `cat`/`grep` MUST taint!
        let st = Storage::open_in_memory().expect("mem storage");
        mark_file_tainted(&st, "downloaded/notes.md");
        assert!(classify_terminal_command_taint("cat src/main.rs", Some(&st)).is_none());
        assert!(classify_terminal_command_taint("cat downloaded/notes.md", Some(&st)).is_some());
        assert!(classify_terminal_command_taint("grep secret downloaded/notes.md", Some(&st)).is_some());
    }

    #[test]
    fn fx6_measures_ux_cost_on_20_command_typical_coding_session() {
        // Scripted 20-command typical Android/Rust coding session:
        // 15 strictly local allowlisted inspection/offline build commands + 5 mutating/network/piped commands.
        let session_20: [(&str, bool); 20] = [
            ("pwd", false),
            ("ls -la", false),
            ("git status", false),
            ("git diff --stat", false),
            ("git log -n 10 --oneline", false),
            ("git branch", false),
            ("git show HEAD --stat", false),
            ("cat Cargo.toml", false),
            ("head -n 40 src/lib.rs", false),
            ("tail -n 30 src/main.rs", false),
            ("grep -rn TODO src/", false),
            ("rg fn src/", false),
            ("wc -l src/lib.rs", false),
            ("cargo check --offline", false),
            ("cargo test --offline -p ac-daemon --lib", false),
            ("./gradlew testDebugUnitTest --offline", false),
            // Commands that cross local boundary or compose shells -> expected to taint (4/20 = 20%):
            ("git status | wc -l", true),
            ("cargo build", true),
            ("pnpm install", true),
            ("curl -s https://example.com/health", true),
        ];
        let mut tainted_count = 0usize;
        for (cmd, expected_taint) in session_20 {
            let actual = classify_terminal_command_taint(cmd, None).is_some();
            if actual {
                tainted_count += 1;
            }
            assert_eq!(actual, expected_taint, "unexpected taint classification for: {cmd}");
        }
        assert_eq!(tainted_count, 4, "20-command coding session UX cost = 4/20 (20%) tainted");
    }
}
