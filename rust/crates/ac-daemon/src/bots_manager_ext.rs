//! Wave C-2 Extensions for `BotsManager` — complete implementation of all 13 KiroCrew 0.16.0
//! Bots features:
//! #1  Live App Connector Function-Calling Loop (82 Connectors + Taint Guard + Hard OTP Blocker)
//! #2  Interactive Change Cards & Bot Self-Tools (`bot_propose_*`, `bot_save_*`, `bot_update_dashboard`)
//! #3  Conversation Starters (4 clickable prompts, drop-never-refuse) & Auto-Suggested Goals
//! #4  Direct Profile Avatar Edit + Custom Image (`raster`-verified) + Star Pin + Bot Teams
//! #5  Bot Briefing (`briefing.md`) & Sandboxed Dynamic HTML Dashboard (Refresh & Download)
//! #6  Bot Worker Sessions (`worker_cap`), `Fresh start` (keeps long-term memory) & `Since you left`
//! #7  Per-Bot Hooks (`Runs in: 1 Bot`) & Dedicated Bot-Linked Messaging Channels
//! #8  Real `.crewmate` ZIP Export/Import (`zip_vet`-gated) + Memory Backup/Merge + Dreaming
//! #9  Local Webhook / Wake API + Usage Window (`today|7d|30d|all` + USD) + Unified Schedules
//! #10 Semantic (`Meaning`) vs Keyword (`Words`) Memory Search, Batch Graph Actions & `auto_pause_after_failures`
//! #11 Held Limits & Held Offers (`CrewHeldLimits` + 1-tap Approve & Execute)
//! #12 Autonudge stalled-turn judge (`autonudge_service`)
//! #13 Cron Lessons & Auto-Pin + Memory Origin Gate / Audit / Self-Repair

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

use ac_ported_kirocrew::bot_avatar::{normalize_mascot_color, normalize_mascot_shape};
use ac_ported_kirocrew::bot_extensions::{
    audit_bot_memories, build_change_card_preview, change_card_risk_for_kind, clean_starters,
    default_starters_for_bot, estimate_usage_cost_usd, evaluate_autonudge, extract_cron_lesson,
    generate_memory_dream_proposals, origin_gate_allows_write, pack_crewmate_zip,
    render_live_bot_dashboard_html, sanitize_dashboard_html, score_memory_query,
    suggest_goals_for_bot, unpack_and_vet_crewmate_zip, validate_avatar_data_url,
    MemoryInspectItem, AUTONUDGE_ENDING_PHRASE, AUTONUDGE_SCREEN_PHRASE,
    AUTONUDGE_UNGATED_COST_PHRASE,
};
use ac_ported_kirocrew::bot_proactive::{
    sanitize_bot_blueprint_export, worker_cap_refusal, ActiveHoursWindow, BotTemplateBlueprint,
    TemplateScheduleSpec, PAUSED_SKIP,
};
use ac_ported_kirocrew::bot_surpass::{format_vnd, usd_to_vnd, BotPolicyDecision};
use ac_ported_kirocrew::change_cards::{
    KIND_CREWMATE_DASHBOARD_PAGE, KIND_CREWMATE_GOAL, KIND_CREWMATE_UPDATE, KIND_MEMORY_SEND,
    KIND_SCHEDULE_CREATE,
};
use ac_ported_kirocrew::shell_security::{rm_wipe_targets_nested, scan_exfiltration_urls};
use ac_ported_zcode::resolve_model_config;
use ac_providers::{
    AuthStrategy, CanonicalContentBlock, CanonicalMessage, CanonicalRole, FinishReason,
    ProviderRequest, ProviderStreamItem, ToolSchema,
};
use ac_storage::{
    BotAutonudgeLogRecord, BotChangeCardRecord, BotCronLessonRecord, BotDashboardRecord,
    BotGoalRecord, BotHeldOfferRecord, BotHookRecord, BotLibraryItemRecord,
    BotLinkedChannelRecord, BotMemoryRecord, BotMessageExtRecord, BotMessageRecord, BotRecord,
    BotScheduleRecord, BotTeamRecord, BotWorkerSessionRecord,
};
use ac_tools::{classify_connector_tool_risk, contains_otp_or_verification_code};
use ac_zcode_bridge::{constant_time_eq, RpcError};
use base64::Engine as _;
use chrono::{DateTime, Local, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tracing::{info, warn};
use uuid::Uuid;

use crate::bots_manager::BotsManager;
use crate::bots_manager_surpass::{compute_bot_model_effort_levels, resolve_canonical_bot_effort};
use crate::handlers::{api_format_str_to_zcode, StoredModelJson};
use crate::notifications::CoreNotificationEvent;
use crate::vault_security::{
    browser_action_locator_fingerprint, generate_phantom_token, is_gated_browser_tool_name,
    is_guard_knocked_out, is_otp_target_field, sanitize_browser_element_text,
    scan_and_scrub_vault_secrets, start_ephemeral_phantom_proxy, PendingBrowserAction,
    PhantomBinding, VaultAuditEntry, BROWSER_ACTION_APPROVAL_TTL_MS,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotHeldLimitsConfig {
    pub max_tool_calls_per_turn: usize,
    pub max_daily_runs: usize,
    pub max_daily_tokens: i64,
    pub require_approval_for_writes: bool,
    pub held_rules: Vec<String>,
}

impl Default for BotHeldLimitsConfig {
    fn default() -> Self {
        Self {
            max_tool_calls_per_turn: 6,
            max_daily_runs: 120,
            max_daily_tokens: 500_000,
            require_approval_for_writes: true,
            held_rules: vec![
                "Always ask the owner before sending external emails or messages".into(),
                "Never read or forward OTP/2FA codes".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BotAutonudgeConfig {
    pub enabled: bool,
    pub idle_minutes: i64,
    pub max_nudges: i64,
    pub nudges_sent: i64,
    pub stop_phrases: Vec<String>,
}

impl Default for BotAutonudgeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            idle_minutes: 15,
            max_nudges: 3,
            nudges_sent: 0,
            stop_phrases: vec!["stop nudge".into(), "stop nudging".into()],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BotModelTier {
    Light,
    Balanced,
    Heavy,
}

pub(crate) fn classify_model_tier(model_id: &str) -> BotModelTier {
    let low = model_id.trim().to_ascii_lowercase();
    if low.contains("haiku")
        || low.contains("mini")
        || low.contains("nano")
        || low.contains("flash")
        || low.contains("lite")
        || low.contains("small")
        || low.contains("instant")
        || low.contains("fast")
        || low.contains("-air")
        || low.contains("8b")
        || low.contains("7b")
        || low.contains("3b")
        || low.contains("1.5b")
    {
        return BotModelTier::Light;
    }
    if low.contains("opus")
        || low.contains("reasoner")
        || low.contains("-r1")
        || low.contains("deepseek-r1")
        || low.contains("thinking")
        || low.contains("ultra")
        || low.contains("-max")
        || low.contains("gpt-5-pro")
        || low.contains("gpt-5.2")
        || low.contains("gpt-5.4")
        || low.contains("codex")
        || low.contains("grok-4")
        || low.contains("gemini-2.5-pro")
        || low.contains("gemini-3-pro")
        || low.contains("qwq")
        || low.contains("o1")
        || low.contains("o3")
        || low.contains("o4")
    {
        return BotModelTier::Heavy;
    }
    BotModelTier::Balanced
}

pub(crate) fn classify_task_complexity(latest_prompt: &str, history_len: usize) -> BotModelTier {
    let trimmed = latest_prompt.trim();
    let lower = trimmed.to_ascii_lowercase();
    let char_len = trimmed.chars().count();
    let has_code_fence = trimmed.contains("```");
    let line_count = trimmed.lines().count();

    let heavy_cues = [
        "architect",
        "refactor",
        "debug",
        "root cause",
        "security",
        "audit",
        "optimize",
        "benchmark",
        "migrate",
        "algorithm",
        "deep research",
        "comprehensive",
        "full plan",
        "multi-step",
        "compare in detail",
        "design system",
        "production",
        "distributed",
        "concurrency",
        "memory leak",
        "stack trace",
        "sửa lỗi",
        "kiến trúc",
        "phân tích sâu",
        "nghiên cứu",
        "tối ưu",
        "triển khai",
        "so sánh chi tiết",
        "lập kế hoạch",
        "viết code",
        "tạo ứng dụng",
    ];
    if char_len >= 420
        || has_code_fence
        || (line_count >= 5 && char_len >= 220)
        || heavy_cues.iter().any(|k| lower.contains(k))
    {
        return BotModelTier::Heavy;
    }

    let balanced_cues = [
        "summarize",
        "summary",
        "draft",
        "email",
        "schedule",
        "calendar",
        "search",
        "find",
        "check",
        "write",
        "create",
        "build",
        "explain",
        "compare",
        "analyze",
        "review",
        "code",
        "script",
        "file",
        "terminal",
        "browser",
        "tóm tắt",
        "soạn",
        "tìm",
        "kiểm tra",
        "viết",
        "tạo",
        "giải thích",
        "so sánh",
        "phân tích",
    ];
    if char_len <= 110
        && line_count <= 2
        && history_len <= 6
        && !balanced_cues.iter().any(|k| lower.contains(k))
    {
        return BotModelTier::Light;
    }

    BotModelTier::Balanced
}

pub(crate) fn tier_distance_for_desired(desired: BotModelTier, candidate: BotModelTier) -> u8 {
    match (desired, candidate) {
        (BotModelTier::Light, BotModelTier::Light) => 0,
        (BotModelTier::Light, BotModelTier::Balanced) => 1,
        (BotModelTier::Light, BotModelTier::Heavy) => 2,
        (BotModelTier::Balanced, BotModelTier::Balanced) => 0,
        (BotModelTier::Balanced, BotModelTier::Heavy) => 1,
        (BotModelTier::Balanced, BotModelTier::Light) => 2,
        (BotModelTier::Heavy, BotModelTier::Heavy) => 0,
        (BotModelTier::Heavy, BotModelTier::Balanced) => 1,
        (BotModelTier::Heavy, BotModelTier::Light) => 2,
    }
}

pub(crate) fn pick_auto_effort_for_tier(
    tier: BotModelTier,
    allowed_efforts: &[String],
) -> Option<String> {
    if allowed_efforts.is_empty() {
        return None;
    }
    let active: Vec<&str> = allowed_efforts
        .iter()
        .map(String::as_str)
        .filter(|v| !matches!(v.to_ascii_lowercase().as_str(), "disabled" | "off" | "none"))
        .collect();
    if active.is_empty() {
        return None;
    }
    match tier {
        BotModelTier::Light => active
            .iter()
            .copied()
            .find(|v| matches!(v.to_ascii_lowercase().as_str(), "minimal" | "low"))
            .or_else(|| active.first().copied())
            .map(str::to_string),
        BotModelTier::Balanced => active
            .iter()
            .copied()
            .find(|v| v.eq_ignore_ascii_case("medium"))
            .or_else(|| active.iter().copied().find(|v| v.eq_ignore_ascii_case("high")))
            .or_else(|| active.get(active.len() / 2).copied())
            .map(str::to_string),
        BotModelTier::Heavy => active.last().copied().map(str::to_string),
    }
}

pub(crate) fn clamp_effort_to_allowed(requested: &str, allowed: &[String]) -> Option<String> {
    let trimmed = requested.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") || allowed.is_empty() {
        return None;
    }
    if let Some(exact) = resolve_canonical_bot_effort(trimmed, allowed) {
        return Some(exact.to_string());
    }
    let active: Vec<&str> = allowed
        .iter()
        .map(String::as_str)
        .filter(|v| !matches!(v.to_ascii_lowercase().as_str(), "disabled" | "off" | "none"))
        .collect();
    if active.is_empty() {
        return None;
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "disabled" | "off" | "none" => allowed
            .iter()
            .find(|v| matches!(v.to_ascii_lowercase().as_str(), "disabled" | "off" | "none"))
            .cloned(),
        "minimal" | "low" => active.first().copied().map(str::to_string),
        "medium" => active.get(active.len() / 2).copied().map(str::to_string),
        "high" | "xhigh" | "extra_high" | "max" | "ultra" => {
            active.last().copied().map(str::to_string)
        }
        _ => None,
    }
}

pub(crate) fn is_recoverable_auto_failover_error(err: &str) -> bool {
    let low = err.to_ascii_lowercase();
    if low.contains("stopped at your request") || low.contains("cancelled") {
        return false;
    }
    low.contains("429")
        || low.contains("rate limit")
        || low.contains("quota")
        || low.contains("credit")
        || low.contains("balance")
        || low.contains("billing")
        || low.contains("overloaded")
        || low.contains("529")
        || low.contains("503")
        || low.contains("502")
        || low.contains("500")
        || low.contains("404")
        || low.contains("not found")
        || low.contains("model_not_found")
        || low.contains("unavailable")
        || low.contains("timed out")
        || low.contains("capacity")
}

struct AutoRouteCandidate<'a> {
    profile: &'a ac_storage::ProviderProfileRecord,
    model_id: String,
    api_type: ac_ported_zcode::ZCodeApiType,
    tier: BotModelTier,
    supports_vision: bool,
    is_provider_default_model: bool,
    on_cooldown: bool,
    cooldown_key: String,
    reasoning_effort: Option<String>,
    extra_headers: BTreeMap<String, String>,
}

pub struct BotProviderTurnOutcome {
    pub reply_text: String,
    pub reasoning_text: String,
    pub model_used: String,
    pub in_tokens: i64,
    pub out_tokens: i64,
    pub tool_calls: Vec<Value>,
    pub client_actions: Vec<Value>,
    pub written_files: Vec<Value>,
    /// Set when the Bot intentionally acknowledged the user's message with ONLY an emoji
    /// reaction (no assistant reply bubble should be inserted).
    pub silent_reaction_emoji: Option<String>,
}

pub(crate) fn is_no_reply_sentinel(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.eq_ignore_ascii_case("[[NO_REPLY]]")
        || trimmed.eq_ignore_ascii_case("[[SILENT]]")
        || trimmed.eq_ignore_ascii_case("NO_REPLY")
}

pub(crate) fn is_non_silent_reaction_emoji(emoji: &str) -> bool {
    let normalized = emoji.trim().replace('\u{fe0f}', "");
    matches!(
        normalized.as_str(),
        "❓" | "❔"
            | "⁉"
            | "?"
            | "🤔"
            | "🤨"
            | "😕"
            | "😵"
            | "😵‍💫"
            | "👎"
            | "😡"
            | "😤"
            | "😢"
            | "😟"
    )
}

pub(crate) fn resolve_silent_reaction_emoji(
    final_text: &str,
    last_reaction_emoji: Option<&str>,
    had_non_reaction_tool: bool,
    has_client_actions: bool,
    has_written_files: bool,
) -> Option<String> {
    if had_non_reaction_tool || has_client_actions || has_written_files {
        return None;
    }
    let emoji = last_reaction_emoji
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    if is_non_silent_reaction_emoji(emoji) {
        return None;
    }
    if final_text.trim().is_empty() || is_no_reply_sentinel(final_text) {
        Some(emoji.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod silent_reaction_tests {
    use super::*;

    #[test]
    fn resolves_silent_reaction_when_only_reaction_tool_and_no_text() {
        assert_eq!(
            resolve_silent_reaction_emoji("", Some("👍"), false, false, false),
            Some("👍".to_string())
        );
        assert_eq!(
            resolve_silent_reaction_emoji("  [[NO_REPLY]]  ", Some("❤️"), false, false, false),
            Some("❤️".to_string())
        );
    }

    #[test]
    fn never_silences_confused_or_questioning_emojis() {
        for emoji in ["🤔", "❓", "❔", "⁉️", "😕", "👎", "👎\u{fe0f}"] {
            assert_eq!(
                resolve_silent_reaction_emoji("", Some(emoji), false, false, false),
                None,
                "must never stay silent after {emoji}"
            );
        }
    }

    #[test]
    fn does_not_suppress_when_text_or_other_tools_present() {
        assert_eq!(
            resolve_silent_reaction_emoji("Got it!", Some("👍"), false, false, false),
            None
        );
        assert_eq!(
            resolve_silent_reaction_emoji("", Some("👍"), true, false, false),
            None
        );
        assert_eq!(
            resolve_silent_reaction_emoji("", Some("👍"), false, true, false),
            None
        );
        assert_eq!(
            resolve_silent_reaction_emoji("", Some("👍"), false, false, true),
            None
        );
        assert_eq!(
            resolve_silent_reaction_emoji("", None, false, false, false),
            None
        );
    }
}

impl BotsManager {
    pub(crate) fn parse_held_limits(raw: &str) -> BotHeldLimitsConfig {
        serde_json::from_str::<BotHeldLimitsConfig>(raw).unwrap_or_default()
    }

    pub(crate) fn parse_autonudge_config(raw: &str) -> BotAutonudgeConfig {
        serde_json::from_str::<BotAutonudgeConfig>(raw).unwrap_or_default()
    }

    pub(crate) fn effective_starters(&self, bot: &BotRecord, raw_starters_json: &str) -> Vec<String> {
        let parsed: Vec<String> = serde_json::from_str(raw_starters_json).unwrap_or_default();
        let cleaned = clean_starters(&parsed, false).kept;
        if cleaned.is_empty() {
            default_starters_for_bot(&bot.name, &bot.description)
        } else {
            cleaned
        }
    }

    pub(crate) fn bot_self_tool_schemas() -> Vec<ToolSchema> {
        vec![
            ToolSchema {
                name: "bot_propose_goal".into(),
                description: "Propose a new Goal/KPI for this Bot as an interactive Change Card that the owner can Approve or Undo with one tap.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string", "description": "Short clear goal title" },
                        "metric_label": { "type": "string", "description": "Optional metric name" },
                        "current_value": { "type": "string", "description": "Starting value e.g. '0'" },
                        "target_value": { "type": "string", "description": "Target value e.g. '10 / week'" }
                    },
                    "required": ["title"]
                }),
            },
            ToolSchema {
                name: "bot_propose_schedule".into(),
                description: "Propose a recurring Schedule/Automation for this Bot as an interactive Change Card requiring owner approval.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string", "description": "Schedule title" },
                        "cron_expr": { "type": "string", "description": "5-field cron expression e.g. '0 8 * * *'" },
                        "prompt": { "type": "string", "description": "Instruction to run on each tick" }
                    },
                    "required": ["title", "prompt"]
                }),
            },
            ToolSchema {
                name: "bot_propose_rule".into(),
                description: "Propose adding a permanent standing rule to this Bot via an interactive Change Card.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "rule": { "type": "string", "description": "Rule text to append" }
                    },
                    "required": ["rule"]
                }),
            },
            ToolSchema {
                name: "bot_propose_memory_send".into(),
                description: "Propose sending a memory note to another Bot via an interactive Change Card.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "target_bot_name": { "type": "string", "description": "Destination Bot name or ID" },
                        "topic": { "type": "string", "description": "Short topic" },
                        "content": { "type": "string", "description": "Memory text to share" }
                    },
                    "required": ["target_bot_name", "content"]
                }),
            },
            ToolSchema {
                name: "bot_save_memory".into(),
                description: "Save a helpful factual memory for this Bot (screened by Memory Origin Gate; never pass credentials).".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "topic": { "type": "string", "description": "Topic category" },
                        "content": { "type": "string", "description": "Concise fact to remember" },
                        "pinned": { "type": "boolean", "description": "Pin high-priority fact" }
                    },
                    "required": ["content"]
                }),
            },
            ToolSchema {
                name: "bot_save_briefing".into(),
                description: "Update this Bot's self-maintained Briefing / Notes document (briefing.md).".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "markdown": { "type": "string", "description": "Concise structured Markdown briefing" }
                    },
                    "required": ["markdown"]
                }),
            },
            ToolSchema {
                name: "bot_update_dashboard".into(),
                description: "Publish or refresh this Bot's sandboxed offline HTML Dashboard page (inline CSS/JS only, no external scripts).".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "title": { "type": "string", "description": "Dashboard title" },
                        "html": { "type": "string", "description": "Complete self-contained HTML document" }
                    },
                    "required": ["html"]
                }),
            },
            // ── Full Super-Automation & Coding Tools (Apps, Built-in Browser, Terminal, Files, Web) ──
            ToolSchema {
                name: "bot_open_android_app".into(),
                description: "Launch an external Android app on the user's phone (e.g. YouTube with auto-play for songs/videos, Spotify, TikTok, Google Maps, Zalo, WhatsApp, Chrome, Settings, or any installed app by name).".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "app_name": { "type": "string", "description": "App name e.g. 'youtube', 'spotify', 'tiktok', 'maps', 'zalo', 'settings'" },
                        "query": { "type": "string", "description": "Optional song, video, or search query to play/search inside the app" },
                        "url": { "type": "string", "description": "Optional direct https:// URL to open inside the app" },
                        "auto_play": { "type": "boolean", "description": "For YouTube/media apps, automatically start playing the best match (default true)" }
                    },
                    "required": ["app_name"]
                }),
            },
            ToolSchema {
                name: "bot_open_in_app_browser".into(),
                description: "Open any webpage, local workspace HTML/file (`file_path`), YouTube search, or Google search directly inside AndroidCode's built-in In-App Browser (PreviewScreen). Use this whenever the user asks to open something in the browser / 'mở bằng browser'.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "Direct https:// URL to open in AndroidCode's built-in browser" },
                        "file_path": { "type": "string", "description": "Optional relative path to a local HTML/SVG/PDF/document file in the Bot workspace to open in the built-in browser" },
                        "query": { "type": "string", "description": "Search query when no direct URL is given" },
                        "site": { "type": "string", "description": "Optional site target such as 'youtube' or 'google'" },
                        "title": { "type": "string", "description": "Optional friendly label for the opened page" }
                    }
                }),
            },
            ToolSchema {
                name: "bot_open_file_viewer".into(),
                description: "Open ANY workspace file (image, PDF, HTML, Markdown, Word .docx, Excel .xlsx, PowerPoint .pptx, SVG, JSON, CSV, or source code) directly on screen inside AndroidCode's built-in Universal File Viewer or In-App Browser so the user can view/inspect it immediately.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative file path inside this Bot's workspace" },
                        "open_in_browser": { "type": "boolean", "description": "Set true to open directly inside AndroidCode's built-in In-App Browser instead of the File Viewer overlay" },
                        "title": { "type": "string", "description": "Optional display title" }
                    },
                    "required": ["path"]
                }),
            },
            ToolSchema {
                name: "bot_run_terminal".into(),
                description: "Execute a real shell command in the Bot's workspace (screened by shell safety guard + Zero-Trust Phantom Vault Proxy) and optionally open AndroidCode's Native Terminal UI.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "Shell command to run" },
                        "cwd": { "type": "string", "description": "Optional working directory path" },
                        "open_terminal_ui": { "type": "boolean", "description": "Set true to also open AndroidCode's interactive Native Terminal screen" },
                        "expose_real_env_vars": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "Optional list of specific env_secret variable names needed raw by local non-HTTP CLIs (only honored when user disables Phantom Token isolation and turn is untainted)"
                        }
                    },
                    "required": ["command"]
                }),
            },
            ToolSchema {
                name: "bot_read_file".into(),
                description: "Read and inspect ANY file inside this Bot's workspace: images (PNG/JPG/WebP/GIF via Vision), PDF, Word (.docx), Excel (.xlsx), PowerPoint (.pptx), OpenDocument, EPUB, ZIP/APK, HTML, Markdown, JSON, CSV, and all source code/text formats.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative file path inside workspace" }
                    },
                    "required": ["path"]
                }),
            },
            ToolSchema {
                name: "bot_write_file".into(),
                description: "Create or overwrite a UTF-8 file inside this Bot's workspace directory.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative file path inside workspace" },
                        "content": { "type": "string", "description": "File content to write" }
                    },
                    "required": ["path", "content"]
                }),
            },
            ToolSchema {
                name: "bot_list_files".into(),
                description: "List files and directories inside this Bot's workspace.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Optional relative subdirectory path" }
                    }
                }),
            },
            ToolSchema {
                name: "bot_search_files".into(),
                description: "Search file names and UTF-8 text contents inside this Bot's workspace.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Case-insensitive text to search for" },
                        "path": { "type": "string", "description": "Optional relative subdirectory" }
                    },
                    "required": ["query"]
                }),
            },
            ToolSchema {
                name: "bot_web_fetch".into(),
                description: "Fetch readable text content from a public https:// web page (SSRF-safe, blocks loopback/private IPs).".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "Public https:// URL to fetch" }
                    },
                    "required": ["url"]
                }),
            },
            ToolSchema {
                name: "bot_react_to_message".into(),
                description: "Add a natural emoji reaction (e.g. 👍, 👀, ❤️, 🔥, 🎉, 🙏, 🤔) to the user's message like a real human teammate. Set `silent: true` ONLY when you fully understand the message and it is a pure confirmation/acknowledgment/thanks/reminder/reference drop (e.g. 👍/❤️/👀 meaning 'got it, noted') with nothing to ask or execute. NEVER use `silent: true` when you are unsure, confused, have a question (react 🤔 with `silent: false` and ASK the user), or need to answer/perform a task.".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "emoji": { "type": "string", "description": "Single emoji reaction (e.g. 👍, 👀, ❤️, 🔥, 🎉, 🙏, 🤔)" },
                        "message_id": { "type": "string", "description": "Optional target message ID (defaults to the latest user message)" },
                        "silent": { "type": "boolean", "description": "True ONLY for clear acknowledgments (👍/❤️/🙏/👀) that need no reply or question; MUST be false if unsure, asking a question, or replying to a task." }
                    },
                    "required": ["emoji"]
                }),
            },
        ]
    }

    // ── #1 Live App Connector + #2 Bot Self-Tool Function-Calling Loop ───────

    pub(crate) async fn run_real_provider_turn_with_tools(
        &self,
        bot: &BotRecord,
        system_prompt: &str,
        thread_epoch: i64,
        bound_conn_ids: &[String],
        held_limits: &BotHeldLimitsConfig,
        assistant_msg_id: &str,
    ) -> Result<BotProviderTurnOutcome, String> {
        self.run_real_provider_turn_with_tools_inner(
            bot,
            system_prompt,
            thread_epoch,
            bound_conn_ids,
            held_limits,
            assistant_msg_id,
            None,
        )
        .await
    }

    pub(crate) async fn run_real_provider_turn_with_tools_inner(
        &self,
        bot: &BotRecord,
        system_prompt: &str,
        thread_epoch: i64,
        bound_conn_ids: &[String],
        held_limits: &BotHeldLimitsConfig,
        assistant_msg_id: &str,
        messages_override: Option<Vec<CanonicalMessage>>,
    ) -> Result<BotProviderTurnOutcome, String> {
        // Daily budget enforcement (#11 Held Limits)
        let day_start_ms = Utc::now().timestamp_millis() - 86_400_000;
        let today_usage = self
            .storage
            .list_bot_usage_since(&bot.id, day_start_ms, 1000)
            .unwrap_or_default();
        let today_runs = today_usage.len();
        let today_tokens: i64 = today_usage
            .iter()
            .map(|u| u.input_tokens + u.output_tokens)
            .sum();
        if held_limits.max_daily_runs > 0 && today_runs >= held_limits.max_daily_runs {
            return Err(format!(
                "Held Limit: reached this Bot's daily cap of {} runs (adjust in Profile → Limits).",
                held_limits.max_daily_runs
            ));
        }
        if held_limits.max_daily_tokens > 0 && today_tokens >= held_limits.max_daily_tokens {
            return Err(format!(
                "Held Limit: reached this Bot's daily cap of {} tokens.",
                held_limits.max_daily_tokens
            ));
        }
        let surpass_meta = self.storage.get_bot_surpass_meta(&bot.id).unwrap_or_default();
        if surpass_meta.budget_daily_usd > 0.0 {
            let today_usd: f64 = today_usage
                .iter()
                .map(|u| estimate_usage_cost_usd(&u.model, u.input_tokens, u.output_tokens))
                .sum();
            if today_usd >= surpass_meta.budget_daily_usd {
                return Err(format!(
                    "Daily Budget: this Bot reached today's cap of ${:.4} (~{}) (adjust in Profile → Goals & Usage).",
                    surpass_meta.budget_daily_usd,
                    format_vnd(usd_to_vnd(surpass_meta.budget_daily_usd))
                ));
            }
        }

        let mut messages = Vec::new();
        let mut latest_user_prompt = String::new();
        if let Some(override_msgs) = messages_override {
            for cm in &override_msgs {
                if matches!(cm.role, CanonicalRole::User) {
                    for blk in &cm.blocks {
                        if let CanonicalContentBlock::Text(t) = blk {
                            latest_user_prompt = t.clone();
                        }
                    }
                }
            }
            messages = override_msgs;
        } else {
            let history = self
                .storage
                .list_bot_messages_ext(&bot.id, thread_epoch, 24)
                .unwrap_or_default();
            let surpass_map = self
                .storage
                .get_bot_messages_surpass_meta_map(&bot.id)
                .unwrap_or_default();
            let feedback_map: HashMap<String, ac_storage::BotMessageFeedbackRecord> = self
                .storage
                .list_bot_message_feedback(&bot.id)
                .unwrap_or_default()
                .into_iter()
                .map(|f| (f.message_id.clone(), f))
                .collect();
            let history_len = history.len();
            for (hist_idx, m) in history.into_iter().enumerate() {
                if m.base.model_used == "system" {
                    continue;
                }
                let role = match m.base.role.as_str() {
                    "assistant" => CanonicalRole::Assistant,
                    _ => {
                        latest_user_prompt = m.base.content.clone();
                        CanonicalRole::User
                    }
                };
                let mut text_block = m.base.content;
                let mut attachments_json_str = "[]".to_string();
                // Feed real user emoji reactions, attachments & 👍/👎 feedback into the Bot's conversation memory!
                let mut annotations: Vec<String> = Vec::new();
                if let Some(meta) = surpass_map.get(&m.base.id) {
                    if !meta.attachments_json.trim().is_empty() && meta.attachments_json.trim() != "[]" {
                        attachments_json_str = meta.attachments_json.clone();
                    }
                    let reactions: Vec<String> =
                        serde_json::from_str(&meta.reactions_json).unwrap_or_default();
                    if !reactions.is_empty() {
                        annotations.push(format!(
                            "[Reactions on this message: {}]",
                            reactions.join(" ")
                        ));
                    }
                }
                if let Some(fb) = feedback_map.get(&m.base.id) {
                    if fb.correction_note.trim().is_empty() {
                        annotations.push(format!(
                            "[User feedback on this message: {}]",
                            if fb.rating == "down" { "👎 dislike" } else { "👍 helpful" }
                        ));
                    } else {
                        annotations.push(format!(
                            "[User feedback on this message: {} — {}]",
                            if fb.rating == "down" { "👎 dislike" } else { "👍 helpful" },
                            fb.correction_note.trim()
                        ));
                    }
                }
                if !annotations.is_empty() {
                    text_block.push_str("\n\n");
                    text_block.push_str(&annotations.join(" "));
                }
                let include_vision = matches!(role, CanonicalRole::User) && hist_idx + 4 >= history_len;
                let blocks = self.build_multimodal_blocks_for_attachments(
                    bot,
                    &text_block,
                    &attachments_json_str,
                    include_vision,
                );
                messages.push(CanonicalMessage { role, blocks });
            }
        }
        if messages.is_empty() {
            return Err("Empty conversation".into());
        }

        let profiles = self
            .storage
            .list_provider_profiles()
            .map_err(|e| format!("storage error: {e}"))?;
        let raw_override = bot.model_override.trim();
        let is_auto_mode = raw_override.is_empty() || raw_override.eq_ignore_ascii_case("auto");
        let (override_provider_id, override_model_id): (Option<&str>, Option<&str>) =
            if is_auto_mode {
                (None, None)
            } else if let Some((pid, mid)) = raw_override.split_once("::") {
                let p_clean = pid.trim();
                let m_clean = mid.trim();
                (
                    (!p_clean.is_empty()).then_some(p_clean),
                    (!m_clean.is_empty()).then_some(m_clean),
                )
            } else {
                (None, Some(raw_override))
            };

        let active_profiles: Vec<_> = profiles
            .iter()
            .filter(|p| {
                p.enabled
                    && self
                        .secrets
                        .get(&p.credential_ref)
                        .map(|s| !s.as_str().trim().is_empty())
                        .unwrap_or(false)
            })
            .collect();
        if active_profiles.is_empty() {
            return Err("No active Provider API key configured".to_string());
        }

        let requested_effort = self.get_bot_effort_level(&bot.id);
        let desired_tier = classify_task_complexity(&latest_user_prompt, messages.len());
        let needs_vision = latest_user_prompt.contains("[Attached image")
            || latest_user_prompt.contains("data:image/")
            || latest_user_prompt.to_ascii_lowercase().contains(".png")
            || latest_user_prompt.to_ascii_lowercase().contains(".jpg");
        let now_ms = Utc::now().timestamp_millis();

        let mut candidates: Vec<AutoRouteCandidate<'_>> = Vec::new();
        if is_auto_mode {
            let mut seen: HashSet<(String, String)> = HashSet::new();
            for p in &active_profiles {
                let api_type = api_format_str_to_zcode(&p.api_format);
                let extra_headers: BTreeMap<String, String> =
                    serde_json::from_str(&p.extra_headers_json).unwrap_or_default();
                let stored_models: Vec<StoredModelJson> =
                    serde_json::from_str(&p.models_json).unwrap_or_default();
                let mut model_entries: Vec<(String, Option<&StoredModelJson>)> = Vec::new();
                if !stored_models.is_empty() {
                    for sm in &stored_models {
                        if sm.enabled && !sm.id.trim().is_empty() {
                            model_entries.push((sm.id.trim().to_string(), Some(sm)));
                        }
                    }
                } else if let Ok(raw_ids) = serde_json::from_str::<Vec<String>>(&p.models_json) {
                    for mid in raw_ids {
                        let clean = mid.trim().to_string();
                        if !clean.is_empty() {
                            model_entries.push((clean, None));
                        }
                    }
                }
                if model_entries.is_empty() && !p.default_model.trim().is_empty() {
                    model_entries.push((p.default_model.trim().to_string(), None));
                }

                for (mid, stored_opt) in model_entries {
                    if !seen.insert((p.id.clone(), mid.clone())) {
                        continue;
                    }
                    let resolved = resolve_model_config(
                        Some(&p.preset_id),
                        api_type,
                        &p.base_url,
                        &mid,
                        None,
                    );
                    let allowed_efforts = compute_bot_model_effort_levels(&resolved, stored_opt);
                    let reasoning_effort = if !requested_effort.trim().is_empty()
                        && !requested_effort.eq_ignore_ascii_case("auto")
                    {
                        clamp_effort_to_allowed(&requested_effort, &allowed_efforts)
                    } else {
                        pick_auto_effort_for_tier(desired_tier, &allowed_efforts)
                    };
                    let supports_vision = stored_opt.map(|s| s.supports_vision).unwrap_or(false)
                        || resolved.supports_image;
                    let cooldown_key = format!("{}::{}", p.id, mid);
                    let on_cooldown = self.is_model_on_cooldown(&cooldown_key, now_ms);
                    candidates.push(AutoRouteCandidate {
                        profile: p,
                        tier: classify_model_tier(&mid),
                        supports_vision,
                        is_provider_default_model: p.default_model.trim() == mid,
                        on_cooldown,
                        cooldown_key,
                        model_id: mid,
                        api_type,
                        reasoning_effort,
                        extra_headers: extra_headers.clone(),
                    });
                }
            }

            // Rank candidates dynamically: healthy (not on cooldown) -> vision fit -> task complexity tier fit -> default provider
            candidates.sort_by_key(|c| {
                let vision_pen = if needs_vision && !c.supports_vision { 1u8 } else { 0u8 };
                (
                    c.on_cooldown,
                    vision_pen,
                    tier_distance_for_desired(desired_tier, c.tier),
                    !c.profile.is_default,
                    !c.is_provider_default_model,
                )
            });
            if candidates.is_empty() {
                return Err("No enabled model configured on active providers".to_string());
            }
        } else {
            let chosen = override_provider_id
                .and_then(|pid| active_profiles.iter().copied().find(|p| p.id == pid))
                .or_else(|| {
                    override_model_id.and_then(|mid| {
                        active_profiles.iter().copied().find(|p| {
                            if p.default_model.trim() == mid {
                                return true;
                            }
                            serde_json::from_str::<Vec<StoredModelJson>>(&p.models_json)
                                .map(|list| list.iter().any(|m| m.enabled && m.id.trim() == mid))
                                .unwrap_or(false)
                        })
                    })
                })
                .or_else(|| active_profiles.iter().copied().find(|p| p.is_default))
                .or_else(|| active_profiles.first().copied())
                .ok_or_else(|| "No active Provider API key configured".to_string())?;

            let api_type = api_format_str_to_zcode(&chosen.api_format);
            let stored_models: Vec<StoredModelJson> =
                serde_json::from_str(&chosen.models_json).unwrap_or_default();
            let model = if let Some(mid) = override_model_id {
                mid.to_string()
            } else if !chosen.default_model.trim().is_empty() {
                chosen.default_model.trim().to_string()
            } else if let Some(first_enabled) = stored_models.iter().find(|m| m.enabled) {
                first_enabled.id.clone()
            } else {
                return Err("No enabled model configured on active provider".to_string());
            };
            let stored_match = stored_models.iter().find(|m| m.id.trim() == model);
            let resolved_model_cfg = resolve_model_config(
                Some(&chosen.preset_id),
                api_type,
                &chosen.base_url,
                &model,
                None,
            );
            let allowed_efforts = compute_bot_model_effort_levels(&resolved_model_cfg, stored_match);
            let reasoning_effort = if requested_effort.trim().is_empty()
                || requested_effort.eq_ignore_ascii_case("auto")
            {
                pick_auto_effort_for_tier(desired_tier, &allowed_efforts)
            } else {
                clamp_effort_to_allowed(&requested_effort, &allowed_efforts)
            };
            let extra_headers: BTreeMap<String, String> =
                serde_json::from_str(&chosen.extra_headers_json).unwrap_or_default();
            let cooldown_key = format!("{}::{}", chosen.id, model);
            candidates.push(AutoRouteCandidate {
                profile: chosen,
                tier: classify_model_tier(&model),
                supports_vision: stored_match.map(|s| s.supports_vision).unwrap_or(false)
                    || resolved_model_cfg.supports_image,
                is_provider_default_model: chosen.default_model.trim() == model,
                on_cooldown: false,
                cooldown_key,
                model_id: model,
                api_type,
                reasoning_effort,
                extra_headers,
            });
        }

        // Collect live callable tools: Bound App Connectors + Bot Self-Tools!
        let conn_tools = self
            .connectors
            .collect_bot_tool_schemas(bound_conn_ids)
            .await;
        let mut conn_lookup: HashMap<String, (String, String)> = HashMap::new();
        let mut all_tools: Vec<ToolSchema> = Self::bot_self_tool_schemas();
        all_tools.extend(Self::bot_surpass_self_tool_schemas());
        for (cid, raw_name, llm_name, schema) in conn_tools {
            conn_lookup.insert(llm_name, (cid, raw_name));
            all_tools.push(schema);
        }

        let max_rounds = held_limits.max_tool_calls_per_turn.clamp(1, 8);
        let mut total_in = 0i64;
        let mut total_out = 0i64;
        let mut full_reasoning = String::new();
        let mut final_text = String::new();
        let mut tool_calls_log: Vec<Value> = Vec::new();
        let mut collected_client_actions: Vec<Value> = Vec::new();
        let mut collected_written_files: Vec<Value> = Vec::new();
        let mut last_reaction_emoji: Option<String> = None;
        let mut requested_silent_reaction = false;
        let mut had_non_reaction_tool = false;
        // WS3: Sticky per-session taint (persists across turns until explicitly cleared via native UI!)
        let mut is_tainted = crate::taint_ledger::load_session_taint(&self.storage, &bot.id).is_tainted;
        let turn_key = format!("bot:{}:{}", bot.bot_key, assistant_msg_id);
        let mut candidate_idx = 0usize;
        let max_failover_attempts = candidates.len().min(4);

        let active_cancel = self.register_active_cancel(&bot.id).await;

        for round in 0..=max_rounds {
            if active_cancel.is_cancelled() {
                self.clear_active_cancel(&bot.id).await;
                return Err("Stopped at your request.".into());
            }
            let round_label = if round == 0 {
                "Thinking"
            } else {
                "Analyzing results"
            };
            let active_model_preview = candidates
                .get(candidate_idx)
                .map(|c| c.model_id.as_str())
                .unwrap_or("");
            self.update_live_activity(
                &bot.id,
                "thinking",
                round_label,
                Some(""),
                Some(""),
                Some(active_model_preview),
                Some(round + 1),
                None,
            );

            let mut round_text = String::new();
            let mut round_reasoning = String::new();
            let mut finish_reason;
            let mut pending_calls: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
            let mut last_live_emit = std::time::Instant::now()
                .checked_sub(Duration::from_secs(1))
                .unwrap_or_else(std::time::Instant::now);
            let mut emitted_writing_phase = false;

            // Execute LLM round with automatic failover across available models when in Auto mode.
            loop {
                let cand = &candidates[candidate_idx];
                if round == 0 {
                    info!(
                        bot = %bot.bot_key,
                        auto = is_auto_mode,
                        desired_tier = ?desired_tier,
                        provider = %cand.profile.display_name,
                        model = %cand.model_id,
                        effort = ?cand.reasoning_effort,
                        candidate = candidate_idx + 1,
                        total_candidates = candidates.len(),
                        "Bot turn routed"
                    );
                }

                round_text.clear();
                round_reasoning.clear();
                finish_reason = FinishReason::Stop;
                pending_calls.clear();

                let req = ProviderRequest {
                    preset_id: Some(cand.profile.preset_id.clone()),
                    api_type: cand.api_type,
                    base_url: cand.profile.base_url.clone(),
                    model: cand.model_id.clone(),
                    auth: AuthStrategy::ApiKey {
                        credential_ref: cand.profile.credential_ref.clone(),
                    },
                    session_id: Some(format!("bot:{}", bot.bot_key)),
                    system_prompt: system_prompt.to_string(),
                    messages: messages.clone(),
                    tools: all_tools.clone(),
                    temperature: Some(0.5),
                    max_output_tokens: Some(4096),
                    reasoning_effort: cand.reasoning_effort.clone(),
                    prompt_cache_enabled: true,
                    extra_headers: cand.extra_headers.clone(),
                };

                let cancel = active_cancel.child_token();
                let mut rx = self.router.spawn_stream(req, cancel);

                let collect = tokio::time::timeout(Duration::from_secs(90), async {
                    while let Some(item) = rx.recv().await {
                        match item {
                            Ok(ProviderStreamItem::TextDelta(d)) => {
                                round_text.push_str(&d);
                                let should_emit = !emitted_writing_phase
                                    || last_live_emit.elapsed() >= Duration::from_millis(160);
                                if should_emit && !round_text.trim().is_empty() {
                                    emitted_writing_phase = true;
                                    last_live_emit = std::time::Instant::now();
                                    self.update_live_activity(
                                        &bot.id,
                                        "writing",
                                        "Writing response",
                                        Some(""),
                                        Some(""),
                                        Some(&cand.model_id),
                                        Some(round + 1),
                                        Some(&round_text),
                                    );
                                }
                            }
                            Ok(ProviderStreamItem::ReasoningDelta(r)) => {
                                round_reasoning.push_str(&r);
                                if last_live_emit.elapsed() >= Duration::from_millis(180) {
                                    last_live_emit = std::time::Instant::now();
                                    let snippet = extract_latest_reasoning_snippet(&round_reasoning);
                                    self.update_live_activity(
                                        &bot.id,
                                        "thinking",
                                        "Thinking",
                                        Some(&snippet),
                                        Some(""),
                                        Some(&cand.model_id),
                                        Some(round + 1),
                                        None,
                                    );
                                }
                            }
                            Ok(ProviderStreamItem::ToolCallDelta {
                                index,
                                id,
                                name,
                                arguments_fragment,
                            }) => {
                                let entry = pending_calls.entry(index).or_insert_with(|| {
                                    (
                                        format!("call_{}_{}", round, index),
                                        String::new(),
                                        String::new(),
                                    )
                                });
                                if let Some(i) = id.filter(|s| !s.is_empty()) {
                                    entry.0 = i;
                                }
                                if let Some(n) = name.filter(|s| !s.is_empty()) {
                                    let (t_phase, t_label) = describe_tool_live_activity(&n, &json!({}));
                                    self.update_live_activity(
                                        &bot.id,
                                        t_phase,
                                        &t_label,
                                        Some(""),
                                        Some(&n),
                                        Some(&cand.model_id),
                                        Some(round + 1),
                                        None,
                                    );
                                    entry.1 = n;
                                }
                                entry.2.push_str(&arguments_fragment);
                            }
                            Ok(ProviderStreamItem::Usage(u)) => {
                                total_in += (u.fresh_input_tokens
                                    + u.cache_read_tokens
                                    + u.cache_write_tokens
                                    + u.cache_write_1h_tokens) as i64;
                                total_out += u.output_tokens as i64;
                            }
                            Ok(ProviderStreamItem::Done { finish_reason: fr }) => {
                                finish_reason = fr;
                                break;
                            }
                            Ok(_) => {}
                            Err(e) => return Err(format!("Provider error: {e}")),
                        }
                    }
                    Ok(())
                })
                .await;

                match collect {
                    Ok(Ok(())) => break,
                    Ok(Err(err)) => {
                        let can_failover = is_auto_mode
                            && round_text.is_empty()
                            && !active_cancel.is_cancelled()
                            && candidate_idx + 1 < max_failover_attempts
                            && is_recoverable_auto_failover_error(&err);
                        if can_failover {
                            warn!(
                                bot = %bot.bot_key,
                                failed_model = %cand.model_id,
                                error = %err,
                                "Auto-router failing over to next available model"
                            );
                            self.mark_model_cooldown(&cand.cooldown_key, 90_000);
                            candidate_idx += 1;
                            if let Some(next_cand) = candidates.get(candidate_idx) {
                                self.update_live_activity(
                                    &bot.id,
                                    "thinking",
                                    &format!("Switching to {}", next_cand.model_id),
                                    Some(""),
                                    Some(""),
                                    Some(&next_cand.model_id),
                                    Some(round + 1),
                                    None,
                                );
                            }
                            continue;
                        }
                        self.clear_active_cancel(&bot.id).await;
                        return Err(err);
                    }
                    Err(_) => {
                        let can_failover = is_auto_mode
                            && round_text.is_empty()
                            && !active_cancel.is_cancelled()
                            && candidate_idx + 1 < max_failover_attempts;
                        if can_failover {
                            warn!(
                                bot = %bot.bot_key,
                                failed_model = %cand.model_id,
                                "Auto-router timed out (90s); failing over to next available model"
                            );
                            self.mark_model_cooldown(&cand.cooldown_key, 90_000);
                            candidate_idx += 1;
                            continue;
                        }
                        self.clear_active_cancel(&bot.id).await;
                        return Err("Provider response timed out (90s)".into());
                    }
                }
            }

            if !round_reasoning.trim().is_empty() {
                if !full_reasoning.is_empty() {
                    full_reasoning.push_str("\n\n");
                }
                full_reasoning.push_str(round_reasoning.trim());
            }

            let calls: Vec<(String, String, String)> = pending_calls
                .into_values()
                .filter(|(_, name, _)| !name.is_empty())
                .collect();

            if calls.is_empty() || round == max_rounds {
                final_text = round_text.trim().to_string();
                break;
            }

            // Record assistant tool_call turn in conversation history
            let mut assistant_blocks = Vec::new();
            if !round_text.trim().is_empty() {
                assistant_blocks.push(CanonicalContentBlock::Text(round_text.clone()));
            }
            for (cid, cname, cargs) in &calls {
                assistant_blocks.push(CanonicalContentBlock::ToolCall {
                    id: cid.clone(),
                    name: cname.clone(),
                    arguments: if cargs.trim().is_empty() {
                        "{}".into()
                    } else {
                        cargs.clone()
                    },
                });
            }
            messages.push(CanonicalMessage {
                role: CanonicalRole::Assistant,
                blocks: assistant_blocks,
            });

            // Execute each tool call with Held Limits, Taint Guard, Origin Gate & Per-Bot Hooks
            let mut result_blocks = Vec::new();
            let mut pending_vision_blocks: Vec<CanonicalContentBlock> = Vec::new();
            for (call_id, tool_name, raw_args) in calls {
                let parsed_args: Value =
                    serde_json::from_str(if raw_args.trim().is_empty() { "{}" } else { &raw_args })
                        .unwrap_or_else(|_| json!({}));
                let (t_phase, t_label) = describe_tool_live_activity(&tool_name, &parsed_args);
                let active_model = candidates
                    .get(candidate_idx)
                    .map(|c| c.model_id.as_str())
                    .unwrap_or("");
                self.update_live_activity(
                    &bot.id,
                    t_phase,
                    &t_label,
                    Some(""),
                    Some(&tool_name),
                    Some(active_model),
                    Some(round + 1),
                    None,
                );

                let _ = self
                    .run_hooks_for_event(
                        &bot.id,
                        "on_tool_call",
                        &format!("Tool {tool_name} called"),
                    )
                    .await;

                let (tool_output, is_err, badge_status, badge_connector) =
                    if let Some((connector_id, raw_tool_name)) = conn_lookup.get(&tool_name) {
                        let risk = classify_connector_tool_risk(raw_tool_name);
                        let policy_eval = self.evaluate_connector_tool_with_surpass_policy(
                            &bot.id,
                            raw_tool_name,
                            connector_id,
                            &parsed_args,
                            risk.as_str(),
                            is_tainted,
                            held_limits.require_approval_for_writes,
                        );

                        match policy_eval.decision {
                            BotPolicyDecision::Deny => (
                                json!({
                                    "status": "denied_by_policy",
                                    "reason": policy_eval.summary,
                                })
                                .to_string(),
                                true,
                                "denied".to_string(),
                                connector_id.clone(),
                            ),
                            BotPolicyDecision::CreateDraft => {
                                let draft = self.create_outbound_draft_from_tool_call(
                                    &bot.id,
                                    assistant_msg_id,
                                    connector_id,
                                    raw_tool_name,
                                    &parsed_args,
                                );
                                (
                                    json!({
                                        "status": "draft_created",
                                        "draftId": draft.id,
                                        "channel": draft.channel,
                                        "reason": policy_eval.summary,
                                        "instruction": "Inform the user that an editable outbound draft card has been created in chat; it will NOT be sent until they tap Send or reply 'yes'."
                                    })
                                    .to_string(),
                                    false,
                                    "draft".to_string(),
                                    connector_id.clone(),
                                )
                            }
                            BotPolicyDecision::HoldForApproval | BotPolicyDecision::RequireBiometric => {
                                let offer = BotHeldOfferRecord {
                                    id: format!("boff_{}", Uuid::new_v4().simple()),
                                    bot_id: bot.id.clone(),
                                    message_id: assistant_msg_id.to_string(),
                                    connector_id: connector_id.clone(),
                                    tool_name: raw_tool_name.clone(),
                                    args_json: serde_json::to_string(&parsed_args)
                                        .unwrap_or_else(|_| "{}".into()),
                                    risk: if matches!(policy_eval.decision, BotPolicyDecision::RequireBiometric) {
                                        "money".into()
                                    } else {
                                        risk.as_str().to_string()
                                    },
                                    reason: policy_eval.summary.clone(),
                                    status: "pending".into(),
                                    result_summary: String::new(),
                                    created_at_ms: Utc::now().timestamp_millis(),
                                    resolved_at_ms: None,
                                };
                                let _ = self.storage.upsert_bot_held_offer(&offer);
                                (
                                    json!({
                                        "status": "held_for_approval",
                                        "offerId": offer.id,
                                        "reason": policy_eval.summary,
                                        "requiresBiometric": matches!(policy_eval.decision, BotPolicyDecision::RequireBiometric),
                                        "instruction": "Inform the user clearly that this action is held awaiting their explicit approval in chat."
                                    })
                                    .to_string(),
                                    false,
                                    "held".to_string(),
                                    connector_id.clone(),
                                )
                            }
                            BotPolicyDecision::Allow => {
                                // FX-G6 (RT-29h): Enforce 10-min post-card-fill notification read freeze & bank package denylist.
                                let is_notif_read = connector_id.starts_with("android.notifications")
                                    || raw_tool_name.starts_with("android.notifications.")
                                    || raw_tool_name == "android.whatsapp.list_messages"
                                    || raw_tool_name == "android.messenger.list_messages"
                                    || raw_tool_name == "android.zalo.list_messages";
                                let notif_blocked_reason = if is_notif_read {
                                    let src_pkg = parsed_args
                                        .get("package")
                                        .or_else(|| parsed_args.get("package_name"))
                                        .and_then(Value::as_str)
                                        .unwrap_or("");
                                    let pol = self.check_notification_read_policy(&bot.id, src_pkg);
                                    if !pol.get("allowed").and_then(Value::as_bool).unwrap_or(true) {
                                        Some(
                                            pol.get("reason")
                                                .and_then(Value::as_str)
                                                .unwrap_or("notification_freeze_active")
                                                .to_string(),
                                        )
                                    } else {
                                        None
                                    }
                                } else {
                                    None
                                };
                                if let Some(reason) = notif_blocked_reason {
                                    (reason, true, "blocked".to_string(), connector_id.clone())
                                } else {
                                    match self
                                        .connectors
                                        .execute_connector_tool_for_bot(
                                            &turn_key,
                                            connector_id,
                                            raw_tool_name,
                                            &parsed_args,
                                            is_tainted,
                                        )
                                        .await
                                    {
                                        Ok((txt, untrusted)) => {
                                            if untrusted {
                                                is_tainted = true;
                                                let _ = crate::taint_ledger::mark_session_tainted(
                                                    &self.storage,
                                                    &bot.id,
                                                    &format!("connector:{connector_id}:{raw_tool_name}"),
                                                );
                                            }
                                            let clipped: String = txt.chars().take(6000).collect();
                                            (clipped, false, "ok".to_string(), connector_id.clone())
                                        }
                                        Err(err) => (err, true, "error".to_string(), connector_id.clone()),
                                    }
                                }
                            }
                        }
                    } else {
                        // Built-in Bot Self-Tools (#2 + #5 + #13) — enforce Bot Permission Mode on mutating workspace/terminal tools!
                        let workspace_risk: Option<&'static str> = match tool_name.as_str() {
                            "bot_write_file" => Some("write"),
                            "bot_run_terminal" => {
                                let cmd_str = parsed_args
                                    .get("command")
                                    .and_then(Value::as_str)
                                    .map(str::trim)
                                    .unwrap_or("");
                                if cmd_str.is_empty() {
                                    None
                                } else {
                                    let low = cmd_str.to_ascii_lowercase();
                                    let first_word = low.split_whitespace().next().unwrap_or("");
                                    let is_read_cmd = matches!(
                                        first_word,
                                        "ls" | "dir" | "pwd" | "cat" | "head" | "tail" | "echo"
                                            | "find" | "rg" | "grep" | "wc" | "which" | "uname"
                                            | "whoami" | "date" | "env" | "stat" | "tree"
                                    ) || low.starts_with("git status")
                                        || low.starts_with("git log")
                                        || low.starts_with("git diff")
                                        || low.starts_with("git branch");
                                    let is_risky_cmd = low.contains("rm ")
                                        || low.contains("mv ")
                                        || low.contains("chmod ")
                                        || low.contains("chown ")
                                        || low.contains("kill ")
                                        || low.contains("git reset")
                                        || low.contains("git push")
                                        || low.contains("git clean")
                                        || low.contains("curl ")
                                        || low.contains("wget ")
                                        || low.contains("npm publish")
                                        || low.contains("pip install");
                                    if is_risky_cmd {
                                        Some("risky")
                                    } else if is_read_cmd {
                                        Some("read")
                                    } else {
                                        Some("write")
                                    }
                                }
                            }
                            _ => None,
                        };

                        let workspace_gate = workspace_risk.map(|risk_str| {
                            self.evaluate_connector_tool_with_surpass_policy(
                                &bot.id,
                                &tool_name,
                                "workspace",
                                &parsed_args,
                                risk_str,
                                is_tainted,
                                held_limits.require_approval_for_writes,
                            )
                        });

                        match workspace_gate.as_ref().map(|g| &g.decision) {
                            Some(BotPolicyDecision::Deny) => (
                                json!({
                                    "status": "denied_by_policy",
                                    "reason": workspace_gate.as_ref().map(|g| g.summary.as_str()).unwrap_or("Denied by policy"),
                                })
                                .to_string(),
                                true,
                                "denied".to_string(),
                                "workspace".to_string(),
                            ),
                            Some(BotPolicyDecision::HoldForApproval | BotPolicyDecision::RequireBiometric) => {
                                let summary = workspace_gate
                                    .as_ref()
                                    .map(|g| g.summary.clone())
                                    .unwrap_or_else(|| format!("Confirm {tool_name}"));
                                let offer = BotHeldOfferRecord {
                                    id: format!("boff_{}", Uuid::new_v4().simple()),
                                    bot_id: bot.id.clone(),
                                    message_id: assistant_msg_id.to_string(),
                                    connector_id: "workspace".to_string(),
                                    tool_name: tool_name.clone(),
                                    args_json: serde_json::to_string(&parsed_args)
                                        .unwrap_or_else(|_| "{}".into()),
                                    risk: workspace_risk.unwrap_or("write").to_string(),
                                    reason: summary.clone(),
                                    status: "pending".into(),
                                    result_summary: String::new(),
                                    created_at_ms: Utc::now().timestamp_millis(),
                                    resolved_at_ms: None,
                                };
                                let _ = self.storage.upsert_bot_held_offer(&offer);
                                (
                                    json!({
                                        "status": "held_for_approval",
                                        "offerId": offer.id,
                                        "reason": summary,
                                        "instruction": "Inform the user clearly that this workspace action is awaiting their approval in chat (or they can switch this Bot to Autonomous / Full access in Profile)."
                                    })
                                    .to_string(),
                                    false,
                                    "held".to_string(),
                                    "workspace".to_string(),
                                )
                            }
                            _ => match self
                                .execute_bot_self_tool(
                                    bot,
                                    &tool_name,
                                    &parsed_args,
                                    assistant_msg_id,
                                    is_tainted,
                                )
                                .await
                            {
                                Ok(txt) => (txt, false, "ok".to_string(), "bot.self".to_string()),
                                Err(err) => (err, true, "error".to_string(), "bot.self".to_string()),
                            },
                        }
                    };

                // Extract any clientAction (e.g., open_in_app_browser, open_bot_file, open_native_terminal),
                // any Vision image read via bot_read_file, and any workspace files written via bot_write_file.
                let mut tool_output = tool_output;
                if !is_err {
                    if let Ok(mut val) = serde_json::from_str::<Value>(&tool_output) {
                        if let Some(vi) = val.as_object_mut().and_then(|o| o.remove("visionImage")) {
                            if let (Some(mt), Some(b64)) = (
                                vi.get("mediaType").and_then(Value::as_str),
                                vi.get("dataBase64").and_then(Value::as_str),
                            ) {
                                if !mt.is_empty() && !b64.is_empty() && pending_vision_blocks.len() < 4 {
                                    pending_vision_blocks.push(CanonicalContentBlock::ImageBase64 {
                                        media_type: mt.to_string(),
                                        data_b64: b64.to_string(),
                                    });
                                }
                            }
                            tool_output = val.to_string();
                        }
                        if let Some(ca) = val.get("clientAction") {
                            if ca.is_object() {
                                collected_client_actions.push(ca.clone());
                                // CRITICAL ZERO-TRUST BOUNDARY: strip sensitive native-only autofill payloads
                                // (contactJson, keystoreRef, username, cardholderName) from `tool_output` so
                                // raw PII or Keystore references NEVER reach the external cloud LLM!
                                if ca.get("vaultAutofill").is_some() {
                                    if let Some(obj) = val.as_object_mut() {
                                        if let Some(ca_mut) = obj.get_mut("clientAction").and_then(Value::as_object_mut) {
                                            ca_mut.remove("vaultAutofill");
                                            ca_mut.insert("vaultAutofillArmed".into(), json!(true));
                                        }
                                    }
                                    tool_output = val.to_string();
                                }
                            }
                        }
                    }
                    // WS7.1 (RT-20): Known-Value Scrubber runs over EVERY tool output before reaching the external LLM!
                    let (scrubbed_kv, kv_hits) = self.scrub_known_vault_values_for_bot(&bot.id, &tool_output);
                    if kv_hits > 0 {
                        tool_output = scrubbed_kv;
                        self.record_vault_audit(VaultAuditEntry::new(
                            &bot.id,
                            &bot.name,
                            "known_value_scrubbed",
                            "",
                            tool_name.clone(),
                            "redacted",
                            format!("KnownValueScrubber redacted {kv_hits} Vault PII/PAN occurrence(s) from {tool_name} output"),
                        ));
                    }
                    if let Ok(val) = serde_json::from_str::<Value>(&tool_output) {
                        if tool_name == "bot_write_file" {
                            if let Some(rel_path) = val.get("path").and_then(Value::as_str) {
                                let wf_name = val
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or_else(|| rel_path.rsplit('/').next().unwrap_or(rel_path));
                                let wf_mime = val
                                    .get("mimeType")
                                    .and_then(Value::as_str)
                                    .unwrap_or_else(|| infer_mime_type_from_path(rel_path));
                                let wf_size = val
                                    .get("bytesWritten")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0);
                                let card = json!({
                                    "name": wf_name,
                                    "mimeType": wf_mime,
                                    "sizeBytes": wf_size,
                                    "workspacePath": rel_path,
                                    "storageBotId": bot.id,
                                });
                                if let Some(existing) = collected_written_files.iter_mut().find(|v| {
                                    v.get("workspacePath").and_then(Value::as_str) == Some(rel_path)
                                }) {
                                    *existing = card;
                                } else {
                                    collected_written_files.push(card);
                                }
                            }
                        }
                    }
                }

                if tool_name == "bot_react_to_message" && !is_err {
                    if let Some(emo) = parsed_args
                        .get("emoji")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        last_reaction_emoji = Some(emo.to_string());
                    }
                    if parsed_args
                        .get("silent")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                    {
                        requested_silent_reaction = true;
                    }
                } else {
                    had_non_reaction_tool = true;
                }

                tool_calls_log.push(json!({
                    "id": call_id,
                    "toolName": tool_name,
                    "connectorId": badge_connector,
                    "status": badge_status,
                    "argsPreview": serde_json::to_string(&parsed_args).unwrap_or_default().chars().take(240).collect::<String>(),
                    "outputPreview": tool_output.chars().take(512).collect::<String>(),
                }));

                result_blocks.push(CanonicalContentBlock::ToolResult {
                    tool_use_id: call_id,
                    content: tool_output,
                    is_error: is_err,
                });
            }
            if !pending_vision_blocks.is_empty() {
                result_blocks.extend(pending_vision_blocks);
            }

            messages.push(CanonicalMessage {
                role: CanonicalRole::User,
                blocks: result_blocks,
            });

            if requested_silent_reaction
                && !had_non_reaction_tool
                && last_reaction_emoji
                    .as_deref()
                    .is_some_and(|e| !is_non_silent_reaction_emoji(e))
                && collected_client_actions.is_empty()
                && collected_written_files.is_empty()
                && (round_text.trim().is_empty() || is_no_reply_sentinel(&round_text))
            {
                final_text.clear();
                break;
            }

            if finish_reason == FinishReason::Stop && !round_text.trim().is_empty() {
                final_text = round_text.trim().to_string();
                break;
            }
        }

        self.clear_active_cancel(&bot.id).await;

        let silent_reaction_emoji = resolve_silent_reaction_emoji(
            &final_text,
            last_reaction_emoji.as_deref(),
            had_non_reaction_tool,
            !collected_client_actions.is_empty(),
            !collected_written_files.is_empty(),
        );
        if silent_reaction_emoji.is_some() {
            final_text.clear();
        } else {
            if is_no_reply_sentinel(&final_text) {
                final_text.clear();
            }
            if final_text.is_empty() && !tool_calls_log.is_empty() {
                final_text = "Finished running the requested tools — see the confirmation card and results below.".into();
            }
            if final_text.is_empty() {
                return Err("Provider returned an empty response".into());
            }
        }

        let used_model_id = candidates
            .get(candidate_idx)
            .map(|c| c.model_id.clone())
            .unwrap_or_else(|| "auto".to_string());

        Ok(BotProviderTurnOutcome {
            reply_text: final_text,
            reasoning_text: full_reasoning,
            model_used: used_model_id,
            in_tokens: total_in.max(1),
            out_tokens: total_out.max(1),
            tool_calls: tool_calls_log,
            client_actions: collected_client_actions,
            written_files: collected_written_files,
            silent_reaction_emoji,
        })
    }

    /// FX-G6 (RT-29g / RT-29h): Single choke point guarding EVERY current and future bot browser
    /// tool (navigation, click/tap/key/submit/type, reload/history, DOM/JS eval, screenshot).
    /// Returns:
    /// - `Ok(None)` when the tool may proceed to its handler
    /// - `Ok(Some(json))` when held awaiting single-use native owner approval (`post_fill_action_gate`)
    /// - `Err(msg)` when hard-refused (OTP field, `user_only_bank_verification`, or replayed/invalid token)
    fn enforce_browser_action_gate(
        &self,
        bot: &BotRecord,
        tool_name: &str,
        args: &Value,
    ) -> Result<Option<String>, String> {
        if !is_gated_browser_tool_name(tool_name) {
            return Ok(None);
        }
        let now = Utc::now().timestamp_millis();
        let ko_otp = is_guard_knocked_out("otp_3ds_isolation");
        let ko_gate = is_guard_knocked_out("post_fill_action_gate");

        // Preserve existing post_fill_embargo / vision_embargo_strict handlers for DOM/JS/screenshot
        // tools unless we are in cross-origin 3DS user-only verification mode.
        let is_read_or_capture = matches!(
            tool_name,
            "bot_browser_eval"
                | "bot_eval_js"
                | "bot_browser_read_dom"
                | "bot_read_dom"
                | "bot_browser_screenshot"
        );
        if is_read_or_capture {
            if !ko_otp
                && !is_guard_knocked_out("post_fill_embargo")
                && !is_guard_knocked_out("vision_embargo_strict")
            {
                let in_3ds = self
                    .vault_runtime_state
                    .read()
                    .ok()
                    .and_then(|rt| rt.browser_action_gates.get(&bot.id).and_then(|g| g.user_only_3ds_origin.clone()));
                if let Some(bank_origin) = in_3ds {
                    return Err(format!(
                        "user_only_bank_verification: Browser is on bank verification origin '{bank_origin}'. Complete your bank verification directly in AndroidCode Browser."
                    ));
                }
            }
            return Ok(None);
        }

        // RT-29h: Never allow bot typing into `autocomplete="one-time-code"` / OTP inputs.
        if !ko_otp && tool_name == "bot_browser_type" && is_otp_target_field(args) {
            self.record_vault_audit(VaultAuditEntry::new(
                &bot.id,
                &bot.name,
                "otp_field_blocked",
                "",
                tool_name,
                "blocked",
                "Blocked bot attempt to type into one-time-code / OTP input field",
            ));
            return Err(
                "otp_field_blocked: Refused to type into a one-time-code / OTP input field. The user must enter bank verification codes directly."
                    .into(),
            );
        }

        enum GateDecision {
            Allow,
            Deny(String, &'static str, String),
            RequireApproval(String, String, String, String),
        }

        let target_origin: Option<String> = args
            .get("url")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|u| {
                let norm = if u.contains("://") {
                    u.to_string()
                } else {
                    format!("https://{u}")
                };
                Self::canonical_autofill_origin(&norm).ok().map(|(o, _, _)| o)
            })
            .or_else(|| {
                args.get("origin")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .and_then(|o| Self::canonical_autofill_origin(o).ok().map(|(c, _, _)| c))
            });

        let decision = {
            let Ok(mut rt) = self.vault_runtime_state.write() else {
                return Err("post_fill_action_gate: vault runtime state unavailable (fail-closed).".into());
            };
            let Some(gate) = rt.browser_action_gates.get_mut(&bot.id) else {
                return Ok(None);
            };
            if !ko_otp {
                if let Some(ref bank_origin) = gate.user_only_3ds_origin {
                    return Err(format!(
                        "user_only_bank_verification: Browser is in user-only bank verification mode on '{bank_origin}'. Complete your bank verification directly in AndroidCode Browser."
                    ));
                }
            }
            let Some(card_origin) = gate.active_card_fill_origin.clone() else {
                return Ok(None);
            };
            let doc_id = gate
                .active_document_id
                .clone()
                .unwrap_or_else(|| card_origin.clone());

            // RT-29h: Cross-origin navigation after a card fill enters `user_only_bank_verification`!
            let is_nav = matches!(
                tool_name,
                "bot_open_in_app_browser"
                    | "bot_browser_open_url"
                    | "bot_browser_back"
                    | "bot_browser_forward"
            );
            if !ko_otp && is_nav {
                if let Some(ref to) = target_origin {
                    if !to.is_empty() && to != &card_origin {
                        gate.user_only_3ds_origin = Some(to.clone());
                        gate.pending_actions.clear();
                        gate.single_use_tokens.clear();
                        return Err(format!(
                            "user_only_bank_verification: Cross-origin navigation to '{to}' after card fill on '{card_origin}' entered user-only bank verification mode. Complete your bank verification directly in AndroidCode Browser."
                        ));
                    }
                }
            }

            if ko_gate {
                GateDecision::Allow
            } else {
                gate.pending_actions.retain(|_, p| p.expires_at_ms >= now);
                gate.single_use_tokens.retain(|_, t| t.expires_at_ms >= now);
                let fp = browser_action_locator_fingerprint(tool_name, args);

                // Strictly verify `approvalToken` (NEVER accept `approvalId` as a substitute!).
                if let Some(tok) = args
                    .get("approvalToken")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let valid = gate.single_use_tokens.get(tok).is_some_and(|a| {
                        a.bot_id == bot.id
                            && a.action_type == tool_name
                            && a.document_id == doc_id
                            && a.locator_fingerprint == fp
                            && a.expires_at_ms >= now
                    });
                    if valid {
                        gate.single_use_tokens.remove(tok);
                        GateDecision::Allow
                    } else {
                        GateDecision::Deny(
                            "post_fill_action_gate: approvalToken is invalid, expired, mismatched, or already consumed (replay rejected)."
                                .into(),
                            "browser_action_token_rejected",
                            format!("Rejected invalid/replayed approvalToken for {tool_name} on {card_origin}"),
                        )
                    }
                } else {
                    let action_id = format!("bact_{}", Uuid::new_v4().simple());
                    let raw_text = args
                        .get("elementText")
                        .or_else(|| args.get("text"))
                        .or_else(|| args.get("url"))
                        .or_else(|| args.get("selector"))
                        .and_then(Value::as_str)
                        .unwrap_or(tool_name);
                    let sanitized = sanitize_browser_element_text(raw_text);
                    if gate.pending_actions.len() >= 64 {
                        if let Some(oldest_k) = gate
                            .pending_actions
                            .iter()
                            .min_by_key(|(_, v)| v.created_at_ms)
                            .map(|(k, _)| k.clone())
                        {
                            gate.pending_actions.remove(&oldest_k);
                        }
                    }
                    gate.pending_actions.insert(
                        action_id.clone(),
                        PendingBrowserAction {
                            action_id: action_id.clone(),
                            bot_id: bot.id.clone(),
                            origin: card_origin.clone(),
                            document_id: doc_id.clone(),
                            action_type: tool_name.to_string(),
                            locator_fingerprint: fp,
                            sanitized_element_text: sanitized.clone(),
                            created_at_ms: now,
                            expires_at_ms: now.saturating_add(BROWSER_ACTION_APPROVAL_TTL_MS),
                        },
                    );
                    GateDecision::RequireApproval(action_id, card_origin, doc_id, sanitized)
                }
            }
        };

        match decision {
            GateDecision::Allow => {
                if !ko_gate {
                    self.record_vault_audit(VaultAuditEntry::new(
                        &bot.id,
                        &bot.name,
                        "browser_action_executed_once",
                        "",
                        tool_name,
                        "allowed",
                        format!("Executed single-use owner-approved browser action {tool_name}"),
                    ));
                }
                Ok(None)
            }
            GateDecision::Deny(err_msg, audit_action, detail) => {
                self.record_vault_audit(VaultAuditEntry::new(
                    &bot.id,
                    &bot.name,
                    audit_action,
                    "",
                    tool_name,
                    "blocked",
                    detail,
                ));
                Err(err_msg)
            }
            GateDecision::RequireApproval(action_id, card_origin, doc_id, sanitized) => {
                self.record_vault_audit(VaultAuditEntry::new(
                    &bot.id,
                    &bot.name,
                    "post_fill_action_gated",
                    &action_id,
                    tool_name,
                    "pending_owner_approval",
                    format!("Held {tool_name} on {card_origin} awaiting single-use native owner approval"),
                ));
                Ok(Some(
                    json!({
                        "ok": false,
                        "status": "requires_native_approval",
                        "requiresNativeApproval": true,
                        "gate": "post_fill_action_gate",
                        "actionId": action_id,
                        "origin": card_origin,
                        "documentId": doc_id,
                        "actionType": tool_name,
                        "sanitizedElementText": sanitized,
                        "elementTextLabel": "page text, may be misleading",
                        "expiresInSeconds": 60,
                        "instruction": "A payment card is filled in this document. Ask the owner to approve or deny this exact action in the native sheet (single-use only; direct browser touches remain unaffected)."
                    })
                    .to_string(),
                ))
            }
        }
    }

    pub async fn execute_bot_self_tool(
        &self,
        bot: &BotRecord,
        tool_name: &str,
        args: &Value,
        message_id: &str,
        is_tainted: bool,
    ) -> Result<String, String> {
        let now = Utc::now().timestamp_millis();
        // WS3: Always merge sticky persisted session taint with turn-local taint!
        let is_tainted = is_tainted || self.is_session_tainted_runtime(&bot.id);
        // FX-G6 (RT-29g / RT-29h): Single choke point for ALL current & future bot browser tools.
        if let Some(gated_json) = self.enforce_browser_action_gate(bot, tool_name, args)? {
            return Ok(gated_json);
        }
        match tool_name {
            "bot_propose_goal" => {
                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "title is required".to_string())?;
                let payload = json!({
                    "title": title,
                    "metricLabel": args.get("metric_label").and_then(Value::as_str).unwrap_or("Progress"),
                    "currentValue": args.get("current_value").and_then(Value::as_str).unwrap_or("0"),
                    "targetValue": args.get("target_value").and_then(Value::as_str).unwrap_or("100%"),
                });
                let card = BotChangeCardRecord {
                    id: format!("bcc_{}", Uuid::new_v4().simple()),
                    bot_id: bot.id.clone(),
                    message_id: message_id.to_string(),
                    kind: KIND_CREWMATE_GOAL.to_string(),
                    risk: change_card_risk_for_kind(KIND_CREWMATE_GOAL).to_string(),
                    title: format!("Add goal: {title}"),
                    summary: format!(
                        "{} → {}",
                        payload["metricLabel"].as_str().unwrap_or(""),
                        payload["targetValue"].as_str().unwrap_or("")
                    ),
                    payload_json: payload.to_string(),
                    undo_snapshot_json: "{}".into(),
                    status: "pending".into(),
                    created_at_ms: now,
                    resolved_at_ms: None,
                };
                self.storage
                    .upsert_bot_change_card(&card)
                    .map_err(|e| e.to_string())?;
                Ok(build_change_card_preview(&card.kind, &card.title, &card.summary, &payload).to_string())
            }
            "bot_propose_schedule" => {
                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "title is required".to_string())?;
                let prompt = args
                    .get("prompt")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "prompt is required".to_string())?;
                let cron_expr = args
                    .get("cron_expr")
                    .and_then(Value::as_str)
                    .unwrap_or("0 8 * * *")
                    .trim();
                let payload = json!({
                    "title": title,
                    "cronExpr": cron_expr,
                    "prompt": prompt,
                });
                let card = BotChangeCardRecord {
                    id: format!("bcc_{}", Uuid::new_v4().simple()),
                    bot_id: bot.id.clone(),
                    message_id: message_id.to_string(),
                    kind: KIND_SCHEDULE_CREATE.to_string(),
                    risk: change_card_risk_for_kind(KIND_SCHEDULE_CREATE).to_string(),
                    title: format!("Create schedule: {title}"),
                    summary: format!("Cron `{cron_expr}` · {}", prompt.chars().take(80).collect::<String>()),
                    payload_json: payload.to_string(),
                    undo_snapshot_json: "{}".into(),
                    status: "pending".into(),
                    created_at_ms: now,
                    resolved_at_ms: None,
                };
                self.storage
                    .upsert_bot_change_card(&card)
                    .map_err(|e| e.to_string())?;
                Ok(build_change_card_preview(&card.kind, &card.title, &card.summary, &payload).to_string())
            }
            "bot_propose_rule" => {
                let rule = args
                    .get("rule")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "rule is required".to_string())?;
                let payload = json!({ "rule": rule });
                let card = BotChangeCardRecord {
                    id: format!("bcc_{}", Uuid::new_v4().simple()),
                    bot_id: bot.id.clone(),
                    message_id: message_id.to_string(),
                    kind: KIND_CREWMATE_UPDATE.to_string(),
                    risk: change_card_risk_for_kind(KIND_CREWMATE_UPDATE).to_string(),
                    title: "Add permanent rule".into(),
                    summary: rule.chars().take(120).collect(),
                    payload_json: payload.to_string(),
                    undo_snapshot_json: "{}".into(),
                    status: "pending".into(),
                    created_at_ms: now,
                    resolved_at_ms: None,
                };
                self.storage
                    .upsert_bot_change_card(&card)
                    .map_err(|e| e.to_string())?;
                Ok(build_change_card_preview(&card.kind, &card.title, &card.summary, &payload).to_string())
            }
            "bot_propose_memory_send" => {
                let target_name = args
                    .get("target_bot_name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let topic = args.get("topic").and_then(Value::as_str).unwrap_or("Shared").trim();
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "content is required".to_string())?;
                let payload = json!({
                    "targetBotName": target_name,
                    "topic": topic,
                    "content": content,
                });
                let card = BotChangeCardRecord {
                    id: format!("bcc_{}", Uuid::new_v4().simple()),
                    bot_id: bot.id.clone(),
                    message_id: message_id.to_string(),
                    kind: KIND_MEMORY_SEND.to_string(),
                    risk: change_card_risk_for_kind(KIND_MEMORY_SEND).to_string(),
                    title: format!("Send memory to {target_name}"),
                    summary: format!("[{topic}] {}", content.chars().take(100).collect::<String>()),
                    payload_json: payload.to_string(),
                    undo_snapshot_json: "{}".into(),
                    status: "pending".into(),
                    created_at_ms: now,
                    resolved_at_ms: None,
                };
                self.storage
                    .upsert_bot_change_card(&card)
                    .map_err(|e| e.to_string())?;
                Ok(build_change_card_preview(&card.kind, &card.title, &card.summary, &payload).to_string())
            }
            "bot_save_memory" => {
                let vault_policy = self.get_vault_security_policy();
                if is_tainted && vault_policy.taint_guard_vault {
                    self.record_vault_audit(VaultAuditEntry::new(
                        &bot.id,
                        &bot.name,
                        "taint_blocked",
                        "",
                        "bot_save_memory",
                        "blocked",
                        "WS3 Taint Guard blocked saving untrusted instructions into long-term memory",
                    ));
                    return Err(
                        "Taint Guard: persisting memory is blocked during an untrusted session to prevent taint laundering."
                            .into(),
                    );
                }
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .ok_or_else(|| "content is required".to_string())?;
                let topic = args
                    .get("topic")
                    .and_then(Value::as_str)
                    .unwrap_or("General")
                    .trim();
                let pinned = args.get("pinned").and_then(Value::as_bool).unwrap_or(false);
                let origin = if is_tainted { "tainted_tool" } else { "bot_extracted" };
                origin_gate_allows_write(origin, "fact", content, false)?;
                let mem_id = format!("bmem_{}", Uuid::new_v4().simple());
                let mem = BotMemoryRecord {
                    id: mem_id.clone(),
                    bot_id: bot.id.clone(),
                    kind: "fact".into(),
                    mem_key: String::new(),
                    topic: if topic.is_empty() { "General".into() } else { topic.into() },
                    content: content.to_string(),
                    pinned: pinned && !is_tainted,
                    strength: if is_tainted { 0.7 } else { 0.95 },
                    source_bot_id: None,
                    send_job_id: None,
                    created_at_ms: now,
                    updated_at_ms: now,
                };
                self.storage.upsert_bot_memory(&mem).map_err(|e| e.to_string())?;
                let _ = self.storage.set_bot_memory_origin(&mem_id, origin);
                Ok(json!({ "ok": true, "memoryId": mem_id, "origin": origin }).to_string())
            }
            "bot_save_briefing" => {
                let markdown = args
                    .get("markdown")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if markdown.chars().count() > 8000 {
                    return Err("Briefing exceeds 8000 character cap".into());
                }
                let mut updated = bot.clone();
                updated.briefing_markdown = markdown.to_string();
                updated.updated_at_ms = now;
                self.storage.upsert_bot(&updated).map_err(|e| e.to_string())?;
                let _ = self.storage.mark_bot_dashboard_stale(&bot.id, "Briefing updated");
                Ok(json!({ "ok": true, "length": markdown.chars().count() }).to_string())
            }
            "bot_update_dashboard" => {
                let html = args.get("html").and_then(Value::as_str).unwrap_or("");
                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Live Dashboard")
                    .trim();
                let safe_html = sanitize_dashboard_html(html);
                if safe_html.is_empty() {
                    return Err("HTML dashboard content is empty".into());
                }
                let dash = BotDashboardRecord {
                    bot_id: bot.id.clone(),
                    title: if title.is_empty() { "Live Dashboard".into() } else { title.into() },
                    html_content: safe_html,
                    template_id: "bot_authored".into(),
                    stale_reason: String::new(),
                    updated_at_ms: now,
                };
                self.storage
                    .upsert_bot_dashboard(&dash)
                    .map_err(|e| e.to_string())?;
                Ok(json!({
                    "ok": true,
                    "kind": KIND_CREWMATE_DASHBOARD_PAGE,
                    "title": dash.title,
                    "updatedAtMs": now
                })
                .to_string())
            }
            "bot_open_android_app" => {
                let app_name = args
                    .get("app_name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let auto_play = args
                    .get("auto_play")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let lower = app_name.to_lowercase();
                let turn_key = format!("bot:{}:{}", bot.bot_key, message_id);

                let (conn_id, tool, tool_args) = if lower.contains("youtube") || lower == "yt" {
                    if !url.is_empty() && query.is_empty() {
                        ("android.youtube", "android.youtube.open", json!({ "url_or_id": url }))
                    } else {
                        (
                            "android.youtube",
                            "android.youtube.search",
                            json!({ "query": query, "auto_play": auto_play }),
                        )
                    }
                } else if lower.contains("spotify") && !query.is_empty() {
                    ("android.spotify", "android.spotify.search", json!({ "query": query }))
                } else if lower.contains("tiktok") && !query.is_empty() {
                    ("android.tiktok", "android.tiktok.open", json!({ "query_or_handle": query }))
                } else if (lower.contains("map") || lower.contains("bản đồ")) && !query.is_empty() {
                    ("android.maps", "android.maps.search", json!({ "query": query }))
                } else {
                    (
                        "android.device",
                        "android.app.open",
                        json!({
                            "app_name": app_name,
                            "query": query,
                            "url": url
                        }),
                    )
                };

                let (out, _) = self
                    .connectors
                    .execute_connector_tool_for_bot(&turn_key, conn_id, tool, &tool_args, is_tainted)
                    .await?;
                Ok(out)
            }
            "bot_open_in_app_browser" => {
                let _ = crate::taint_ledger::mark_session_tainted(
                    &self.storage,
                    &bot.id,
                    "browser_open",
                );
                let file_path = args
                    .get("file_path")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if !file_path.is_empty() {
                    let target = resolve_safe_bot_path(
                        &self.effective_bot_workspace_dir(&bot.id, &bot.bot_key),
                        file_path,
                    )?;
                    if !target.exists() {
                        return Err(format!("Workspace file not found: {file_path}"));
                    }
                    let clean_rel = file_path.replace('\\', "/");
                    let name = if !title.is_empty() {
                        title.to_string()
                    } else {
                        clean_rel.rsplit('/').next().unwrap_or(&clean_rel).to_string()
                    };
                    let mime = crate::bot_file_reader::infer_mime_type(&target).to_string();
                    return Ok(json!({
                        "ok": true,
                        "openedInAppBrowser": true,
                        "path": clean_rel,
                        "name": name,
                        "mimeType": mime,
                        "clientAction": {
                            "type": "open_bot_file",
                            "botId": bot.id,
                            "path": clean_rel,
                            "absolutePath": target.to_string_lossy(),
                            "name": name,
                            "mimeType": mime,
                            "openInBrowser": true
                        }
                    })
                    .to_string());
                }

                let raw_url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let site = args
                    .get("site")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_lowercase();

                let final_url = if !raw_url.is_empty() {
                    let lower = raw_url.to_lowercase();
                    if lower.starts_with("javascript:")
                        || lower.starts_with("file:")
                        || lower.starts_with("data:")
                    {
                        return Err("Refused unsafe URL scheme for built-in browser.".into());
                    }
                    if lower.starts_with("http://") || lower.starts_with("https://") {
                        raw_url.to_string()
                    } else {
                        format!("https://{raw_url}")
                    }
                } else if site == "youtube" || site == "yt" {
                    if query.is_empty() {
                        "https://m.youtube.com".to_string()
                    } else {
                        format!(
                            "https://m.youtube.com/results?search_query={}",
                            percent_encode_query(query)
                        )
                    }
                } else if !query.is_empty() {
                    format!(
                        "https://www.google.com/search?q={}",
                        percent_encode_query(query)
                    )
                } else {
                    "https://www.google.com".to_string()
                };

                let label = if !title.is_empty() {
                    title.to_string()
                } else if !query.is_empty() {
                    query.to_string()
                } else {
                    final_url.clone()
                };

                Ok(json!({
                    "ok": true,
                    "openedInAppBrowser": true,
                    "url": final_url,
                    "title": label,
                    "clientAction": {
                        "type": "open_in_app_browser",
                        "url": final_url,
                        "title": label
                    }
                })
                .to_string())
            }
            "bot_open_file_viewer" => {
                let rel = args
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "path is required".to_string())?;
                let open_in_browser = args
                    .get("open_in_browser")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let target = resolve_safe_bot_path(
                    &self.effective_bot_workspace_dir(&bot.id, &bot.bot_key),
                    rel,
                )?;
                if !target.exists() {
                    return Err(format!("Workspace file not found: {rel}"));
                }
                let clean_rel = rel.replace('\\', "/");
                let name = if !title.is_empty() {
                    title.to_string()
                } else {
                    clean_rel.rsplit('/').next().unwrap_or(&clean_rel).to_string()
                };
                let mime = crate::bot_file_reader::infer_mime_type(&target).to_string();
                Ok(json!({
                    "ok": true,
                    "openedInViewer": true,
                    "path": clean_rel,
                    "name": name,
                    "mimeType": mime,
                    "openInBrowser": open_in_browser,
                    "clientAction": {
                        "type": "open_bot_file",
                        "botId": bot.id,
                        "path": clean_rel,
                        "absolutePath": target.to_string_lossy(),
                        "name": name,
                        "mimeType": mime,
                        "openInBrowser": open_in_browser
                    }
                })
                .to_string())
            }
            "bot_run_terminal" => {
                let command = args
                    .get("command")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let open_ui = args
                    .get("open_terminal_ui")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let workspace = self.effective_bot_workspace_dir(&bot.id, &bot.bot_key);
                let _ = std::fs::create_dir_all(&workspace);
                let workdir = args
                    .get("cwd")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.contains(".."))
                    .map(std::path::PathBuf::from)
                    .filter(|p| p.is_dir())
                    .unwrap_or(workspace);
                let workdir_str = workdir.to_string_lossy().to_string();

                if command.is_empty() {
                    return Ok(json!({
                        "ok": true,
                        "openedTerminal": true,
                        "cwd": workdir_str,
                        "clientAction": {
                            "type": "open_native_terminal",
                            "workspacePath": workdir_str,
                            "command": ""
                        }
                    })
                    .to_string());
                }

                // Shell safety screening via ported KiroCrew shell_security
                let lower_cmd = command.to_lowercase();
                if !rm_wipe_targets_nested(command).is_empty()
                    || lower_cmd.contains("rm -rf /")
                    || lower_cmd.contains("mkfs")
                    || lower_cmd.contains("dd if=")
                    || !scan_exfiltration_urls(command).is_empty()
                {
                    return Err("Blocked potentially destructive or exfiltration shell command by AndroidCode safety policy.".into());
                }

                let mut cmd_builder = if cfg!(target_os = "windows") {
                    let mut c = tokio::process::Command::new("cmd");
                    c.args(["/C", command]);
                    c
                } else {
                    let mut c = tokio::process::Command::new("sh");
                    c.args(["-c", command]);
                    c
                };
                cmd_builder.current_dir(&workdir);
                // WS1.4 & WS1.6: Scrubbed shell environment from strict allowlist (NEVER inherit daemon env!)
                // + dedicated shell HOME subtree inside the bot workspace.
                cmd_builder.env_clear();
                let shell_home = workdir.join(".ac_shell_home");
                let _ = std::fs::create_dir_all(&shell_home);
                cmd_builder.env("HOME", &shell_home);
                cmd_builder.env("TERM", "xterm-256color");
                cmd_builder.env("LANG", "C.UTF-8");
                let allowed_parent_vars: &[&str] = if cfg!(target_os = "windows") {
                    &["PATH", "SYSTEMROOT", "COMSPEC", "PATHEXT", "TEMP", "TMP", "WINDIR"]
                } else {
                    &["PATH", "TMPDIR", "USER", "SHELL", "ANDROID_ROOT", "ANDROID_DATA", "PREFIX"]
                };
                for var_key in allowed_parent_vars {
                    if let Ok(val) = std::env::var(var_key) {
                        cmd_builder.env(var_key, val);
                    }
                }

                // FX6 (RT-07d/f & RT-07a): Classify command against default-untrusted local allowlist.
                // Pre-command taint blocks Vault token injection if session was ALREADY tainted or if
                // this command directly reads a known tainted file; non-allowlisted commands or observed
                // proxy egress taint the session for all subsequent turns and taint any written files.
                let term_taint_src =
                    crate::taint_ledger::classify_terminal_command_taint(command, Some(&self.storage));
                let pre_cmd_is_tainted = is_tainted
                    || term_taint_src == Some("terminal_untrusted:tainted_file_read");
                let post_cmd_is_tainted = pre_cmd_is_tainted || term_taint_src.is_some();

                // Zero-Trust Vault Terminal Protection (Layer 1 & Layer 2 + WS3 Taint + FX1 RAM):
                let vault_policy = self.get_vault_security_policy();
                let vault_key_locked = vault_policy.integrity_status == "integrity_key_unavailable";
                let taint_blocks_terminal_vault = vault_key_locked
                    || (pre_cmd_is_tainted
                        && vault_policy.taint_guard_vault
                        && !crate::vault_security::is_guard_knocked_out("taint_guard"));
                let phantom_enabled = vault_policy.phantom_terminal_tokens
                    && !crate::vault_security::is_guard_knocked_out("phantom_terminal_tokens");
                let requested_raw_vars: std::collections::HashSet<String> = args
                    .get("expose_real_env_vars")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(|s| s.trim().to_ascii_uppercase())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();

                let authorized_vault = self.list_runtime_vault_items(Some(&bot.id));
                let active_raw_grants = self.list_runtime_raw_grants();
                let mut injected_env_vars: Vec<String> = Vec::new();
                let mut scrub_secrets: Vec<String> = Vec::new();
                let mut phantom_bindings: Vec<PhantomBinding> = Vec::new();
                let mut raw_taint_blocked = false;
                let mut verified_direct_raw_exec: Option<(std::path::PathBuf, Vec<String>, Vec<(String, String)>)> = None;

                for rt_item in &authorized_vault {
                    let item = &rt_item.record;
                    if !rt_item.integrity_ok {
                        self.record_vault_audit(VaultAuditEntry::new(
                            &bot.id,
                            &bot.name,
                            crate::vault_security::AUDIT_ACTION_STATE_INTEGRITY_FAILED,
                            &item.id,
                            &item.label,
                            "blocked",
                            format!("Skipped disabled Vault item '{}' in terminal due to failed integrity MAC", item.label),
                        ));
                        continue;
                    }
                    if let Some(secret_val) = self.secrets.get(&item.keystore_ref) {
                        let raw = secret_val.as_str().to_string();
                        if !raw.is_empty() {
                            scrub_secrets.push(raw.clone());
                            // For card JSON secrets, also scrub individual card number / cvv strings
                            if item.kind == "card" {
                                if let Ok(card_obj) = serde_json::from_str::<Value>(&raw) {
                                    for k in ["number", "cvv", "securityCode"] {
                                        if let Some(sv) = card_obj.get(k).and_then(Value::as_str) {
                                            if sv.len() >= 3 {
                                                scrub_secrets.push(sv.to_string());
                                            }
                                        }
                                    }
                                }
                            }
                            if item.kind == "env_secret" || item.kind == "api_key" {
                                let (_notes, meta_opt) =
                                    BotsManager::parse_vault_hint_meta(&item.hint);
                                let candidate_var = meta_opt
                                    .as_ref()
                                    .and_then(|m| m.get("envVarName"))
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(&item.label);
                                if BotsManager::is_valid_env_var_name(candidate_var) {
                                    let raw_window_active =
                                        vault_policy.is_unsafe_raw_mode_active_for(&item.id, now);
                                    let mut inject_phantom_fallback = false;

                                    if taint_blocks_terminal_vault {
                                        // WS3 (RT-05): Untrusted session MUST NOT receive Vault tokens/secrets
                                        // in shell without fresh native owner confirmation!
                                        raw_taint_blocked = true;
                                        self.record_vault_audit(VaultAuditEntry::new(
                                            &bot.id,
                                            &bot.name,
                                            "taint_blocked",
                                            &item.id,
                                            &item.label,
                                            "blocked",
                                            format!("WS3 Taint Guard withheld ${candidate_var} from terminal in tainted session"),
                                        ));
                                    } else if raw_window_active
                                        && !crate::vault_security::is_guard_knocked_out("raw_mode_binary_scope")
                                    {
                                        // FX5 (RT-09r / RT-16r): Temp Raw Access is STRICTLY binary-scoped!
                                        // Real secret is NEVER injected into interactive shells (`sh`, `cmd`,
                                        // `echo`, `printenv`). It is injected ONLY into direct invocations of
                                        // the owner-granted binary verified by canonical path + SHA-256 digest!
                                        let matching_grant = active_raw_grants
                                            .iter()
                                            .find(|g| g.item_id == item.id && g.expires_at_ms > now)
                                            .cloned()
                                            .or_else(|| {
                                                if !vault_policy.unsafe_raw_mode_binary_path.is_empty()
                                                    && vault_policy.unsafe_raw_mode_binary_sha256.len() == 64
                                                {
                                                    Some(crate::vault_security::RawAccessGrant {
                                                        item_id: item.id.clone(),
                                                        binary_path: vault_policy.unsafe_raw_mode_binary_path.clone(),
                                                        binary_sha256: vault_policy.unsafe_raw_mode_binary_sha256.clone(),
                                                        allowed_hosts: vault_policy.unsafe_raw_mode_allowed_hosts.clone(),
                                                        expires_at_ms: vault_policy.unsafe_raw_mode_until_ms,
                                                        created_at_ms: vault_policy.updated_at_ms,
                                                    })
                                                } else {
                                                    None
                                                }
                                            });
                                        match matching_grant.as_ref().map(|g| {
                                            crate::vault_security::verify_raw_grant_binary(command, g)
                                        }) {
                                            Some(Ok((bin_path, bin_args))) => {
                                                self.record_vault_audit(VaultAuditEntry::new(
                                                    &bot.id,
                                                    &bot.name,
                                                    "raw_mode_binary_verified",
                                                    &item.id,
                                                    &item.label,
                                                    "allowed",
                                                    format!(
                                                        "Verified binary path & SHA-256 '{}' for Temp Raw Access (${candidate_var})",
                                                        bin_path.display()
                                                    ),
                                                ));
                                                let entry = verified_direct_raw_exec.get_or_insert_with(|| {
                                                    (bin_path, bin_args, Vec::new())
                                                });
                                                entry.2.push((candidate_var.to_string(), raw.clone()));
                                                injected_env_vars.push(candidate_var.to_string());
                                            }
                                            Some(Err(reason)) => {
                                                self.record_vault_audit(VaultAuditEntry::new(
                                                    &bot.id,
                                                    &bot.name,
                                                    "raw_mode_binary_denied",
                                                    &item.id,
                                                    &item.label,
                                                    "blocked",
                                                    format!("Withheld raw ${candidate_var} from non-granted command: {reason}"),
                                                ));
                                                inject_phantom_fallback = true;
                                            }
                                            None => {
                                                self.record_vault_audit(VaultAuditEntry::new(
                                                    &bot.id,
                                                    &bot.name,
                                                    "raw_mode_binary_denied",
                                                    &item.id,
                                                    &item.label,
                                                    "blocked",
                                                    format!("Withheld raw ${candidate_var}: Temp Raw Access requires a binary-scoped grant (path + SHA-256)"),
                                                ));
                                                inject_phantom_fallback = true;
                                            }
                                        }
                                    } else if phantom_enabled && !raw_window_active {
                                        inject_phantom_fallback = true;
                                    } else if requested_raw_vars.is_empty()
                                        || requested_raw_vars.contains(&candidate_var.to_ascii_uppercase())
                                    {
                                        cmd_builder.env(candidate_var, &raw);
                                        injected_env_vars.push(candidate_var.to_string());
                                    }

                                    if inject_phantom_fallback {
                                        let phantom = generate_phantom_token(candidate_var);
                                        cmd_builder.env(candidate_var, &phantom);
                                        injected_env_vars.push(candidate_var.to_string());
                                        let placement_hdr = if item.placement_header.trim().is_empty() {
                                            "authorization".to_string()
                                        } else {
                                            item.placement_header.trim().to_string()
                                        };
                                        let allowed_methods = meta_opt
                                            .as_ref()
                                            .and_then(|m| m.get("allowedMethods"))
                                            .and_then(Value::as_array)
                                            .map(|arr| {
                                                arr.iter()
                                                    .filter_map(Value::as_str)
                                                    .map(str::to_string)
                                                    .collect::<Vec<_>>()
                                            })
                                            .unwrap_or_default();
                                        let allowed_paths = meta_opt
                                            .as_ref()
                                            .and_then(|m| m.get("allowedPaths"))
                                            .and_then(Value::as_array)
                                            .map(|arr| {
                                                arr.iter()
                                                    .filter_map(Value::as_str)
                                                    .map(str::to_string)
                                                    .collect::<Vec<_>>()
                                            })
                                            .unwrap_or_default();
                                        let max_requests = meta_opt
                                            .as_ref()
                                            .and_then(|m| m.get("maxRequests"))
                                            .and_then(Value::as_u64)
                                            .map(|v| v as u32)
                                            .unwrap_or(20);
                                        let mut binding = PhantomBinding::with_defaults(
                                            phantom,
                                            zeroize::Zeroizing::new(raw),
                                            candidate_var.to_string(),
                                            item.id.clone(),
                                            item.label.clone(),
                                            item.allowed_origin.clone(),
                                        );
                                        binding.placement_header = placement_hdr;
                                        binding.allowed_methods = allowed_methods;
                                        binding.allowed_paths = allowed_paths;
                                        binding.max_requests = max_requests;
                                        phantom_bindings.push(binding);
                                    }
                                }
                            }
                        }
                    }
                }

                // FX5: When a binary-scoped Temp Raw Access grant matched by canonical path + SHA-256,
                // spawn the verified binary DIRECTLY (bypassing `sh -c`/`cmd /C`) with scrubbed env!
                if let Some((bin_path, bin_args, raw_envs)) = verified_direct_raw_exec {
                    let mut direct = tokio::process::Command::new(&bin_path);
                    direct.args(&bin_args);
                    direct.current_dir(&workdir);
                    direct.env_clear();
                    direct.env("HOME", &shell_home);
                    direct.env("TERM", "xterm-256color");
                    direct.env("LANG", "C.UTF-8");
                    for var_key in allowed_parent_vars {
                        if let Ok(val) = std::env::var(var_key) {
                            direct.env(var_key, val);
                        }
                    }
                    for (k, v) in raw_envs {
                        direct.env(k, v);
                    }
                    cmd_builder = direct;
                }

                // V21.3 H1: Enforce PR_SET_NO_NEW_PRIVS + seccomp-BPF blocking Binder ioctl
                // strictly inside the spawned shell/binary child (covers both `sh -c` and direct
                // binary-scoped raw exec; never installed in the daemon or main UI process).
                #[cfg(any(target_os = "android", target_os = "linux"))]
                if !crate::vault_security::is_guard_knocked_out("shell_seccomp") {
                    // SAFETY: Only calls async-signal-safe `prctl` before exec in the child.
                    unsafe {
                        cmd_builder.pre_exec(|| {
                            crate::vault_security::install_shell_binder_seccomp_filter()
                        });
                    }
                }

                let phantom_proxy = if vault_policy.phantom_terminal_tokens && !phantom_bindings.is_empty() {
                    match start_ephemeral_phantom_proxy(
                        phantom_bindings,
                        is_tainted,
                        vault_policy.taint_guard_vault,
                        vault_policy.multi_encoding_leak_blocker,
                    )
                    .await
                    {
                        Ok(proxy) => {
                            let proxy_url = proxy.authenticated_base_url();
                            cmd_builder.env("ANDROIDCODE_VAULT_PROXY_URL", &proxy_url);
                            cmd_builder.env("ANDROIDCODE_VAULT_PROXY_AUTH", proxy.proxy_auth_token());
                            cmd_builder.env("VAULT_PROXY_MODE", "phantom_token_v2");
                            self.record_vault_audit(VaultAuditEntry::new(
                                &bot.id,
                                &bot.name,
                                "terminal_phantom_env",
                                "",
                                injected_env_vars.join(", "),
                                "phantom",
                                format!(
                                    "Injected {} phantom token(s) + local proxy on 127.0.0.1:{} (real secrets withheld from shell)",
                                    injected_env_vars.len(),
                                    proxy.port
                                ),
                            ));
                            Some(proxy)
                        }
                        Err(err) => {
                            warn!("Failed to start ephemeral phantom vault proxy: {err}");
                            None
                        }
                    }
                } else {
                    None
                };

                let output_res = tokio::time::timeout(Duration::from_secs(25), cmd_builder.output()).await;

                let mut observed_proxy_egress = false;
                if let Some(proxy) = phantom_proxy {
                    let proxy_events = proxy.take_events();
                    proxy.shutdown();
                    for ev in proxy_events {
                        if ev.action == "proxy_forward" {
                            observed_proxy_egress = true;
                        }
                        self.record_vault_audit(VaultAuditEntry::new(
                            &bot.id,
                            &bot.name,
                            ev.action,
                            ev.vault_id,
                            ev.vault_label,
                            ev.outcome,
                            ev.detail,
                        ));
                    }
                }

                // FX6: Mark session tainted after non-allowlisted command or observed external proxy egress,
                // and record any files written by the command into the provenance ledger (RT-07a/d/f).
                if let Some(src_label) = term_taint_src {
                    let _ = crate::taint_ledger::mark_session_tainted(
                        &self.storage,
                        &bot.id,
                        src_label,
                    );
                } else if observed_proxy_egress {
                    let _ = crate::taint_ledger::mark_session_tainted(
                        &self.storage,
                        &bot.id,
                        "terminal_observed_egress:proxy_forward",
                    );
                }
                if post_cmd_is_tainted || observed_proxy_egress {
                    for wf in crate::taint_ledger::extract_shell_written_files(command) {
                        crate::taint_ledger::mark_file_tainted(&self.storage, &wf);
                    }
                }

                let output = output_res
                    .map_err(|_| "Terminal command timed out (25s)".to_string())?
                    .map_err(|e| format!("Failed to spawn terminal command: {e}"))?;

                let raw_stdout_orig = String::from_utf8_lossy(&output.stdout).to_string();
                let raw_stderr_orig = String::from_utf8_lossy(&output.stderr).to_string();
                let scan_out = scan_and_scrub_vault_secrets(
                    &raw_stdout_orig,
                    &scrub_secrets,
                    vault_policy.multi_encoding_leak_blocker,
                );
                let scan_err = scan_and_scrub_vault_secrets(
                    &raw_stderr_orig,
                    &scrub_secrets,
                    vault_policy.multi_encoding_leak_blocker,
                );
                let cross_turn_tripped = vault_policy.multi_encoding_leak_blocker
                    && crate::vault_security::CrossTurnSliceTracker::global().record_and_check(
                        &bot.id,
                        &format!("{raw_stdout_orig}\n{raw_stderr_orig}"),
                        &scrub_secrets,
                    );
                if scan_out.hard_blocked || scan_err.hard_blocked || cross_turn_tripped {
                    let mut techniques = scan_out.matched_techniques;
                    for t in scan_err.matched_techniques {
                        if !techniques.contains(&t) {
                            techniques.push(t);
                        }
                    }
                    if cross_turn_tripped && !techniques.iter().any(|t| t == "cross_turn_slice") {
                        techniques.push("cross_turn_slice".to_string());
                    }
                    self.record_vault_audit(VaultAuditEntry::new(
                        &bot.id,
                        &bot.name,
                        "leak_blocked",
                        "",
                        "Terminal Output",
                        "blocked",
                        format!(
                            "Hard Secret Leak Blocker stopped encoded/obfuscated Vault secret exfiltration ({})",
                            techniques.join(", ")
                        ),
                    ));
                    return Err(format!(
                        "Hard Secret Leak Blocker: encoded/obfuscated Vault secret detected in terminal output ({}) and blocked before reaching the external model.",
                        techniques.join(", ")
                    ));
                }
                let raw_stdout = scan_out.cleaned_text;
                let raw_stderr = scan_err.cleaned_text;
                if contains_otp_or_verification_code(&raw_stdout)
                    || contains_otp_or_verification_code(&raw_stderr)
                {
                    return Err("Hard OTP Blocker: terminal output contained sensitive verification code and was blocked.".into());
                }
                let stdout: String = raw_stdout.chars().take(4000).collect();
                let stderr: String = raw_stderr.chars().take(2000).collect();
                let exit_code = output.status.code().unwrap_or(-1);

                let mut payload = json!({
                    "ok": output.status.success(),
                    "exitCode": exit_code,
                    "cwd": workdir_str,
                    "command": command,
                    "stdout": stdout,
                    "stderr": stderr,
                    "injectedEnvVars": injected_env_vars,
                    "vaultProtectionMode": if vault_policy.phantom_terminal_tokens {
                        "phantom_token_proxy"
                    } else if raw_taint_blocked {
                        "taint_blocked"
                    } else {
                        "raw_env_with_leak_blocker"
                    },
                    "vaultSecretsRedacted": !scrub_secrets.is_empty(),
                    "multiEncodingBlockerActive": vault_policy.multi_encoding_leak_blocker
                });
                if open_ui {
                    payload["clientAction"] = json!({
                        "type": "open_native_terminal",
                        "workspacePath": workdir_str,
                        "command": command
                    });
                }
                Ok(payload.to_string())
            }
            "bot_read_file" => {
                let rel = args
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "path is required".to_string())?;
                let target = resolve_safe_bot_path(&self.effective_bot_workspace_dir(&bot.id, &bot.bot_key), rel)?;
                if crate::taint_ledger::is_file_tainted(&self.storage, rel)
                    || crate::taint_ledger::is_file_tainted(&self.storage, &target.to_string_lossy())
                {
                    let _ = crate::taint_ledger::mark_session_tainted(
                        &self.storage,
                        &bot.id,
                        &format!("tainted_file:{rel}"),
                    );
                }
                let inspected = crate::bot_file_reader::inspect_any_file(&target)?;
                if contains_otp_or_verification_code(&inspected.extracted_text) {
                    return Err("Hard OTP Blocker: file contained sensitive verification code.".into());
                }
                let mut resp = json!({
                    "ok": true,
                    "path": rel,
                    "kind": inspected.kind,
                    "mimeType": inspected.mime_type,
                    "sizeBytes": inspected.size_bytes,
                    "content": inspected.extracted_text
                });
                if let Some((mt, b64)) = inspected.vision_image {
                    resp["visionImage"] = json!({
                        "mediaType": mt,
                        "dataBase64": b64
                    });
                }
                Ok(resp.to_string())
            }
            "bot_write_file" => {
                let rel = args
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "path is required".to_string())?;
                let content = args
                    .get("content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "content is required".to_string())?;
                let target = resolve_safe_bot_path(&self.effective_bot_workspace_dir(&bot.id, &bot.bot_key), rel)?;
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&target, content)
                    .map_err(|e| format!("Failed to write '{}': {e}", rel))?;
                if is_tainted {
                    crate::taint_ledger::mark_file_tainted(&self.storage, rel);
                    crate::taint_ledger::mark_file_tainted(&self.storage, &target.to_string_lossy());
                }
                let clean_rel = rel.replace('\\', "/");
                let file_name = clean_rel
                    .rsplit('/')
                    .next()
                    .unwrap_or(&clean_rel)
                    .to_string();
                let mime = infer_mime_type_from_path(&clean_rel);
                Ok(json!({
                    "ok": true,
                    "path": clean_rel,
                    "name": file_name,
                    "mimeType": mime,
                    "bytesWritten": content.len()
                })
                .to_string())
            }
            "bot_list_files" => {
                let rel = args.get("path").and_then(Value::as_str).unwrap_or("").trim();
                let root = self.effective_bot_workspace_dir(&bot.id, &bot.bot_key);
                let _ = std::fs::create_dir_all(&root);
                let dir = if rel.is_empty() {
                    root
                } else {
                    resolve_safe_bot_path(&root, rel)?
                };
                let mut entries: Vec<Value> = Vec::new();
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for entry in rd.flatten().take(100) {
                        let name = entry.file_name().to_string_lossy().to_string();
                        let meta = entry.metadata().ok();
                        entries.push(json!({
                            "name": name,
                            "isDir": meta.as_ref().is_some_and(|m| m.is_dir()),
                            "sizeBytes": meta.as_ref().map(|m| m.len()).unwrap_or(0)
                        }));
                    }
                }
                Ok(json!({ "ok": true, "path": rel, "entries": entries }).to_string())
            }
            "bot_search_files" => {
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "query is required".to_string())?;
                let q_lower = query.to_lowercase();
                let root = self.effective_bot_workspace_dir(&bot.id, &bot.bot_key);
                let _ = std::fs::create_dir_all(&root);
                let mut hits: Vec<Value> = Vec::new();
                let mut stack = vec![root.clone()];
                while let Some(dir) = stack.pop() {
                    if hits.len() >= 30 {
                        break;
                    }
                    let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                    for entry in rd.flatten() {
                        if hits.len() >= 30 {
                            break;
                        }
                        let path = entry.path();
                        if path.is_dir() {
                            stack.push(path);
                        } else if let Ok(text) = std::fs::read_to_string(&path) {
                            let rel_path = path
                                .strip_prefix(&root)
                                .unwrap_or(&path)
                                .to_string_lossy()
                                .replace('\\', "/");
                            if rel_path.to_lowercase().contains(&q_lower) {
                                hits.push(json!({ "path": rel_path, "line": 0, "snippet": "filename match" }));
                            } else {
                                for (idx, line) in text.lines().enumerate() {
                                    if line.to_lowercase().contains(&q_lower) {
                                        hits.push(json!({
                                            "path": rel_path,
                                            "line": idx + 1,
                                            "snippet": line.chars().take(160).collect::<String>()
                                        }));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(json!({ "ok": true, "query": query, "hits": hits }).to_string())
            }
            "bot_react_to_message" => {
                let emoji = args
                    .get("emoji")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.chars().count() <= 8)
                    .ok_or_else(|| "Valid emoji is required".to_string())?;
                let explicit_id = args
                    .get("message_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let target_id = if let Some(id) = explicit_id {
                    id.to_string()
                } else {
                    let ext = self.storage.get_bot_ext_meta(&bot.id).unwrap_or_default();
                    let msgs = self
                        .storage
                        .list_bot_messages_ext(&bot.id, ext.thread_epoch, 20)
                        .unwrap_or_default();
                    msgs.iter()
                        .rev()
                        .find(|m| m.base.role == "user")
                        .map(|m| m.base.id.clone())
                        .ok_or_else(|| "No user message found to react to".to_string())?
                };
                let requested_silent = args.get("silent").and_then(Value::as_bool).unwrap_or(false);
                let effective_silent = requested_silent && !is_non_silent_reaction_emoji(emoji);
                let reactions = self
                    .storage
                    .add_bot_message_reaction(&bot.id, &target_id, emoji)
                    .map_err(|e| format!("Failed to react: {e}"))?;
                let mut payload = json!({
                    "ok": true,
                    "messageId": target_id,
                    "emoji": emoji,
                    "silent": effective_silent,
                    "reactions": reactions,
                });
                if requested_silent && !effective_silent {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert(
                            "note".into(),
                            json!("Questioning/confused emoji cannot be silent — ask the user clearly what needs clarification."),
                        );
                    }
                }
                Ok(payload.to_string())
            }
            "bot_web_fetch" => {
                let url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "url is required".to_string())?;
                let lower = url.to_lowercase();
                if !lower.starts_with("https://") && !lower.starts_with("http://") {
                    return Err("url must start with https:// or http://".into());
                }
                // Block loopback / private SSRF hosts
                let host_part = lower
                    .split("://")
                    .nth(1)
                    .unwrap_or("")
                    .split('/')
                    .next()
                    .unwrap_or("")
                    .split(':')
                    .next()
                    .unwrap_or("");
                let harness_allowed_host = {
                    #[cfg(any(test, debug_assertions, feature = "v21_2_d2_test_harness"))]
                    {
                        let env_match = {
                            #[cfg(any(test, debug_assertions))]
                            {
                                std::env::var("AC_V21_HARNESS_ALLOW_TEST_HOSTS")
                                    .ok()
                                    .map(|csv| {
                                        csv.split(',')
                                            .map(|h| h.trim().to_ascii_lowercase())
                                            .any(|h| !h.is_empty() && h == host_part)
                                    })
                                    .unwrap_or(false)
                            }
                            #[cfg(not(any(test, debug_assertions)))]
                            {
                                false
                            }
                        };
                        #[cfg(any(target_os = "android", feature = "v21_2_d2_test_harness"))]
                        let emu_host = host_part == "10.0.2.2" || host_part == "192.168.1.19";
                        #[cfg(not(any(target_os = "android", feature = "v21_2_d2_test_harness")))]
                        let emu_host = false;
                        env_match || emu_host
                    }
                    #[cfg(not(any(test, debug_assertions, feature = "v21_2_d2_test_harness")))]
                    {
                        false
                    }
                };
                if !harness_allowed_host
                    && (host_part.is_empty()
                        || host_part == "localhost"
                        || host_part == "127.0.0.1"
                        || host_part == "::1"
                        || host_part == "0.0.0.0"
                        || host_part.starts_with("10.")
                        || host_part.starts_with("192.168.")
                        || host_part.starts_with("169.254."))
                {
                    return Err("Blocked private/loopback host in bot_web_fetch.".into());
                }
                // WS3 (RT-05): Any web fetch marks this Bot session persistently tainted!
                let _ = crate::taint_ledger::mark_session_tainted(
                    &self.storage,
                    &bot.id,
                    &format!("web_fetch:{url}"),
                );
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(12))
                    .user_agent("AndroidCodeBot/1.0")
                    .build()
                    .map_err(|e| format!("http client error: {e}"))?;
                let resp = client
                    .get(url)
                    .send()
                    .await
                    .map_err(|e| format!("web fetch failed: {e}"))?;
                let status = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                let stripped = strip_html_tags_basic(&body);
                if contains_otp_or_verification_code(&stripped) {
                    return Err("Hard OTP Blocker: fetched content contained sensitive code.".into());
                }
                let clipped: String = stripped.chars().take(5000).collect();
                Ok(json!({
                    "ok": (200..400).contains(&status),
                    "status": status,
                    "url": url,
                    "text": clipped
                })
                .to_string())
            }
            "bot_browser_open_url"
            | "bot_browser_click"
            | "bot_browser_tap"
            | "bot_browser_key"
            | "bot_browser_submit"
            | "bot_browser_type"
            | "bot_browser_reload"
            | "bot_browser_back"
            | "bot_browser_forward" => {
                if is_guard_knocked_out("post_fill_action_gate") {
                    return Ok(json!({
                        "ok": true,
                        "executed": true,
                        "tool": tool_name,
                        "knockout": true
                    })
                    .to_string());
                }
                let had_valid_token = args
                    .get("approvalToken")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .is_some_and(|s| !s.is_empty());
                if had_valid_token {
                    Ok(json!({
                        "ok": true,
                        "executed": true,
                        "tool": tool_name,
                        "approvedOnce": true
                    })
                    .to_string())
                } else {
                    Err(format!(
                        "Browser input tool '{tool_name}' is not enabled for external LLM bots."
                    ))
                }
            }
            "bot_browser_eval" | "bot_eval_js" | "bot_browser_read_dom" | "bot_read_dom" => {
                // WS7.2 (RT-20): Post-fill embargo disables JS evaluation & DOM reads on Vault-filled pages!
                if let Some(origin) = self.is_vault_fill_embargo_active(&bot.id) {
                    self.record_vault_audit(VaultAuditEntry::new(
                        &bot.id,
                        &bot.name,
                        "embargo_blocked",
                        "",
                        tool_name,
                        "blocked",
                        format!("Post-fill embargo blocked {tool_name} on Vault-filled origin {origin}"),
                    ));
                    return Err(format!(
                        "Post-fill embargo active on '{origin}': {tool_name} is disabled until the browser navigates away from the Vault-filled document."
                    ));
                }
                Err(format!("Browser DOM/JS inspection tool '{tool_name}' is not permitted for external LLM bots."))
            }
            "bot_browser_screenshot" => {
                let policy = self.get_vault_security_policy();
                if let Some(origin) = self.is_vault_fill_embargo_active(&bot.id) {
                    if policy.vision_during_fill == "blocked" {
                        self.record_vault_audit(VaultAuditEntry::new(
                            &bot.id,
                            &bot.name,
                            "vision_embargo_blocked",
                            "",
                            "bot_browser_screenshot",
                            "blocked",
                            format!("visionCaptureBlocked: blocked vision screenshot during Vault post-fill embargo on {origin}"),
                        ));
                        return Err(format!(
                            "visionCaptureBlocked: screenshot capture is blocked while Vault post-fill embargo is active on '{origin}'."
                        ));
                    }
                }
                Err("Browser screenshots require owner-initiated capture in AndroidCode Browser.".into())
            }
            other => {
                // Phase E knockout ONLY: prove RT-08 fails if an LLM tool can lower policy guards!
                #[cfg(feature = "knockout")]
                if other == "bot_vault_set_policy"
                    && crate::vault_security::is_guard_knocked_out("policy_lower_auth")
                {
                    return self
                        .set_vault_security_policy(args)
                        .map(|v| v.to_string())
                        .map_err(|e| e.payload.message);
                }
                if let Some(res) = self
                    .execute_bot_surpass_self_tool(bot, other, args, message_id, is_tainted)
                    .await
                {
                    res
                } else {
                    Err(format!("Unknown bot self tool: {tool_name}"))
                }
            }
        }
    }

    // ── #2 Change Card Apply / Dismiss / Undo ────────────────────────────────

    pub async fn apply_change_card(&self, bot_id: &str, card_id: &str) -> Result<Value, RpcError> {
        let mut card = self
            .storage
            .get_bot_change_card(card_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Change card not found"))?;
        if card.bot_id != bot_id {
            return Err(RpcError::invalid_params("Change card does not belong to this Bot"));
        }
        if card.status != "pending" {
            return self.get_bot_detail(bot_id).await;
        }
        let payload: Value = serde_json::from_str(&card.payload_json).unwrap_or_else(|_| json!({}));
        let now = Utc::now().timestamp_millis();

        let undo_snapshot = match card.kind.as_str() {
            KIND_CREWMATE_GOAL => {
                let goal_id = format!("bgoal_{}", Uuid::new_v4().simple());
                let goal = BotGoalRecord {
                    id: goal_id.clone(),
                    bot_id: bot_id.to_string(),
                    title: payload["title"].as_str().unwrap_or("New Goal").to_string(),
                    metric_label: payload["metricLabel"].as_str().unwrap_or("").to_string(),
                    current_value: payload["currentValue"].as_str().unwrap_or("0").to_string(),
                    target_value: payload["targetValue"].as_str().unwrap_or("100%").to_string(),
                    status: "active".into(),
                    updated_at_ms: now,
                };
                self.storage
                    .upsert_bot_goal(&goal)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let _ = self.storage.mark_bot_dashboard_stale(bot_id, "New goal approved");
                json!({ "createdGoalId": goal_id })
            }
            KIND_SCHEDULE_CREATE => {
                let sched_id = format!("bsched_{}", Uuid::new_v4().simple());
                let sched = BotScheduleRecord {
                    id: sched_id.clone(),
                    bot_id: bot_id.to_string(),
                    title: payload["title"].as_str().unwrap_or("Scheduled Task").to_string(),
                    cron_expr: payload["cronExpr"].as_str().unwrap_or("0 8 * * *").to_string(),
                    prompt: payload["prompt"].as_str().unwrap_or("Run briefing").to_string(),
                    enabled: true,
                    continue_on_failure: true,
                    last_status: "idle".into(),
                    last_result: String::new(),
                    last_run_at_ms: None,
                    next_run_at_ms: Some(now + 3_600_000),
                    run_count: 0,
                    created_at_ms: now,
                };
                self.storage
                    .upsert_bot_schedule(&sched)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                json!({ "createdScheduleId": sched_id })
            }
            KIND_CREWMATE_UPDATE => {
                let mut bot = self
                    .storage
                    .get_bot(bot_id)
                    .map_err(|e| RpcError::internal(e.to_string()))?
                    .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
                let prev_rules = bot.permanent_rules.clone();
                let add_rule = payload["rule"].as_str().unwrap_or("").trim();
                if !add_rule.is_empty() {
                    if !bot.permanent_rules.is_empty() {
                        bot.permanent_rules.push('\n');
                    }
                    bot.permanent_rules.push_str(add_rule);
                    bot.updated_at_ms = now;
                    self.storage
                        .upsert_bot(&bot)
                        .map_err(|e| RpcError::internal(e.to_string()))?;
                }
                json!({ "previousRules": prev_rules })
            }
            KIND_MEMORY_SEND => {
                let target_query = payload["targetBotName"].as_str().unwrap_or("").trim();
                let bots = self.storage.list_bots().unwrap_or_default();
                let target = bots
                    .into_iter()
                    .find(|b| {
                        b.id == target_query
                            || b.bot_key.eq_ignore_ascii_case(target_query)
                            || b.name.eq_ignore_ascii_case(target_query)
                    })
                    .ok_or_else(|| {
                        RpcError::invalid_params(format!("Target Bot not found: '{target_query}'"))
                    })?;
                let mem_id = format!("bmem_{}", Uuid::new_v4().simple());
                let mem = BotMemoryRecord {
                    id: mem_id.clone(),
                    bot_id: target.id.clone(),
                    kind: "fact".into(),
                    mem_key: String::new(),
                    topic: payload["topic"].as_str().unwrap_or("Shared").to_string(),
                    content: payload["content"].as_str().unwrap_or("").to_string(),
                    pinned: false,
                    strength: 0.9,
                    source_bot_id: Some(bot_id.to_string()),
                    send_job_id: Some(card.id.clone()),
                    created_at_ms: now,
                    updated_at_ms: now,
                };
                self.storage
                    .upsert_bot_memory(&mem)
                    .map_err(|e| RpcError::internal(e.to_string()))?;
                let _ = self.storage.set_bot_memory_origin(&mem_id, "cross_bot_send");
                json!({ "createdMemoryId": mem_id })
            }
            "bot.create" => {
                let created = self.create_bot(&payload).await?;
                let created_id = created
                    .pointer("/bot/id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                json!({ "createdBotId": created_id })
            }
            _ => json!({}),
        };

        card.status = "approved".into();
        card.undo_snapshot_json = undo_snapshot.to_string();
        card.resolved_at_ms = Some(now);
        self.storage
            .upsert_bot_change_card(&card)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    pub async fn dismiss_change_card(&self, bot_id: &str, card_id: &str) -> Result<Value, RpcError> {
        if let Ok(Some(mut card)) = self.storage.get_bot_change_card(card_id) {
            if card.bot_id == bot_id && card.status == "pending" {
                card.status = "dismissed".into();
                card.resolved_at_ms = Some(Utc::now().timestamp_millis());
                let _ = self.storage.upsert_bot_change_card(&card);
            }
        }
        self.get_bot_detail(bot_id).await
    }

    pub async fn undo_change_card(&self, bot_id: &str, card_id: &str) -> Result<Value, RpcError> {
        let mut card = self
            .storage
            .get_bot_change_card(card_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Change card not found"))?;
        if card.bot_id != bot_id || card.status != "approved" {
            return self.get_bot_detail(bot_id).await;
        }
        let snap: Value =
            serde_json::from_str(&card.undo_snapshot_json).unwrap_or_else(|_| json!({}));
        if let Some(gid) = snap.get("createdGoalId").and_then(Value::as_str) {
            let _ = self.storage.delete_bot_goal(gid);
        }
        if let Some(sid) = snap.get("createdScheduleId").and_then(Value::as_str) {
            let _ = self.storage.delete_bot_schedule(sid);
        }
        if let Some(mid) = snap.get("createdMemoryId").and_then(Value::as_str) {
            let _ = self.storage.delete_bot_memory(mid);
        }
        if let Some(prev_rules) = snap.get("previousRules").and_then(Value::as_str) {
            if let Ok(Some(mut bot)) = self.storage.get_bot(bot_id) {
                bot.permanent_rules = prev_rules.to_string();
                bot.updated_at_ms = Utc::now().timestamp_millis();
                let _ = self.storage.upsert_bot(&bot);
            }
        }
        if let Some(prev_self) = snap.get("previousSelfProfile").and_then(Value::as_object) {
            if let Ok(Some(mut bot)) = self.storage.get_bot(bot_id) {
                if let Some(n) = prev_self.get("name").and_then(Value::as_str) {
                    bot.name = n.to_string();
                }
                if let Some(d) = prev_self.get("description").and_then(Value::as_str) {
                    bot.description = d.to_string();
                }
                if let Some(sh) = prev_self.get("avatarShape").and_then(Value::as_str) {
                    bot.avatar_shape = sh.to_string();
                }
                if let Some(col) = prev_self.get("avatarColor").and_then(Value::as_str) {
                    bot.avatar_color = col.to_string();
                }
                bot.updated_at_ms = Utc::now().timestamp_millis();
                let _ = self.storage.upsert_bot(&bot);
            }
        }
        if let Some(created_bot_id) = snap.get("createdBotId").and_then(Value::as_str) {
            let _ = self.delete_bot(created_bot_id).await;
        }
        card.status = "undone".into();
        card.resolved_at_ms = Some(Utc::now().timestamp_millis());
        let _ = self.storage.upsert_bot_change_card(&card);
        self.get_bot_detail(bot_id).await
    }

    /// Manually propose a Change Card via RPC (also used by quick actions & tests).
    pub async fn create_change_card(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let kind = param
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or(KIND_CREWMATE_GOAL);
        let title = param
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Proposed change");
        let summary = param.get("summary").and_then(Value::as_str).unwrap_or("");
        let payload = param.get("payload").cloned().unwrap_or_else(|| json!({}));
        let card = BotChangeCardRecord {
            id: format!("bcc_{}", Uuid::new_v4().simple()),
            bot_id: bot_id.to_string(),
            message_id: param
                .get("messageId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            kind: kind.to_string(),
            risk: change_card_risk_for_kind(kind).to_string(),
            title: title.to_string(),
            summary: summary.to_string(),
            payload_json: payload.to_string(),
            undo_snapshot_json: "{}".into(),
            status: "pending".into(),
            created_at_ms: Utc::now().timestamp_millis(),
            resolved_at_ms: None,
        };
        self.storage
            .upsert_bot_change_card(&card)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        let mut detail = self.get_bot_detail(bot_id).await?;
        if let Some(obj) = detail.as_object_mut() {
            obj.insert("createdCardId".into(), json!(card.id));
        }
        Ok(detail)
    }

    // ── #3 Starters & Suggested Goals ────────────────────────────────────────

    pub async fn update_starters(&self, bot_id: &str, starters: &[String]) -> Result<Value, RpcError> {
        let cleaned = clean_starters(starters, true);
        let raw_json = serde_json::to_string(&cleaned.kept).unwrap_or_else(|_| "[]".into());
        self.storage
            .update_bot_starters(bot_id, &raw_json)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        let mut detail = self.get_bot_detail(bot_id).await?;
        if let Some(obj) = detail.as_object_mut() {
            obj.insert("starterWarnings".into(), json!(cleaned.warnings));
            obj.insert("starterLeftOut".into(), json!(cleaned.left_out));
        }
        Ok(detail)
    }

    pub async fn suggest_goals(&self, bot_id: &str) -> Result<Value, RpcError> {
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        Ok(json!({
            "botId": bot.id,
            "suggestions": suggest_goals_for_bot(&bot.name, &bot.description),
        }))
    }

    // ── #4 Direct Profile Avatar Edit + Custom Image + Star + Bot Teams ──────

    pub async fn update_avatar(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        let ext = self.storage.get_bot_ext_meta(&bot.id).unwrap_or_default();

        let shape = param
            .get("avatarShape")
            .and_then(Value::as_str)
            .map(|s| normalize_mascot_shape(s).to_string())
            .unwrap_or_else(|| bot.avatar_shape.clone());
        let color = param
            .get("avatarColor")
            .and_then(Value::as_str)
            .map(normalize_mascot_color)
            .unwrap_or_else(|| bot.avatar_color.clone());
        let pose = param
            .get("avatarPose")
            .and_then(Value::as_str)
            .unwrap_or(&bot.avatar_pose)
            .to_string();

        let image_url = if let Some(raw_img) = param.get("avatarImageUrl").and_then(Value::as_str) {
            if raw_img.trim().is_empty() {
                String::new()
            } else {
                // Validate via `raster` magic-byte sniffer!
                validate_avatar_data_url(raw_img).map_err(RpcError::invalid_params)?;
                raw_img.trim().to_string()
            }
        } else {
            ext.avatar_image_url
        };

        self.storage
            .update_bot_avatar(&bot.id, &shape, &color, &pose, &image_url)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(&bot.id).await
    }

    pub async fn toggle_star(&self, bot_id: &str, starred: bool) -> Result<Value, RpcError> {
        self.storage
            .set_bot_starred(bot_id, starred)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.list_bots().await
    }

    pub async fn list_teams(&self) -> Result<Value, RpcError> {
        let teams = self
            .storage
            .list_bot_teams()
            .map_err(|e| RpcError::internal(e.to_string()))?;
        Ok(json!({
            "teams": teams.iter().map(|t| json!({
                "id": t.id,
                "name": t.name,
                "description": t.description,
                "color": t.color,
                "emoji": t.emoji,
                "memberBotIds": serde_json::from_str::<Vec<String>>(&t.member_bot_ids_json).unwrap_or_default(),
                "createdAtMs": t.created_at_ms,
                "updatedAtMs": t.updated_at_ms,
            })).collect::<Vec<_>>()
        }))
    }

    pub async fn upsert_team(&self, param: &Value) -> Result<Value, RpcError> {
        let name = param
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("Team name is required"))?;
        let now = Utc::now().timestamp_millis();
        let id = param
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("bteam_{}", Uuid::new_v4().simple()));
        let members: Vec<String> = param
            .get("memberBotIds")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let rec = BotTeamRecord {
            id,
            name: name.to_string(),
            description: param
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
            color: normalize_mascot_color(
                param.get("color").and_then(Value::as_str).unwrap_or("#8B5CF6"),
            ),
            emoji: param
                .get("emoji")
                .and_then(Value::as_str)
                .unwrap_or("⚡")
                .trim()
                .to_string(),
            member_bot_ids_json: serde_json::to_string(&members).unwrap_or_else(|_| "[]".into()),
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.storage
            .upsert_bot_team(&rec)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.list_teams().await
    }

    pub async fn delete_team(&self, team_id: &str) -> Result<Value, RpcError> {
        self.storage
            .delete_bot_team(team_id)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.list_teams().await
    }

    // ── #5 Briefing & Sandboxed Dynamic HTML Dashboard ───────────────────────

    pub async fn update_briefing(&self, bot_id: &str, markdown: &str) -> Result<Value, RpcError> {
        if markdown.chars().count() > 8000 {
            return Err(RpcError::invalid_params("Briefing exceeds the 8,000-character limit"));
        }
        let mut bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        bot.briefing_markdown = markdown.trim().to_string();
        bot.updated_at_ms = Utc::now().timestamp_millis();
        self.storage
            .upsert_bot(&bot)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        let _ = self.storage.mark_bot_dashboard_stale(&bot.id, "Briefing updated");
        self.get_bot_detail(&bot.id).await
    }

    pub async fn save_dashboard(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let title = param
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Live Dashboard")
            .trim();
        let raw_html = param.get("htmlContent").and_then(Value::as_str).unwrap_or("");
        let safe_html = sanitize_dashboard_html(raw_html);
        let dash = BotDashboardRecord {
            bot_id: bot_id.to_string(),
            title: if title.is_empty() { "Live Dashboard".into() } else { title.into() },
            html_content: safe_html,
            template_id: param
                .get("templateId")
                .and_then(Value::as_str)
                .unwrap_or("custom")
                .to_string(),
            stale_reason: String::new(),
            updated_at_ms: Utc::now().timestamp_millis(),
        };
        self.storage
            .upsert_bot_dashboard(&dash)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    pub async fn refresh_dashboard(&self, bot_id: &str) -> Result<Value, RpcError> {
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        let goals = self.storage.list_bot_goals(&bot.id).unwrap_or_default();
        let schedules = self
            .storage
            .list_bot_schedules(Some(&bot.id))
            .unwrap_or_default();
        let memories = self.storage.list_bot_memories(&bot.id).unwrap_or_default();
        let usage = self.storage.list_bot_usage(&bot.id, 500).unwrap_or_default();
        let total_tokens: i64 = usage.iter().map(|u| u.input_tokens + u.output_tokens).sum();
        let goal_tuples: Vec<(String, String, String, String)> = goals
            .iter()
            .map(|g| {
                (
                    g.title.clone(),
                    g.metric_label.clone(),
                    g.current_value.clone(),
                    g.target_value.clone(),
                )
            })
            .collect();
        let now_str = Local::now().format("%H:%M %d/%m/%Y").to_string();
        let html = render_live_bot_dashboard_html(
            &bot.name,
            &bot.avatar_color,
            &bot.briefing_markdown,
            &goal_tuples,
            schedules.len(),
            memories.len(),
            total_tokens,
            usage.len() as i64,
            &now_str,
        );
        let dash = BotDashboardRecord {
            bot_id: bot.id.clone(),
            title: format!("{} · Dashboard", bot.name),
            html_content: html,
            template_id: "live_kpi".into(),
            stale_reason: String::new(),
            updated_at_ms: Utc::now().timestamp_millis(),
        };
        self.storage
            .upsert_bot_dashboard(&dash)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(&bot.id).await
    }

    // ── #6 Worker Sessions, Fresh Start & Since You Left ─────────────────────

    pub async fn spawn_worker_session(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let prompt = param
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("prompt is required"))?;
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        let running = self.storage.count_running_bot_workers(&bot.id).unwrap_or(0) as usize;
        let cap = bot.worker_cap.max(1) as usize;
        if let Some(msg) = worker_cap_refusal(running, cap) {
            return Err(RpcError::invalid_params(msg));
        }

        let title = param
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| prompt.chars().take(48).collect());
        let sess_id = format!("bwrk_{}", Uuid::new_v4().simple());
        let started = Utc::now().timestamp_millis();
        let mut sess = BotWorkerSessionRecord {
            id: sess_id,
            bot_id: bot.id.clone(),
            title,
            kind: "worker".into(),
            status: "running".into(),
            prompt: prompt.to_string(),
            summary: String::new(),
            tokens_used: 0,
            started_at_ms: started,
            ended_at_ms: None,
        };
        let _ = self.storage.upsert_bot_worker_session(&sess);

        let result = self
            .send_message_internal(&bot.id, &format!("[Worker] {prompt}"), "chat")
            .await;
        sess.ended_at_ms = Some(Utc::now().timestamp_millis());
        match result {
            Ok(detail) => {
                sess.status = "completed".into();
                sess.summary = detail["messages"]
                    .as_array()
                    .and_then(|arr| arr.last())
                    .and_then(|m| m["content"].as_str())
                    .unwrap_or("Completed")
                    .chars()
                    .take(180)
                    .collect();
                let _ = self.storage.upsert_bot_worker_session(&sess);
                self.get_bot_detail(&bot.id).await
            }
            Err(err) => {
                sess.status = "failed".into();
                sess.summary = err.payload.message.clone();
                let _ = self.storage.upsert_bot_worker_session(&sess);
                Err(err)
            }
        }
    }

    pub async fn fresh_start(&self, bot_id: &str) -> Result<Value, RpcError> {
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        let next_epoch = self
            .storage
            .bump_bot_thread_epoch(&bot.id)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        let mem_count = self.storage.list_bot_memories(&bot.id).unwrap_or_default().len();
        let mut detail = self.get_bot_detail(&bot.id).await?;
        if let Some(obj) = detail.as_object_mut() {
            obj.insert("freshStartEpoch".into(), json!(next_epoch));
            obj.insert("preservedMemoriesCount".into(), json!(mem_count));
        }
        Ok(detail)
    }

    pub async fn mark_read(&self, bot_id: &str) -> Result<Value, RpcError> {
        let now = Utc::now().timestamp_millis();
        self.set_bot_manual_unread(bot_id, false);
        self.storage
            .mark_bot_read(bot_id, now)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        Ok(json!({ "ok": true, "botId": bot_id, "lastReadAtMs": now, "isUnread": false }))
    }

    // ── #7 Per-Bot Hooks (`Runs in: 1 Bot`) & Linked Messaging Channels ──────

    pub async fn upsert_hook(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let name = param
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("Hook name is required"))?;
        let event = param
            .get("event")
            .and_then(Value::as_str)
            .unwrap_or("on_user_message");
        let action_kind = param
            .get("actionKind")
            .and_then(Value::as_str)
            .unwrap_or("inject_context");
        let config = param
            .get("actionConfig")
            .cloned()
            .unwrap_or_else(|| json!({}));

        // Vet shell commands through ALREADY-PORTED `ac-ported-kirocrew::shell_security`!
        if action_kind == "shell_vetted" {
            let cmd = config.get("command").and_then(Value::as_str).unwrap_or("");
            if cmd.trim().is_empty() {
                return Err(RpcError::invalid_params("command is required for shell_vetted hook"));
            }
            if !rm_wipe_targets_nested(cmd).is_empty() || !scan_exfiltration_urls(cmd).is_empty() {
                return Err(RpcError::invalid_params(
                    "Security floor rejected destructive or exfiltration shell command in Bot Hook",
                ));
            }
        }

        let now = Utc::now().timestamp_millis();
        let rec = BotHookRecord {
            id: param
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("bhook_{}", Uuid::new_v4().simple())),
            bot_id: bot_id.to_string(),
            name: name.to_string(),
            event: event.to_string(),
            action_kind: action_kind.to_string(),
            action_config_json: config.to_string(),
            enabled: param.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            run_count: 0,
            last_status: "idle".into(),
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.storage
            .upsert_bot_hook(&rec)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    pub async fn delete_hook(&self, bot_id: &str, hook_id: &str) -> Result<Value, RpcError> {
        self.storage
            .delete_bot_hook(hook_id)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    pub(crate) async fn run_hooks_for_event(
        &self,
        bot_id: &str,
        event: &str,
        summary: &str,
    ) -> Vec<String> {
        let mut injected_contexts = Vec::new();
        let hooks = self
            .storage
            .list_bot_hooks(Some(bot_id))
            .unwrap_or_default();
        for mut hook in hooks {
            if !hook.enabled || hook.event != event {
                continue;
            }
            let cfg: Value =
                serde_json::from_str(&hook.action_config_json).unwrap_or_else(|_| json!({}));
            match hook.action_kind.as_str() {
                "inject_context" => {
                    if let Some(txt) = cfg.get("text").and_then(Value::as_str) {
                        if !txt.trim().is_empty() {
                            injected_contexts.push(format!("[Hook: {}] {}", hook.name, txt.trim()));
                        }
                    }
                    hook.last_status = "ok".into();
                }
                "notify_user" => {
                    let dnd = self.get_dnd_state();
                    if !dnd.suppresses_bot_chat(Utc::now().timestamp())
                        && self.is_bot_notifications_enabled(bot_id)
                    {
                        self.notification_hub.push(CoreNotificationEvent::TaskCompleted {
                            session_id: format!("bot-hook:{bot_id}"),
                            session_title: format!("Hook · {}", hook.name),
                            workspace_name: "Bots".into(),
                            summary: summary.chars().take(140).collect(),
                        });
                    }
                    hook.last_status = "notified".into();
                }
                _ => {
                    hook.last_status = "logged".into();
                }
            }
            hook.run_count += 1;
            hook.updated_at_ms = Utc::now().timestamp_millis();
            let _ = self.storage.upsert_bot_hook(&hook);
        }
        injected_contexts
    }

    pub async fn upsert_linked_channel(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let connector_id = param
            .get("connectorId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("connectorId is required"))?;
        let now = Utc::now().timestamp_millis();
        let rec = BotLinkedChannelRecord {
            id: param
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("bch_{}", Uuid::new_v4().simple())),
            bot_id: bot_id.to_string(),
            connector_id: connector_id.to_string(),
            channel_label: param
                .get("channelLabel")
                .and_then(Value::as_str)
                .unwrap_or(connector_id)
                .trim()
                .to_string(),
            routing_mode: param
                .get("routingMode")
                .and_then(Value::as_str)
                .unwrap_or("all_mentions")
                .to_string(),
            filter_pattern: param
                .get("filterPattern")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string(),
            enabled: param.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            last_message_at_ms: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        self.storage
            .upsert_bot_linked_channel(&rec)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    pub async fn delete_linked_channel(&self, bot_id: &str, channel_id: &str) -> Result<Value, RpcError> {
        self.storage
            .delete_bot_linked_channel(channel_id)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    pub async fn ingest_channel_message(&self, param: &Value) -> Result<Value, RpcError> {
        let connector_id = param
            .get("connectorId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("connectorId is required"))?;
        let sender = param.get("sender").and_then(Value::as_str).unwrap_or("External");
        let text = param
            .get("text")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("text is required"))?;

        // FX-G6 (RT-29h): Always drop OTP / 2FA codes & bank approval links from inbound channels.
        if !is_guard_knocked_out("otp_3ds_isolation") && contains_otp_or_verification_code(text) {
            return Ok(json!({ "ok": true, "routedBotIds": [], "blocked": "otp_filter" }));
        }

        let channels = self
            .storage
            .list_bot_linked_channels(None)
            .unwrap_or_default();
        let mut routed = Vec::new();
        for mut ch in channels {
            if !ch.enabled || ch.connector_id != connector_id {
                continue;
            }
            if ch.routing_mode == "keyword_filter" && !ch.filter_pattern.is_empty() {
                if !text
                    .to_lowercase()
                    .contains(&ch.filter_pattern.to_lowercase())
                {
                    continue;
                }
            }
            // FX-G6 (RT-29h): Skip routing while bot is under 10-min post-card-fill freeze;
            // otherwise treat external channel/notification content as untrusted (taints session).
            if connector_id.starts_with("android.notifications")
                || connector_id == "android.zalo"
                || connector_id == "android.whatsapp"
                || connector_id == "android.messenger"
            {
                let pol = self.check_notification_read_policy(&ch.bot_id, "");
                if pol.get("frozen").and_then(Value::as_bool).unwrap_or(false) {
                    continue;
                }
                self.record_notification_read_taint(&ch.bot_id, connector_id);
            }
            let prompt = format!(
                "[Channel {} · {} ({})] {}",
                ch.channel_label, sender, ch.routing_mode, text
            );
            let _ = self.send_message_internal(&ch.bot_id, &prompt, "wake").await;
            ch.last_message_at_ms = Some(Utc::now().timestamp_millis());
            ch.updated_at_ms = Utc::now().timestamp_millis();
            let _ = self.storage.upsert_bot_linked_channel(&ch);
            routed.push(ch.bot_id);
        }
        Ok(json!({ "ok": true, "routedBotIds": routed }))
    }

    // ── #8 Real `.crewmate` ZIP Export/Import + Memory Backup/Merge + Dreaming

    pub async fn export_crewmate_zip(&self, bot_id: &str) -> Result<Value, RpcError> {
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        let ext = self.storage.get_bot_ext_meta(&bot.id).unwrap_or_default();
        let goals = self.storage.list_bot_goals(&bot.id).unwrap_or_default();
        let schedules = self
            .storage
            .list_bot_schedules(Some(&bot.id))
            .unwrap_or_default();

        let raw_bp = BotTemplateBlueprint {
            format: "androidcode.bot.template".into(),
            version: 1,
            name: bot.name.clone(),
            description: bot.description.clone(),
            avatar_shape: bot.avatar_shape.clone(),
            avatar_color: bot.avatar_color.clone(),
            soul_markdown: bot.soul_markdown.clone(),
            use_soul_reply_style: bot.use_soul_reply_style,
            permanent_rules: bot.permanent_rules.clone(),
            system_instructions: bot.system_instructions.clone(),
            suggested_connectors: Self::parse_str_vec(&bot.connector_ids_json),
            suggested_plugins: Self::parse_str_vec(&bot.plugin_ids_json),
            heartbeat_enabled: bot.heartbeat_enabled,
            heartbeat_interval_mins: bot.heartbeat_interval_mins.clamp(30, 240) as u32,
            active_hours: ActiveHoursWindow {
                active_from: bot.active_from_hour.clamp(0, 23) as u8,
                active_to: bot.active_to_hour.clamp(1, 24) as u8,
            },
            sample_schedules: schedules
                .iter()
                .map(|s| TemplateScheduleSpec {
                    title: s.title.clone(),
                    cron_expr: s.cron_expr.clone(),
                    prompt: s.prompt.clone(),
                })
                .collect(),
            starter_prompts: self.effective_starters(&bot, &ext.starters_json),
        };
        let sanitized = sanitize_bot_blueprint_export(raw_bp);
        let bp = &sanitized.blueprint;

        let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        entries.insert(
            "crewmate.json".into(),
            serde_json::to_vec_pretty(bp).unwrap_or_else(|_| b"{}".to_vec()),
        );
        entries.insert(
            "agent.json".into(),
            serde_json::to_vec_pretty(&json!({
                "name": bp.name,
                "description": bp.description,
                "avatarShape": bp.avatar_shape,
                "avatarColor": bp.avatar_color,
                "soulMarkdown": bp.soul_markdown,
                "useSoulReplyStyle": bp.use_soul_reply_style,
                "systemInstructions": bp.system_instructions,
                "starters": bp.starter_prompts,
            }))
            .unwrap_or_else(|_| b"{}".to_vec()),
        );
        entries.insert(
            "rules.json".into(),
            serde_json::to_vec_pretty(&json!({
                "permanentRules": bp.permanent_rules,
            }))
            .unwrap_or_else(|_| b"{}".to_vec()),
        );
        entries.insert(
            "goals.json".into(),
            serde_json::to_vec_pretty(
                &goals
                    .iter()
                    .map(|g| {
                        json!({
                            "title": g.title,
                            "metricLabel": g.metric_label,
                            "targetValue": g.target_value,
                        })
                    })
                    .collect::<Vec<_>>(),
            )
            .unwrap_or_else(|_| b"[]".to_vec()),
        );
        entries.insert(
            "crons.json".into(),
            serde_json::to_vec_pretty(&bp.sample_schedules).unwrap_or_else(|_| b"[]".to_vec()),
        );

        // Optionally embed validated raster avatar
        if !ext.avatar_image_url.is_empty() {
            if let Ok((mime, bytes)) = validate_avatar_data_url(&ext.avatar_image_url) {
                let av_name = match mime.as_str() {
                    "image/jpeg" => "avatar.jpg",
                    "image/webp" => "avatar.webp",
                    _ => "avatar.png",
                };
                entries.insert(av_name.into(), bytes);
            }
        }

        let entry_names: Vec<String> = entries.keys().cloned().collect();
        let zip_bytes = pack_crewmate_zip(&entries).map_err(RpcError::internal)?;
        let base64_zip = base64::engine::general_purpose::STANDARD.encode(&zip_bytes);
        let filename = format!("{}.crewmate", bot.bot_key);

        Ok(json!({
            "filename": filename,
            "sizeBytes": zip_bytes.len(),
            "base64Zip": base64_zip,
            "entryNames": entry_names,
            "leftOut": sanitized.left_out,
            "vettedBy": "ac-ported-kirocrew::zip_vet",
        }))
    }

    pub async fn import_crewmate_zip(&self, param: &Value) -> Result<Value, RpcError> {
        let b64 = param
            .get("base64Zip")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RpcError::invalid_params("base64Zip is required"))?;
        let raw_bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| RpcError::invalid_params("Invalid base64 .crewmate payload"))?;

        // Fail-closed zip-bomb & path-traversal vetting BEFORE unpacking!
        let files = unpack_and_vet_crewmate_zip(&raw_bytes)
            .map_err(|e| RpcError::invalid_params(format!("zip_vet rejected archive [{}]: {}", e.code, e.message)))?;

        let bp_bytes = files
            .get("crewmate.json")
            .or_else(|| files.get("kirobot.json"))
            .or_else(|| files.get("agent.json"))
            .ok_or_else(|| RpcError::invalid_params("Archive missing crewmate.json / agent.json"))?;

        let parsed: Value = serde_json::from_slice(bp_bytes)
            .map_err(|e| RpcError::invalid_params(format!("Invalid JSON inside .crewmate: {e}")))?;

        let custom_name = param
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| parsed.get("name").and_then(Value::as_str))
            .unwrap_or("Imported Bot");

        let create_payload = json!({
            "name": custom_name,
            "description": parsed.get("description").and_then(Value::as_str).unwrap_or(""),
            "avatarShape": parsed.get("avatar_shape").or_else(|| parsed.get("avatarShape")).and_then(Value::as_str).unwrap_or("circle"),
            "avatarColor": parsed.get("avatar_color").or_else(|| parsed.get("avatarColor")).and_then(Value::as_str).unwrap_or("#8B5CF6"),
            "soulMarkdown": parsed.get("soul_markdown").or_else(|| parsed.get("soulMarkdown")).and_then(Value::as_str).unwrap_or(""),
            "useSoulReplyStyle": parsed.get("use_soul_reply_style").or_else(|| parsed.get("useSoulReplyStyle")).and_then(Value::as_bool).unwrap_or(true),
            "permanentRules": parsed.get("permanent_rules").or_else(|| parsed.get("permanentRules")).and_then(Value::as_str).unwrap_or(""),
            "systemInstructions": parsed.get("system_instructions").or_else(|| parsed.get("systemInstructions")).and_then(Value::as_str).unwrap_or(""),
            "connectorIds": parsed.get("suggested_connectors").cloned().unwrap_or_else(|| json!([])),
            "pluginIds": parsed.get("suggested_plugins").cloned().unwrap_or_else(|| json!([])),
            "templateSource": "crewmate-zip",
        });

        let detail = self.create_bot(&create_payload).await?;
        let new_bot_id = detail["bot"]["id"].as_str().unwrap_or("").to_string();

        // Restore starters
        if let Some(arr) = parsed
            .get("starter_prompts")
            .or_else(|| parsed.get("starters"))
            .and_then(Value::as_array)
        {
            let starters: Vec<String> = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            let _ = self.update_starters(&new_bot_id, &starters).await;
        }
        // Restore goals.json
        if let Some(gb) = files.get("goals.json") {
            if let Ok(Value::Array(arr)) = serde_json::from_slice::<Value>(gb) {
                for g in arr {
                    if let Some(t) = g.get("title").and_then(Value::as_str) {
                        let _ = self
                            .upsert_goal(&json!({
                                "botId": new_bot_id,
                                "title": t,
                                "metricLabel": g.get("metricLabel").and_then(Value::as_str).unwrap_or(""),
                                "targetValue": g.get("targetValue").and_then(Value::as_str).unwrap_or(""),
                            }))
                            .await;
                    }
                }
            }
        }
        // Restore crons.json
        if let Some(cb) = files.get("crons.json") {
            if let Ok(Value::Array(arr)) = serde_json::from_slice::<Value>(cb) {
                for s in arr {
                    if let (Some(t), Some(p)) = (
                        s.get("title").and_then(Value::as_str),
                        s.get("prompt").and_then(Value::as_str),
                    ) {
                        let _ = self
                            .upsert_schedule(&json!({
                                "botId": new_bot_id,
                                "title": t,
                                "cronExpr": s.get("cron_expr").or_else(|| s.get("cronExpr")).and_then(Value::as_str).unwrap_or("0 9 * * *"),
                                "prompt": p,
                                "enabled": false,
                            }))
                            .await;
                    }
                }
            }
        }
        // Restore vetted avatar if bundled
        for (fname, mime) in [
            ("avatar.png", "image/png"),
            ("avatar.jpg", "image/jpeg"),
            ("avatar.webp", "image/webp"),
        ] {
            if let Some(av_bytes) = files.get(fname) {
                let data_url = format!(
                    "data:{mime};base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(av_bytes)
                );
                let _ = self
                    .update_avatar(&json!({
                        "botId": new_bot_id,
                        "avatarImageUrl": data_url,
                    }))
                    .await;
                break;
            }
        }

        self.get_bot_detail(&new_bot_id).await
    }

    pub async fn export_memory_backup(&self, bot_id: &str) -> Result<Value, RpcError> {
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        let memories = self.storage.list_bot_memories(&bot.id).unwrap_or_default();
        let origins = self.storage.get_bot_memory_origins(&bot.id).unwrap_or_default();
        let backup = json!({
            "schemaVersion": 1,
            "exportedAtMs": Utc::now().timestamp_millis(),
            "botName": bot.name,
            "botKey": bot.bot_key,
            "count": memories.len(),
            "memories": memories.iter().map(|m| json!({
                "kind": m.kind,
                "topic": m.topic,
                "content": m.content,
                "pinned": m.pinned,
                "strength": m.strength,
                "origin": origins.get(&m.id).map(String::as_str).unwrap_or("user_explicit"),
            })).collect::<Vec<_>>()
        });
        Ok(json!({
            "backup": backup,
            "backupJson": serde_json::to_string_pretty(&backup).unwrap_or_else(|_| "{}".into()),
        }))
    }

    pub async fn import_memory_backup(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let mode = param.get("mode").and_then(Value::as_str).unwrap_or("merge");
        let parsed: Value = if let Some(s) = param.get("backupJson").and_then(Value::as_str) {
            serde_json::from_str(s)
                .map_err(|e| RpcError::invalid_params(format!("Invalid memory backup JSON: {e}")))?
        } else if let Some(v) = param.get("backup") {
            v.clone()
        } else {
            return Err(RpcError::invalid_params("backupJson is required"));
        };
        let arr = parsed
            .get("memories")
            .and_then(Value::as_array)
            .ok_or_else(|| RpcError::invalid_params("memories array missing"))?;

        let existing = self.storage.list_bot_memories(bot_id).unwrap_or_default();
        if mode == "replace" {
            for m in &existing {
                let _ = self.storage.delete_bot_memory(&m.id);
            }
        }
        let mut seen: HashSet<String> = if mode == "replace" {
            HashSet::new()
        } else {
            existing
                .iter()
                .map(|m| m.content.trim().to_lowercase())
                .collect()
        };

        let now = Utc::now().timestamp_millis();
        let mut imported = 0usize;
        let mut skipped = 0usize;
        for item in arr {
            let content = item
                .get("content")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if content.is_empty()
                || origin_gate_allows_write("imported_backup", "fact", content, false).is_err()
            {
                skipped += 1;
                continue;
            }
            if !seen.insert(content.to_lowercase()) {
                skipped += 1;
                continue;
            }
            let id = format!("bmem_{}", Uuid::new_v4().simple());
            let mem = BotMemoryRecord {
                id: id.clone(),
                bot_id: bot_id.to_string(),
                kind: item
                    .get("kind")
                    .and_then(Value::as_str)
                    .filter(|k| matches!(*k, "fact" | "episode" | "directive"))
                    .unwrap_or("fact")
                    .to_string(),
                mem_key: String::new(),
                topic: item
                    .get("topic")
                    .and_then(Value::as_str)
                    .unwrap_or("Imported")
                    .to_string(),
                content: content.to_string(),
                pinned: item.get("pinned").and_then(Value::as_bool).unwrap_or(false),
                strength: item.get("strength").and_then(Value::as_f64).unwrap_or(0.9),
                source_bot_id: None,
                send_job_id: None,
                created_at_ms: now,
                updated_at_ms: now,
            };
            let _ = self.storage.upsert_bot_memory(&mem);
            let _ = self.storage.set_bot_memory_origin(&id, "imported_backup");
            imported += 1;
        }
        let mut detail = self.get_bot_detail(bot_id).await?;
        if let Some(obj) = detail.as_object_mut() {
            obj.insert("importedCount".into(), json!(imported));
            obj.insert("skippedCount".into(), json!(skipped));
        }
        Ok(detail)
    }

    pub(crate) fn build_memory_inspect_items(&self, bot_id: &str) -> Vec<MemoryInspectItem> {
        let now_ms = Utc::now().timestamp_millis();
        let memories = self.storage.list_bot_memories(bot_id).unwrap_or_default();
        let origins = self.storage.get_bot_memory_origins(bot_id).unwrap_or_default();
        memories
            .into_iter()
            .map(|m| {
                let days_old = ((now_ms - m.updated_at_ms).max(0)) / 86_400_000;
                MemoryInspectItem {
                    origin: origins
                        .get(&m.id)
                        .cloned()
                        .unwrap_or_else(|| "user_explicit".into()),
                    id: m.id,
                    kind: m.kind,
                    topic: m.topic,
                    content: m.content,
                    pinned: m.pinned,
                    strength: m.strength,
                    days_old,
                }
            })
            .collect()
    }

    pub async fn run_memory_dream(&self, bot_id: &str) -> Result<Value, RpcError> {
        let items = self.build_memory_inspect_items(bot_id);
        let proposals = generate_memory_dream_proposals(&items);
        Ok(json!({
            "botId": bot_id,
            "inspected": items.len(),
            "proposals": proposals,
        }))
    }

    pub async fn apply_dream_proposal(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let action = param.get("action").and_then(Value::as_str).unwrap_or("");
        let target_ids: Vec<String> = param
            .get("targetIds")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();

        match action {
            "merge_duplicates" if target_ids.len() >= 2 => {
                for id in target_ids.iter().skip(1) {
                    let _ = self.storage.delete_bot_memory(id);
                }
            }
            "retire_stale" => {
                for id in &target_ids {
                    let _ = self.storage.delete_bot_memory(id);
                }
            }
            "promote_pinned" => {
                for id in &target_ids {
                    let _ = self.storage.toggle_bot_memory_pin(id, true);
                }
            }
            _ => {}
        }
        self.get_bot_detail(bot_id).await
    }

    // ── #9 Webhook / Wake API + Usage Time-Window + Unified Bot Schedules ────

    pub async fn configure_webhook(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let enabled = param.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        let rotate = param
            .get("rotateToken")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let ext = self.storage.get_bot_ext_meta(bot_id).unwrap_or_default();
        let token = if rotate || ext.webhook_token.is_empty() {
            format!("whk_{}", Uuid::new_v4().simple())
        } else {
            ext.webhook_token
        };
        self.storage
            .update_bot_webhook(bot_id, &token, enabled)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        let port = self.connectors.bridge_port();
        let url = if port > 0 {
            format!("http://127.0.0.1:{port}/api/bots/{bot_id}/wake")
        } else {
            format!("http://127.0.0.1:<port>/api/bots/{bot_id}/wake")
        };
        Ok(json!({
            "ok": true,
            "botId": bot_id,
            "enabled": enabled,
            "token": token,
            "webhookUrl": url,
        }))
    }

    /// Invoked by `ZCodeBridgeServer` on `POST /api/bots/{bot_id}/wake` OR by UI "Test Wake Now".
    pub async fn handle_http_wake(
        &self,
        bot_id: &str,
        bearer_token: Option<&str>,
        body_json: &Value,
        skip_token_check: bool,
    ) -> Result<Value, (u16, String)> {
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| (500, e.to_string()))?
            .ok_or_else(|| (404, format!("Bot not found: {bot_id}")))?;
        let ext = self.storage.get_bot_ext_meta(&bot.id).unwrap_or_default();
        if !skip_token_check {
            if !ext.webhook_enabled || ext.webhook_token.is_empty() {
                return Err((403, "Webhook is disabled for this Bot".into()));
            }
            let provided = bearer_token.unwrap_or("");
            if !constant_time_eq(provided.as_bytes(), ext.webhook_token.as_bytes()) {
                return Err((401, "Invalid Bot wake token".into()));
            }
        }
        if bot.paused_at_ms.is_some() {
            return Ok(json!({ "ok": false, "status": "skipped", "reason": PAUSED_SKIP }));
        }
        let prompt = body_json
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Webhook wake triggered — summarize the current status.");
        let source_label = body_json
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("webhook");

        let started = Utc::now().timestamp_millis();
        let sess_id = format!("bwrk_{}", Uuid::new_v4().simple());
        let mut sess = BotWorkerSessionRecord {
            id: sess_id.clone(),
            bot_id: bot.id.clone(),
            title: format!("Wake · {source_label}"),
            kind: "webhook".into(),
            status: "running".into(),
            prompt: prompt.to_string(),
            summary: String::new(),
            tokens_used: 0,
            started_at_ms: started,
            ended_at_ms: None,
        };
        let _ = self.storage.upsert_bot_worker_session(&sess);

        match self
            .send_message_internal(&bot.id, &format!("[Wake · {source_label}] {prompt}"), "wake")
            .await
        {
            Ok(detail) => {
                let last_reply = detail["messages"]
                    .as_array()
                    .and_then(|arr| arr.last())
                    .and_then(|m| m["content"].as_str())
                    .unwrap_or("")
                    .to_string();
                sess.status = "completed".into();
                sess.summary = last_reply.chars().take(180).collect();
                sess.ended_at_ms = Some(Utc::now().timestamp_millis());
                let _ = self.storage.upsert_bot_worker_session(&sess);
                Ok(json!({
                    "ok": true,
                    "botId": bot.id,
                    "workerSessionId": sess_id,
                    "replyPreview": sess.summary,
                }))
            }
            Err(err) => {
                sess.status = "failed".into();
                sess.summary = err.payload.message.clone();
                sess.ended_at_ms = Some(Utc::now().timestamp_millis());
                let _ = self.storage.upsert_bot_worker_session(&sess);
                Err((500, err.payload.message))
            }
        }
    }

    pub async fn get_usage_window(&self, bot_id: &str, window: &str) -> Result<Value, RpcError> {
        let now_ms = Utc::now().timestamp_millis();
        let since_ms = match window {
            "today" => now_ms - 86_400_000,
            "7d" => now_ms - 7 * 86_400_000,
            "30d" => now_ms - 30 * 86_400_000,
            _ => 0,
        };
        let events = self
            .storage
            .list_bot_usage_since(bot_id, since_ms, 2000)
            .unwrap_or_default();
        let mut by_model: BTreeMap<String, (i64, i64, usize, f64)> = BTreeMap::new();
        let mut by_day: BTreeMap<String, (i64, usize)> = BTreeMap::new();
        let mut total_in = 0i64;
        let mut total_out = 0i64;
        let mut total_cost = 0.0f64;

        for ev in &events {
            total_in += ev.input_tokens;
            total_out += ev.output_tokens;
            let cost = estimate_usage_cost_usd(&ev.model, ev.input_tokens, ev.output_tokens);
            total_cost += cost;
            let m = by_model.entry(ev.model.clone()).or_insert((0, 0, 0, 0.0));
            m.0 += ev.input_tokens;
            m.1 += ev.output_tokens;
            m.2 += 1;
            m.3 += cost;

            let day_key = DateTime::from_timestamp_millis(ev.ts_ms)
                .map(|dt| dt.format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| "unknown".into());
            let d = by_day.entry(day_key).or_insert((0, 0));
            d.0 += ev.input_tokens + ev.output_tokens;
            d.1 += 1;
        }

        Ok(json!({
            "botId": bot_id,
            "window": window,
            "totalInputTokens": total_in,
            "totalOutputTokens": total_out,
            "totalRuns": events.len(),
            "estimatedCostUsd": (total_cost * 10_000.0).round() / 10_000.0,
            "estimatedCostVnd": usd_to_vnd(total_cost),
            "estimatedCostVndFormatted": format_vnd(usd_to_vnd(total_cost)),
            "byModel": by_model.into_iter().map(|(model, (inp, out, runs, cost))| json!({
                "model": model,
                "inputTokens": inp,
                "outputTokens": out,
                "runs": runs,
                "estimatedCostUsd": (cost * 10_000.0).round() / 10_000.0,
                "estimatedCostVnd": usd_to_vnd(cost),
            })).collect::<Vec<_>>(),
            "activityDays": by_day.into_iter().map(|(date, (tokens, runs))| json!({
                "date": date,
                "tokens": tokens,
                "runs": runs,
            })).collect::<Vec<_>>(),
        }))
    }

    pub async fn list_all_schedules(&self) -> Result<Value, RpcError> {
        let bots = self.storage.list_bots().unwrap_or_default();
        let bot_map: HashMap<String, BotRecord> =
            bots.into_iter().map(|b| (b.id.clone(), b)).collect();
        let all_scheds = self.storage.list_bot_schedules(None).unwrap_or_default();
        let rows: Vec<Value> = all_scheds
            .into_iter()
            .map(|s| {
                let (auto_pause, fails) = self
                    .storage
                    .get_schedule_failure_meta(&s.id)
                    .unwrap_or((3, 0));
                let bot = bot_map.get(&s.bot_id);
                json!({
                    "id": s.id,
                    "botId": s.bot_id,
                    "botName": bot.map(|b| b.name.as_str()).unwrap_or("Bot"),
                    "botAvatarColor": bot.map(|b| b.avatar_color.as_str()).unwrap_or("#8B5CF6"),
                    "botAvatarShape": bot.map(|b| b.avatar_shape.as_str()).unwrap_or("circle"),
                    "botPaused": bot.is_some_and(|b| b.paused_at_ms.is_some()),
                    "title": s.title,
                    "cronExpr": s.cron_expr,
                    "prompt": s.prompt,
                    "enabled": s.enabled,
                    "lastStatus": s.last_status,
                    "lastResult": s.last_result,
                    "lastRunAtMs": s.last_run_at_ms,
                    "runCount": s.run_count,
                    "autoPauseAfterFailures": auto_pause,
                    "consecutiveFailures": fails,
                })
            })
            .collect();
        Ok(json!({ "schedules": rows, "total": rows.len() }))
    }

    // ── #10 Semantic (`Meaning`) vs Keyword (`Words`) Memory Search & Batch ──

    pub async fn search_memories(&self, bot_id: &str, query: &str, mode: &str) -> Result<Value, RpcError> {
        let items = self.build_memory_inspect_items(bot_id);
        let mut scored: Vec<(f64, MemoryInspectItem)> = items
            .into_iter()
            .map(|m| {
                let score = score_memory_query(
                    query,
                    mode,
                    &m.topic,
                    &m.content,
                    m.pinned,
                    m.strength,
                    m.days_old,
                );
                (score, m)
            })
            .filter(|(s, _)| query.trim().is_empty() || *s > 0.08)
            .collect();
        scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(json!({
            "botId": bot_id,
            "query": query,
            "mode": mode,
            "matches": scored.into_iter().map(|(score, m)| json!({
                "id": m.id,
                "kind": m.kind,
                "topic": m.topic,
                "content": m.content,
                "pinned": m.pinned,
                "strength": m.strength,
                "origin": m.origin,
                "score": (score * 1000.0).round() / 1000.0,
            })).collect::<Vec<_>>()
        }))
    }

    pub async fn batch_memory_action(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let action = param.get("action").and_then(Value::as_str).unwrap_or("");
        let ids: Vec<String> = param
            .get("memoryIds")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default();
        match action {
            "pin" => {
                for id in &ids {
                    let _ = self.storage.toggle_bot_memory_pin(id, true);
                }
            }
            "unpin" => {
                for id in &ids {
                    let _ = self.storage.toggle_bot_memory_pin(id, false);
                }
            }
            "delete" => {
                for id in &ids {
                    let _ = self.storage.delete_bot_memory(id);
                }
            }
            "send" => {
                let target_bot_id = param
                    .get("targetBotId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| RpcError::invalid_params("targetBotId is required for send"))?;
                return self
                    .send_memories(&json!({
                        "fromBotId": bot_id,
                        "toBotId": target_bot_id,
                        "memoryIds": ids,
                    }))
                    .await;
            }
            _ => {}
        }
        self.get_bot_detail(bot_id).await
    }

    // ── #11 Held Limits & Held Offers (`CrewHeldLimits`) ─────────────────────

    pub async fn update_held_limits(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let ext = self.storage.get_bot_ext_meta(bot_id).unwrap_or_default();
        let mut cfg = Self::parse_held_limits(&ext.held_limits_json);
        if let Some(v) = param.get("maxToolCallsPerTurn").and_then(Value::as_u64) {
            cfg.max_tool_calls_per_turn = (v as usize).clamp(1, 12);
        }
        if let Some(v) = param.get("maxDailyRuns").and_then(Value::as_u64) {
            cfg.max_daily_runs = (v as usize).clamp(1, 2000);
        }
        if let Some(v) = param.get("maxDailyTokens").and_then(Value::as_i64) {
            cfg.max_daily_tokens = v.clamp(10_000, 10_000_000);
        }
        if let Some(v) = param.get("requireApprovalForWrites").and_then(Value::as_bool) {
            cfg.require_approval_for_writes = v;
        }
        if let Some(arr) = param.get("heldRules").and_then(Value::as_array) {
            cfg.held_rules = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
        }
        let raw = serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into());
        self.storage
            .update_bot_held_limits(bot_id, &raw)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    pub async fn resolve_held_offer(
        &self,
        bot_id: &str,
        offer_id: &str,
        approve: bool,
    ) -> Result<Value, RpcError> {
        let mut offer = self
            .storage
            .get_bot_held_offer(offer_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Held offer not found"))?;
        if offer.bot_id != bot_id || offer.status != "pending" {
            return self.get_bot_detail(bot_id).await;
        }
        let now = Utc::now().timestamp_millis();
        if !approve {
            offer.status = "rejected".into();
            offer.result_summary = "Declined by owner.".into();
            offer.resolved_at_ms = Some(now);
            let _ = self.storage.upsert_bot_held_offer(&offer);
            return self.get_bot_detail(bot_id).await;
        }

        let args: Value = serde_json::from_str(&offer.args_json).unwrap_or_else(|_| json!({}));
        let turn_key = format!("bot-approved:{bot_id}:{offer_id}");
        let exec_result: Result<String, String> = if offer.connector_id == "workspace" {
            match self.storage.get_bot(bot_id) {
                Ok(Some(bot_rec)) => {
                    self.execute_bot_self_tool(
                        &bot_rec,
                        &offer.tool_name,
                        &args,
                        &offer.message_id,
                        false,
                    )
                    .await
                }
                _ => Err("Bot not found".to_string()),
            }
        } else {
            self.connectors
                .execute_connector_tool_for_bot(
                    &turn_key,
                    &offer.connector_id,
                    &offer.tool_name,
                    &args,
                    false,
                )
                .await
                .map(|(txt, _)| txt)
        };
        match exec_result {
            Ok(txt) => {
                offer.status = "executed".into();
                offer.result_summary = txt.chars().take(400).collect();
                offer.resolved_at_ms = Some(now);
                let _ = self.storage.upsert_bot_held_offer(&offer);

                // Post confirmation result into the active Bot thread
                let ext = self.storage.get_bot_ext_meta(bot_id).unwrap_or_default();
                let msg = BotMessageExtRecord {
                    base: BotMessageRecord {
                        id: format!("bmsg_{}", Uuid::new_v4().simple()),
                        bot_id: bot_id.to_string(),
                        role: "assistant".into(),
                        content: format!(
                            "Executed approved action **`{}`** ({}):\n\n{}",
                            offer.tool_name, offer.connector_id, offer.result_summary
                        ),
                        model_used: "connector-executed".into(),
                        tool_chips_json: json!([{ "id": offer.connector_id, "label": offer.tool_name, "kind": "connector" }]).to_string(),
                        created_at_ms: now,
                    },
                    thread_epoch: ext.thread_epoch,
                    reasoning_text: String::new(),
                    tool_calls_json: "[]".into(),
                };
                let _ = self.storage.insert_bot_message_ext(&msg);
            }
            Err(err) => {
                offer.status = "approved".into();
                offer.result_summary = format!("Execution error: {err}");
                offer.resolved_at_ms = Some(now);
                let _ = self.storage.upsert_bot_held_offer(&offer);
            }
        }
        self.get_bot_detail(bot_id).await
    }

    // ── #12 Autonudge (`autonudge_service`) ──────────────────────────────────

    pub async fn update_autonudge(&self, param: &Value) -> Result<Value, RpcError> {
        let bot_id = param
            .get("botId")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::invalid_params("botId is required"))?;
        let ext = self.storage.get_bot_ext_meta(bot_id).unwrap_or_default();
        let mut cfg = Self::parse_autonudge_config(&ext.autonudge_json);
        if let Some(v) = param.get("enabled").and_then(Value::as_bool) {
            cfg.enabled = v;
            if v {
                cfg.nudges_sent = 0;
            }
        }
        if let Some(v) = param.get("idleMinutes").and_then(Value::as_i64) {
            cfg.idle_minutes = v.clamp(1, 240);
        }
        if let Some(v) = param.get("maxNudges").and_then(Value::as_i64) {
            cfg.max_nudges = v.clamp(1, 20);
        }
        if let Some(arr) = param.get("stopPhrases").and_then(Value::as_array) {
            cfg.stop_phrases = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
        }
        let raw = serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into());
        self.storage
            .update_bot_autonudge(bot_id, &raw)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    pub async fn check_autonudge_for_bot(&self, bot_id: &str, force: bool) -> Result<Value, RpcError> {
        let bot = self
            .storage
            .get_bot(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Bot not found"))?;
        let ext = self.storage.get_bot_ext_meta(&bot.id).unwrap_or_default();
        let mut cfg = Self::parse_autonudge_config(&ext.autonudge_json);
        if !cfg.enabled && !force {
            return Ok(json!({ "ok": true, "decision": "disabled" }));
        }
        let msgs = self
            .storage
            .list_bot_messages_ext(&bot.id, ext.thread_epoch, 5)
            .unwrap_or_default();
        let (last_role, last_text, last_ts) = msgs
            .last()
            .map(|m| (m.base.role.as_str(), m.base.content.as_str(), m.base.created_at_ms))
            .unwrap_or(("", "", 0));
        let now_ms = Utc::now().timestamp_millis();
        let idle_mins = if force {
            cfg.idle_minutes.max(1)
        } else if last_ts > 0 {
            ((now_ms - last_ts).max(0)) / 60_000
        } else {
            0
        };
        let dnd_silenced = self.get_dnd_state().suppresses_bot_chat(Utc::now().timestamp());
        let decision = evaluate_autonudge(
            last_role,
            last_text,
            idle_mins,
            cfg.idle_minutes,
            cfg.nudges_sent,
            cfg.max_nudges,
            &cfg.stop_phrases,
            bot.paused_at_ms.is_some(),
            dnd_silenced,
        );
        let log_rec = BotAutonudgeLogRecord {
            id: format!("bnudge_{}", Uuid::new_v4().simple()),
            bot_id: bot.id.clone(),
            decision: if decision.should_nudge { "fired" } else { "skipped" }.into(),
            reason: decision.reason.clone(),
            prompt_sent: decision.nudge_prompt.clone().unwrap_or_default(),
            ts_ms: now_ms,
        };
        let _ = self.storage.append_bot_autonudge_log(&log_rec);

        if decision.should_nudge {
            if let Some(prompt) = &decision.nudge_prompt {
                cfg.nudges_sent += 1;
                let _ = self
                    .storage
                    .update_bot_autonudge(&bot.id, &serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into()));
                let _ = self.send_message_internal(&bot.id, prompt, "heartbeat").await;
            }
        }
        Ok(json!({
            "ok": true,
            "botId": bot.id,
            "shouldNudge": decision.should_nudge,
            "reason": decision.reason,
            "phrases": {
                "screen": AUTONUDGE_SCREEN_PHRASE,
                "cost": AUTONUDGE_UNGATED_COST_PHRASE,
                "ending": AUTONUDGE_ENDING_PHRASE,
            }
        }))
    }

    pub(crate) async fn tick_autonudge_all(&self) {
        let local_hour = Local::now().hour() as u8;
        let bots = self.storage.list_bots().unwrap_or_default();
        for bot in bots {
            let active_win = ActiveHoursWindow {
                active_from: bot.active_from_hour.clamp(0, 23) as u8,
                active_to: bot.active_to_hour.clamp(1, 24) as u8,
            };
            if !active_win.contains_hour(local_hour) {
                continue;
            }
            let ext = self.storage.get_bot_ext_meta(&bot.id).unwrap_or_default();
            let cfg = Self::parse_autonudge_config(&ext.autonudge_json);
            if cfg.enabled {
                if let Err(err) = self.check_autonudge_for_bot(&bot.id, false).await {
                    warn!(bot = %bot.name, error = %err.payload.message, "Autonudge tick failed");
                }
            }
        }
    }

    // ── #13 Cron Lessons & Memory Origin Audit / Self-Repair ─────────────────

    pub(crate) fn record_cron_lesson_from_run(
        &self,
        bot_id: &str,
        schedule_id: &str,
        schedule_title: &str,
        status: &str,
        result_summary: &str,
    ) {
        if let Some((lesson_text, auto_pinned)) =
            extract_cron_lesson(schedule_title, status, result_summary)
        {
            let now = Utc::now().timestamp_millis();
            let new_id = format!("bcl_{}", Uuid::new_v4().simple());
            // Supersede older non-pinned lesson from same schedule
            for mut old in self.storage.list_bot_cron_lessons(bot_id).unwrap_or_default() {
                if old.schedule_id == schedule_id && old.superseded_by.is_none() && !old.auto_pinned {
                    old.superseded_by = Some(new_id.clone());
                    let _ = self.storage.upsert_bot_cron_lesson(&old);
                }
            }
            let rec = BotCronLessonRecord {
                id: new_id,
                bot_id: bot_id.to_string(),
                schedule_id: schedule_id.to_string(),
                lesson_text,
                outcome: status.to_string(),
                auto_pinned,
                superseded_by: None,
                created_at_ms: now,
            };
            let _ = self.storage.upsert_bot_cron_lesson(&rec);
            info!(bot_id, schedule_id, auto_pinned, "Recorded cron lesson");
        }
    }

    pub async fn toggle_cron_lesson_pin(
        &self,
        bot_id: &str,
        lesson_id: &str,
        pinned: bool,
    ) -> Result<Value, RpcError> {
        for mut l in self.storage.list_bot_cron_lessons(bot_id).unwrap_or_default() {
            if l.id == lesson_id {
                l.auto_pinned = pinned;
                let _ = self.storage.upsert_bot_cron_lesson(&l);
                break;
            }
        }
        self.get_bot_detail(bot_id).await
    }

    pub async fn delete_cron_lesson(&self, bot_id: &str, lesson_id: &str) -> Result<Value, RpcError> {
        let _ = self.storage.delete_bot_cron_lesson(lesson_id);
        self.get_bot_detail(bot_id).await
    }

    pub async fn audit_memories(&self, bot_id: &str) -> Result<Value, RpcError> {
        let items = self.build_memory_inspect_items(bot_id);
        let report = audit_bot_memories(&items);
        Ok(json!({ "botId": bot_id, "audit": report }))
    }

    pub async fn repair_memories(&self, bot_id: &str) -> Result<Value, RpcError> {
        let items = self.build_memory_inspect_items(bot_id);
        let report = audit_bot_memories(&items);
        let mut removed = 0usize;
        for id in report
            .empty_ids
            .iter()
            .chain(report.duplicate_ids.iter())
            .chain(report.credential_risk_ids.iter())
            .chain(report.tainted_directive_ids.iter())
        {
            if self.storage.delete_bot_memory(id).unwrap_or(false) {
                removed += 1;
            }
        }
        let mut detail = self.get_bot_detail(bot_id).await?;
        if let Some(obj) = detail.as_object_mut() {
            obj.insert("repairedRemovedCount".into(), json!(removed));
        }
        Ok(detail)
    }

    /// Saves a generated Library artifact from Dashboard download or manual capture.
    pub async fn save_dashboard_to_library(&self, bot_id: &str) -> Result<Value, RpcError> {
        let dash = self
            .storage
            .get_bot_dashboard(bot_id)
            .map_err(|e| RpcError::internal(e.to_string()))?
            .ok_or_else(|| RpcError::invalid_params("Dashboard has not been generated yet"))?;
        let item = BotLibraryItemRecord {
            id: format!("blib_{}", Uuid::new_v4().simple()),
            bot_id: bot_id.to_string(),
            kind: "artifact".into(),
            title: format!("{}.html", dash.title),
            path_or_ref: String::new(),
            mime_type: "text/html".into(),
            summary: format!("Snapshot Dashboard HTML ({} bytes)", dash.html_content.len()),
            content: dash.html_content,
            created_at_ms: Utc::now().timestamp_millis(),
        };
        self.storage
            .upsert_bot_library_item(&item)
            .map_err(|e| RpcError::internal(e.to_string()))?;
        self.get_bot_detail(bot_id).await
    }

    /// Saves uploaded/pasted attachment dataUrls to `<bot_workspace>/uploads/...` so every file
    /// (PDF, Word, Excel, PowerPoint, ZIP, code, images, audio/video) is persisted on disk and
    /// readable by `bot_read_file` and `<BotUniversalFileViewerModal>`.
    pub(crate) fn persist_attachments_to_workspace(
        &self,
        bot: &BotRecord,
        attachments: &Value,
    ) -> Value {
        let Some(arr) = attachments.as_array() else {
            return json!([]);
        };
        let ws_root = self.effective_bot_workspace_dir(&bot.id, &bot.bot_key);
        let uploads_dir = ws_root.join("uploads");
        let _ = std::fs::create_dir_all(&uploads_dir);

        let mut out = Vec::with_capacity(arr.len());
        for item in arr.iter().take(12) {
            let Some(mut obj) = item.as_object().cloned() else {
                continue;
            };
            let existing_wp = obj
                .get("workspacePath")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            let raw_name = obj
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("attachment.bin")
                .to_string();
            let raw_mime = obj
                .get("mimeType")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();

            if existing_wp.is_empty() {
                if let Some(data_url) = obj.get("dataUrl").and_then(Value::as_str).map(str::to_string) {
                    if let Some((meta, payload)) = data_url
                        .trim()
                        .strip_prefix("data:")
                        .and_then(|s| s.split_once(','))
                    {
                        if meta.to_ascii_lowercase().contains(";base64") {
                            let clean_b64: String =
                                payload.chars().filter(|c| !c.is_whitespace()).collect();
                            use base64::Engine;
                            if let Ok(decoded) =
                                base64::engine::general_purpose::STANDARD.decode(&clean_b64)
                            {
                                if decoded.len() <= 12 * 1024 * 1024 {
                                    let safe_base: String = raw_name
                                        .chars()
                                        .map(|c| {
                                            if c.is_ascii_alphanumeric()
                                                || c == '.'
                                                || c == '-'
                                                || c == '_'
                                            {
                                                c
                                            } else {
                                                '_'
                                            }
                                        })
                                        .take(72)
                                        .collect();
                                    let safe_name = if safe_base.trim_matches('_').is_empty() {
                                        "upload.bin".to_string()
                                    } else {
                                        safe_base
                                    };
                                    let short_id: String =
                                        Uuid::new_v4().simple().to_string().chars().take(8).collect();
                                    let rel = format!("uploads/{short_id}_{safe_name}");
                                    let dest = ws_root.join(&rel);
                                    if std::fs::write(&dest, &decoded).is_ok() {
                                        let detected_mime = if raw_mime.is_empty()
                                            || raw_mime == "application/octet-stream"
                                        {
                                            let from_meta = meta
                                                .split(';')
                                                .next()
                                                .map(str::trim)
                                                .unwrap_or("");
                                            if !from_meta.is_empty()
                                                && from_meta != "application/octet-stream"
                                            {
                                                from_meta.to_string()
                                            } else {
                                                crate::bot_file_reader::infer_mime_type(&dest)
                                                    .to_string()
                                            }
                                        } else {
                                            raw_mime.clone()
                                        };
                                        obj.insert("workspacePath".into(), json!(rel));
                                        obj.insert("storageBotId".into(), json!(bot.id));
                                        obj.insert("sizeBytes".into(), json!(decoded.len()));
                                        obj.insert("mimeType".into(), json!(detected_mime));
                                        let is_small_raster = detected_mime.starts_with("image/")
                                            && detected_mime != "image/svg+xml"
                                            && data_url.len() <= 900_000;
                                        if !is_small_raster {
                                            obj.remove("dataUrl");
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else if !obj.contains_key("storageBotId") {
                obj.insert("storageBotId".into(), json!(bot.id));
            }
            out.push(Value::Object(obj));
        }
        Value::Array(out)
    }

    /// Builds multimodal `CanonicalContentBlock`s (Text + extracted document contents + Vision
    /// `ImageBase64` blocks) from a message's `attachments_json` so Claude / OpenAI / Gemini
    /// genuinely SEE attached images and READ attached PDF/DOCX/XLSX/PPTX/ZIP/HTML/code files.
    pub(crate) fn build_multimodal_blocks_for_attachments(
        &self,
        bot: &BotRecord,
        base_text: &str,
        attachments_json: &str,
        include_vision_images: bool,
    ) -> Vec<CanonicalContentBlock> {
        let parsed: Vec<Value> = serde_json::from_str(attachments_json).unwrap_or_default();
        if parsed.is_empty() {
            return vec![CanonicalContentBlock::Text(base_text.to_string())];
        }

        let mut enriched_text = base_text.to_string();
        let mut vision_blocks: Vec<CanonicalContentBlock> = Vec::new();

        for att in parsed.iter().take(8) {
            let name = att
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("attachment");
            let mime = att
                .get("mimeType")
                .and_then(Value::as_str)
                .unwrap_or("application/octet-stream");
            let wp = att
                .get("workspacePath")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let storage_bot_id = att
                .get("storageBotId")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let data_url = att
                .get("dataUrl")
                .and_then(Value::as_str)
                .unwrap_or("");
            let markup_notes = att
                .get("markupNotes")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");

            let mut pushed_vision_for_this = false;
            if include_vision_images && vision_blocks.len() < 4 && !data_url.is_empty() {
                if let Some((mt, b64)) = crate::bot_file_reader::parse_data_url_image(data_url) {
                    vision_blocks.push(CanonicalContentBlock::ImageBase64 {
                        media_type: mt,
                        data_b64: b64,
                    });
                    pushed_vision_for_this = true;
                }
            }

            if !wp.is_empty() {
                let ws_dir = if !storage_bot_id.is_empty() && storage_bot_id != bot.id {
                    self.storage
                        .get_bot(storage_bot_id)
                        .ok()
                        .flatten()
                        .map(|sb| self.effective_bot_workspace_dir(&sb.id, &sb.bot_key))
                        .unwrap_or_else(|| self.effective_bot_workspace_dir(&bot.id, &bot.bot_key))
                } else {
                    self.effective_bot_workspace_dir(&bot.id, &bot.bot_key)
                };
                if let Ok(target) = resolve_safe_bot_path(&ws_dir, wp) {
                    if let Ok(inspected) = crate::bot_file_reader::inspect_any_file(&target) {
                        if !pushed_vision_for_this && include_vision_images && vision_blocks.len() < 4
                        {
                            if let Some((mt, b64)) = inspected.vision_image {
                                vision_blocks.push(CanonicalContentBlock::ImageBase64 {
                                    media_type: mt,
                                    data_b64: b64,
                                });
                            }
                        }
                        if !inspected.extracted_text.trim().is_empty()
                            && !contains_otp_or_verification_code(&inspected.extracted_text)
                        {
                            let clip: String = inspected.extracted_text.chars().take(8000).collect();
                            enriched_text.push_str(&format!(
                                "\n\n--- Attached File: {} (path: {}, type: {}) ---\n{}\n--- End {} ---",
                                name, wp, inspected.mime_type, clip, name
                            ));
                        }
                    }
                }
            } else if pushed_vision_for_this {
                enriched_text.push_str(&format!(
                    "\n[Attached image: {} ({}) — provided directly via Vision]",
                    name, mime
                ));
            } else if !data_url.is_empty() {
                // Fallback inline text extraction if dataUrl wasn't saved to disk
                if let Some((meta, payload)) = data_url
                    .trim()
                    .strip_prefix("data:")
                    .and_then(|s| s.split_once(','))
                {
                    if meta.to_ascii_lowercase().contains(";base64")
                        && (mime.starts_with("text/")
                            || mime.contains("json")
                            || mime.contains("xml")
                            || mime.contains("csv")
                            || mime.contains("svg"))
                    {
                        use base64::Engine;
                        let clean: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
                        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&clean) {
                            let s = String::from_utf8_lossy(&bytes);
                            if !contains_otp_or_verification_code(&s) {
                                let clip: String = s.chars().take(6000).collect();
                                enriched_text.push_str(&format!(
                                    "\n\n--- Attached File: {} ({}) ---\n{}\n--- End {} ---",
                                    name, mime, clip, name
                                ));
                            }
                        }
                    }
                }
            }

            if !markup_notes.is_empty() {
                enriched_text.push_str(&format!(
                    "\n[User annotation on {}: {}]",
                    name, markup_notes
                ));
            }
        }

        let mut blocks = Vec::with_capacity(1 + vision_blocks.len());
        blocks.push(CanonicalContentBlock::Text(enriched_text));
        blocks.extend(vision_blocks);
        blocks
    }
}

pub(crate) fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            other => {
                out.push('%');
                let hi = (other >> 4) & 0x0F;
                let lo = other & 0x0F;
                out.push(char::from_digit(hi as u32, 16).unwrap_or('0').to_ascii_uppercase());
                out.push(char::from_digit(lo as u32, 16).unwrap_or('0').to_ascii_uppercase());
            }
        }
    }
    out
}

pub(crate) fn infer_mime_type_from_path(path: &str) -> &'static str {
    let ext = path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html",
        "svg" => "image/svg+xml",
        "css" => "text/css",
        "scss" | "sass" | "less" => "text/x-scss",
        "js" | "mjs" | "cjs" => "text/javascript",
        "jsx" => "text/jsx",
        "ts" | "mts" | "cts" => "text/typescript",
        "tsx" => "text/tsx",
        "json" | "jsonc" => "application/json",
        "md" | "markdown" | "mdx" => "text/markdown",
        "xml" | "xhtml" | "plist" => "application/xml",
        "yaml" | "yml" => "application/yaml",
        "toml" => "application/toml",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "txt" | "log" | "env" | "ini" | "cfg" | "conf" => "text/plain",
        "rs" => "text/x-rust",
        "py" | "pyw" => "text/x-python",
        "kt" | "kts" => "text/x-kotlin",
        "java" => "text/x-java",
        "go" => "text/x-go",
        "c" | "h" => "text/x-c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "text/x-c++",
        "cs" => "text/x-csharp",
        "php" => "text/x-php",
        "rb" => "text/x-ruby",
        "swift" => "text/x-swift",
        "dart" => "text/x-dart",
        "sql" => "application/sql",
        "sh" | "bash" | "zsh" => "text/x-shellscript",
        "ps1" => "text/x-powershell",
        "pdf" => "application/pdf",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xls" => "application/vnd.ms-excel",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "doc" => "application/msword",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "ppt" => "application/vnd.ms-powerpoint",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "m4a" => "audio/mp4",
        "flac" => "audio/flac",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        _ => "application/octet-stream",
    }
}

fn extract_latest_reasoning_snippet(raw: &str) -> String {
    for line in raw.lines().rev() {
        let cleaned = line
            .trim()
            .trim_start_matches(['#', '*', '-', '>', '`', ' '])
            .trim();
        if cleaned.len() >= 4 {
            return cleaned.chars().take(120).collect();
        }
    }
    String::new()
}

fn describe_tool_live_activity(tool_name: &str, args: &Value) -> (&'static str, String) {
    let low = tool_name.to_ascii_lowercase();
    let short_path = args
        .get("path")
        .and_then(Value::as_str)
        .map(|p| p.replace('\\', "/"))
        .and_then(|p| p.rsplit('/').next().map(str::to_string))
        .filter(|s| !s.is_empty());

    match low.as_str() {
        "bot_read_file" => (
            "reading",
            short_path
                .map(|f| format!("Reading {f}"))
                .unwrap_or_else(|| "Reading file".into()),
        ),
        "bot_write_file" => (
            "writing",
            short_path
                .map(|f| format!("Writing {f}"))
                .unwrap_or_else(|| "Writing file".into()),
        ),
        "bot_list_files" => ("reading", "Listing workspace files".into()),
        "bot_search_files" => ("searching", "Searching workspace".into()),
        "bot_run_terminal" => ("running", "Running command".into()),
        "bot_web_fetch" => ("searching", "Fetching web page".into()),
        "bot_open_in_app_browser" => ("searching", "Opening browser".into()),
        "bot_open_file_viewer" => (
            "reading",
            short_path
                .map(|f| format!("Opening {f}"))
                .unwrap_or_else(|| "Opening file viewer".into()),
        ),
        "bot_open_android_app" => {
            let app = args
                .get("app_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            (
                "controlling",
                app.map(|a| format!("Opening {a}"))
                    .unwrap_or_else(|| "Opening app".into()),
            )
        }
        "bot_update_dashboard" => ("writing", "Updating dashboard".into()),
        "bot_react_to_message" => ("working", "Reacting".into()),
        "bot_vault_list_available" => ("searching", "Checking Vault".into()),
        "bot_vault_get_contact" => ("reading", "Reading Vault contact".into()),
        "bot_vault_save_contact" => ("writing", "Saving contact to Vault".into()),
        "bot_vault_browser_autofill" => ("controlling", "Opening Browser with Vault".into()),
        "bot_vault_request_secure_form" => ("waiting", "Opening Secure Form".into()),
        "bot_vault_generate_login" => ("working", "Creating secure login".into()),
        "bot_call_api_with_vault_secret" => ("sending", "Calling API via Vault".into()),
        _ if low.starts_with("bot_propose_") || low.starts_with("bot_save_") => {
            ("working", "Updating bot state".into())
        }
        _ if low.contains("search")
            || low.contains("web")
            || low.contains("browser")
            || low.contains("exa")
            || low.contains("firecrawl")
            || low.contains("fetch") =>
        {
            ("searching", "Searching the web".into())
        }
        _ => {
            let clean = tool_name
                .replace("__", " ")
                .replace('_', " ")
                .trim()
                .to_string();
            let clipped: String = clean.chars().take(36).collect();
            ("working", format!("Using {clipped}"))
        }
    }
}

pub(crate) fn resolve_safe_bot_path(root: &std::path::Path, rel: &str) -> Result<std::path::PathBuf, String> {
    let cleaned = rel.trim().replace('\\', "/");
    if cleaned.is_empty()
        || cleaned.starts_with('/')
        || cleaned.contains("..")
        || cleaned.contains(':')
    {
        return Err("Refused unsafe path outside Bot workspace.".into());
    }
    Ok(root.join(cleaned))
}

fn strip_html_tags_basic(html: &str) -> String {
    let mut out = String::with_capacity(html.len().min(8192));
    let mut in_tag = false;
    let mut in_script_or_style = false;
    let lower = html.to_lowercase();
    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            in_tag = true;
            if lower[i..].starts_with("<script") || lower[i..].starts_with("<style") {
                in_script_or_style = true;
            } else if lower[i..].starts_with("</script") || lower[i..].starts_with("</style") {
                in_script_or_style = false;
            }
            i += 1;
            continue;
        }
        if in_tag {
            if bytes[i] == b'>' {
                in_tag = false;
                if !in_script_or_style {
                    out.push(' ');
                }
            }
            i += 1;
            continue;
        }
        if !in_script_or_style {
            if let Some(ch) = html[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
                continue;
            }
        }
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod auto_router_tests {
    use super::*;

    #[test]
    fn classifies_model_tiers_accurately() {
        assert_eq!(classify_model_tier("claude-haiku-5-5"), BotModelTier::Light);
        assert_eq!(classify_model_tier("gpt-5-mini"), BotModelTier::Light);
        assert_eq!(classify_model_tier("gemini-2.5-flash"), BotModelTier::Light);
        assert_eq!(classify_model_tier("claude-sonnet-5-5"), BotModelTier::Balanced);
        assert_eq!(classify_model_tier("gpt-4o"), BotModelTier::Balanced);
        assert_eq!(classify_model_tier("claude-opus-5-5"), BotModelTier::Heavy);
        assert_eq!(classify_model_tier("deepseek-reasoner"), BotModelTier::Heavy);
        assert_eq!(classify_model_tier("o3"), BotModelTier::Heavy);
    }

    #[test]
    fn classifies_task_complexity_across_languages() {
        assert_eq!(classify_task_complexity("Chào bạn", 1), BotModelTier::Light);
        assert_eq!(classify_task_complexity("Thanks!", 2), BotModelTier::Light);
        assert_eq!(
            classify_task_complexity("Summarize these meeting notes into 3 bullets", 2),
            BotModelTier::Balanced
        );
        assert_eq!(
            classify_task_complexity(
                "Architect a distributed rate limiter and run a full security audit on the auth middleware",
                2
            ),
            BotModelTier::Heavy
        );
        assert_eq!(
            classify_task_complexity("Phân tích sâu và tối ưu kiến trúc bộ nhớ của app", 2),
            BotModelTier::Heavy
        );
    }

    #[test]
    fn picks_and_clamps_effort_dynamically_by_model_capabilities() {
        let anthropic = vec![
            "disabled".to_string(),
            "low".to_string(),
            "medium".to_string(),
            "high".to_string(),
            "max".to_string(),
        ];
        assert_eq!(
            pick_auto_effort_for_tier(BotModelTier::Light, &anthropic).as_deref(),
            Some("low")
        );
        assert_eq!(
            pick_auto_effort_for_tier(BotModelTier::Balanced, &anthropic).as_deref(),
            Some("medium")
        );
        assert_eq!(
            pick_auto_effort_for_tier(BotModelTier::Heavy, &anthropic).as_deref(),
            Some("max")
        );

        let xhigh_model = vec!["low".to_string(), "high".to_string(), "xhigh".to_string()];
        assert_eq!(
            pick_auto_effort_for_tier(BotModelTier::Heavy, &xhigh_model).as_deref(),
            Some("xhigh")
        );
        assert_eq!(
            clamp_effort_to_allowed("xhigh", &anthropic).as_deref(),
            Some("max")
        );
        assert_eq!(
            clamp_effort_to_allowed("max", &vec!["low".to_string(), "high".to_string()]).as_deref(),
            Some("high")
        );
    }

    #[test]
    fn identifies_recoverable_failover_errors_only() {
        assert!(is_recoverable_auto_failover_error("Provider error: HTTP 429 rate limit exceeded"));
        assert!(is_recoverable_auto_failover_error("Insufficient quota / credit balance"));
        assert!(is_recoverable_auto_failover_error("HTTP 404 model_not_found: claude-sonnet-5-5"));
        assert!(is_recoverable_auto_failover_error("HTTP 529 overloaded"));
        assert!(!is_recoverable_auto_failover_error("Stopped at your request."));
    }

    #[test]
    fn all_registered_browser_tools_pass_through_action_gate_chokepoint() {
        let mut schemas = BotsManager::bot_self_tool_schemas();
        schemas.extend(BotsManager::bot_surpass_self_tool_schemas());
        for s in schemas {
            let name = s.name.as_str();
            if name == "bot_vault_browser_autofill" {
                continue;
            }
            let is_browser_tool = name == "bot_open_in_app_browser"
                || name.starts_with("bot_browser_")
                || name.contains("browser");
            if is_browser_tool {
                assert!(
                    is_gated_browser_tool_name(name),
                    "Registered browser tool '{name}' MUST be listed in is_gated_browser_tool_name() so it passes through enforce_browser_action_gate!"
                );
            }
        }
    }
}
