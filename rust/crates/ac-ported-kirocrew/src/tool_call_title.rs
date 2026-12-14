//! Human-readable tool-call titles derived from each call's own arguments.
//!
//! Pure-Rust port of KiroCrew's tool-call title pipeline (`mcp_tool_titles`,
//! `tool_call_title_shell_parse`, `tool_call_title_shell_classify`, and
//! `tool_call_title`):
//! - Word-only shell tokenizer/parser (`tokenize_shell`, `split_segments`,
//!   `parse_sed_pure`, `awk_program_is_pure`, `parse_grep_like`,
//!   `parse_fd_query_and_path`, `parse_find_query_and_path`,
//!   `is_mutating_xargs`, `find_mutates`, `sort_writes_file`,
//!   `rg_has_preprocessor`, `is_small_formatting_command`, `short_display_path`).
//! - Per-segment and whole-script shell classifier (`summarize_segment`,
//!   `classify_git`, `classify_curl`, `classify_gh`, `classify_node_pm`,
//!   `classify_tool`, `classify_shell_command`).
//! - Native & MCP tool classifiers (`classify_tool_call`, `is_sensitive_arg_key`,
//!   `decode_path_for_display`, `rel_display_path`, `diff_target_path`,
//!   `declared_tool_title`).
//! - English action template renderer (`render_tool_action`) and full title
//!   derivation (`derive_tool_call_title`).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// A single shell token emitted by [`tokenize_shell`]: either a literal word
/// or a command-sequence operator (`&&`, `||`, `|`, `;`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tok {
    Word(String),
    Op(String),
}

impl Tok {
    /// Convert to the `{"word": ...}` / `{"op": ...}` JSON shape.
    pub fn to_json(&self) -> Value {
        match self {
            Self::Word(w) => json!({ "word": w }),
            Self::Op(o) => json!({ "op": o }),
        }
    }
}

/// Structured, language-neutral classification of one tool call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassifiedToolCall {
    pub action: Value,
    pub more: usize,
    pub kind: String,
}

/// Final derived display title for a tool-call row plus tooltip metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DerivedToolTitle {
    pub title: String,
    pub kind: String,
    pub raw_title: String,
    pub derived: bool,
}

/// Input arguments for [`classify_tool_call`] and [`derive_tool_call_title`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToolCallTitleInput {
    pub title: String,
    pub kind: String,
    pub raw_input: Option<Value>,
    pub is_shell: bool,
    pub tool_name: String,
    pub mcp_server: String,
    pub cwd: String,
}

// ---------------------------------------------------------------------------
// Declared MCP tool titles (data/mcp_tool_titles.json)
// ---------------------------------------------------------------------------

/// Return the declared display title for `tool` on `server`, or `""` if none.
pub fn declared_tool_title(server: &str, tool: &str) -> &'static str {
    match server {
        "kirocrew-core" => match tool {
            "spawn_run" => "Start sub-agent",
            "spawn_continue" => "Continue sub-agent",
            "spawn_steer" => "Steer sub-agent",
            "spawn_release" => "Release sub-agent",
            "spawn_list" => "List sub-agents",
            "spawn_status" => "Read sub-agent status",
            "spawn_sub_agents" => "Run sub-agents",
            "resource_status" => "Check host resources",
            "memory_recall" => "Recall memory",
            "learn_add" => "Save lesson",
            "learn_list" => "List lessons",
            "learn_remove" => "Remove lesson",
            "learn_update" => "Change lesson tier",
            "pinned_memory" => "Manage pinned memory",
            "session_ledger_read" => "Read progress log",
            "session_ledger_record" => "Log progress step",
            "skill_search" => "Search skills",
            "skill_discover" => "Discover skills",
            "skill_fetch" => "Fetch skill",
            "app_store_search" => "Search App Store",
            "kiro_cli_logs" => "Read kiro-cli logs",
            "task_run" => "Start task",
            "wait" => "Wait",
            "mcp_server_wait" => "Wait for MCP server",
            "route_crew" => "Route to crew",
            "select_crew" => "Select crew",
            "register_hook" => "Register webhook",
            "autonudge_stop" => "Stop nudge loop",
            "ask_question" => "Ask question",
            "nothing_to_do" => "Nothing to report",
            "monitor_watch" => "Watch pull request",
            "monitor_inspect" => "Inspect monitor",
            "monitor_stop" => "Stop monitor",
            "monitor_start" => "Start monitor",
            "monitor_update" => "Update monitor",
            "set_project" => "Set project",
            "reset_conversation" => "Reset conversation",
            "chat_tag" => "Tag session",
            "chat_rename" => "Rename session",
            "suggest_followup" => "Suggest follow-ups",
            "request_server" => "Request MCP server",
            "propose_hook" => "Propose hook",
            "send_message" => "Send message",
            "send_notification" => "Send notification",
            "dismiss_notification" => "Dismiss notification",
            "delete_message" => "Delete message",
            "update_message" => "Edit message",
            "read_slack_profile" => "Read Slack profile",
            "read_slack_history" => "Read Slack history",
            "file_send" => "Send file",
            "artifact_save" => "Save artifact",
            "artifact_get" => "Read artifact",
            "artifact_update" => "Update artifact",
            "artifact_revert" => "Revert artifact",
            "artifact_list" => "List artifacts",
            "artifact_versions" => "List artifact versions",
            "artifact_delete" => "Delete artifact",
            "artifact_get_comments" => "Read artifact comments",
            "artifact_post_comment" => "Comment on artifact",
            "artifact_reply_comment" => "Reply to artifact comment",
            "artifact_mark_review" => "Mark comment for review",
            "artifact_delete_comment" => "Delete artifact comment",
            "artifact_folder_list" => "List artifact folders",
            "artifact_folder_create" => "Create artifact folder",
            "artifact_folder_rename" => "Rename artifact folder",
            "artifact_folder_move" => "Move artifact folder",
            "artifact_folder_delete" => "Delete artifact folder",
            "artifact_move" => "Move artifact",
            "deploy_artifact" => "Preview artifact deploy",
            "local_knowledge_search" => "Search knowledge",
            "knowledge_list_sources" => "List knowledge sources",
            "knowledge_add_document" => "Add knowledge document",
            "knowledge_dedup" => "Deduplicate knowledge",
            "search_chat_history" => "Search chat history",
            "get_chat_session" => "Read chat session",
            "list_sessions" => "List sessions",
            "workflow_author" => "Write workflow",
            "workflow_run" => "Run workflow",
            "workflow_library_list" => "List saved workflows",
            "workflow_status" => "Read workflow status",
            "workflow_result" => "Read workflow result",
            "workflow_list" => "List workflow runs",
            "workflow_cancel" => "Cancel workflow",
            "workflow_rerun_subtree" => "Rerun workflow",
            "ops_mission_control_api" => "Call Ops Mission Control",
            "pod_up" => "Start pod",
            "pod_restart" => "Restart pod",
            "pod_down" => "Stop pod",
            "pod_status" => "Read pod status",
            "pod_ls" => "List pods",
            "pod_api" => "Call pod API",
            "pod_provision_start" => "Provision pod",
            "pod_provision_status" => "Read provision status",
            "browser" => "Drive browser",
            "code_channel_set_view" => "Publish code channel view",
            "code_channel_publish_plan_canvas" => "Publish plan canvas",
            "code_channel_read_plan_canvas" => "Read plan canvas",
            "code_channel_set_context_bar" => "Set code channel context bar",
            "code_channel_rename" => "Rename code channel",
            "code_channel_set_status" => "Set code channel status",
            "code_channel_wrap_up" => "Post code channel wrap-up",
            "resource_subscribe" => "Subscribe to resource",
            "resource_subscriptions" => "List resource subscriptions",
            "resource_unsubscribe" => "Unsubscribe from resource",
            "aws_access" => "Ask for AWS access",
            _ => "",
        },
        "kirocrew-dashboard" => match tool {
            "chat_folder_tree" => "Read folder tree",
            "chat_folder_create" => "Create folder",
            "chat_folder_move" => "Move folder",
            "chat_folder_update" => "Update folder",
            "chat_folder_move_session" => "Move session to folder",
            "chat_folder_delete" => "Delete empty folder",
            "chat_session_pin" => "Pin session",
            "chat_session_pin_move" => "Move pinned session",
            "chat_tag_list" => "List tags",
            "chat_tag_create" => "Create tag",
            "chat_tag_update" => "Update tag",
            "chat_tag_assign" => "Tag session",
            "chat_tag_column_list" => "List board columns",
            "chat_tag_column_create" => "Add board column",
            "chat_tag_column_move" => "Move board column",
            "session_move_to_column" => "Move session to column",
            "session_create" => "Create session",
            "session_fork" => "Fork session",
            "session_stop" => "Stop session",
            "session_end_wait" => "End session wait",
            "session_retry" => "Retry session turn",
            "session_continue" => "Continue session",
            "session_set_model" => "Set session model",
            "session_set_color" => "Set session color",
            "session_set_note" => "Leave session note",
            "session_reload" => "Reload session",
            "session_rename" => "Rename session",
            "session_generate_title" => "Regenerate session title",
            "session_status" => "Read session roster",
            "session_revive" => "Reopen session",
            "session_history_list" => "List archived sessions",
            "session_close" => "Close session",
            "session_send" => "Send to session",
            "session_adopt" => "Adopt session",
            "session_handoff" => "Hand off session",
            "session_broadcast" => "Broadcast to sessions",
            "session_release" => "Release session",
            "session_read_message" => "Read session message",
            "session_summary" => "Read session summary",
            "work_dispatch" => "Dispatch work item",
            "session_queue" => "Manage session queue",
            "crew_list" => "List remote crews",
            "worker_capabilities" => "Check worker tools",
            "session_run_queued" => "Run queued message now",
            _ => "",
        },
        "kirocrew-cron" => match tool {
            "cron_list" => "List schedules",
            "cron_add" => "Add schedule",
            "cron_update" => "Update schedule",
            "cron_remove" => "Remove schedule",
            "cron_remove_all" => "Remove all schedules",
            "cron_pause" => "Pause schedule",
            "cron_resume" => "Resume schedule",
            "cron_trigger" => "Run schedule now",
            "cron_secret_request" => "Request schedule secrets",
            _ => "",
        },
        _ => "",
    }
}

// ---------------------------------------------------------------------------
// Python-compatible character/whitespace/regex helpers
// ---------------------------------------------------------------------------

#[inline]
fn is_py_ws(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

#[inline]
fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_ws)
}

#[inline]
fn py_rstrip(s: &str) -> &str {
    s.trim_end_matches(is_py_ws)
}

#[inline]
fn is_py_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Python `re` `\d` (Unicode decimal digit, general category `Nd`).
#[inline]
fn is_unicode_nd(c: char) -> bool {
    if c.is_ascii_digit() {
        return true;
    }
    let cp = c as u32;
    if cp < 0x0660 {
        return false;
    }
    // Unicode Nd ranges (Unicode 15.1 / Python 3.12).
    matches!(
        cp,
        0x0660..=0x0669
            | 0x06F0..=0x06F9
            | 0x07C0..=0x07C9
            | 0x0966..=0x096F
            | 0x09E6..=0x09EF
            | 0x0A66..=0x0A6F
            | 0x0AE6..=0x0AEF
            | 0x0B66..=0x0B6F
            | 0x0BE6..=0x0BEF
            | 0x0C66..=0x0C6F
            | 0x0CE6..=0x0CEF
            | 0x0D66..=0x0D6F
            | 0x0DE6..=0x0DEF
            | 0x0E50..=0x0E59
            | 0x0ED0..=0x0ED9
            | 0x0F20..=0x0F29
            | 0x1040..=0x1049
            | 0x1090..=0x1099
            | 0x17E0..=0x17E9
            | 0x1810..=0x1819
            | 0x1946..=0x194F
            | 0x19D0..=0x19D9
            | 0x1A80..=0x1A89
            | 0x1A90..=0x1A99
            | 0x1B50..=0x1B59
            | 0x1BB0..=0x1BB9
            | 0x1C40..=0x1C49
            | 0x1C50..=0x1C59
            | 0xA620..=0xA629
            | 0xA8D0..=0xA8D9
            | 0xA900..=0xA909
            | 0xA9D0..=0xA9D9
            | 0xA9F0..=0xA9F9
            | 0xAA50..=0xAA59
            | 0xABF0..=0xABF9
            | 0xFF10..=0xFF19
            | 0x104A0..=0x104A9
            | 0x10D30..=0x10D39
            | 0x11066..=0x1106F
            | 0x110F0..=0x110F9
            | 0x11136..=0x1113F
            | 0x111D0..=0x111D9
            | 0x112F0..=0x112F9
            | 0x11450..=0x11459
            | 0x114D0..=0x114D9
            | 0x11650..=0x11659
            | 0x116C0..=0x116C9
            | 0x11730..=0x11739
            | 0x118E0..=0x118E9
            | 0x11950..=0x11959
            | 0x11C50..=0x11C59
            | 0x11D50..=0x11D59
            | 0x11DA0..=0x11DA9
            | 0x11F50..=0x11F59
            | 0x16A60..=0x16A69
            | 0x16AC0..=0x16AC9
            | 0x16B50..=0x16B59
            | 0x1D7CE..=0x1D7FF
            | 0x1E140..=0x1E149
            | 0x1E2F0..=0x1E2F9
            | 0x1E4F0..=0x1E4F9
            | 0x1E950..=0x1E959
            | 0x1FBF0..=0x1FBF9
    )
}

/// Parse a non-empty run of Unicode `Nd` decimal digits as `i64` (matching Python `int()`).
fn parse_unicode_nd_i64(s: &str) -> Option<i64> {
    if s.is_empty() {
        return None;
    }
    let mut acc: i64 = 0;
    for ch in s.chars() {
        let d = unicode_nd_value(ch)?;
        acc = acc.checked_mul(10)?.checked_add(i64::from(d))?;
    }
    Some(acc)
}

fn unicode_nd_value(c: char) -> Option<u32> {
    if c.is_ascii_digit() {
        return Some((c as u32) - ('0' as u32));
    }
    if !is_unicode_nd(c) {
        return None;
    }
    let cp = c as u32;
    let base = match cp {
        0x0660..=0x0669 => 0x0660,
        0x06F0..=0x06F9 => 0x06F0,
        0x07C0..=0x07C9 => 0x07C0,
        0x0966..=0x096F => 0x0966,
        0x09E6..=0x09EF => 0x09E6,
        0x0A66..=0x0A6F => 0x0A66,
        0x0AE6..=0x0AEF => 0x0AE6,
        0x0B66..=0x0B6F => 0x0B66,
        0x0BE6..=0x0BEF => 0x0BE6,
        0x0C66..=0x0C6F => 0x0C66,
        0x0CE6..=0x0CEF => 0x0CE6,
        0x0D66..=0x0D6F => 0x0D66,
        0x0DE6..=0x0DEF => 0x0DE6,
        0x0E50..=0x0E59 => 0x0E50,
        0x0ED0..=0x0ED9 => 0x0ED0,
        0x0F20..=0x0F29 => 0x0F20,
        0x1040..=0x1049 => 0x1040,
        0x1090..=0x1099 => 0x1090,
        0x17E0..=0x17E9 => 0x17E0,
        0x1810..=0x1819 => 0x1810,
        0x1946..=0x194F => 0x1946,
        0x19D0..=0x19D9 => 0x19D0,
        0x1A80..=0x1A89 => 0x1A80,
        0x1A90..=0x1A99 => 0x1A90,
        0x1B50..=0x1B59 => 0x1B50,
        0x1BB0..=0x1BB9 => 0x1BB0,
        0x1C40..=0x1C49 => 0x1C40,
        0x1C50..=0x1C59 => 0x1C50,
        0xA620..=0xA629 => 0xA620,
        0xA8D0..=0xA8D9 => 0xA8D0,
        0xA900..=0xA909 => 0xA900,
        0xA9D0..=0xA9D9 => 0xA9D0,
        0xA9F0..=0xA9F9 => 0xA9F0,
        0xAA50..=0xAA59 => 0xAA50,
        0xABF0..=0xABF9 => 0xABF0,
        0xFF10..=0xFF19 => 0xFF10,
        0x104A0..=0x104A9 => 0x104A0,
        0x10D30..=0x10D39 => 0x10D30,
        0x11066..=0x1106F => 0x11066,
        0x110F0..=0x110F9 => 0x110F0,
        0x11136..=0x1113F => 0x11136,
        0x111D0..=0x111D9 => 0x111D0,
        0x112F0..=0x112F9 => 0x112F0,
        0x11450..=0x11459 => 0x11450,
        0x114D0..=0x114D9 => 0x114D0,
        0x11650..=0x11659 => 0x11650,
        0x116C0..=0x116C9 => 0x116C0,
        0x11730..=0x11739 => 0x11730,
        0x118E0..=0x118E9 => 0x118E0,
        0x11950..=0x11959 => 0x11950,
        0x11C50..=0x11C59 => 0x11C50,
        0x11D50..=0x11D59 => 0x11D50,
        0x11DA0..=0x11DA9 => 0x11DA0,
        0x11F50..=0x11F59 => 0x11F50,
        0x16A60..=0x16A69 => 0x16A60,
        0x16AC0..=0x16AC9 => 0x16AC0,
        0x16B50..=0x16B59 => 0x16B50,
        0x1D7CE..=0x1D7D7 => 0x1D7CE,
        0x1D7D8..=0x1D7E1 => 0x1D7D8,
        0x1D7E2..=0x1D7EB => 0x1D7E2,
        0x1D7EC..=0x1D7F5 => 0x1D7EC,
        0x1D7F6..=0x1D7FF => 0x1D7F6,
        0x1E140..=0x1E149 => 0x1E140,
        0x1E2F0..=0x1E2F9 => 0x1E2F0,
        0x1E4F0..=0x1E4F9 => 0x1E4F0,
        0x1E950..=0x1E959 => 0x1E950,
        0x1FBF0..=0x1FBF9 => 0x1FBF0,
        _ => return None,
    };
    Some(cp - base)
}

/// Collapse runs of Python whitespace to single spaces (like `re.sub(r"\s+", " ", s)`).
fn replace_ws_runs(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for ch in s.chars() {
        if is_py_ws(ch) {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

/// Collapse whitespace and trim ends (like `" ".join(s.split())`).
fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut need_space = false;
    let mut in_word = false;
    for ch in s.chars() {
        if is_py_ws(ch) {
            if in_word {
                need_space = true;
                in_word = false;
            }
        } else {
            if need_space {
                out.push(' ');
                need_space = false;
            }
            out.push(ch);
            in_word = true;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Shell tokenizer & parser (tool_call_title_shell_parse)
// ---------------------------------------------------------------------------

const DISPLAY_SEP: char = '/';
const SHORT_PATH_SKIP: &[&str] = &["build", "dist", "node_modules", "src"];

#[inline]
fn is_bare_reject(c: char) -> bool {
    matches!(
        c,
        '{' | '}' | '*' | '?' | '[' | ']' | '\\' | '~' | '^' | '#' | '$' | '`'
    )
}

fn match_dev_null(chars: &[char], start: usize) -> Option<usize> {
    const DEV_NULL: &[char] = &['/', 'd', 'e', 'v', '/', 'n', 'u', 'l', 'l'];
    if chars.len().saturating_sub(start) >= DEV_NULL.len()
        && &chars[start..start + DEV_NULL.len()] == DEV_NULL
    {
        Some(start + DEV_NULL.len())
    } else {
        None
    }
}

/// Match `(?:2>&1|[12]?>>?\s*/dev/null|&>\s*/dev/null)` starting at `p`,
/// followed by lookahead `(?=\s|\Z)`.
fn match_noise_redirect_body(chars: &[char], p: usize) -> Option<usize> {
    let n = chars.len();
    let end = if p + 4 <= n
        && chars[p] == '2'
        && chars[p + 1] == '>'
        && chars[p + 2] == '&'
        && chars[p + 3] == '1'
    {
        p + 4
    } else if p + 2 <= n && chars[p] == '&' && chars[p + 1] == '>' {
        let mut j = p + 2;
        while j < n && is_py_ws(chars[j]) {
            j += 1;
        }
        match_dev_null(chars, j)?
    } else {
        let mut j = p;
        if j < n && matches!(chars[j], '1' | '2') {
            j += 1;
        }
        if j >= n || chars[j] != '>' {
            return None;
        }
        j += 1;
        if j < n && chars[j] == '>' {
            j += 1;
        }
        while j < n && is_py_ws(chars[j]) {
            j += 1;
        }
        match_dev_null(chars, j)?
    };
    if end == n || is_py_ws(chars[end]) {
        Some(end)
    } else {
        None
    }
}

fn strip_noise_redirects(script: &str) -> String {
    let chars: Vec<char> = script.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(script.len());
    let mut i = 0;
    while i < n {
        let matched = if i == 0 {
            match_noise_redirect_body(&chars, 0).or_else(|| {
                if is_py_ws(chars[0]) {
                    match_noise_redirect_body(&chars, 1)
                } else {
                    None
                }
            })
        } else if is_py_ws(chars[i]) {
            match_noise_redirect_body(&chars, i + 1)
        } else {
            None
        };
        if let Some(end) = matched {
            out.push(' ');
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Tokenize a shell script into words and connectors, or `None` when the script
/// uses anything outside the plain-words grammar.
pub fn tokenize_shell(script: &str) -> Option<Vec<Tok>> {
    let src_str = strip_noise_redirects(script);
    let src: Vec<char> = src_str.chars().collect();
    let n = src.len();
    let mut out: Vec<Tok> = Vec::new();
    let mut word = String::new();
    let mut has_word = false;
    let mut i = 0;

    let flush = |word: &mut String, has_word: &mut bool, out: &mut Vec<Tok>| {
        if *has_word {
            out.push(Tok::Word(std::mem::take(word)));
        }
        word.clear();
        *has_word = false;
    };

    while i < n {
        let ch = src[i];
        if matches!(ch, ' ' | '\t' | '\r') {
            flush(&mut word, &mut has_word, &mut out);
            i += 1;
            continue;
        }
        if ch == '\n' {
            flush(&mut word, &mut has_word, &mut out);
            out.push(Tok::Op(";".to_string()));
            i += 1;
            continue;
        }
        if matches!(ch, '&' | '|' | ';') {
            flush(&mut word, &mut has_word, &mut out);
            if i + 1 < n {
                if ch == '&' && src[i + 1] == '&' {
                    out.push(Tok::Op("&&".to_string()));
                    i += 2;
                    continue;
                }
                if ch == '|' && src[i + 1] == '|' {
                    out.push(Tok::Op("||".to_string()));
                    i += 2;
                    continue;
                }
            }
            if ch == '&' {
                return None;
            }
            out.push(Tok::Op(ch.to_string()));
            i += 1;
            continue;
        }
        if matches!(ch, '<' | '>' | '(' | ')') {
            return None;
        }
        if ch == '\'' {
            let mut end = None;
            let mut j = i + 1;
            while j < n {
                if src[j] == '\'' {
                    end = Some(j);
                    break;
                }
                j += 1;
            }
            let end_idx = end?;
            for &c in &src[i + 1..end_idx] {
                word.push(c);
            }
            has_word = true;
            i = end_idx + 1;
            continue;
        }
        if ch == '"' {
            let mut j = i + 1;
            let mut buf = String::new();
            let mut closed = false;
            while j < n {
                let c = src[j];
                if c == '"' {
                    closed = true;
                    break;
                }
                if matches!(c, '$' | '`') {
                    return None;
                }
                if c == '\\' {
                    if j + 1 < n && matches!(src[j + 1], '"' | '\\') {
                        buf.push(src[j + 1]);
                        j += 2;
                        continue;
                    }
                    return None;
                }
                buf.push(c);
                j += 1;
            }
            if !closed {
                return None;
            }
            word.push_str(&buf);
            has_word = true;
            i = j + 1;
            continue;
        }
        if is_bare_reject(ch) {
            return None;
        }
        word.push(ch);
        has_word = true;
        i += 1;
    }
    flush(&mut word, &mut has_word, &mut out);
    Some(out)
}

/// Split a token sequence on operator tokens into command segments.
pub fn split_segments(tokens: &[Tok]) -> Vec<Vec<String>> {
    let mut segs: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    for t in tokens {
        match t {
            Tok::Op(_) => {
                if !cur.is_empty() {
                    segs.push(std::mem::take(&mut cur));
                }
            }
            Tok::Word(w) => cur.push(w.clone()),
        }
    }
    if !cur.is_empty() {
        segs.push(cur);
    }
    segs
}

/// Last displayable path component, skipping `build`/`dist`/`node_modules`/`src`.
pub fn short_display_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    let mut last: Option<&str> = None;
    for p in trimmed.split(DISPLAY_SEP) {
        if !p.is_empty() && !SHORT_PATH_SKIP.contains(&p) {
            last = Some(p);
        }
    }
    last.unwrap_or(trimmed).to_string()
}

/// True when `s` is non-empty and consists solely of ASCII digits `0-9`.
pub fn is_digits(s: Option<&str>) -> bool {
    match s {
        Some(v) => !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

/// True when `s` looks like a filesystem path (`.`, `..`, relative prefix, or separator).
pub fn is_pathish(s: &str) -> bool {
    s == "."
        || s == ".."
        || s.starts_with("./")
        || s.starts_with("../")
        || s.contains('/')
        || s.contains('\\')
}

/// True when `p` looks like an absolute POSIX, Windows drive, or UNC path.
pub fn is_abs_like(p: &str) -> bool {
    if p.starts_with('/') || p.starts_with("\\\\") {
        return true;
    }
    let bytes = p.as_bytes();
    bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

/// Join `rel` onto `base` with `/` unless `rel` is already absolute or `base` is empty.
pub fn join_paths(base: &str, rel: &str) -> String {
    if is_abs_like(rel) || base.is_empty() {
        return rel.to_string();
    }
    let trimmed = base.trim_end_matches(DISPLAY_SEP);
    let mut out = String::with_capacity(trimmed.len() + 1 + rel.len());
    out.push_str(trimmed);
    out.push(DISPLAY_SEP);
    out.push_str(rel);
    out
}

/// Skip values consumed by `flags_with_vals` and `--flag=value` forms;
/// `--` passes everything after it through.
pub fn skip_flag_values(args: &[String], flags_with_vals: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip_next = false;
    for (i, a) in args.iter().enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }
        if a == "--" {
            out.extend_from_slice(&args[i + 1..]);
            break;
        }
        if a.starts_with("--") && a.contains('=') {
            continue;
        }
        if flags_with_vals.contains(&a.as_str()) {
            if i + 1 < args.len() {
                skip_next = true;
            }
            continue;
        }
        out.push(a.clone());
    }
    out
}

/// Non-flag operands after flag-value skipping.
pub fn positional_operands(args: &[String], flags_with_vals: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut after_dd = false;
    let mut skip_next = false;
    for (i, a) in args.iter().enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }
        if after_dd {
            out.push(a.clone());
            continue;
        }
        if a == "--" {
            after_dd = true;
            continue;
        }
        if a.starts_with("--") && a.contains('=') {
            continue;
        }
        if flags_with_vals.contains(&a.as_str()) {
            if i + 1 < args.len() {
                skip_next = true;
            }
            continue;
        }
        if a.starts_with('-') {
            continue;
        }
        out.push(a.clone());
    }
    out
}

/// First non-flag positional operand, if any.
pub fn first_non_flag_operand(args: &[String], flags_with_vals: &[&str]) -> Option<String> {
    positional_operands(args, flags_with_vals)
        .into_iter()
        .next()
}

/// The sole non-flag positional operand when there is exactly one.
pub fn single_non_flag_operand(args: &[String], flags_with_vals: &[&str]) -> Option<String> {
    let mut ops = positional_operands(args, flags_with_vals);
    if ops.len() == 1 { ops.pop() } else { None }
}

const SED_PURE_FLAGS: &[&str] = &[
    "-n",
    "--quiet",
    "--silent",
    "-E",
    "-r",
    "--regexp-extended",
    "-z",
    "--null-data",
    "-u",
    "--unbuffered",
];

fn sed_range_script_match(script: &str) -> bool {
    let s = script.strip_suffix('\n').unwrap_or(script);
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    if n < 2 {
        return false;
    }
    if !matches!(chars[n - 1], 'p' | 'd') {
        return false;
    }
    let body = &chars[..n - 1];
    let is_addr = |part: &[char]| -> bool {
        if part.len() == 1 && part[0] == '$' {
            return true;
        }
        !part.is_empty() && part.iter().all(|&c| is_unicode_nd(c))
    };
    if let Some(comma) = body.iter().position(|&c| c == ',') {
        is_addr(&body[..comma]) && is_addr(&body[comma + 1..])
    } else {
        is_addr(body)
    }
}

/// True for a pure `s<d>pattern<d>replacement<d>flags` sed script (no `w` or `e` flags).
pub fn is_sed_substitute_script(script: &str) -> bool {
    let chars: Vec<char> = script.chars().collect();
    if chars.len() < 4 || chars[0] != 's' {
        return false;
    }
    let d = chars[1];
    if d.is_ascii_alphanumeric() || d == '\\' || is_py_ws(d) {
        return false;
    }
    let mut i = 2;
    let mut delims = 0;
    while i < chars.len() && delims < 2 {
        let c = chars[i];
        if c == '\\' {
            i += 2;
            continue;
        }
        if c == d {
            delims += 1;
        }
        i += 1;
    }
    if delims != 2 {
        return false;
    }
    let rest: String = chars[i..].iter().collect();
    let rest_no_nl = rest.strip_suffix('\n').unwrap_or(&rest);
    rest_no_nl
        .chars()
        .all(|c| matches!(c, 'g' | 'I' | 'i' | 'p' | '0'..='9'))
}

fn sed_short_cluster_match(a: &str) -> bool {
    let s = a.strip_suffix('\n').unwrap_or(a);
    let Some(rest) = s.strip_prefix('-') else {
        return false;
    };
    !rest.is_empty()
        && rest
            .chars()
            .all(|c| matches!(c, 'n' | 'E' | 'r' | 'z' | 'u'))
}

fn sed_short_cluster_e_match(a: &str) -> bool {
    let s = a.strip_suffix('\n').unwrap_or(a);
    let Some(rest) = s.strip_prefix('-') else {
        return false;
    };
    let Some(prefix) = rest.strip_suffix('e') else {
        return false;
    };
    prefix
        .chars()
        .all(|c| matches!(c, 'n' | 'E' | 'r' | 'z' | 'u'))
}

/// Parse a read-only `sed` invocation into `(scripts, files, quiet)`, or `None`.
pub fn parse_sed_pure(args: &[String]) -> Option<(Vec<String>, Vec<String>, bool)> {
    let mut scripts: Vec<String> = Vec::new();
    let mut operands: Vec<String> = Vec::new();
    let mut quiet = false;
    let mut after_dd = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        i += 1;
        if after_dd {
            operands.push(a.clone());
            continue;
        }
        if a == "--" {
            after_dd = true;
            continue;
        }
        if a == "-e" || a == "--expression" {
            if i >= args.len() {
                return None;
            }
            scripts.push(args[i].clone());
            i += 1;
            continue;
        }
        if let Some(expr) = a.strip_prefix("--expression=") {
            scripts.push(expr.to_string());
            continue;
        }
        if a.starts_with('-') {
            if matches!(a.as_str(), "-n" | "--quiet" | "--silent") {
                quiet = true;
            }
            if SED_PURE_FLAGS.contains(&a.as_str()) {
                continue;
            }
            if sed_short_cluster_match(a) {
                if a.contains('n') {
                    quiet = true;
                }
                continue;
            }
            if sed_short_cluster_e_match(a) {
                if a.contains('n') {
                    quiet = true;
                }
                if i >= args.len() {
                    return None;
                }
                scripts.push(args[i].clone());
                i += 1;
                continue;
            }
            return None;
        }
        operands.push(a.clone());
    }
    if scripts.is_empty() {
        if operands.is_empty() {
            return None;
        }
        scripts.push(operands.remove(0));
    }
    for sc in &scripts {
        if !sed_range_script_match(sc) && !is_sed_substitute_script(sc) {
            return None;
        }
    }
    Some((scripts, operands, quiet))
}

/// Path read by `sed -n <range>p <file>`, or `None`.
pub fn sed_read_path(args: &[String]) -> Option<String> {
    let (scripts, mut files, quiet) = parse_sed_pure(args)?;
    if !quiet || files.len() != 1 || scripts.len() != 1 {
        return None;
    }
    if !scripts[0].ends_with('p') || !sed_range_script_match(&scripts[0]) {
        return None;
    }
    files.pop()
}

/// True when `sed` is used purely as a stdin pipeline filter (no file operands).
pub fn sed_is_pure_filter(args: &[String]) -> bool {
    parse_sed_pure(args).is_some_and(|(_, files, _)| files.is_empty())
}

const AWK_PURE_BUILTINS: &[&str] = &[
    "print", "printf", "length", "substr", "split", "index", "match", "sub", "gsub", "sprintf",
    "toupper", "tolower", "int", "sqrt", "exp", "log", "sin", "cos", "atan2", "rand", "strtonum",
    "if", "while", "for",
];

fn awk_has_side_effect(program: &str) -> bool {
    let chars: Vec<char> = program.chars().collect();
    let n = chars.len();
    if chars.iter().any(|&c| matches!(c, '>' | '|' | '@')) {
        return true;
    }
    if program.contains("getline") {
        return true;
    }
    let check_call_kw = |kw: &[char]| -> bool {
        let m = kw.len();
        if n <= m {
            return false;
        }
        for i in 0..=n - m {
            if &chars[i..i + m] == kw {
                let mut j = i + m;
                while j < n && is_py_ws(chars[j]) {
                    j += 1;
                }
                if j < n && chars[j] == '(' {
                    return true;
                }
            }
        }
        false
    };
    check_call_kw(&['s', 'y', 's', 't', 'e', 'm'])
        || check_call_kw(&['c', 'l', 'o', 's', 'e'])
        || check_call_kw(&['f', 'f', 'l', 'u', 's', 'h'])
}

/// True when an inline `awk` program has no side effects and calls only pure builtins.
pub fn awk_program_is_pure(program: &str) -> bool {
    if awk_has_side_effect(program) {
        return false;
    }
    // Mirror `_AWK_CALL_RE = re.compile(r"([A-Za-z_][A-Za-z0-9_]*)\s*\(")` finditer.
    let chars: Vec<char> = program.chars().collect();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
            let start = i;
            let mut end = i + 1;
            while end < n && is_py_ascii_word(chars[end]) {
                end += 1;
            }
            let mut j = end;
            while j < n && is_py_ws(chars[j]) {
                j += 1;
            }
            if j < n && chars[j] == '(' {
                let name: String = chars[start..end].iter().collect();
                if !AWK_PURE_BUILTINS.contains(&name.as_str()) {
                    return false;
                }
                i = j + 1;
                continue;
            }
            i = end;
        } else {
            i += 1;
        }
    }
    true
}

fn awk_has_script_file(args: &[String]) -> bool {
    args.iter()
        .any(|a| a == "-f" || a == "--file" || a.starts_with("--file="))
}

fn awk_non_flags(args: &[String]) -> Vec<String> {
    skip_flag_values(args, &["-F", "-v", "--field-separator", "--assign"])
        .into_iter()
        .filter(|a| !a.starts_with('-'))
        .collect()
}

/// Data file operand of a pure inline `awk` invocation, or `None`.
pub fn awk_data_file_operand(args: &[String]) -> Option<String> {
    if args.is_empty() || awk_has_script_file(args) {
        return None;
    }
    let non_flags = awk_non_flags(args);
    if non_flags.len() < 2 || !awk_program_is_pure(&non_flags[0]) {
        return None;
    }
    Some(non_flags[1].clone())
}

/// True when `awk` is a pure stdin filter with an inline program.
pub fn awk_is_pure_filter(args: &[String]) -> bool {
    if awk_has_script_file(args) {
        return false;
    }
    let non_flags = awk_non_flags(args);
    non_flags.len() == 1 && awk_program_is_pure(&non_flags[0])
}

/// True for `python`, `python2`, `python3`, `python2.*`, or `python3.*`.
pub fn is_python_command(cmd: &str) -> bool {
    matches!(cmd, "python" | "python2" | "python3")
        || cmd.starts_with("python2.")
        || cmd.starts_with("python3.")
}

/// Target directory operand of `cd`, or `None`.
pub fn cd_target(args: &[String]) -> Option<String> {
    let mut target: Option<String> = None;
    for (i, a) in args.iter().enumerate() {
        if a == "--" {
            return args.get(i + 1).cloned();
        }
        if a == "-L" || a == "-P" || a.starts_with('-') {
            continue;
        }
        target = Some(a.clone());
    }
    target
}

const GREP_VALUE_FLAGS: &[&str] = &[
    "-m",
    "--max-count",
    "-C",
    "--context",
    "-A",
    "--after-context",
    "-B",
    "--before-context",
];

/// Parse `grep`/`egrep`/`fgrep`/`git grep` arguments into a search (or unknown) action.
pub fn parse_grep_like(args: &[String]) -> Value {
    let mut operands: Vec<String> = Vec::new();
    let mut pattern: Option<String> = None;
    let mut after_dd = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if after_dd {
            operands.push(a.clone());
            i += 1;
            continue;
        }
        if a == "--" {
            after_dd = true;
            i += 1;
            continue;
        }
        if matches!(a.as_str(), "-e" | "--regexp" | "-f" | "--file") {
            if i + 1 < args.len() && pattern.is_none() {
                pattern = Some(args[i + 1].clone());
            }
            i += 2;
            continue;
        }
        if GREP_VALUE_FLAGS.contains(&a.as_str()) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        operands.push(a.clone());
        i += 1;
    }
    let has_pattern = pattern.is_some();
    let query = if has_pattern {
        pattern
    } else {
        operands.first().cloned()
    };
    let path_idx = usize::from(!has_pattern);
    let path = operands.get(path_idx).cloned();
    let Some(q) = query else {
        return json!({ "type": "unknown", "cmd": "" });
    };
    let mut action = Map::new();
    action.insert("type".to_string(), Value::String("search".to_string()));
    action.insert("query".to_string(), Value::String(q));
    if let Some(p) = path
        && !p.is_empty()
    {
        action.insert("path".to_string(), Value::String(short_display_path(&p)));
    }
    Value::Object(action)
}

/// Extract `(query, path)` from `fd` arguments.
pub fn parse_fd_query_and_path(tail: &[String]) -> (Option<String>, Option<String>) {
    let non_flags: Vec<String> = skip_flag_values(
        tail,
        &[
            "-t",
            "--type",
            "-e",
            "--extension",
            "-E",
            "--exclude",
            "--search-path",
        ],
    )
    .into_iter()
    .filter(|a| !a.starts_with('-'))
    .collect();
    if non_flags.len() == 1 {
        if is_pathish(&non_flags[0]) {
            return (None, Some(short_display_path(&non_flags[0])));
        }
        return (Some(non_flags[0].clone()), None);
    }
    if non_flags.len() >= 2 {
        return (
            Some(non_flags[0].clone()),
            Some(short_display_path(&non_flags[1])),
        );
    }
    (None, None)
}

const FIND_MUTATING_ACTIONS: &[&str] = &[
    "-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls",
];

/// True when `find` arguments contain a mutating or exec-capable action.
pub fn find_mutates(tail: &[String]) -> bool {
    tail.iter()
        .any(|a| FIND_MUTATING_ACTIONS.contains(&a.as_str()))
}

/// Extract `(query, path)` from `find` arguments.
pub fn parse_find_query_and_path(tail: &[String]) -> (Option<String>, Option<String>) {
    let mut path: Option<String> = None;
    for a in tail {
        if !a.starts_with('-') && !matches!(a.as_str(), "!" | "(" | ")") {
            path = Some(short_display_path(a));
            break;
        }
    }
    let mut query: Option<String> = None;
    for (i, a) in tail.iter().enumerate() {
        if matches!(a.as_str(), "-name" | "-iname" | "-path" | "-regex") {
            if i + 1 < tail.len() {
                query = Some(tail[i + 1].clone());
            }
            break;
        }
    }
    (query, path)
}

const ALWAYS_FORMATTING: &[&str] = &["wc", "tr", "cut", "uniq", "column", "yes", "printf"];

const XARGS_READ_ONLY_TARGETS: &[&str] = &[
    "cat",
    "grep",
    "egrep",
    "fgrep",
    "rg",
    "ag",
    "wc",
    "head",
    "tail",
    "ls",
    "stat",
    "file",
    "echo",
    "sort",
    "uniq",
    "cut",
    "tr",
    "column",
    "md5sum",
    "sha256sum",
    "du",
];

/// True when `sort` arguments write output to a file (`-o`, `--output`, or `-...o...`).
pub fn sort_writes_file(args: &[String]) -> bool {
    args.iter().any(|a| {
        a == "-o"
            || a.starts_with("--output")
            || (a.starts_with('-') && !a.starts_with("--") && a.len() > 1 && a[1..].contains('o'))
    })
}

/// True for ASCII digits with an optional leading `+`.
pub fn is_plus_digits(s: &str) -> bool {
    if let Some(rest) = s.strip_prefix('+') {
        is_digits(Some(rest))
    } else {
        is_digits(Some(s))
    }
}

/// True when `rg` arguments use `--pre` or `--pre-glob`.
pub fn rg_has_preprocessor(args: &[String]) -> bool {
    args.iter().any(|a| {
        a == "--pre" || a == "--pre-glob" || a.starts_with("--pre=") || a.starts_with("--pre-glob=")
    })
}

/// Subcommand executed by `xargs`, or `None` for bare `xargs`.
pub fn xargs_subcommand(tokens: &[String]) -> Option<Vec<String>> {
    if tokens.first().map(String::as_str) != Some("xargs") {
        return None;
    }
    let mut i = 1;
    while i < tokens.len() {
        let t = &tokens[i];
        if t == "--" {
            return if tokens.len() > i + 1 {
                Some(tokens[i + 1..].to_vec())
            } else {
                None
            };
        }
        if !t.starts_with('-') {
            return Some(tokens[i..].to_vec());
        }
        let takes_value = matches!(t.as_str(), "-E" | "-e" | "-I" | "-L" | "-n" | "-P" | "-s");
        i += if takes_value && t.chars().count() == 2 {
            2
        } else {
            1
        };
    }
    None
}

/// True unless `xargs` invokes a read-only target in a read-only mode.
pub fn is_mutating_xargs(tokens: &[String]) -> bool {
    let Some(sub) = xargs_subcommand(tokens) else {
        return false;
    };
    if sub.is_empty() {
        return false;
    }
    let head = sub[0].as_str();
    let tail = &sub[1..];
    if !XARGS_READ_ONLY_TARGETS.contains(&head) {
        return true;
    }
    if head == "rg" {
        return tail.iter().any(|t| t == "--replace" || t == "-r") || rg_has_preprocessor(tail);
    }
    if head == "sort" {
        return sort_writes_file(tail);
    }
    false
}

/// True for small read-only pipeline formatting helpers that may be dropped from titles.
pub fn is_small_formatting_command(tokens: &[String]) -> bool {
    let Some(cmd) = tokens.first().map(String::as_str) else {
        return false;
    };
    if ALWAYS_FORMATTING.contains(&cmd) {
        return true;
    }
    if cmd == "sort" {
        return !sort_writes_file(&tokens[1..]);
    }
    if cmd == "xargs" {
        return !is_mutating_xargs(tokens);
    }
    if cmd == "awk" {
        return awk_is_pure_filter(&tokens[1..]);
    }
    if cmd == "head" {
        if tokens.len() == 1 {
            return true;
        }
        if tokens.len() == 2 {
            return tokens[1].starts_with('-');
        }
        if tokens.len() == 3
            && matches!(tokens[1].as_str(), "-n" | "-c")
            && is_digits(Some(&tokens[2]))
        {
            return true;
        }
        return false;
    }
    if cmd == "tail" {
        if tokens.len() == 1 {
            return true;
        }
        if tokens.len() == 2 {
            return tokens[1].starts_with('-');
        }
        if tokens.len() == 3
            && matches!(tokens[1].as_str(), "-n" | "-c")
            && is_plus_digits(&tokens[2])
        {
            return true;
        }
        return false;
    }
    if cmd == "sed" {
        return sed_is_pure_filter(&tokens[1..]);
    }
    false
}

// ---------------------------------------------------------------------------
// Shell per-segment & whole-script classifier (tool_call_title_shell_classify)
// ---------------------------------------------------------------------------

const GIT_DESTRUCTIVE_FLAGS: &[&str] = &[
    "--force",
    "-f",
    "--force-if-includes",
    "--hard",
    "--mirror",
    "--prune",
    "--delete",
    "-D",
];
const GIT_REF_DELETING_SUBS: &[&str] = &["push", "branch", "tag", "remote"];
const GIT_SUBCOMMANDS: &[&str] = &[
    "status",
    "diff",
    "log",
    "show",
    "add",
    "commit",
    "push",
    "pull",
    "fetch",
    "checkout",
    "switch",
    "branch",
    "rebase",
    "merge",
    "stash",
    "worktree",
    "clone",
    "rev-parse",
    "ls-remote",
    "blame",
    "restore",
    "reset",
    "tag",
    "remote",
    "rm",
    "mv",
];
const GIT_PATHSPEC_SUBS: &[&str] = &[
    "status", "diff", "log", "show", "add", "blame", "restore", "rm", "mv",
];
const GIT_PATHSPEC_AFTER_DD_SUBS: &[&str] = &["checkout", "reset"];
const GIT_GLOBAL_FLAGS_WITH_VALS: &[&str] = &["-C", "--git-dir", "--work-tree"];
const GIT_GLOBAL_FLAGS_BARE: &[&str] = &[
    "--no-pager",
    "-P",
    "--no-replace-objects",
    "--literal-pathspecs",
    "--glob-pathspecs",
    "--noglob-pathspecs",
    "--icase-pathspecs",
];
const GIT_SUB_FLAGS_WITH_VALS: &[&str] = &[
    "-m",
    "--message",
    "-C",
    "-c",
    "--author",
    "--date",
    "-b",
    "-B",
    "-u",
    "--set-upstream",
    "-M",
    "-S",
    "-G",
    "--since",
    "--until",
    "--grep",
    "-L",
    "--format",
    "--pretty",
    "-n",
    "--max-count",
    "--depth",
    "-o",
    "--origin",
];
const NODE_PMS: &[&str] = &["npm", "pnpm", "yarn", "bun"];
const LINTERS: &[&str] = &[
    "eslint",
    "flake8",
    "ruff",
    "mypy",
    "black",
    "prettier",
    "isort",
    "pylint",
    "stylelint",
];
const TEST_RUNNERS: &[&str] = &["pytest", "vitest", "jest", "mocha"];
const NPX_PASSTHROUGH: &[&str] = &[
    "vitest",
    "jest",
    "mocha",
    "tsc",
    "eslint",
    "prettier",
    "stylelint",
];
const CURL_FLAGS_WITH_VALS: &[&str] = &[
    "-X",
    "--request",
    "-H",
    "--header",
    "-d",
    "--data",
    "--data-raw",
    "--data-binary",
    "--data-urlencode",
    "-F",
    "--form",
    "-o",
    "--output",
    "-u",
    "--user",
    "-A",
    "--user-agent",
    "-e",
    "--referer",
    "-b",
    "--cookie",
    "-c",
    "--cookie-jar",
    "-m",
    "--max-time",
    "--connect-timeout",
    "-w",
    "--write-out",
    "--retry",
    "--retry-delay",
    "-T",
    "--upload-file",
    "-x",
    "--proxy",
    "--url",
    "-K",
    "--config",
    "--cacert",
    "--cert",
    "--key",
    "--resolve",
    "--limit-rate",
    "--json",
    "--form-string",
    "--data-ascii",
];
const CURL_FETCH_METHODS: &[&str] = &["GET", "HEAD"];
const CURL_LOCAL_IO_FLAGS: &[&str] = &[
    "-T",
    "--upload-file",
    "-o",
    "--output",
    "-O",
    "--remote-name",
    "--remote-name-all",
    "-J",
    "--remote-header-name",
    "--output-dir",
    "--create-dirs",
    "-c",
    "--cookie-jar",
    "-D",
    "--dump-header",
    "-K",
    "--config",
];
const CURL_BODY_FLAGS: &[&str] = &[
    "-d",
    "--data",
    "--data-raw",
    "--data-binary",
    "--data-urlencode",
    "--data-ascii",
    "-F",
    "--form",
    "--form-string",
    "--json",
];
const GH_FLAGS_WITH_VALS: &[&str] = &[
    "-R",
    "--repo",
    "-F",
    "--field",
    "-f",
    "--raw-field",
    "-H",
    "--header",
    "-q",
    "--jq",
    "-t",
    "--template",
    "-L",
    "--limit",
    "-s",
    "--state",
    "-l",
    "--label",
    "-a",
    "--assignee",
    "-A",
    "--author",
    "-S",
    "--search",
    "-b",
    "--body",
    "-B",
    "--body-file",
    "--title",
    "-X",
    "--method",
    "--json",
];
const GH_API_MUTATING_FLAGS: &[&str] = &[
    "-X",
    "--method",
    "-f",
    "--raw-field",
    "-F",
    "--field",
    "--input",
];

fn unknown(tokens: &[String]) -> Value {
    json!({ "type": "unknown", "cmd": tokens.join(" ") })
}

fn read_action(path: String) -> Value {
    json!({ "type": "read", "path": path })
}

fn list_action(path: Option<String>) -> Value {
    match path {
        Some(p) if !p.is_empty() => json!({ "type": "list_files", "path": p }),
        _ => json!({ "type": "list_files" }),
    }
}

fn search_action(query: Option<String>, path: Option<String>, tokens: &[String]) -> Value {
    let Some(q) = query else {
        return unknown(tokens);
    };
    let mut action = Map::new();
    action.insert("type".to_string(), Value::String("search".to_string()));
    action.insert("query".to_string(), Value::String(q));
    if let Some(p) = path
        && !p.is_empty()
    {
        action.insert("path".to_string(), Value::String(p));
    }
    Value::Object(action)
}

fn head_tail_read(tail: &[String], allow_plus: bool) -> Option<String> {
    let valid = |s: &str| {
        if allow_plus {
            is_plus_digits(s)
        } else {
            is_digits(Some(s))
        }
    };
    let mut has_valid_n = false;
    if let Some(first) = tail.first() {
        if first == "-n" {
            has_valid_n = tail.len() > 1 && valid(&tail[1]);
        } else if let Some(rest) = first.strip_prefix("-n") {
            has_valid_n = valid(rest);
        }
    }
    if has_valid_n {
        let mut candidates: Vec<&str> = Vec::new();
        let mut i = 0;
        while i < tail.len() {
            if i == 0 && tail[i] == "-n" && i + 1 < tail.len() && valid(&tail[i + 1]) {
                i += 2;
                continue;
            }
            candidates.push(&tail[i]);
            i += 1;
        }
        if let Some(p) = candidates.into_iter().find(|c| !c.starts_with('-'))
            && !p.is_empty()
        {
            return Some(p.to_string());
        }
    }
    if tail.len() == 1 && !tail[0].starts_with('-') {
        return Some(tail[0].clone());
    }
    None
}

/// Extract display hostname from a URL-like token, or `None`.
pub fn host_of(url: &str) -> Option<String> {
    let chars: Vec<char> = url.chars().collect();
    let n = chars.len();
    let mut i = 0;

    // Optional scheme: `(?:[a-z][a-z0-9+.-]*://)?`
    if i < n && chars[i].is_ascii_lowercase() {
        let mut j = i + 1;
        while j < n
            && (chars[j].is_ascii_lowercase()
                || chars[j].is_ascii_digit()
                || matches!(chars[j], '+' | '.' | '-'))
        {
            j += 1;
        }
        if j + 2 < n && chars[j] == ':' && chars[j + 1] == '/' && chars[j + 2] == '/' {
            i = j + 3;
        }
    }

    // Optional userinfo: `(?:[^@/\s]+@)?`
    {
        let mut j = i;
        while j < n && chars[j] != '@' && chars[j] != '/' && !is_py_ws(chars[j]) {
            j += 1;
        }
        if j > i && j < n && chars[j] == '@' {
            i = j + 1;
        }
    }

    // Host: `([A-Za-z0-9.-]+)`
    let host_start = i;
    while i < n && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '.' | '-')) {
        i += 1;
    }
    if i == host_start {
        return None;
    }
    let host: String = chars[host_start..i].iter().collect();

    // Optional port: `(?::[0-9]+)?`
    if i < n && chars[i] == ':' {
        let port_start = i + 1;
        let mut j = port_start;
        while j < n && chars[j].is_ascii_digit() {
            j += 1;
        }
        if j == port_start {
            return None;
        }
        i = j;
    }

    // Trailing boundary: `(?:[/?#]|\Z)`
    if i < n && !matches!(chars[i], '/' | '?' | '#') {
        return None;
    }

    if host.contains('.') || host == "localhost" {
        Some(host)
    } else {
        None
    }
}

fn long_flag_name(t: &str) -> &str {
    if t.starts_with("--")
        && let Some(eq) = t.find('=')
    {
        return &t[..eq];
    }
    t
}

fn git_short_cluster_fd(t: &str) -> bool {
    let s = t.strip_suffix('\n').unwrap_or(t);
    let Some(rest) = s.strip_prefix('-') else {
        return false;
    };
    !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_alphabetic())
        && rest.bytes().any(|b| b == b'f' || b == b'D')
}

/// Classify a `git` command segment.
pub fn classify_git(tokens: &[String]) -> Value {
    let mut idx = 1;
    while idx < tokens.len() && tokens[idx].starts_with('-') {
        let t = tokens[idx].as_str();
        if GIT_GLOBAL_FLAGS_WITH_VALS.contains(&t) {
            idx += 2;
            continue;
        }
        if GIT_GLOBAL_FLAGS_BARE.contains(&t)
            || t.starts_with("--git-dir=")
            || t.starts_with("--work-tree=")
        {
            idx += 1;
            continue;
        }
        return unknown(tokens);
    }
    if idx >= tokens.len() {
        return unknown(tokens);
    }
    let sub = tokens[idx].as_str();
    let sub_tail = &tokens[idx + 1..];
    if sub == "grep" {
        let a = parse_grep_like(sub_tail);
        return if a.get("type").and_then(Value::as_str) == Some("unknown") {
            unknown(tokens)
        } else {
            a
        };
    }
    if sub == "ls-files" {
        let p = first_non_flag_operand(
            sub_tail,
            &["--exclude", "--exclude-from", "--pathspec-from-file"],
        );
        return list_action(p.filter(|s| !s.is_empty()).map(|s| short_display_path(&s)));
    }
    if !GIT_SUBCOMMANDS.contains(&sub) {
        return unknown(tokens);
    }
    for t in sub_tail {
        if t == "--" {
            break;
        }
        let flag = long_flag_name(t);
        if GIT_DESTRUCTIVE_FLAGS.contains(&flag) || flag.starts_with("--force-with-lease") {
            return unknown(tokens);
        }
        if flag == "-d" && GIT_REF_DELETING_SUBS.contains(&sub) {
            return unknown(tokens);
        }
        if git_short_cluster_fd(t) {
            return unknown(tokens);
        }
        if GIT_REF_DELETING_SUBS.contains(&sub) && (t.starts_with(':') || t.starts_with('+')) {
            return unknown(tokens);
        }
    }
    if sub == "stash"
        && matches!(
            sub_tail.first().map(String::as_str),
            Some("drop") | Some("clear")
        )
    {
        return unknown(tokens);
    }
    let dd = sub_tail.iter().position(|t| t == "--");
    let candidates: Vec<String> = if GIT_PATHSPEC_SUBS.contains(&sub) {
        match dd {
            Some(pos) => sub_tail[pos + 1..].to_vec(),
            None => positional_operands(sub_tail, GIT_SUB_FLAGS_WITH_VALS),
        }
    } else if GIT_PATHSPEC_AFTER_DD_SUBS.contains(&sub)
        && let Some(pos) = dd
    {
        sub_tail[pos + 1..].to_vec()
    } else {
        Vec::new()
    };
    let path = candidates.into_iter().find(|c| {
        is_pathish(c)
            && !c.contains("..")
            && !(c.starts_with("origin/") || c.starts_with("upstream/") || c.starts_with("refs/"))
    });
    let mut action = Map::new();
    action.insert("type".to_string(), Value::String("git".to_string()));
    action.insert("sub".to_string(), Value::String(sub.to_string()));
    if let Some(p) = path
        && !p.is_empty()
    {
        action.insert("path".to_string(), Value::String(short_display_path(&p)));
    }
    Value::Object(action)
}

/// Classify a Node package-manager command (`npm`, `pnpm`, `yarn`, `bun`).
pub fn classify_node_pm(tokens: &[String]) -> Value {
    let head = tokens[0].as_str();
    let tail = &tokens[1..];
    let ops = positional_operands(tail, &[]);
    let Some(sub) = ops.first().map(String::as_str) else {
        return if head == "yarn" {
            json!({ "type": "install" })
        } else {
            unknown(tokens)
        };
    };
    if matches!(sub, "install" | "i" | "add" | "ci") {
        return json!({ "type": "install" });
    }
    if matches!(sub, "test" | "t") {
        return json!({ "type": "test" });
    }
    if matches!(sub, "run" | "run-script") {
        return match ops.get(1) {
            Some(name) if !name.is_empty() => json!({ "type": "script", "name": name }),
            _ => unknown(tokens),
        };
    }
    if sub == "build" {
        return json!({ "type": "build" });
    }
    if sub == "lint" {
        return json!({ "type": "lint" });
    }
    unknown(tokens)
}

/// Classify developer tool invocations (`pip`, `uv`, `poetry`, `cargo`, `go`, `make`, `tsc`).
pub fn classify_tool(tokens: &[String]) -> Value {
    let head = tokens[0].as_str();
    let tail = &tokens[1..];
    let ops = positional_operands(tail, &[]);
    let op0 = ops.first().map(String::as_str);
    let op1 = ops.get(1).map(String::as_str);
    if matches!(head, "pip" | "pip3") {
        return if op0 == Some("install") {
            json!({ "type": "install" })
        } else {
            unknown(tokens)
        };
    }
    if head == "uv" {
        if matches!(op0, Some("sync") | Some("add"))
            || (op0 == Some("pip") && op1 == Some("install"))
        {
            return json!({ "type": "install" });
        }
        if op0 == Some("run")
            && let Some(r) = op1
            && !r.is_empty()
        {
            return if TEST_RUNNERS.contains(&r) {
                json!({ "type": "test" })
            } else {
                json!({ "type": "script", "name": r })
            };
        }
        return unknown(tokens);
    }
    if head == "poetry" {
        if op0 == Some("install") {
            return json!({ "type": "install" });
        }
        if op0 == Some("run")
            && let Some(r) = op1
            && !r.is_empty()
        {
            return if TEST_RUNNERS.contains(&r) {
                json!({ "type": "test" })
            } else {
                json!({ "type": "script", "name": r })
            };
        }
        return unknown(tokens);
    }
    if head == "cargo" {
        return match op0 {
            Some("add" | "fetch") => json!({ "type": "install" }),
            Some("test") => json!({ "type": "test" }),
            Some("build") => json!({ "type": "build" }),
            Some("clippy" | "fmt") => json!({ "type": "lint" }),
            _ => unknown(tokens),
        };
    }
    if head == "go" {
        return match op0 {
            Some("test") => json!({ "type": "test" }),
            Some("build") => json!({ "type": "build" }),
            Some("vet") => json!({ "type": "lint" }),
            Some("mod") if matches!(op1, Some("download" | "tidy")) => {
                json!({ "type": "install" })
            }
            _ => unknown(tokens),
        };
    }
    if head == "make" {
        return match op0 {
            Some(name) if !name.is_empty() => json!({ "type": "script", "name": name }),
            _ => json!({ "type": "build" }),
        };
    }
    if head == "tsc" {
        return json!({ "type": "build" });
    }
    unknown(tokens)
}

fn gh_glued_mutating(t: &str) -> bool {
    let mut chars = t.chars();
    let Some('-') = chars.next() else {
        return false;
    };
    let Some(flag) = chars.next() else {
        return false;
    };
    if !matches!(flag, 'X' | 'f' | 'F') {
        return false;
    }
    matches!(chars.next(), Some(c) if c != '\n')
}

/// Classify a GitHub CLI (`gh`) invocation.
pub fn classify_gh(tokens: &[String]) -> Value {
    if tokens.get(1).map(String::as_str) == Some("api")
        && tokens[2..]
            .iter()
            .any(|t| GH_API_MUTATING_FLAGS.contains(&long_flag_name(t)) || gh_glued_mutating(t))
    {
        return unknown(tokens);
    }
    let ops = positional_operands(&tokens[1..], GH_FLAGS_WITH_VALS);
    if ops.is_empty() {
        return unknown(tokens);
    }
    let op1 = ops.get(1).map(String::as_str);
    if ops[0] == "api" {
        let Some(p) = op1 else {
            return unknown(tokens);
        };
        if p.is_empty() {
            return unknown(tokens);
        }
        let seg = p
            .trim_start_matches(DISPLAY_SEP)
            .split(DISPLAY_SEP)
            .next()
            .unwrap_or("");
        return if !seg.is_empty() {
            json!({ "type": "github_api", "path": seg })
        } else {
            unknown(tokens)
        };
    }
    let Some(verb) = op1 else {
        return unknown(tokens);
    };
    if verb.is_empty() {
        return unknown(tokens);
    }
    let mut action = Map::new();
    action.insert("type".to_string(), Value::String("github".to_string()));
    action.insert("noun".to_string(), Value::String(ops[0].clone()));
    action.insert("verb".to_string(), Value::String(verb.to_string()));
    if let Some(target) = ops.get(2)
        && !target.is_empty()
    {
        action.insert("target".to_string(), Value::String(target.clone()));
    }
    Value::Object(action)
}

fn curl_short_cluster(t: &str) -> bool {
    let s = t.strip_suffix('\n').unwrap_or(t);
    let Some(rest) = s.strip_prefix('-') else {
        return false;
    };
    rest.len() >= 2 && rest.bytes().all(|b| b.is_ascii_alphabetic())
}

fn curl_attached_value(t: &str) -> bool {
    let Some(rest) = t.strip_prefix('-') else {
        return false;
    };
    for c in rest.chars() {
        if c.is_ascii_alphabetic() {
            continue;
        }
        return c != '-';
    }
    false
}

fn curl_form_file(val: &str) -> bool {
    if val.starts_with('@') || val.starts_with('<') {
        return true;
    }
    val.contains("=@") || val.contains("=<")
}

fn curl_urlencode_file(val: &str) -> bool {
    for c in val.chars() {
        if c == '@' {
            return true;
        }
        if c == '=' {
            return false;
        }
    }
    false
}

/// Classify a `curl` invocation.
pub fn classify_curl(tokens: &[String]) -> Value {
    let tail = &tokens[1..];
    let mut method: Option<String> = None;
    let mut sends_body = false;
    for (i, t) in tail.iter().enumerate() {
        let eq_pos = if t.starts_with("--") {
            t.find('=')
        } else {
            None
        };
        let flag = match eq_pos {
            Some(pos) => &t[..pos],
            None => t.as_str(),
        };
        if CURL_LOCAL_IO_FLAGS.contains(&flag) {
            return unknown(tokens);
        }
        if curl_short_cluster(t)
            && t[1..]
                .chars()
                .any(|c| matches!(c, 'T' | 'o' | 'O' | 'J' | 'c' | 'D' | 'K'))
        {
            return unknown(tokens);
        }
        if curl_attached_value(t) {
            let leading = t[1..].chars().take_while(char::is_ascii_alphabetic);
            if leading
                .into_iter()
                .any(|c| matches!(c, 'T' | 'o' | 'O' | 'J' | 'c' | 'D' | 'K' | 'd' | 'F' | 'X'))
            {
                return unknown(tokens);
            }
        }
        if CURL_BODY_FLAGS.contains(&flag) {
            let val = match eq_pos {
                Some(pos) => &t[pos + 1..],
                None => tail.get(i + 1).map_or("", String::as_str),
            };
            if val.starts_with('@')
                || (matches!(flag, "-F" | "--form") && curl_form_file(val))
                || (flag == "--data-urlencode" && curl_urlencode_file(val))
            {
                return unknown(tokens);
            }
            sends_body = true;
        }
        if method.is_none() && matches!(flag, "-X" | "--request") {
            let nxt = match eq_pos {
                Some(pos) => Some(&t[pos + 1..]),
                None => tail.get(i + 1).map(String::as_str),
            };
            method = nxt.map(str::to_uppercase);
        }
    }
    if method.is_none() && sends_body {
        method = Some("POST".to_string());
    }
    let ops = positional_operands(tail, CURL_FLAGS_WITH_VALS);
    for op in ops {
        if let Some(host) = host_of(&op) {
            let mut action = Map::new();
            action.insert("type".to_string(), Value::String("fetch".to_string()));
            action.insert("host".to_string(), Value::String(host));
            if let Some(m) = method
                && !m.is_empty()
                && !CURL_FETCH_METHODS.contains(&m.as_str())
            {
                action.insert("method".to_string(), Value::String(m));
            }
            return Value::Object(action);
        }
    }
    unknown(tokens)
}

/// Classify a single shell pipeline segment.
pub fn summarize_segment(segment: &[String], single: bool) -> Value {
    if segment.is_empty() {
        return unknown(segment);
    }
    let tokens = if segment[0] == "npx"
        && let Some(next) = segment.get(1)
        && NPX_PASSTHROUGH.contains(&next.as_str())
    {
        &segment[1..]
    } else {
        segment
    };
    let head = tokens[0].as_str();
    let tail = &tokens[1..];
    if matches!(head, "ls" | "eza" | "exa") {
        let flags: &[&str] = if head == "ls" {
            &[
                "-I",
                "-w",
                "--block-size",
                "--format",
                "--time-style",
                "--color",
                "--quoting-style",
            ]
        } else {
            &[
                "-I",
                "--ignore-glob",
                "--color",
                "--sort",
                "--time-style",
                "--time",
            ]
        };
        let p = first_non_flag_operand(tail, flags);
        return list_action(p.filter(|s| !s.is_empty()).map(|s| short_display_path(&s)));
    }
    if head == "tree" {
        let p = first_non_flag_operand(
            tail,
            &["-L", "-P", "-I", "--charset", "--filelimit", "--sort"],
        );
        return list_action(p.filter(|s| !s.is_empty()).map(|s| short_display_path(&s)));
    }
    if head == "du" {
        let p = first_non_flag_operand(
            tail,
            &[
                "-d",
                "--max-depth",
                "-B",
                "--block-size",
                "--exclude",
                "--time-style",
            ],
        );
        return list_action(p.filter(|s| !s.is_empty()).map(|s| short_display_path(&s)));
    }
    if matches!(head, "rg" | "rga" | "ripgrep-all") {
        if rg_has_preprocessor(tail) {
            return unknown(tokens);
        }
        let has_files = tail.iter().any(|t| t == "--files");
        let non_flags: Vec<String> = skip_flag_values(
            tail,
            &[
                "-g",
                "--glob",
                "--iglob",
                "-t",
                "--type",
                "--type-add",
                "--type-not",
                "-m",
                "--max-count",
                "-A",
                "-B",
                "-C",
                "--context",
                "--max-depth",
                "-e",
                "--regexp",
            ],
        )
        .into_iter()
        .filter(|a| !a.starts_with('-'))
        .collect();
        if has_files {
            let first = non_flags.first().filter(|s| !s.is_empty());
            return list_action(first.map(|s| short_display_path(s)));
        }
        let e_idx = tail.iter().position(|a| a == "-e" || a == "--regexp");
        let query = match e_idx {
            Some(idx) => tail.get(idx + 1).cloned(),
            None => non_flags.first().cloned(),
        };
        let path = match e_idx {
            Some(_) => non_flags.first().cloned(),
            None => non_flags.get(1).cloned(),
        };
        return search_action(
            query,
            path.filter(|s| !s.is_empty())
                .map(|s| short_display_path(&s)),
            tokens,
        );
    }
    if head == "git" {
        return classify_git(tokens);
    }
    if head == "fd" {
        if tail.iter().any(|t| {
            matches!(t.as_str(), "-x" | "-X" | "--exec" | "--exec-batch")
                || t.starts_with("--exec=")
                || t.starts_with("--exec-batch=")
        }) {
            return unknown(tokens);
        }
        let (query, path) = parse_fd_query_and_path(tail);
        if let Some(q) = query {
            let mut action = Map::new();
            action.insert("type".to_string(), Value::String("search".to_string()));
            action.insert("query".to_string(), Value::String(q));
            if let Some(p) = path
                && !p.is_empty()
            {
                action.insert("path".to_string(), Value::String(p));
            }
            return Value::Object(action);
        }
        return list_action(path);
    }
    if head == "find" {
        if find_mutates(tail) {
            return unknown(tokens);
        }
        let (query, path) = parse_find_query_and_path(tail);
        if let Some(q) = query {
            let mut action = Map::new();
            action.insert("type".to_string(), Value::String("search".to_string()));
            action.insert("query".to_string(), Value::String(q));
            if let Some(p) = path
                && !p.is_empty()
            {
                action.insert("path".to_string(), Value::String(p));
            }
            return Value::Object(action);
        }
        return list_action(path);
    }
    if matches!(head, "grep" | "egrep" | "fgrep") {
        let a = parse_grep_like(tail);
        return if a.get("type").and_then(Value::as_str) == Some("unknown") {
            unknown(tokens)
        } else {
            a
        };
    }
    if matches!(head, "ag" | "ack" | "pt") {
        let non_flags: Vec<String> = skip_flag_values(
            tail,
            &[
                "-G",
                "-g",
                "--file-search-regex",
                "--ignore-dir",
                "--ignore-file",
                "--path-to-ignore",
            ],
        )
        .into_iter()
        .filter(|a| !a.starts_with('-'))
        .collect();
        let second = non_flags.get(1).filter(|s| !s.is_empty());
        return search_action(
            non_flags.first().cloned(),
            second.map(|s| short_display_path(s)),
            tokens,
        );
    }
    if head == "cat" {
        return match single_non_flag_operand(tail, &[]) {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if matches!(head, "bat" | "batcat") {
        let p = single_non_flag_operand(
            tail,
            &[
                "--theme",
                "--language",
                "--style",
                "--terminal-width",
                "--tabs",
                "--line-range",
                "--map-syntax",
            ],
        );
        return match p {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if head == "less" {
        let p = single_non_flag_operand(
            tail,
            &[
                "-p",
                "-P",
                "-x",
                "-y",
                "-z",
                "-j",
                "--pattern",
                "--prompt",
                "--tabs",
                "--shift",
                "--jump-target",
            ],
        );
        return match p {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if head == "more" {
        return match single_non_flag_operand(tail, &[]) {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if head == "head" {
        return match head_tail_read(tail, false) {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if head == "tail" {
        return match head_tail_read(tail, true) {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if head == "awk" {
        return match awk_data_file_operand(tail) {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if head == "nl" {
        let p = skip_flag_values(tail, &["-s", "-w", "-v", "-i", "-b"])
            .into_iter()
            .find(|a| !a.starts_with('-'));
        return match p {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if head == "sed" {
        return match sed_read_path(tail) {
            Some(p) if !p.is_empty() => read_action(p),
            _ => unknown(tokens),
        };
    }
    if NODE_PMS.contains(&head) {
        return classify_node_pm(tokens);
    }
    if TEST_RUNNERS.contains(&head) {
        return json!({ "type": "test" });
    }
    if head == "gh" {
        return classify_gh(tokens);
    }
    if head == "curl" {
        return classify_curl(tokens);
    }
    if matches!(head, "echo" | "printf") {
        return if single {
            json!({ "type": "print" })
        } else {
            unknown(tokens)
        };
    }
    if is_python_command(head) {
        if tail.first().map(String::as_str) == Some("-m")
            && tail.get(1).map(String::as_str) == Some("pytest")
        {
            return json!({ "type": "test" });
        }
        return unknown(tokens);
    }
    if LINTERS.contains(&head) {
        return json!({ "type": "lint" });
    }
    classify_tool(tokens)
}

/// Strip outer `bash -c`/`sh -lc` or leading `yes`/`no` pipe wrappers.
pub fn strip_wrapper(segments: Vec<Vec<String>>) -> Option<Vec<Vec<String>>> {
    if segments.len() == 1 {
        let seg = &segments[0];
        if seg.len() == 3
            && matches!(seg[0].as_str(), "bash" | "zsh" | "sh")
            && matches!(seg[1].as_str(), "-c" | "-lc")
        {
            let inner = tokenize_shell(&seg[2])?;
            return strip_wrapper(split_segments(&inner));
        }
    }
    if segments.len() >= 2
        && segments[0].len() == 1
        && matches!(segments[0][0].as_str(), "yes" | "y" | "no" | "n")
    {
        return Some(segments[1..].to_vec());
    }
    Some(segments)
}

/// True when the segment begins with a `VAR=value` environment assignment.
pub fn has_env_prefix(seg: &[String]) -> bool {
    let Some(first) = seg.first() else {
        return false;
    };
    let Some(eq) = first.find('=') else {
        return false;
    };
    let name = &first[..eq];
    let mut chars = name.chars();
    let Some(first_c) = chars.next() else {
        return false;
    };
    (first_c.is_ascii_alphabetic() || first_c == '_') && chars.all(is_py_ascii_word)
}

fn starts_with_word_or_end(cmd: &str, word: &str) -> bool {
    let Some(rest) = cmd.strip_prefix(word) else {
        return false;
    };
    rest.is_empty() || rest.chars().next().is_some_and(is_py_ws)
}

fn is_bare_nl_cmd(cmd: &str) -> bool {
    let Some(mut rest) = cmd.strip_prefix("nl") else {
        return false;
    };
    while !rest.is_empty() {
        let ws_len = rest
            .chars()
            .take_while(|&c| is_py_ws(c))
            .map(char::len_utf8)
            .sum::<usize>();
        if ws_len == 0 {
            return false;
        }
        rest = &rest[ws_len..];
        let Some(after_dash) = rest.strip_prefix('-') else {
            return false;
        };
        let flag_len = after_dash
            .chars()
            .take_while(|&c| !is_py_ws(c))
            .map(char::len_utf8)
            .sum::<usize>();
        if flag_len == 0 {
            return false;
        }
        rest = &after_dash[flag_len..];
    }
    true
}

/// Drop a leading `echo`, a `cd` followed by something, `true`, or bare `nl -flags`.
pub fn simplify_once(actions: &[Value]) -> Option<Vec<Value>> {
    if actions.len() <= 1 {
        return None;
    }
    fn is_unknown(a: &Value) -> bool {
        a.get("type").and_then(Value::as_str) == Some("unknown")
    }
    fn cmd_of(a: &Value) -> &str {
        a.get("cmd").and_then(Value::as_str).unwrap_or("")
    }
    if is_unknown(&actions[0]) && starts_with_word_or_end(cmd_of(&actions[0]), "echo") {
        return Some(actions[1..].to_vec());
    }
    if let Some(cd_idx) = actions
        .iter()
        .position(|a| is_unknown(a) && starts_with_word_or_end(cmd_of(a), "cd"))
        && actions.len() > cd_idx + 1
    {
        let mut next = Vec::with_capacity(actions.len() - 1);
        next.extend_from_slice(&actions[..cd_idx]);
        next.extend_from_slice(&actions[cd_idx + 1..]);
        return Some(next);
    }
    if let Some(true_idx) = actions
        .iter()
        .position(|a| is_unknown(a) && cmd_of(a) == "true")
    {
        let mut next = Vec::with_capacity(actions.len() - 1);
        next.extend_from_slice(&actions[..true_idx]);
        next.extend_from_slice(&actions[true_idx + 1..]);
        return Some(next);
    }
    if let Some(nl_idx) = actions
        .iter()
        .position(|a| is_unknown(a) && is_bare_nl_cmd(cmd_of(a)))
    {
        let mut next = Vec::with_capacity(actions.len() - 1);
        next.extend_from_slice(&actions[..nl_idx]);
        next.extend_from_slice(&actions[nl_idx + 1..]);
        return Some(next);
    }
    None
}

/// Classify a full shell script into `(main_action, more_count)`, or `None`.
pub fn classify_shell_command(script: &str) -> Option<(Value, usize)> {
    let tokens = tokenize_shell(script)?;
    let mut segments = strip_wrapper(split_segments(&tokens))?;
    if segments.is_empty() {
        return None;
    }
    if segments.iter().any(|seg| has_env_prefix(seg)) {
        return None;
    }
    let multi = segments.len() > 1;
    if multi {
        segments.retain(|s| !is_small_formatting_command(s));
    }
    if segments.is_empty() {
        return None;
    }
    let mut actions: Vec<Value> = Vec::new();
    let mut cwd: Option<String> = None;
    for seg in &segments {
        if seg.first().map(String::as_str) == Some("cd") {
            if let Some(d) = cd_target(&seg[1..])
                && !d.is_empty()
            {
                cwd = Some(match cwd {
                    Some(base) => join_paths(&base, &d),
                    None => d,
                });
            }
            continue;
        }
        let mut action = summarize_segment(seg, !multi);
        if action.get("type").and_then(Value::as_str) == Some("read")
            && let Some(ref c) = cwd
            && let Some(obj) = action.as_object_mut()
            && let Some(p) = obj.get("path").and_then(Value::as_str).map(str::to_string)
        {
            obj.insert("path".to_string(), Value::String(join_paths(c, &p)));
        }
        actions.push(action);
    }
    if actions.len() > 1 {
        actions.retain(|a| {
            !(a.get("type").and_then(Value::as_str) == Some("unknown")
                && a.get("cmd").and_then(Value::as_str) == Some("true"))
        });
        while let Some(nxt) = simplify_once(&actions) {
            actions = nxt;
        }
    }
    let mut deduped: Vec<Value> = Vec::new();
    for a in actions {
        if deduped.last() != Some(&a) {
            deduped.push(a);
        }
    }
    if deduped.is_empty()
        || deduped
            .iter()
            .any(|a| a.get("type").and_then(Value::as_str) == Some("unknown"))
    {
        return None;
    }
    let more = deduped.len() - 1;
    let mut main = deduped.swap_remove(0);
    if main.get("type").and_then(Value::as_str) == Some("read")
        && let Some(obj) = main.as_object_mut()
        && let Some(p) = obj.get("path").and_then(Value::as_str).map(str::to_string)
    {
        obj.insert("path".to_string(), Value::String(short_display_path(&p)));
    }
    Some((main, more))
}

// ---------------------------------------------------------------------------
// Native & MCP classifiers (tool_call_title)
// ---------------------------------------------------------------------------

const NATIVE_TOOL_NAMES: &[&str] = &[
    "fs_read",
    "fs_write",
    "read",
    "write",
    "edit",
    "glob",
    "grep",
    "web_fetch",
    "web_search",
    "Read",
    "Write",
    "Edit",
    "Glob",
    "Grep",
    "WebFetch",
    "WebSearch",
];
const MAX_MCP_ARG_CHARS: usize = 60;
const MAX_RAW_TITLE_CHARS: usize = 80;
const MCP_SALIENT_KEYS: &[&str] = &[
    "target",
    "path",
    "file_path",
    "url",
    "query",
    "pattern",
    "name",
    "title",
    "message",
    "task",
    "slug",
    "job_id",
    "doc_id",
    "repo",
    "id",
];
const SENSITIVE_KEY_SEGMENTS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "pass",
    "secret",
    "token",
    "key",
    "auth",
    "authorization",
    "credential",
    "credentials",
    "cookie",
    "bearer",
    "apikey",
];
const SHELL_STUB_TITLES: &[&str] = &[
    "shell",
    "execute_bash",
    "Run Command",
    "Terminal",
    "bash",
    "Bash",
];
const SHELL_TOOL_NAMES: &[&str] = &[
    "execute_bash",
    "shell",
    "bash",
    "Bash",
    "execute",
    "terminal",
];

fn insert_camel_sep(s: &str, sep: char) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut prev: Option<char> = None;
    for ch in s.chars() {
        if let Some(p) = prev
            && (p.is_ascii_lowercase() || p.is_ascii_digit())
            && ch.is_ascii_uppercase()
        {
            out.push(sep);
        }
        out.push(ch);
        prev = Some(ch);
    }
    out
}

/// True when an argument key name contains a credential-marking segment.
pub fn is_sensitive_arg_key(key: &str) -> bool {
    let snake = insert_camel_sep(key, '_').to_lowercase();
    snake
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .any(|seg| !seg.is_empty() && SENSITIVE_KEY_SEGMENTS.contains(&seg))
}

fn non_empty_str(v: Option<&Value>) -> Option<&str> {
    match v {
        Some(Value::String(s)) if !py_strip(s).is_empty() => Some(s.as_str()),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
enum JsonNum {
    Int(i64),
    UInt(u64),
    Float(f64),
}

impl JsonNum {
    fn from_value(v: Option<&Value>) -> Option<Self> {
        let Value::Number(n) = v? else {
            return None;
        };
        if let Some(i) = n.as_i64() {
            return Some(Self::Int(i));
        }
        if let Some(u) = n.as_u64() {
            return Some(Self::UInt(u));
        }
        let f = n.as_f64()?;
        if !f.is_finite() {
            return None;
        }
        if f.fract() == 0.0 && f >= (i64::MIN as f64) && f < 9_223_372_036_854_775_808.0 {
            return Some(Self::Int(f as i64));
        }
        Some(Self::Float(f))
    }

    fn add_minus_one(self, other: Self) -> Value {
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => match a.checked_add(b).and_then(|s| s.checked_sub(1)) {
                Some(v) => json!(v),
                None => json!((a as f64) + (b as f64) - 1.0),
            },
            (Self::UInt(a), Self::UInt(b)) => {
                match a.checked_add(b).and_then(|s| s.checked_sub(1)) {
                    Some(v) => json!(v),
                    None => json!((a as f64) + (b as f64) - 1.0),
                }
            }
            (a, b) => json!(a.as_f64() + b.as_f64() - 1.0),
        }
    }

    fn as_f64(self) -> f64 {
        match self {
            Self::Int(i) => i as f64,
            Self::UInt(u) => u as f64,
            Self::Float(f) => f,
        }
    }

    fn to_value(self) -> Value {
        match self {
            Self::Int(i) => json!(i),
            Self::UInt(u) => json!(u),
            Self::Float(f) => json!(f),
        }
    }
}

/// Parse `raw_input` into an object map when it is a JSON object or JSON object string.
pub fn parse_tool_args(raw_input: Option<&Value>) -> Option<Map<String, Value>> {
    let val = raw_input?;
    if let Some(map) = val.as_object() {
        return Some(map.clone());
    }
    if let Some(s) = val.as_str() {
        let trimmed = py_strip(s);
        if !trimmed.starts_with('{') {
            return None;
        }
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
            return Some(map);
        }
    }
    None
}

/// Path relative to `cwd` when under it; else `parent/basename`; preserves `~/...`.
pub fn rel_display_path(path: &str, cwd: &str) -> String {
    let p = path.replace('\\', "/");
    let parts: Vec<&str> = p
        .trim_end_matches(DISPLAY_SEP)
        .split(DISPLAY_SEP)
        .filter(|x| !x.is_empty())
        .collect();
    if !cwd.is_empty() {
        let base_owned = cwd.replace('\\', "/");
        let base = base_owned.trim_end_matches('/');
        if !base.is_empty() {
            if let Some(rest) = p.strip_prefix(base).and_then(|r| r.strip_prefix('/')) {
                return rest.to_string();
            }
            if p.trim_end_matches('/') == base
                && let Some(last) = parts.last()
            {
                return (*last).to_string();
            }
        }
    }
    if p.starts_with("~/") {
        return p;
    }
    if parts.len() <= 2 {
        let joined = parts.join("/");
        return if joined.is_empty() { p } else { joined };
    }
    parts[parts.len() - 2..].join("/")
}

fn scan_escapes(text: &str) -> (bool, bool) {
    let bytes = text.as_bytes();
    let mut has_escape = false;
    let mut malformed = false;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 < bytes.len()
                && bytes[i + 1].is_ascii_hexdigit()
                && bytes[i + 2].is_ascii_hexdigit()
            {
                has_escape = true;
            } else {
                malformed = true;
            }
        }
        i += 1;
    }
    (has_escape, malformed)
}

fn is_unsafe_decoded(text: &str) -> bool {
    text.chars().any(|c| {
        let cp = c as u32;
        cp < 0x20
            || cp == 0x7F
            || matches!(
                c,
                '/' | '\\'
                    | '\u{200e}'
                    | '\u{200f}'
                    | '\u{202a}'
                    | '\u{202b}'
                    | '\u{202c}'
                    | '\u{202d}'
                    | '\u{202e}'
                    | '\u{2066}'
                    | '\u{2067}'
                    | '\u{2068}'
                    | '\u{2069}'
            )
    })
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn unquote_utf8_strict(seg: &str) -> Option<String> {
    let bytes = seg.as_bytes();
    let mut raw: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            raw.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        raw.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(raw).ok()
}

/// Decode percent-escapes per path segment for display only, rejecting unsafe outputs.
pub fn decode_path_for_display(path: &str) -> String {
    if !scan_escapes(path).0 {
        return path.to_string();
    }
    path.split(DISPLAY_SEP)
        .map(|seg| {
            if !seg.contains('%') || scan_escapes(seg).1 {
                return seg.to_string();
            }
            match unquote_utf8_strict(seg) {
                Some(decoded) if !is_unsafe_decoded(&decoded) => decoded,
                _ => seg.to_string(),
            }
        })
        .collect::<Vec<String>>()
        .join("/")
}

/// Target path named by a unified diff (`+++ b/path` or `+++ path`), or `None`.
pub fn diff_target_path(text: &str) -> Option<String> {
    for line in text.split('\n') {
        let Some(rest) = line.strip_prefix("+++ ") else {
            continue;
        };
        let extract = |s: &str| -> Option<String> {
            if s.is_empty() {
                return None;
            }
            let trimmed = py_rstrip(s);
            if !trimmed.is_empty() {
                Some(trimmed.to_string())
            } else {
                s.chars().next().map(|c| c.to_string())
            }
        };
        let matched = if let Some(after_b) = rest.strip_prefix("b/") {
            extract(after_b).or_else(|| extract(rest))
        } else {
            extract(rest)
        };
        if let Some(p) = matched {
            return if !p.is_empty() && p != "/dev/null" {
                Some(p)
            } else {
                None
            };
        }
    }
    None
}

fn diff_has_dev_null_source(text: &str) -> bool {
    text.split('\n').any(|line| {
        line.strip_prefix("--- /dev/null")
            .is_some_and(|rest| rest.chars().all(is_py_ws))
    })
}

fn finding_re_match(title: &str) -> bool {
    let Some(rest) = title.strip_prefix("Finding") else {
        return false;
    };
    !rest.chars().next().is_some_and(is_py_ascii_word)
}

fn read_from_kiro_cli_title(title: &str) -> Option<ClassifiedToolCall> {
    let t = py_strip(title);
    let rest = t.strip_prefix("Reading")?;
    let ws_len = rest
        .chars()
        .take_while(|&c| is_py_ws(c))
        .map(char::len_utf8)
        .sum::<usize>();
    if ws_len == 0 {
        return None;
    }
    let body = &rest[ws_len..];
    if body.is_empty() || body.chars().any(is_py_ws) {
        return None;
    }
    // `^Reading\s+(\S+?)(?::(\d+)-(\d+))?$`
    // Because `\S+?` is non-greedy, prefer splitting off a valid `:<digits>-<digits>` suffix
    // where the left side is non-empty.
    for (colon_idx, _) in body.match_indices(':') {
        if colon_idx == 0 {
            continue;
        }
        let suffix = &body[colon_idx + 1..];
        if let Some((a, b)) = suffix.split_once('-')
            && !a.is_empty()
            && !b.is_empty()
            && a.chars().all(is_unicode_nd)
            && b.chars().all(is_unicode_nd)
            && let (Some(from_v), Some(to_v)) = (parse_unicode_nd_i64(a), parse_unicode_nd_i64(b))
        {
            let path = &body[..colon_idx];
            return Some(ClassifiedToolCall {
                action: json!({ "type": "read", "path": path, "from": from_v, "to": to_v }),
                more: 0,
                kind: "read".to_string(),
            });
        }
    }
    Some(ClassifiedToolCall {
        action: json!({ "type": "read", "path": body }),
        more: 0,
        kind: "read".to_string(),
    })
}

fn classify_native(inp: &ToolCallTitleInput) -> Option<ClassifiedToolCall> {
    let kind = inp.kind.as_str();
    let tool = inp.tool_name.as_str();
    let args = parse_tool_args(inp.raw_input.as_ref());
    let rel = |p: &str| rel_display_path(&decode_path_for_display(p), &inp.cwd);

    // -- read ---------------------------------------------------------------
    if kind == "read" || matches!(tool, "fs_read" | "read" | "Read") {
        let Some(ref args_map) = args else {
            return read_from_kiro_cli_title(&inp.title);
        };
        if let Some(Value::Array(raw_ops)) = args_map.get("operations") {
            let ops: Vec<&Map<String, Value>> =
                raw_ops.iter().filter_map(Value::as_object).collect();
            if !ops.is_empty() {
                let first = ops[0];
                let path = non_empty_str(first.get("path"))?;
                let distinct: HashSet<&str> = ops
                    .iter()
                    .filter_map(|o| non_empty_str(o.get("path")))
                    .collect();
                let more = distinct.len().saturating_sub(1);
                let mode = non_empty_str(first.get("mode"));
                if mode == Some("Directory") {
                    return Some(ClassifiedToolCall {
                        action: json!({ "type": "list_files", "path": rel(path) }),
                        more,
                        kind: "read".to_string(),
                    });
                }
                if mode == Some("Image") {
                    return Some(ClassifiedToolCall {
                        action: json!({ "type": "view_image", "path": rel(path) }),
                        more,
                        kind: "read".to_string(),
                    });
                }
                if mode == Some("Search") {
                    let q = non_empty_str(first.get("pattern"))
                        .or_else(|| non_empty_str(first.get("query")))?;
                    return Some(ClassifiedToolCall {
                        action: json!({ "type": "search", "query": q, "path": rel(path) }),
                        more,
                        kind: "search".to_string(),
                    });
                }
                let frm = JsonNum::from_value(first.get("offset"))
                    .or_else(|| JsonNum::from_value(first.get("start_line")));
                let limit = JsonNum::from_value(first.get("limit"));
                let to_val = JsonNum::from_value(first.get("end_line"))
                    .map(JsonNum::to_value)
                    .or_else(|| match (frm, limit) {
                        (Some(f), Some(l)) => Some(f.add_minus_one(l)),
                        _ => None,
                    });
                let action = if let (Some(f), Some(t)) = (frm, to_val)
                    && more == 0
                {
                    json!({ "type": "read", "path": rel(path), "from": f.to_value(), "to": t })
                } else {
                    json!({ "type": "read", "path": rel(path) })
                };
                return Some(ClassifiedToolCall {
                    action,
                    more,
                    kind: "read".to_string(),
                });
            }
        }
        let path = non_empty_str(args_map.get("path"))
            .or_else(|| non_empty_str(args_map.get("file_path")))?;
        let frm = JsonNum::from_value(args_map.get("offset"));
        let limit = JsonNum::from_value(args_map.get("limit"));
        let action = match (frm, limit) {
            (Some(f), Some(l)) => {
                json!({ "type": "read", "path": rel(path), "from": f.to_value(), "to": f.add_minus_one(l) })
            }
            _ => json!({ "type": "read", "path": rel(path) }),
        };
        return Some(ClassifiedToolCall {
            action,
            more: 0,
            kind: "read".to_string(),
        });
    }

    // -- edit / create ------------------------------------------------------
    if kind == "edit" || matches!(tool, "fs_write" | "write" | "edit" | "Write" | "Edit") {
        if let Some(ref args_map) = args {
            let path = non_empty_str(args_map.get("path"))
                .or_else(|| non_empty_str(args_map.get("file_path")))?;
            let cmd = non_empty_str(args_map.get("command"));
            let is_create = cmd == Some("create")
                || matches!(tool, "write" | "Write")
                || (cmd.is_none()
                    && args_map.contains_key("content")
                    && !args_map.contains_key("oldStr")
                    && !args_map.contains_key("old_string"));
            return Some(ClassifiedToolCall {
                action: json!({ "type": if is_create { "create" } else { "edit" }, "path": rel(path) }),
                more: 0,
                kind: "edit".to_string(),
            });
        }
        if let Some(Value::String(s)) = inp.raw_input.as_ref()
            && s.starts_with("---")
        {
            let path = diff_target_path(s)?;
            let is_create = diff_has_dev_null_source(s);
            return Some(ClassifiedToolCall {
                action: json!({ "type": if is_create { "create" } else { "edit" }, "path": rel(&path) }),
                more: 0,
                kind: "edit".to_string(),
            });
        }
        return None;
    }

    // -- search (grep / glob) -----------------------------------------------
    if kind == "search" || matches!(tool, "grep" | "glob" | "Grep" | "Glob") {
        let args_map = args?;
        let pattern = non_empty_str(args_map.get("pattern"))?;
        let path = non_empty_str(args_map.get("path"));
        let is_glob = matches!(tool, "glob" | "Glob")
            || (tool.is_empty()
                && !args_map.contains_key("include")
                && finding_re_match(&inp.title));
        let mut action = Map::new();
        if is_glob {
            action.insert("type".to_string(), Value::String("find_files".to_string()));
            action.insert("pattern".to_string(), Value::String(pattern.to_string()));
        } else {
            action.insert("type".to_string(), Value::String("search".to_string()));
            action.insert("query".to_string(), Value::String(pattern.to_string()));
        }
        if let Some(p) = path {
            action.insert("path".to_string(), Value::String(rel(p)));
        }
        return Some(ClassifiedToolCall {
            action: Value::Object(action),
            more: 0,
            kind: "search".to_string(),
        });
    }

    // -- fetch / web search -------------------------------------------------
    if kind == "fetch" || matches!(tool, "web_fetch" | "web_search" | "WebFetch" | "WebSearch") {
        let args_map = args?;
        if let Some(url) = non_empty_str(args_map.get("url")) {
            let host = host_of(url)?;
            return Some(ClassifiedToolCall {
                action: json!({ "type": "fetch", "host": host }),
                more: 0,
                kind: "fetch".to_string(),
            });
        }
        let query = non_empty_str(args_map.get("query"))?;
        return Some(ClassifiedToolCall {
            action: json!({ "type": "search_web", "query": query }),
            more: 0,
            kind: "fetch".to_string(),
        });
    }
    None
}

fn is_mcp_server_head(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn is_ascii_word_nonempty(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_py_ascii_word)
}

/// Extract `(server, tool)` from an MCP-shaped title, or `None`.
pub fn mcp_identity_from_title(title: &str) -> Option<(String, String)> {
    let t = py_strip(title);

    // 1. `^(?:Running:\s*)?@([^/\s]+)/(\S+)\Z`
    {
        let after_prefix = if let Some(rest) = t.strip_prefix("Running:") {
            rest.trim_start_matches(is_py_ws)
        } else {
            t
        };
        if let Some(after_at) = after_prefix.strip_prefix('@')
            && let Some((srv, tool)) = after_at.split_once('/')
            && !srv.is_empty()
            && !srv.chars().any(is_py_ws)
            && !tool.is_empty()
            && !tool.chars().any(is_py_ws)
        {
            return Some((srv.to_string(), tool.to_string()));
        }
    }

    // 2. `^([a-z0-9][\w.-]*)___(\w+)\Z` (re.IGNORECASE | re.ASCII)
    // Greedy prefix means match the rightmost `___` whose sides satisfy the grammar.
    for (idx, _) in t.rmatch_indices("___") {
        let left = &t[..idx];
        let right = &t[idx + 3..];
        if is_mcp_server_head(left) && is_ascii_word_nonempty(right) {
            return Some((left.to_string(), right.to_string()));
        }
    }

    // 3. `^mcp__(.+?)__(\w+)\Z` (re.ASCII)
    // Non-greedy middle means match the leftmost `__` after index 5 (non-empty, no `\n`).
    if let Some(rest) = t.strip_prefix("mcp__") {
        for (idx, _) in rest.match_indices("__") {
            let left = &rest[..idx];
            let right = &rest[idx + 2..];
            if !left.is_empty() && !left.contains('\n') && is_ascii_word_nonempty(right) {
                return Some((left.to_string(), right.to_string()));
            }
        }
    }

    // 4. `^([a-z0-9][\w.-]*): (\w+)\Z` gated by `declared_tool_title`
    if let Some((srv, tool)) = t.split_once(": ")
        && is_mcp_server_head(srv)
        && is_ascii_word_nonempty(tool)
        && !declared_tool_title(srv, tool).is_empty()
    {
        return Some((srv.to_string(), tool.to_string()));
    }

    None
}

/// Convert `session_send` / `artifact-folder-create` / `readSessionTail` -> `Session send` etc.
pub fn humanize_tool_name(name: &str) -> String {
    let camel = insert_camel_sep(name, ' ');
    let mut spaced = String::with_capacity(camel.len());
    let mut in_sep = false;
    for ch in camel.chars() {
        if matches!(ch, '_' | '-' | '.') {
            if !in_sep {
                spaced.push(' ');
                in_sep = true;
            }
        } else {
            spaced.push(ch);
            in_sep = false;
        }
    }
    let words = py_strip(&spaced).to_lowercase();
    if words.is_empty() {
        return name.to_string();
    }
    let mut chars = words.chars();
    let Some(first) = chars.next() else {
        return name.to_string();
    };
    let mut out = String::with_capacity(words.len() + 2);
    for upper in first.to_uppercase() {
        out.push(upper);
    }
    out.push_str(chars.as_str());
    out
}

/// Flatten whitespace and cap `s` at `mx` characters on a word boundary with `…`.
pub fn one_line(s: &str, mx: usize) -> String {
    let flat = py_strip(&replace_ws_runs(s)).to_string();
    let chars: Vec<char> = flat.chars().collect();
    if chars.len() <= mx {
        return flat;
    }
    let search_end = (mx + 1).min(chars.len());
    let cut = chars[..search_end].iter().rposition(|&c| c == ' ');
    let take = match cut {
        Some(pos) if pos >= mx / 2 => pos,
        _ => mx,
    };
    let prefix: String = chars[..take].iter().collect();
    format!("{}…", py_rstrip(&prefix))
}

fn salient_mcp_arg(args: Option<&Map<String, Value>>) -> Option<String> {
    let args_map = args?;
    for &k in MCP_SALIENT_KEYS {
        if !args_map.contains_key(k) || is_sensitive_arg_key(k) {
            continue;
        }
        if let Some(s) = non_empty_str(args_map.get(k)) {
            return Some(one_line(s, MAX_MCP_ARG_CHARS));
        }
    }
    None
}

fn classify_mcp(inp: &ToolCallTitleInput) -> Option<ClassifiedToolCall> {
    let from_title = mcp_identity_from_title(&inp.title);
    let tool = if !inp.tool_name.is_empty() {
        inp.tool_name.clone()
    } else {
        from_title.as_ref()?.1.clone()
    };
    if inp.mcp_server.is_empty() && from_title.is_none() {
        return None;
    }
    let args = parse_tool_args(inp.raw_input.as_ref());
    let arg = salient_mcp_arg(args.as_ref());
    let mut action = Map::new();
    action.insert("type".to_string(), Value::String("mcp".to_string()));
    action.insert("tool".to_string(), Value::String(tool.clone()));
    let srv = if !inp.mcp_server.is_empty() {
        inp.mcp_server.as_str()
    } else {
        from_title.as_ref().map_or("", |(s, _)| s.as_str())
    };
    let declared = declared_tool_title(srv, &tool);
    if !declared.is_empty() {
        action.insert("title".to_string(), Value::String(declared.to_string()));
    }
    if let Some(a) = arg
        && !a.is_empty()
    {
        action.insert("arg".to_string(), Value::String(a));
    }
    let kind = if !inp.kind.is_empty() && inp.kind != "unknown" {
        inp.kind.clone()
    } else {
        "other".to_string()
    };
    Some(ClassifiedToolCall {
        action: Value::Object(action),
        more: 0,
        kind,
    })
}

fn shell_command_of(inp: &ToolCallTitleInput) -> Option<String> {
    let args = parse_tool_args(inp.raw_input.as_ref())?;
    non_empty_str(args.get("command")).map(str::to_string)
}

fn is_shell_call(inp: &ToolCallTitleInput) -> bool {
    if inp.is_shell || inp.kind == "execute" {
        return true;
    }
    if !inp.tool_name.is_empty() && SHELL_TOOL_NAMES.contains(&inp.tool_name.as_str()) {
        return true;
    }
    let title = py_strip(&inp.title);
    let kind_unknown = inp.kind.is_empty() || inp.kind == "unknown";
    if !kind_unknown {
        return false;
    }
    if title.starts_with("Running:") && !title.starts_with("Running: @") {
        return true;
    }
    shell_command_of(inp).is_some() && SHELL_STUB_TITLES.contains(&title)
}

fn strip_running_prefix(s: &str) -> &str {
    if let Some(rest) = s.strip_prefix("Running:") {
        rest.trim_start_matches(is_py_ws)
    } else {
        s
    }
}

fn shell_command_from_title(title: &str) -> Option<String> {
    let t = py_strip(title);
    if t.is_empty() || SHELL_STUB_TITLES.contains(&t) {
        return None;
    }
    Some(strip_running_prefix(t).to_string())
}

fn strip_trailing_ellipsis(s: &str) -> &str {
    let trimmed = py_rstrip(s);
    let after = if let Some(r) = trimmed.strip_suffix("...") {
        r
    } else if let Some(r) = trimmed.strip_suffix('\u{2026}') {
        r
    } else {
        return s;
    };
    py_rstrip(after)
}

fn is_argument_digest_of(title: &str, cmd: &str) -> bool {
    let body = strip_trailing_ellipsis(title);
    let fragments: Vec<&str> = body
        .split(',')
        .map(py_strip)
        .filter(|f| !f.is_empty())
        .collect();
    if fragments.is_empty() {
        return false;
    }
    let haystack = collapse_ws(cmd);
    fragments.iter().all(|f| haystack.contains(f))
}

fn backend_shell_description(inp: &ToolCallTitleInput) -> Option<String> {
    if !is_shell_call(inp) {
        return None;
    }
    let title = py_strip(&inp.title);
    if title.is_empty() || SHELL_STUB_TITLES.contains(&title) {
        return None;
    }
    let cmd = shell_command_of(inp)?;
    let t = collapse_ws(strip_running_prefix(title));
    if t.is_empty() || t == collapse_ws(&cmd) {
        return None;
    }
    if is_argument_digest_of(&t, &cmd) {
        return None;
    }
    Some(title.to_string())
}

/// Classify a tool call into its language-neutral action structure, or `None`.
pub fn classify_tool_call(inp: &ToolCallTitleInput) -> Option<ClassifiedToolCall> {
    if is_shell_call(inp) {
        let cmd = shell_command_of(inp).or_else(|| shell_command_from_title(&inp.title))?;
        if cmd.is_empty() {
            return None;
        }
        let (action, more) = classify_shell_command(&cmd)?;
        let kind = match action.get("type").and_then(Value::as_str) {
            Some("read" | "list_files") => "read",
            Some("search" | "find_files") => "search",
            _ => "execute",
        };
        return Some(ClassifiedToolCall {
            action,
            more,
            kind: kind.to_string(),
        });
    }
    let native_kind = matches!(inp.kind.as_str(), "read" | "edit" | "search" | "fetch");
    if native_kind
        || (!inp.tool_name.is_empty() && NATIVE_TOOL_NAMES.contains(&inp.tool_name.as_str()))
    {
        if let Some(native) = classify_native(inp) {
            return Some(native);
        }
        if inp.mcp_server.is_empty() && mcp_identity_from_title(&inp.title).is_none() {
            return None;
        }
    }
    classify_mcp(inp)
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

fn py_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                i != 0
            } else if let Some(u) = n.as_u64() {
                u != 0
            } else {
                n.as_f64().is_some_and(|f| f != 0.0)
            }
        }
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
    }
}

fn py_str_value(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => v.to_string(),
    }
}

fn py_get_str_or_empty(map: &Map<String, Value>, key: &str) -> String {
    match map.get(key) {
        Some(v) => py_str_value(v),
        None => String::new(),
    }
}

/// Render one structured action using the English templates.
pub fn render_tool_action(action: &Value) -> Result<String, String> {
    let Some(map) = action.as_object() else {
        return Err("TypeError: action must be a mapping".to_string());
    };
    let Some(t_val) = map.get("type") else {
        return Err("KeyError: 'type'".to_string());
    };
    let t = t_val.as_str().unwrap_or("");
    let cap = |key: &str| one_line(&py_get_str_or_empty(map, key), MAX_MCP_ARG_CHARS);

    let out = match t {
        "read" => {
            let from_v = map.get("from").filter(|v| !v.is_null());
            let to_v = map.get("to").filter(|v| !v.is_null());
            if let (Some(f), Some(to)) = (from_v, to_v) {
                format!(
                    "Read {} ({}\u{2013}{})",
                    cap("path"),
                    py_str_value(f),
                    py_str_value(to)
                )
            } else {
                format!("Read {}", cap("path"))
            }
        }
        "list_files" => {
            if py_truthy(map.get("path")) {
                format!("List files in {}", cap("path"))
            } else {
                "List files".to_string()
            }
        }
        "search" => {
            if py_truthy(map.get("path")) {
                format!("Search '{}' in {}", cap("query"), cap("path"))
            } else {
                format!("Search '{}'", cap("query"))
            }
        }
        "find_files" => {
            if py_truthy(map.get("path")) {
                format!("Find files '{}' in {}", cap("pattern"), cap("path"))
            } else {
                format!("Find files '{}'", cap("pattern"))
            }
        }
        "git" => {
            let sub = map
                .get("sub")
                .ok_or_else(|| "KeyError: 'sub'".to_string())?;
            if py_truthy(map.get("path")) {
                format!("Git {} {}", py_str_value(sub), cap("path"))
            } else {
                format!("Git {}", py_str_value(sub))
            }
        }
        "install" => "Install dependencies".to_string(),
        "test" => "Run tests".to_string(),
        "script" => format!("Run script {}", cap("name")),
        "build" => "Build".to_string(),
        "lint" => "Lint".to_string(),
        "print" => "Print".to_string(),
        "github" => {
            let noun_val = map
                .get("noun")
                .ok_or_else(|| "KeyError: 'noun'".to_string())?;
            let verb_val = map
                .get("verb")
                .ok_or_else(|| "KeyError: 'verb'".to_string())?;
            let noun = if noun_val.as_str() == Some("pr") {
                "PR".to_string()
            } else {
                py_str_value(noun_val)
            };
            if py_truthy(map.get("target")) {
                format!(
                    "GitHub {} {} {}",
                    noun,
                    py_str_value(verb_val),
                    cap("target")
                )
            } else {
                format!("GitHub {} {}", noun, py_str_value(verb_val))
            }
        }
        "github_api" => format!("GitHub API {}", cap("path")),
        "fetch" => {
            if py_truthy(map.get("method"))
                && let Some(m) = map.get("method")
            {
                format!("{} {}", py_str_value(m), cap("host"))
            } else {
                format!("Fetch {}", cap("host"))
            }
        }
        "search_web" => format!("Search web for '{}'", cap("query")),
        "edit" => format!("Edit {}", cap("path")),
        "create" => format!("Create {}", cap("path")),
        "view_image" => format!("View image {}", cap("path")),
        "mcp" => {
            let label = if py_truthy(map.get("title"))
                && let Some(tv) = map.get("title")
            {
                py_str_value(tv)
            } else {
                let tool_val = map
                    .get("tool")
                    .ok_or_else(|| "KeyError: 'tool'".to_string())?;
                let Some(tool_s) = tool_val.as_str() else {
                    return Err("TypeError: tool must be a string".to_string());
                };
                humanize_tool_name(tool_s)
            };
            if py_truthy(map.get("arg"))
                && let Some(av) = map.get("arg")
            {
                format!("{label}: {}", py_str_value(av))
            } else {
                label
            }
        }
        _ => py_get_str_or_empty(map, "cmd"),
    };
    Ok(out)
}

/// Format a raw command into a single line capped at 80 characters.
pub fn format_raw_command(cmd: &str) -> String {
    let lines: Vec<&str> = cmd
        .split('\n')
        .map(py_strip)
        .filter(|ln| !ln.is_empty())
        .collect();
    if lines.is_empty() {
        return String::new();
    }
    let first = replace_ws_runs(lines[0]);
    let multi = lines.len() > 1;
    let chars: Vec<char> = first.chars().collect();
    if chars.len() <= MAX_RAW_TITLE_CHARS {
        return if multi {
            format!("{first} \u{2026}")
        } else {
            first
        };
    }
    let search_end = (MAX_RAW_TITLE_CHARS + 1).min(chars.len());
    let cut = chars[..search_end].iter().rposition(|&c| c == ' ');
    let take = match cut {
        Some(pos) if pos >= 40 => pos,
        _ => MAX_RAW_TITLE_CHARS,
    };
    let prefix: String = chars[..take].iter().collect();
    format!("{}\u{2026}", py_rstrip(&prefix))
}

/// Derive the display title, icon kind, raw tooltip title, and `derived` flag.
pub fn derive_tool_call_title(inp: &ToolCallTitleInput) -> DerivedToolTitle {
    let incoming = py_strip(&inp.title).to_string();
    let shell = is_shell_call(inp);
    let cmd = if shell {
        shell_command_of(inp).or_else(|| shell_command_from_title(&incoming))
    } else {
        None
    };
    let raw_title = cmd.clone().unwrap_or_else(|| incoming.clone());
    let kind_in = if !inp.kind.is_empty() && inp.kind != "unknown" {
        inp.kind.clone()
    } else if shell {
        "execute".to_string()
    } else {
        "other".to_string()
    };
    let classified = classify_tool_call(inp);
    if let Some(description) = backend_shell_description(inp) {
        return DerivedToolTitle {
            title: description,
            kind: classified
                .as_ref()
                .map_or_else(|| "execute".to_string(), |c| c.kind.clone()),
            raw_title,
            derived: true,
        };
    }
    if let Some(c) = classified {
        let mut rendered = render_tool_action(&c.action).unwrap_or_default();
        if c.more > 0 {
            rendered = format!("{rendered} and {} more", c.more);
        }
        return DerivedToolTitle {
            title: rendered,
            kind: c.kind,
            raw_title,
            derived: true,
        };
    }
    if shell
        && let Some(ref c) = cmd
        && !c.is_empty()
    {
        return DerivedToolTitle {
            title: format_raw_command(c),
            kind: "execute".to_string(),
            raw_title,
            derived: false,
        };
    }
    DerivedToolTitle {
        title: incoming,
        kind: kind_in,
        raw_title,
        derived: false,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn svec(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn tokenize_shell_words_quotes_and_rejects() {
        let toks = tokenize_shell("ls -la && cat a\ngrep x | wc").unwrap();
        assert_eq!(
            toks,
            vec![
                Tok::Word("ls".into()),
                Tok::Word("-la".into()),
                Tok::Op("&&".into()),
                Tok::Word("cat".into()),
                Tok::Word("a".into()),
                Tok::Op(";".into()),
                Tok::Word("grep".into()),
                Tok::Word("x".into()),
                Tok::Op("|".into()),
                Tok::Word("wc".into()),
            ]
        );
        assert_eq!(
            tokenize_shell("rg -g\"*.py\" 'a b'").unwrap(),
            vec![
                Tok::Word("rg".into()),
                Tok::Word("-g*.py".into()),
                Tok::Word("a b".into()),
            ]
        );
        for rejected in [
            "ls $HOME",
            "echo $(date)",
            "ls > out.txt",
            "wc < a.txt",
            "ls *.py",
            "cat ~/a",
            "(ls)",
            "sleep 1 &",
            "echo `date`",
            "echo 'unterminated",
            "echo \"$X\"",
            "ls # comment",
            "ls 2>err.txt",
        ] {
            assert!(
                tokenize_shell(rejected).is_none(),
                "expected reject for {rejected}"
            );
        }
        assert_eq!(
            tokenize_shell("ls x 2>/dev/null 2>&1").unwrap(),
            vec![Tok::Word("ls".into()), Tok::Word("x".into())]
        );
    }

    #[test]
    fn sed_and_awk_read_only_grammars() {
        let parsed = parse_sed_pure(&svec(&["-n", "80,160p", "src/a.rs"])).unwrap();
        assert_eq!(parsed, (svec(&["80,160p"]), svec(&["src/a.rs"]), true));
        assert!(parse_sed_pure(&svec(&["-i", "s/a/b/g", "a.rs"])).is_none());
        assert!(parse_sed_pure(&svec(&["s/a/b/e"])).is_none());
        assert!(parse_sed_pure(&svec(&["s/a/b/w out"])).is_none());
        assert!(parse_sed_pure(&svec(&["--expression=s|a\\|b|c|gi"])).is_some());

        assert!(awk_program_is_pure("{print $1, length($2)}"));
        assert!(!awk_program_is_pure("BEGIN{system(\"id\")}"));
        assert!(!awk_program_is_pure("{print $1 > \"out\"}"));
        assert!(!awk_program_is_pure("{custom_fn($1)}"));
    }

    #[test]
    fn xargs_find_sort_rg_safety_checks() {
        assert!(!is_mutating_xargs(&svec(&["xargs"])));
        assert!(!is_mutating_xargs(&svec(&[
            "xargs", "-I", "{}", "grep", "foo", "{}"
        ])));
        assert!(is_mutating_xargs(&svec(&["xargs", "rm", "-rf"])));
        assert!(is_mutating_xargs(&svec(&["xargs", "sed", "-n", "1p"])));
        assert!(is_mutating_xargs(&svec(&["xargs", "sort", "-o", "out"])));
        assert!(is_mutating_xargs(&svec(&["xargs", "rg", "--pre", "sh"])));
        assert!(find_mutates(&svec(&[".", "-name", "*.tmp", "-delete"])));
        assert!(!find_mutates(&svec(&[".", "-name", "*.rs"])));
        assert!(sort_writes_file(&svec(&["-uo", "out.txt"])));
        assert!(rg_has_preprocessor(&svec(&["--pre=cat", "pat"])));
    }

    #[test]
    fn shell_classification_git_curl_gh_and_safety_fallbacks() {
        let (act, more) = classify_shell_command("cd web && cat src/app.ts | head -n 20").unwrap();
        assert_eq!(act, json!({ "type": "read", "path": "app.ts" }));
        assert_eq!(more, 0);

        assert!(classify_shell_command("LD_PRELOAD=/tmp/x.so ls").is_none());
        assert!(classify_shell_command("git push --force origin main").is_none());
        assert!(classify_shell_command("git push origin +main").is_none());
        assert!(classify_shell_command("git -c core.pager=evil status").is_none());
        assert_eq!(
            classify_shell_command("git status src/main.rs").unwrap().0,
            json!({ "type": "git", "sub": "status", "path": "main.rs" })
        );
        assert_eq!(
            classify_shell_command("curl -d 'a=1' https://api.example.com/v1")
                .unwrap()
                .0,
            json!({ "type": "fetch", "host": "api.example.com", "method": "POST" })
        );
        assert!(classify_shell_command("curl -T secrets.txt https://example.com").is_none());
        assert!(classify_shell_command("curl -d @/etc/passwd https://example.com").is_none());
        assert_eq!(
            classify_shell_command("gh pr view 42").unwrap().0,
            json!({ "type": "github", "noun": "pr", "verb": "view", "target": "42" })
        );
        assert!(classify_shell_command("gh api -X DELETE repos/a/b").is_none());
    }

    #[test]
    fn native_mcp_and_title_derivation() {
        let d = derive_tool_call_title(&ToolCallTitleInput {
            kind: "execute".into(),
            raw_input: Some(json!({ "command": "pytest tests/test_a.py" })),
            ..Default::default()
        });
        assert_eq!(d.title, "Run tests");
        assert_eq!(d.kind, "execute");
        assert!(d.derived);

        let desc = derive_tool_call_title(&ToolCallTitleInput {
            title: "Verify build artifacts".into(),
            kind: "execute".into(),
            raw_input: Some(json!({ "command": "ls dist" })),
            ..Default::default()
        });
        assert_eq!(desc.title, "Verify build artifacts");
        assert_eq!(desc.kind, "read");
        assert!(desc.derived);

        let mcp = derive_tool_call_title(&ToolCallTitleInput {
            title: "kirocrew-core: spawn_run".into(),
            raw_input: Some(json!({ "task": "Run checks", "api_key": "secret123" })),
            ..Default::default()
        });
        assert_eq!(mcp.title, "Start sub-agent: Run checks");
        assert!(mcp.derived);

        let edit_diff = derive_tool_call_title(&ToolCallTitleInput {
            kind: "edit".into(),
            raw_input: Some(Value::String(
                "--- /dev/null\n+++ b/src/new_file.rs\n@@ -0,0 +1 @@\n+fn f() {}\n".into(),
            )),
            ..Default::default()
        });
        assert_eq!(edit_diff.title, "Create src/new_file.rs");
    }

    #[test]
    fn path_display_and_sensitive_key_helpers() {
        assert!(is_sensitive_arg_key("apiKey"));
        assert!(is_sensitive_arg_key("auth_token"));
        assert!(!is_sensitive_arg_key("file_path"));
        assert_eq!(decode_path_for_display("dir/a%20b.md"), "dir/a b.md");
        assert_eq!(decode_path_for_display("dir/a%2Fb.md"), "dir/a%2Fb.md");
        assert_eq!(
            decode_path_for_display("dir/a%E2%80%AEb.md"),
            "dir/a%E2%80%AEb.md"
        );
        assert_eq!(
            rel_display_path("/home/u/proj/src/lib.rs", "/home/u/proj"),
            "src/lib.rs"
        );
        assert_eq!(
            rel_display_path("~/docs/readme.md", "/home/u/proj"),
            "~/docs/readme.md"
        );
        assert_eq!(
            declared_tool_title("kirocrew-core", "spawn_run"),
            "Start sub-agent"
        );
        assert_eq!(
            declared_tool_title("kirocrew-cron", "cron_add"),
            "Add schedule"
        );
        assert_eq!(declared_tool_title("unknown", "spawn_run"), "");
    }

    #[test]
    fn node_pm_and_developer_tool_runners() {
        assert_eq!(
            classify_shell_command("npm install").unwrap().0,
            json!({ "type": "install" })
        );
        assert_eq!(
            classify_shell_command("yarn").unwrap().0,
            json!({ "type": "install" })
        );
        assert_eq!(
            classify_shell_command("pnpm run build:web").unwrap().0,
            json!({ "type": "script", "name": "build:web" })
        );
        assert_eq!(
            classify_shell_command("npx vitest run").unwrap().0,
            json!({ "type": "test" })
        );
        assert_eq!(
            classify_shell_command("cargo clippy --all-targets")
                .unwrap()
                .0,
            json!({ "type": "lint" })
        );
        assert_eq!(
            classify_shell_command("go test ./...").unwrap().0,
            json!({ "type": "test" })
        );
        assert_eq!(
            classify_shell_command("uv run pytest").unwrap().0,
            json!({ "type": "test" })
        );
        assert_eq!(
            classify_shell_command("make").unwrap().0,
            json!({ "type": "build" })
        );
        assert_eq!(
            classify_shell_command("python3 -m pytest tests").unwrap().0,
            json!({ "type": "test" })
        );
        assert!(classify_shell_command("python3 -c 'print(1)'").is_none());
    }

    #[test]
    fn native_multi_op_read_search_and_fetch() {
        let multi = derive_tool_call_title(&ToolCallTitleInput {
            tool_name: "fs_read".into(),
            cwd: "/work/repo".into(),
            raw_input: Some(json!({
                "operations": [
                    { "path": "/work/repo/src/a.rs", "offset": 10, "limit": 20 },
                    { "path": "/work/repo/src/b.rs" }
                ]
            })),
            ..Default::default()
        });
        assert_eq!(multi.title, "Read src/a.rs and 1 more");
        assert_eq!(multi.kind, "read");

        let single_range = derive_tool_call_title(&ToolCallTitleInput {
            tool_name: "Read".into(),
            raw_input: Some(json!({ "file_path": "/a/b/c.rs", "offset": 5, "limit": 10 })),
            ..Default::default()
        });
        assert_eq!(single_range.title, "Read b/c.rs (5\u{2013}14)");

        let glob_call = derive_tool_call_title(&ToolCallTitleInput {
            kind: "search".into(),
            title: "Finding files".into(),
            raw_input: Some(json!({ "pattern": "**/*.rs", "path": "/repo/crates" })),
            ..Default::default()
        });
        assert_eq!(glob_call.title, "Find files '**/*.rs' in repo/crates");

        let web = derive_tool_call_title(&ToolCallTitleInput {
            tool_name: "WebFetch".into(),
            raw_input: Some(json!({ "url": "https://docs.rs/serde/latest" })),
            ..Default::default()
        });
        assert_eq!(web.title, "Fetch docs.rs");
    }

    #[test]
    fn backend_digest_vs_description_and_raw_format() {
        let digest = derive_tool_call_title(&ToolCallTitleInput {
            title: "--title, demo...".into(),
            kind: "execute".into(),
            raw_input: Some(json!({ "command": "custom-cli --title demo --verbose" })),
            ..Default::default()
        });
        assert!(!digest.derived);
        assert_eq!(digest.title, "custom-cli --title demo --verbose");

        assert_eq!(
            format_raw_command("  first   line \n second "),
            "first line \u{2026}"
        );
        assert_eq!(humanize_tool_name("readSessionTail"), "Read session tail");
    }
}
