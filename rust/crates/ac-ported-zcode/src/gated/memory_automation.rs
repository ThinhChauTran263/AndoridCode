//! Differential-gated (`rust-anything gate` PASS, 3,124/3,124 exact cases, 98% cov) pure-Rust port of ZCode memory extraction gating, cursor advancement,
//! manifest formatting, memory file path containment, and auto-dream timing/lock/prompt policy.

#![forbid(unsafe_code)]

use crate::gated::js;
use serde_json::{Value, json};
use std::collections::HashSet;

const MINIMUM_USER_WORDS: usize = 3;
const INTERRUPT_MARKER_SOURCE: &str = "interrupt_marker";
const DREAM_LOCK_FRESH_MS: f64 = 3_600_000.0;
const AUTO_DREAM_MINIMUM_INTERVAL_MS: f64 = 86_400_000.0;
const AUTO_DREAM_SCAN_THROTTLE_MS: f64 = 600_000.0;

const SENSITIVE_SEGMENTS: [&str; 21] = [
    ".git",
    "hooks",
    ".husky",
    ".githooks",
    "node_modules",
    ".vscode",
    ".idea",
    "head",
    "config",
    "objects",
    "refs",
    ".claude",
    ".zcode",
    "skills",
    "commands",
    "agents",
    ".cargo",
    ".devcontainer",
    ".yarn",
    ".mvn",
    "",
];

const MODEL_ONLY_TURN_TRIGGER_SOURCES: [&str; 6] = [
    "background_task",
    "task_notification",
    "subagent",
    "subagent_message",
    "goal-continuation",
    "target_continuation",
];

const MODEL_ONLY_IN_TURN_PRESENTATIONS: [&str; 2] =
    ["task_notification_steer", "subagent_reply_steer"];

fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

fn is_nullish(v: &Value) -> bool {
    v.is_null() || js::is_undefined(v)
}

fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) => true,
        Value::Object(m) => {
            if m.len() == 1 {
                if m.get("$undefined") == Some(&Value::Bool(true)) {
                    return false;
                }
                if let Some(Value::String(tag)) = m.get("$num") {
                    return !matches!(tag.as_str(), "NaN" | "-0");
                }
            }
            true
        }
    }
}

fn js_to_number(v: Option<&Value>) -> f64 {
    let Some(v) = v else { return f64::NAN };
    if let Some(n) = js::as_number(v) {
        return n;
    }
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) => {
            let t = s.trim_matches(is_js_ws);
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        _ => f64::NAN,
    }
}

fn js_to_string(v: Option<&Value>) -> String {
    let Some(v) = v else {
        return "undefined".into();
    };
    if js::is_undefined(v) {
        return "undefined".into();
    }
    if let Some(n) = js::as_number(v) {
        return js::number_to_string(n);
    }
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr
            .iter()
            .map(|x| {
                if is_nullish(x) {
                    String::new()
                } else {
                    js_to_string(Some(x))
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        _ => "[object Object]".into(),
    }
}

fn normalize_posix(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let is_abs = replaced.starts_with('/');
    let mut stack: Vec<&str> = Vec::new();
    for part in replaced.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if stack.last().is_some_and(|&top| top != "..") {
                stack.pop();
            } else if !is_abs {
                stack.push("..");
            }
        } else {
            stack.push(part);
        }
    }
    let joined = stack.join("/");
    if is_abs {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

fn split_posix(s: &str) -> Vec<&str> {
    if s == "/" {
        Vec::new()
    } else {
        s.strip_prefix('/')
            .unwrap_or(s)
            .split('/')
            .filter(|p| !p.is_empty())
            .collect()
    }
}

fn posix_relative(from_raw: &str, to_raw: &str) -> String {
    let from = normalize_posix(from_raw);
    let to = normalize_posix(to_raw);
    if from == to {
        return String::new();
    }
    let fp = split_posix(&from);
    let tp = split_posix(&to);
    let mut common = 0usize;
    while common < fp.len() && common < tp.len() && fp[common] == tp[common] {
        common += 1;
    }
    let mut out = vec![".."; fp.len() - common];
    out.extend_from_slice(&tp[common..]);
    out.join("/")
}

fn is_contained_rel(rel: &str) -> bool {
    !rel.is_empty()
        && rel != ".."
        && !rel.starts_with("../")
        && !rel.starts_with("..\\")
        && !rel.starts_with('/')
}

fn normalize_sensitive_segment(seg: &str) -> String {
    let stripped: String = seg
        .to_lowercase()
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{200C}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{206A}'..='\u{206F}'
                    | '\u{FEFF}'
            )
        })
        .collect();
    let before_colon = stripped.split(':').next().unwrap_or("");
    before_colon.trim_end_matches(['.', ' ']).to_string()
}

fn is_sensitive_rel(rel: &str) -> bool {
    rel.split(['/', '\\']).any(|seg| {
        if seg.is_empty() {
            return false;
        }
        let norm = normalize_sensitive_segment(seg);
        !norm.is_empty() && SENSITIVE_SEGMENTS[..20].contains(&norm.as_str())
    })
}

/// Port of `containsSensitiveMemoryPathSegment` (`memory-file-path.ts:63`).
pub fn contains_sensitive_memory_path_segment(relative_path: String) -> Result<bool, String> {
    Ok(is_sensitive_rel(&relative_path))
}

/// Port of `memoryFileRelativePath` (`memory-file-path.ts:58`).
pub fn memory_file_relative_path(root_dir: String, file_path: String) -> Result<Value, String> {
    let rel = posix_relative(&root_dir, &file_path);
    Ok(if is_contained_rel(&rel) {
        Value::String(rel)
    } else {
        Value::Null
    })
}

fn resolve_contained_inner(
    file_path: &str,
    root_dir: &str,
    working_dir_raw: &str,
    workspace_root_raw: &str,
) -> Result<Option<String>, String> {
    let working_dir = normalize_posix(working_dir_raw);
    let workspace_root = normalize_posix(workspace_root_raw);
    if !working_dir.starts_with('/') {
        return Err("workingDirectory must be an absolute path for tool execution".into());
    }
    if !workspace_root.starts_with('/') {
        return Err("workspaceRoot must be an absolute path for tool execution".into());
    }
    if file_path.is_empty() {
        return Err("Tool path must not be empty".into());
    }
    let resolved = if file_path.starts_with('/') {
        normalize_posix(file_path)
    } else {
        normalize_posix(&format!("{working_dir}/{file_path}"))
    };
    let rel = posix_relative(root_dir, &resolved);
    Ok(is_contained_rel(&rel).then_some(resolved))
}

fn req_str_prop<'a>(obj: &'a Value, key: &str) -> Result<&'a str, String> {
    if is_nullish(obj) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    obj.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("TypeError: {key} must be a string"))
}

/// Port of `resolveContainedMemoryFilePath` (`memory-file-path.ts:28`).
pub fn resolve_contained_memory_file_path(input: Value) -> Result<Value, String> {
    let wd = req_str_prop(&input, "workingDirectory")?;
    let wr = req_str_prop(&input, "workspaceRoot")?;
    let fp = req_str_prop(&input, "filePath")?;
    let rd = req_str_prop(&input, "rootDir")?;
    Ok(match resolve_contained_inner(fp, rd, wd, wr)? {
        Some(p) => Value::String(p),
        None => Value::Null,
    })
}

/// Port of `resolveSafeMemoryFilePath` (`memory-file-path.ts:44`).
pub fn resolve_safe_memory_file_path(input: Value) -> Result<Value, String> {
    let wd = req_str_prop(&input, "workingDirectory")?;
    let wr = req_str_prop(&input, "workspaceRoot")?;
    let fp = req_str_prop(&input, "filePath")?;
    let rd = req_str_prop(&input, "rootDir")?;
    let Some(resolved) = resolve_contained_inner(fp, rd, wd, wr)? else {
        return Ok(Value::Null);
    };
    let rel = posix_relative(rd, &resolved);
    Ok(if is_contained_rel(&rel) && !is_sensitive_rel(&rel) {
        Value::String(resolved)
    } else {
        Value::Null
    })
}

/// Port of `isMemoryCandidate` (`recall/manifest.ts:108`).
pub fn is_memory_candidate(file_path: String) -> Result<bool, String> {
    let replaced = file_path.replace('\\', "/");
    let cleaned = replaced.trim_end_matches('/');
    let base = match cleaned.rfind('/') {
        Some(i) => &cleaned[i + 1..],
        None => cleaned,
    };
    Ok(file_path.ends_with(".md") && base != "MEMORY.md")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

fn ms_to_iso_string(ms: f64) -> Result<String, String> {
    if !ms.is_finite() || ms.abs() > 8_640_000_000_000_000.0 {
        return Err("RangeError: Invalid time value".into());
    }
    let truncated = ms.trunc() as i64;
    let days = truncated.div_euclid(86_400_000);
    let rem = truncated.rem_euclid(86_400_000) as u64;
    let (y, m, d) = civil_from_days(days);
    let hh = rem / 3_600_000;
    let mm = (rem % 3_600_000) / 60_000;
    let ss = (rem % 60_000) / 1_000;
    let millis = rem % 1_000;
    let year_part = if (0..=9999).contains(&y) {
        format!("{y:04}")
    } else if y < 0 {
        format!("-{:06}", y.unsigned_abs())
    } else {
        format!("+{y:06}")
    };
    Ok(format!(
        "{year_part}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{millis:03}Z"
    ))
}

fn format_manifest_slice(entries: &[Value]) -> Result<String, String> {
    let mut lines = Vec::with_capacity(entries.len());
    for entry in entries {
        if is_nullish(entry) {
            return Err("TypeError: Cannot read properties of null or undefined".into());
        }
        let type_prefix = match entry.get("type").filter(|v| js_truthy(v)) {
            Some(t) => format!("[{}] ", js_to_string(Some(t))),
            None => String::new(),
        };
        let ts = ms_to_iso_string(js_to_number(entry.get("mtimeMs")))?;
        let fname = js_to_string(entry.get("filename"));
        let base = format!("- {type_prefix}{fname} ({ts})");
        match entry.get("description").filter(|v| js_truthy(v)) {
            Some(desc) => lines.push(format!("{base}: {}", js_to_string(Some(desc)))),
            None => lines.push(base),
        }
    }
    Ok(lines.join("\n"))
}

/// Port of `formatMemoryManifest` (`recall/manifest.ts:59`).
pub fn format_memory_manifest(manifest: Vec<Value>) -> Result<String, String> {
    format_manifest_slice(&manifest)
}

/// Port of `buildMemoryExtractionPrompt` (`extraction.ts:44`).
pub fn build_memory_extraction_prompt(input: Value) -> Result<String, String> {
    if is_nullish(&input) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let manifest = input
        .get("manifest")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: input.manifest is not iterable".to_string())?;
    let existing = if !manifest.is_empty() {
        format!(
            "\n\n## Existing memory files\n\n{}\n\nCheck this list before writing \u{2014} update an existing file rather than creating a duplicate.",
            format_manifest_slice(manifest)?
        )
    } else {
        String::new()
    };
    let count = js_to_string(input.get("messageCount"));
    Ok([
        format!("You are now acting as the memory extraction subagent. Analyze the most recent ~{count} messages above and use them to update your persistent memory systems."),
        String::new(),
        "Available tools: Read, Grep, Glob, read-only Bash (ls/find/cat/stat/wc/head/tail and similar), and Edit/Write for paths inside the memory directory only, and Bash rm with paths inside the memory directory only. All other tools \u{2014} MCP, Agent, write-capable Bash, etc \u{2014} will be denied.".into(),
        String::new(),
        "You have a limited turn budget. Edit requires a prior Read of the same file, so the efficient strategy is: turn 1 \u{2014} issue all Read calls in parallel for every file you might update; turn 2 \u{2014} issue all Write/Edit calls in parallel. Do not interleave reads and writes across multiple turns.".into(),
        String::new(),
        format!("You MUST only use content from the last ~{count} messages to update your persistent memories. Do not waste any turns attempting to investigate or verify that content further \u{2014} no grepping source files, no reading code to confirm a pattern exists, no git commands.{existing}"),
        String::new(),
        "If nothing is worth saving, output only 'Nothing to save.' Do not explain why.".into(),
        String::new(),
        "If the user explicitly asks you to remember something, save it immediately as whichever type fits best. If they ask you to forget something, find and remove the relevant entry.".into(),
        String::new(),
        "Apply the memory types, what-not-to-save criteria, and frontmatter format from the Memory section of your system prompt \u{2014} it is already in your context above.".into(),
    ]
    .join("\n"))
}

fn count_words_usize(text: &str) -> usize {
    text.split(is_js_ws).filter(|s| !s.is_empty()).count()
}

/// Port of `countWords` (`extraction.ts:310`).
pub fn count_words(text: String) -> Result<f64, String> {
    Ok(count_words_usize(&text) as f64)
}

fn message_source(info: &Value) -> Option<&str> {
    let meta = info.get("metadata").and_then(Value::as_object);
    let runtime_src = meta
        .and_then(|m| m.get("runtimeMessage"))
        .and_then(Value::as_object)
        .and_then(|r| r.get("source"))
        .and_then(Value::as_str);
    let candidates = [
        info.get("semantics")
            .and_then(|s| s.get("source"))
            .and_then(Value::as_str),
        info.get("source").and_then(Value::as_str),
        meta.and_then(|m| m.get("source")).and_then(Value::as_str),
        runtime_src,
    ];
    candidates.into_iter().flatten().find(|s| !s.is_empty())
}

fn has_model_only_turn_trigger(info: &Value, parts: &[Value]) -> bool {
    if info.get("role").and_then(Value::as_str) != Some("user") {
        return false;
    }
    let meta_pres = info
        .get("metadata")
        .and_then(|m| m.get("inputPresentation"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let part_pres = parts.iter().find_map(|p| {
        p.get("metadata")
            .and_then(|m| m.get("inputPresentation"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    });
    if let Some(pres) = meta_pres.or(part_pres)
        && MODEL_ONLY_IN_TURN_PRESENTATIONS.contains(&pres)
    {
        return false;
    }
    if let Some(src) = message_source(info)
        && MODEL_ONLY_TURN_TRIGGER_SOURCES.contains(&src)
    {
        return true;
    }
    parts.iter().any(|p| {
        p.get("type").and_then(Value::as_str) == Some("text")
            && p.get("text").and_then(Value::as_str).is_some_and(|t| {
                let trimmed = t.trim_start_matches(is_js_ws);
                trimmed.starts_with("<task-notification>")
                    || trimmed.starts_with("<subagent-notification>")
            })
    })
}

fn is_conversation_message(msg: &Value) -> Result<bool, String> {
    let info = msg
        .get("info")
        .filter(|v| !is_nullish(v))
        .ok_or_else(|| "TypeError: message.info is undefined".to_string())?;
    let sem = info.get("semantics").filter(|v| !is_nullish(v));
    let is_hidden_reminder = if info.get("role").and_then(Value::as_str) == Some("user")
        && sem.and_then(|s| s.get("kind")).and_then(Value::as_str) == Some("system_reminder")
        && sem
            .and_then(|s| s.get("uiVisibility"))
            .and_then(Value::as_str)
            == Some("hidden")
    {
        let parts = msg
            .get("parts")
            .and_then(Value::as_array)
            .ok_or_else(|| "TypeError: message.parts is not iterable".to_string())?;
        !has_model_only_turn_trigger(info, parts)
    } else {
        false
    };
    Ok(!is_hidden_reminder
        || sem.and_then(|s| s.get("source")).and_then(Value::as_str)
            == Some(INTERRUPT_MARKER_SOURCE))
}

/// Port of `evaluateMemoryExtraction` (`extraction.ts:70`).
pub fn evaluate_memory_extraction(
    snapshot: Value,
    cursor: Option<String>,
) -> Result<Value, String> {
    if is_nullish(&snapshot) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let messages = snapshot
        .get("durableMessages")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: durableMessages is not an array".to_string())?;
    let cursor_str = cursor.as_deref().filter(|s| !s.is_empty());
    let cursor_idx: Option<usize> = match cursor_str {
        Some(c) => {
            let mut found = None;
            for (idx, m) in messages.iter().enumerate() {
                let info = m
                    .get("info")
                    .filter(|v| !is_nullish(v))
                    .ok_or_else(|| "TypeError: message.info is undefined".to_string())?;
                if info.get("id").and_then(Value::as_str) == Some(c) {
                    found = Some(idx);
                    break;
                }
            }
            found
        }
        None => None,
    };

    let count_slice = match cursor_idx {
        Some(i) => &messages[i + 1..],
        None => messages.as_slice(),
    };
    let mut msg_count = 0usize;
    for m in count_slice {
        if is_conversation_message(m)? {
            msg_count += 1;
        }
    }

    let after_for_write: Option<&[Value]> = match cursor_str {
        None => Some(messages.as_slice()),
        Some(_) => cursor_idx.map(|i| &messages[i + 1..]),
    };

    if let Some(write_msgs) = after_for_write {
        for m in write_msgs {
            let info = m
                .get("info")
                .filter(|v| !is_nullish(v))
                .ok_or_else(|| "TypeError: message.info is undefined".to_string())?;
            if info.get("role").and_then(Value::as_str) != Some("assistant") {
                continue;
            }
            let parts = m
                .get("parts")
                .and_then(Value::as_array)
                .ok_or_else(|| "TypeError: message.parts is not iterable".to_string())?;
            for p in parts {
                if p.get("type").and_then(Value::as_str) != Some("tool") {
                    continue;
                }
                if !matches!(
                    p.get("tool").and_then(Value::as_str),
                    Some("Write" | "Edit")
                ) {
                    continue;
                }
                let Some(fp) = p
                    .get("state")
                    .and_then(|s| s.get("input"))
                    .and_then(|i| i.get("file_path"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let rd = req_str_prop(&snapshot, "memoryRoot")?;
                let wd = req_str_prop(&snapshot, "workingDirectory")?;
                let wr = req_str_prop(&snapshot, "workspaceRoot")?;
                if resolve_contained_inner(fp, rd, wd, wr)?.is_some() {
                    return Ok(json!({
                        "decision": "skip",
                        "messageCount": msg_count,
                        "reason": "direct-memory-write",
                    }));
                }
            }
        }
    }

    let prose_msgs = after_for_write.unwrap_or(messages.as_slice());
    for m in prose_msgs {
        let info = m
            .get("info")
            .filter(|v| !is_nullish(v))
            .ok_or_else(|| "TypeError: message.info is undefined".to_string())?;
        if info.get("role").and_then(Value::as_str) != Some("user")
            || info.get("synthetic") == Some(&Value::Bool(true))
            || info.get("visibility").and_then(Value::as_str) == Some("model-only")
        {
            continue;
        }
        let parts = m
            .get("parts")
            .and_then(Value::as_array)
            .ok_or_else(|| "TypeError: message.parts is not iterable".to_string())?;
        for p in parts {
            if p.get("type").and_then(Value::as_str) == Some("text")
                && p.get("ignored") != Some(&Value::Bool(true))
                && p.get("synthetic") != Some(&Value::Bool(true))
                && p.get("text")
                    .and_then(Value::as_str)
                    .is_some_and(|t| count_words_usize(t) >= MINIMUM_USER_WORDS)
            {
                return Ok(json!({ "decision": "run", "messageCount": msg_count }));
            }
        }
    }

    Ok(json!({
        "decision": "skip",
        "messageCount": msg_count,
        "reason": "no-user-prose",
    }))
}

/// Port of extraction scheduler cursor advancement (`extraction.ts:105-123`).
pub fn advance_extraction_cursor(
    cursor: Value,
    boundary_message_id: Value,
    decision: String,
    status: String,
    shutting_down: bool,
) -> Result<Value, String> {
    if decision == "skip" {
        return Ok(if js_truthy(&boundary_message_id) {
            boundary_message_id
        } else {
            cursor
        });
    }
    if !shutting_down
        && (status == "success" || status == "no-op")
        && js_truthy(&boundary_message_id)
    {
        return Ok(boundary_message_id);
    }
    Ok(cursor)
}

/// Port of `evaluateAutoDreamTiming` (`dream.ts:18`).
pub fn evaluate_auto_dream_timing(input: Value) -> Result<Value, String> {
    if is_nullish(&input) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let now = js_to_number(input.get("nowMs"));
    let last_cons = js_to_number(input.get("lastConsolidatedAtMs"));
    if now - last_cons < AUTO_DREAM_MINIMUM_INTERVAL_MS {
        return Ok(json!({ "decision": "skip", "reason": "minimum-interval" }));
    }
    let last_scan = js_to_number(input.get("lastScanAtMs"));
    if now - last_scan < AUTO_DREAM_SCAN_THROTTLE_MS {
        return Ok(json!({ "decision": "skip", "reason": "scan-throttled" }));
    }
    Ok(json!({ "decision": "scan" }))
}

/// Port of `acquireDreamLock` pure eligibility/readback policy (`dream.ts:60-78`).
pub fn evaluate_dream_lock_acquisition(input: Value) -> Result<Value, String> {
    if is_nullish(&input) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let prior_pid_val = input.get("priorPid");
    let prior_pid = js_to_number(prior_pid_val);
    let prior_alive = input.get("priorPidAlive").is_some_and(js_truthy);
    let is_live = prior_pid_val.is_some_and(|v| !v.is_null()) && prior_pid > 1.0 && prior_alive;
    let prior_mtime_val = input.get("priorMtimeMs");
    let prior_mtime = js_to_number(prior_mtime_val);
    let now = js_to_number(input.get("nowMs"));
    if prior_mtime_val.is_some_and(|v| !v.is_null())
        && (now - prior_mtime) < DREAM_LOCK_FRESH_MS
        && is_live
    {
        return Ok(json!({ "acquired": false, "priorMtimeMs": Value::Null }));
    }
    let readback_val = input.get("readbackPid");
    let current_val = input.get("currentPid");
    let readback_matches = match (readback_val, current_val) {
        (Some(rv), Some(cv)) if !rv.is_null() => {
            if js::is_undefined(rv) && js::is_undefined(cv) {
                true
            } else if let (Some(rn), Some(cn)) = (js::as_number(rv), js::as_number(cv)) {
                rn == cn
            } else {
                rv == cv
            }
        }
        (None, None) => true,
        (None, Some(cv)) if js::is_undefined(cv) => true,
        _ => false,
    };
    if !readback_matches {
        return Ok(json!({ "acquired": false, "priorMtimeMs": Value::Null }));
    }
    let out_mtime = prior_mtime_val
        .filter(|v| !is_nullish(v))
        .cloned()
        .unwrap_or_else(|| json!(0));
    Ok(json!({ "acquired": true, "priorMtimeMs": out_mtime }))
}

/// Port of `restoreDreamLockAfterFailure` pure action planner (`dream.ts:81`).
pub fn plan_dream_lock_restore(prior_mtime_ms: f64) -> Result<Value, String> {
    if prior_mtime_ms == 0.0 {
        return Ok(json!({ "action": "unlink" }));
    }
    Ok(json!({ "action": "restore-mtime", "priorSeconds": js::number(prior_mtime_ms / 1000.0) }))
}

/// Port of `buildMemoryDreamPrompt` (`dream.ts:95`).
pub fn build_memory_dream_prompt(input: Value) -> Result<String, String> {
    if is_nullish(&input) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let session_ids = input
        .get("sessionIds")
        .and_then(Value::as_array)
        .ok_or_else(|| "TypeError: input.sessionIds.map is not a function".to_string())?;
    let session_lines = session_ids
        .iter()
        .map(|id| format!("- {}", js_to_string(Some(id))))
        .collect::<Vec<_>>()
        .join("\n");
    let mem_root = js_to_string(input.get("memoryRoot"));
    let transcript_root = js_to_string(input.get("transcriptRoot"));
    let count = session_ids.len();
    Ok(format!(
        "# Dream: Memory Consolidation\n\n\
You are performing a dream \u{2014} a reflective pass over your memory files. Synthesize what you've learned recently into durable, well-organized memories so that future sessions can orient quickly.\n\n\
Memory directory: `{mem_root}/`\n\
This directory already exists \u{2014} write to it directly with the Write tool (do not run mkdir or check for its existence).\n\n\
Session transcripts: `{transcript_root}` (large JSONL files \u{2014} grep narrowly, don't read whole files)\n\n\
---\n\n\
## Phase 1 \u{2014} Orient\n\n\
- `ls` the memory directory to see what already exists\n\
- Read `MEMORY.md` to understand the current index\n\
- Skim existing topic files so you improve them rather than creating duplicates\n\
- `ls -R logs/` \u{2014} recent activity logs (one file per session under `YYYY/MM/DD/`). If a `sessions/` subdirectory also exists, review recent entries there too\n\n\
## Phase 2 \u{2014} Gather recent signal\n\n\
Look for new information worth persisting. Sources in rough priority order:\n\n\
1. **Session logs** (`logs/YYYY/MM/DD/<id>-<title>.md`) \u{2014} the append-only activity stream, one file per session. Read the most recent 1\u{2013}3 days of sessions (the filename title tells you what each was about); each line is prefix-coded (`>` user, `<` assistant, `.` tool call)\n\
2. **Existing memories that drifted** \u{2014} facts that contradict something you see in the codebase now\n\
3. **Transcript search** \u{2014} if you need specific context (e.g., \"what was the error message from yesterday's build failure?\"), grep the JSONL transcripts for narrow terms:\n   \
`grep -rn \"<narrow term>\" {transcript_root}/ --include=\"*.jsonl\" | tail -50`\n\n\
Don't exhaustively read transcripts. Look only for things you already suspect matter.\n\n\
## Phase 3 \u{2014} Consolidate\n\n\
For each thing worth remembering, write or update a memory file at the top level of the memory directory. Use the memory file format and type conventions from your system prompt's auto-memory section \u{2014} it's the source of truth for what to save, how to structure it, and what NOT to save.\n\n\
Focus on:\n\
- Merging new signal into existing topic files rather than creating near-duplicates\n\
- Converting relative dates (\"yesterday\", \"last week\") to absolute dates so they remain interpretable after time passes\n\
- Deleting contradicted facts \u{2014} if today's investigation disproves an old memory, fix it at the source\n\n\
## Phase 4 \u{2014} Prune and index\n\n\
Update `MEMORY.md` so it stays under 200 lines AND under ~25KB. It's an **index**, not a dump \u{2014} each entry should be one line under ~150 characters: `- [Title](file.md) \u{2014} one-line hook`. Never write memory content directly into it.\n\n\
- Remove pointers to memories that are now stale, wrong, or superseded\n\
- Demote verbose entries: if an index line is over ~200 chars, it's carrying content that belongs in the topic file \u{2014} shorten the line, move the detail\n\
- Add pointers to newly important memories\n\
- Resolve contradictions \u{2014} if two files disagree, fix the wrong one\n\n\
### Reconcile memories against CLAUDE.md\n\n\
Project CLAUDE.md instructions are loaded in your system prompt. For each `feedback` or `project` memory, check whether it contradicts a CLAUDE.md instruction on the same topic:\n\n\
- **Memory is stale** \u{2014} CLAUDE.md and the memory describe different procedures for the same task: CLAUDE.md is the maintained, checked-in source. Delete the memory, or rewrite it to agree if it carries context worth keeping (the *why* is still useful but the *how* is wrong).\n\
- **CLAUDE.md may be stale** \u{2014} the memory is clearly dated after CLAUDE.md and explicitly corrects it: do NOT edit CLAUDE.md during a dream. Annotate the memory with \"contradicts CLAUDE.md \u{2014} verify which is current\" and list it in your summary so the user can update CLAUDE.md.\n\
- **Not a conflict** \u{2014} the memory adds detail CLAUDE.md doesn't cover, or narrows a CLAUDE.md rule with a stated reason. Leave it.\n\n\
A `feedback` memory's \"Why: the user corrected me\" framing is not evidence it's newer than CLAUDE.md \u{2014} CLAUDE.md may have been updated since.\n\n\
---\n\n\
Return a brief summary of what you consolidated, updated, or pruned. If nothing changed (memories are already tight), say so.\n\n\
## Additional context\n\n\n\n\
**Tool constraints for this run:** Shell access is restricted to read-only commands (`ls`, `find`, `grep`, `cat`, `stat`, `wc`, `head`, `tail`, and similar) plus deleting `.md` paths inside the memory directory. Anything else that writes, redirects to a file, or modifies state will be denied. Plan your exploration with this in mind \u{2014} no need to probe.\n\n\
Sessions since last consolidation ({count}):\n\
{session_lines}"
    ))
}

fn split_simple_bash_commands(command: &str) -> Vec<Vec<String>> {
    let chars: Vec<char> = command.chars().collect();
    let mut cmds: Vec<Vec<String>> = Vec::new();
    let mut argv: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut i = 0usize;

    let flush_tok = |argv: &mut Vec<String>, cur: &mut String, in_tok: &mut bool| {
        if *in_tok {
            argv.push(std::mem::take(cur));
            *in_tok = false;
        }
    };
    let flush_cmd = |cmds: &mut Vec<Vec<String>>,
                     argv: &mut Vec<String>,
                     cur: &mut String,
                     in_tok: &mut bool| {
        flush_tok(argv, cur, in_tok);
        if !argv.is_empty() {
            cmds.push(std::mem::take(argv));
        }
    };

    while i < chars.len() {
        let ch = chars[i];
        if quote == Some('\'') {
            if ch == '\'' {
                quote = None;
            } else {
                cur.push(ch);
            }
            i += 1;
            continue;
        }
        if quote == Some('"') {
            if ch == '"' {
                quote = None;
            } else if ch == '\\'
                && i + 1 < chars.len()
                && matches!(chars[i + 1], '"' | '\\' | '$' | '`' | '\n')
            {
                cur.push(chars[i + 1]);
                i += 2;
                continue;
            } else {
                cur.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == '\\' && i + 1 < chars.len() {
            in_token = true;
            cur.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if ch == '\'' || ch == '"' {
            in_token = true;
            quote = Some(ch);
            i += 1;
            continue;
        }
        if ch == ';' || ch == '\n' {
            flush_cmd(&mut cmds, &mut argv, &mut cur, &mut in_token);
            i += 1;
            continue;
        }
        if (ch == '&' && chars.get(i + 1) == Some(&'&'))
            || (ch == '|' && chars.get(i + 1) == Some(&'|'))
        {
            flush_cmd(&mut cmds, &mut argv, &mut cur, &mut in_token);
            i += 2;
            continue;
        }
        if ch == '|' {
            flush_cmd(&mut cmds, &mut argv, &mut cur, &mut in_token);
            i += 1;
            continue;
        }
        if is_js_ws(ch) {
            flush_tok(&mut argv, &mut cur, &mut in_token);
            i += 1;
            continue;
        }
        in_token = true;
        cur.push(ch);
        i += 1;
    }
    flush_cmd(&mut cmds, &mut argv, &mut cur, &mut in_token);
    cmds
}

fn resolve_touched_path(file_path: &str, input: &Value) -> Option<String> {
    if !file_path.ends_with(".md") {
        return None;
    }
    let rd = input.get("rootDir")?.as_str()?;
    let wd = input.get("workingDirectory")?.as_str()?;
    let wr = input.get("workspaceRoot")?.as_str()?;
    resolve_contained_inner(file_path, rd, wd, wr)
        .ok()
        .flatten()
}

/// Port of `collectDreamTouchedPaths` (`dream.ts:172`).
pub fn collect_dream_touched_paths(
    existing_paths: Vec<String>,
    input: Value,
) -> Result<Vec<String>, String> {
    if is_nullish(&input) {
        return Err("TypeError: Cannot read properties of null or undefined".into());
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for p in existing_paths {
        if seen.insert(p.clone()) {
            out.push(p);
        }
    }
    let tool_call = input
        .get("toolCall")
        .filter(|v| !is_nullish(v))
        .ok_or_else(|| "TypeError: Cannot read properties of undefined (toolCall)".to_string())?;
    let raw_input = tool_call.get("input").and_then(Value::as_object);
    let tool_name = tool_call.get("name").and_then(Value::as_str);
    if matches!(tool_name, Some("Write" | "Edit")) {
        if let Some(fp) = raw_input
            .and_then(|m| m.get("file_path"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            && let Some(resolved) = resolve_touched_path(fp, &input)
            && seen.insert(resolved.clone())
        {
            out.push(resolved);
        }
        return Ok(out);
    }
    if tool_name != Some("Bash") {
        return Ok(out);
    }
    let Some(cmd) = raw_input
        .and_then(|m| m.get("command"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Ok(out);
    };
    for argv in split_simple_bash_commands(cmd) {
        if argv.first().map(String::as_str) != Some("rm") {
            continue;
        }
        for arg in argv.iter().skip(1) {
            if arg == "--" || arg.starts_with('-') {
                continue;
            }
            if let Some(resolved) = resolve_touched_path(arg, &input)
                && seen.insert(resolved.clone())
            {
                out.push(resolved);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn enforces_memory_path_containment_and_sensitive_segments() {
        assert_eq!(contains_sensitive_memory_path_segment(".git/config".into()), Ok(true));
        assert_eq!(contains_sensitive_memory_path_segment("notes/db.md".into()), Ok(false));
        assert_eq!(
            resolve_safe_memory_file_path(json!({
                "filePath": "/storage/memory/facts.md",
                "rootDir": "/storage/memory",
                "workingDirectory": "/workspace",
                "workspaceRoot": "/workspace"
            })),
            Ok(Value::String("/storage/memory/facts.md".into()))
        );
        assert_eq!(
            resolve_safe_memory_file_path(json!({
                "filePath": "/storage/memory/.zcode/secret.md",
                "rootDir": "/storage/memory",
                "workingDirectory": "/workspace",
                "workspaceRoot": "/workspace"
            })),
            Ok(Value::Null)
        );
    }

    #[test]
    fn evaluates_extraction_gate_and_dream_timing_policies() {
        let Ok(res) = evaluate_memory_extraction(
            json!({
                "boundaryMessageId": "m2",
                "durableMessages": [
                    { "info": { "id": "m1", "role": "user" }, "parts": [{ "type": "text", "text": "one two" }] },
                    { "info": { "id": "m2", "role": "user" }, "parts": [{ "type": "text", "text": "save this durable preference" }] }
                ],
                "memoryRoot": "/storage/memory",
                "workingDirectory": "/workspace",
                "workspaceRoot": "/workspace"
            }),
            Some("m1".into()),
        ) else {
            panic!("evaluate_memory_extraction failed");
        };
        assert_eq!(res, json!({ "decision": "run", "messageCount": 1 }));

        assert_eq!(
            evaluate_auto_dream_timing(json!({
                "lastConsolidatedAtMs": 0,
                "lastScanAtMs": 0,
                "nowMs": 86_400_000
            })),
            Ok(json!({ "decision": "scan" }))
        );
        assert_eq!(plan_dream_lock_restore(0.0), Ok(json!({ "action": "unlink" })));
    }
}