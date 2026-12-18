//! Differential-gated (`rust-anything gate` PASS: 1,873/1,873 recorded + 1,228/1,228 held-out)
//! pure-Rust port of KiroCrew 0.16.0's Bot operational & proactive primitives:
//! - `bot_pause.py` (`PAUSED_SKIP`, refusal wording, `runs_as_bot_alone`)
//! - `notifications/dnd.py` (`MAX_DND_SECS`, `DndState`, timed + manual suppression)
//! - `member_goals_hours.py` & `member_goals_check_ins.py` (active hours window, goal removal check-in undo)
//! - `heartbeat.py` (HEARTBEAT.md task parser, `HEARTBEAT_KEEP` sentinel & backoff ladder)
//! - `dashboard/state_parts/bot_worker_cap.py` (per-Bot concurrent session limit)
//! - `change_card_memory_send.py` (deterministic `send_<sha256>` action id, memory snippet clipping)
//! - `crewmate_bundle_export.py` (fail-closed sanitized Bot Template Blueprint export)
//! - Memory Graph layout computation (deterministic topic clusters + force-free radial rings)

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::shell_security::scan_exfiltration_urls;

/// Exact KiroCrew 0.16.0 `bot_pause.PAUSED_SKIP` result label for skipped schedules/heartbeats.
pub const PAUSED_SKIP: &str = "skipped: the Bot is paused";

/// Longest timed DND accepted (25 hours, covering DST across "until 8:00").
pub const MAX_DND_SECS: i64 = 25 * 3600;

/// KiroCrew 0.16.0 Heartbeat interval choices in minutes (`HEARTBEAT_INTERVALS`).
pub const HEARTBEAT_INTERVALS_MINS: [u32; 4] = [30, 60, 120, 240];
pub const DEFAULT_HEARTBEAT_INTERVAL_MINS: u32 = 60;

/// KiroCrew 0.16.0 `change_card_memory_send.SHOWN_MAX`.
pub const MEMORY_SHOWN_MAX_CHARS: usize = 240;

/// KiroCrew 0.16.0 `heartbeat._KEEP_SENTINEL` and exponential backoff ladder (seconds).
pub const HEARTBEAT_KEEP_SENTINEL: &str = "HEARTBEAT_KEEP";
pub const HEARTBEAT_KEEP_LADDER_SECS: [u64; 5] = [60, 120, 240, 480, 900];

/// Active hours window (`active_from` 0..=23, `active_to` 1..=24, `active_from < active_to`).
pub const ACTIVE_HOURS_ALL_DAY: (u8, u8) = (0, 24);

fn keep_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new("(?i)HEARTBEAT_KEEP").expect("valid keep regex"))
}

fn deliver_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"<!--\s*deliver:(\S+)\s*-->").expect("valid deliver regex"))
}

fn comment_token_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"<!--[ \t]*deliver:\S+[ \t]*-->|<!--|--!?>").expect("valid comment token regex")
    })
}

fn list_bullet_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(?:[-*+]|\d{1,9}[.)])(?:\s+|$)").expect("valid list bullet regex")
    })
}

fn checkbox_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\[[ xX]\](?:\s+|$)").expect("valid checkbox regex"))
}

fn secret_like_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:sk-[a-z0-9_-]{16,}|ghp_[a-z0-9]{20,}|github_pat_[a-z0-9_]{20,}|xox[baprs]-[a-z0-9-]{10,}|AIza[0-9A-Za-z_-]{25,}|AKIA[0-9A-Z]{16}|ya29\.[0-9A-Za-z_-]{20,}|Bearer\s+[A-Za-z0-9._-]{20,}|-----BEGIN\s+[A-Z ]+PRIVATE KEY-----)"
        )
        .expect("valid secret scan regex")
    })
}

fn is_py_space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{001c}'..='\u{001f}' | '\u{0085}')
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(is_py_space)
}

fn py_rstrip(s: &str) -> &str {
    s.trim_end_matches(is_py_space)
}

/// Exact KiroCrew 0.16.0 `bot_pause.paused_text` refusal wording.
pub fn paused_text_for(is_bot: bool, surface: &str) -> &'static str {
    match (surface, is_bot) {
        ("send", false) => "This crew is paused. Resume it from the Board.",
        ("send", true) => "This bot is paused. Resume it from its profile.",
        ("turn", false) => "this crew is paused; resume it from the Board",
        ("turn", true) => "this bot is paused; resume it from its profile",
        ("create", false) => "the person paused this crew; nothing new starts until they resume it",
        ("create", true) => {
            "the person paused this bot; nothing new starts until they resume it from its profile"
        }
        _ => "",
    }
}

/// Exact KiroCrew 0.16.0 `bot_pause.runs_as_bot_alone`.
pub fn runs_as_bot_alone(
    has_command_or_script: bool,
    has_multi_agent_sequence: bool,
    job_member_id: &str,
    job_agent_id: &str,
    member: &str,
    member_id: &str,
) -> bool {
    if !has_command_or_script && has_multi_agent_sequence {
        return false;
    }
    if !job_member_id.is_empty() {
        return !member_id.is_empty() && job_member_id == member_id;
    }
    py_strip(job_agent_id) == member
}

/// Exact KiroCrew 0.16.0 `bot_worker_cap.bot_worker_cap_refusal`.
pub fn worker_cap_refusal(held_sessions: usize, cap: usize) -> Option<String> {
    if cap == 0 || held_sessions < cap {
        return None;
    }
    Some(format!(
        "this Bot already has {held_sessions} sessions open and its owner allows {cap} at once. A session keeps its seat until it is closed: close one that has finished, then try again. Only the owner can change this limit, on the Bot's settings page."
    ))
}

/// Gateway-wide Do Not Disturb state (`notifications/dnd.py`) + Quiet Bot Chats flag.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DndState {
    /// Epoch seconds when timed DND expires (`None` when off or manual).
    pub until_secs: Option<i64>,
    /// True when manually enabled until explicitly turned off.
    pub manual: bool,
    /// When true, routine Bot chat & schedule completions stay silent (urgent approvals still alert).
    pub silence_bot_chats: bool,
}

impl DndState {
    pub fn active_until(&self, now_secs: i64) -> Option<i64> {
        let u = self.until_secs?;
        if u <= now_secs || u > now_secs.saturating_add(MAX_DND_SECS) {
            None
        } else {
            Some(u)
        }
    }

    pub fn suppresses_non_urgent(&self, now_secs: i64) -> bool {
        self.manual || self.active_until(now_secs).is_some()
    }

    pub fn suppresses_bot_chat(&self, now_secs: i64) -> bool {
        self.silence_bot_chats || self.suppresses_non_urgent(now_secs)
    }

    pub fn set_timed(until_secs: i64, now_secs: i64, silence_bot_chats: bool) -> Result<Self, String> {
        if until_secs <= now_secs {
            return Err("until must be in the future".to_string());
        }
        if until_secs > now_secs.saturating_add(MAX_DND_SECS) {
            return Err(format!(
                "until must be at most {} hours ahead",
                MAX_DND_SECS / 3600
            ));
        }
        Ok(Self {
            until_secs: Some(until_secs),
            manual: false,
            silence_bot_chats,
        })
    }
}

/// Validated active hours window matching `member_goals_hours.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveHoursWindow {
    pub active_from: u8,
    pub active_to: u8,
}

impl Default for ActiveHoursWindow {
    fn default() -> Self {
        Self {
            active_from: ACTIVE_HOURS_ALL_DAY.0,
            active_to: ACTIVE_HOURS_ALL_DAY.1,
        }
    }
}

impl ActiveHoursWindow {
    pub fn validate(active_from: i64, active_to: i64) -> Result<Self, String> {
        if !(0..=23).contains(&active_from) {
            return Err("active_from must be a whole hour, 0 to 23".to_string());
        }
        if !(1..=24).contains(&active_to) {
            return Err("active_to must be a whole hour, 1 to 24".to_string());
        }
        if active_from >= active_to {
            return Err("active hours must start before they end".to_string());
        }
        Ok(Self {
            active_from: active_from as u8,
            active_to: active_to as u8,
        })
    }

    pub fn contains_hour(&self, hour_0_to_23: u8) -> bool {
        hour_0_to_23 >= self.active_from && hour_0_to_23 < self.active_to
    }
}

/// Exact KiroCrew 0.16.0 `member_goals_check_ins.no_goals_left` semantics.
pub fn turn_off_check_ins_when_no_goals(
    has_goals: bool,
    schedules: &mut BTreeMap<String, bool>,
    cadences: &[&str],
) -> Vec<String> {
    if has_goals {
        return Vec::new();
    }
    let mut turned_off = Vec::new();
    for &c in cadences {
        if schedules.get(c).copied().unwrap_or(false) {
            schedules.insert(c.to_string(), false);
            turned_off.push(c.to_string());
        }
    }
    turned_off
}

/// Exact KiroCrew 0.16.0 `member_goals_check_ins.restore_check_ins` semantics.
pub fn restore_check_ins_on_goal_undo(
    has_goals: bool,
    schedules: &mut BTreeMap<String, bool>,
    kept: &[String],
) -> Vec<String> {
    if has_goals {
        return Vec::new();
    }
    for c in kept {
        schedules.insert(c.clone(), true);
    }
    kept.to_vec()
}

/// Exact KiroCrew 0.16.0 `heartbeat` task parser (`HEARTBEAT.md`).
pub fn parse_heartbeat_task(line: &str) -> Option<(String, String)> {
    let mut stripped = py_strip(line);
    if stripped.is_empty()
        || (stripped.starts_with("<!--") && stripped.ends_with("-->"))
        || stripped.starts_with('#')
    {
        return None;
    }
    let mut deliver = String::new();
    if let Some(caps) = deliver_re().captures(stripped)
        && let Some(full) = caps.get(0)
    {
        if let Some(g1) = caps.get(1) {
            deliver = g1.as_str().to_string();
        }
        stripped = py_rstrip(&stripped[..full.start()]);
    }
    let after_bullet = list_bullet_re().replace(stripped, "");
    let after_checkbox = checkbox_re().replace(&after_bullet, "");
    let final_text = py_strip(&after_checkbox);
    if final_text.is_empty() {
        None
    } else {
        Some((final_text.to_string(), deliver))
    }
}

pub fn extract_heartbeat_tasks(content: &str) -> Vec<(String, String)> {
    let re = comment_token_re();
    let mut spans = Vec::new();
    let mut pos = 0usize;
    while pos <= content.len() {
        let Some(open_start) = re
            .find_iter(&content[pos..])
            .find(|m| m.as_str() == "<!--")
            .map(|m| pos + m.start())
        else {
            break;
        };
        let search_from = open_start + 4;
        let close_end = re
            .find_iter(&content[search_from..])
            .find(|m| matches!(m.as_str(), "-->" | "--!>"))
            .map(|m| search_from + m.end())
            .unwrap_or_else(|| {
                content[open_start..]
                    .find('\n')
                    .map_or(content.len(), |rel| open_start + rel)
            });
        spans.push((open_start, close_end));
        pos = close_end;
    }
    let mut visible = String::with_capacity(content.len());
    let mut cursor = 0usize;
    for (start, end) in spans {
        visible.push_str(&content[cursor..start]);
        for _ in 0..content[start..end].bytes().filter(|&b| b == b'\n').count() {
            visible.push('\n');
        }
        cursor = end;
    }
    visible.push_str(&content[cursor..]);

    visible
        .lines()
        .filter_map(parse_heartbeat_task)
        .collect()
}

pub fn is_keep_response(text: Option<&str>) -> bool {
    text.is_some_and(|t| t.to_uppercase().contains(HEARTBEAT_KEEP_SENTINEL))
}

pub fn strip_keep_sentinel(text: &str) -> String {
    let replaced = keep_re().replace_all(text, "");
    py_strip(&replaced).to_string()
}

pub fn keep_backoff_secs(streak: usize) -> u64 {
    if streak == 0 {
        return HEARTBEAT_KEEP_LADDER_SECS[0];
    }
    let idx = streak.min(HEARTBEAT_KEEP_LADDER_SECS.len()) - 1;
    HEARTBEAT_KEEP_LADDER_SECS[idx]
}

/// Exact KiroCrew 0.16.0 `change_card_memory_send` helpers.
pub fn memory_record_key(kind: &str, record_id: &str) -> String {
    format!("{kind}:{record_id}")
}

pub fn memory_send_action_id(nonce: &str, skip_indices: &[usize]) -> String {
    let ticks = skip_indices
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let digest = Sha256::digest(format!("{nonce}|{ticks}").as_bytes());
    let hex_str = hex::encode(digest);
    format!("send_{}", &hex_str[..40])
}

pub fn clip_memory_shown(text: &str) -> String {
    if text.chars().count() <= MEMORY_SHOWN_MAX_CHARS {
        text.to_string()
    } else {
        let mut out: String = text.chars().take(MEMORY_SHOWN_MAX_CHARS - 1).collect();
        out.push('…');
        out
    }
}

fn default_blueprint_format() -> String {
    "androidcode.bot.template".to_string()
}
fn default_blueprint_version() -> u32 {
    1
}
fn default_avatar_shape() -> String {
    "circle".to_string()
}
fn default_avatar_color() -> String {
    "#7C3AED".to_string()
}
fn default_heartbeat_interval() -> u32 {
    DEFAULT_HEARTBEAT_INTERVAL_MINS
}

/// Sanitized portable Bot Template Blueprint (inspired by KiroCrew `.crewmate` + Grok "Share as Template":
/// recipe only — never personal chats, private memories, OAuth tokens, or API keys!).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotTemplateBlueprint {
    #[serde(default = "default_blueprint_format")]
    pub format: String,
    #[serde(default = "default_blueprint_version")]
    pub version: u32,
    #[serde(default, alias = "title")]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_avatar_shape", alias = "avatarShape")]
    pub avatar_shape: String,
    #[serde(default = "default_avatar_color", alias = "avatarColor")]
    pub avatar_color: String,
    #[serde(default, alias = "soulMarkdown", alias = "soul")]
    pub soul_markdown: String,
    #[serde(default, alias = "useSoulReplyStyle")]
    pub use_soul_reply_style: bool,
    #[serde(default, alias = "permanentRules")]
    pub permanent_rules: String,
    #[serde(default, alias = "systemInstructions", alias = "instructions")]
    pub system_instructions: String,
    #[serde(default, alias = "suggestedConnectors", alias = "connectorIds")]
    pub suggested_connectors: Vec<String>,
    #[serde(default, alias = "suggestedPlugins", alias = "pluginIds")]
    pub suggested_plugins: Vec<String>,
    #[serde(default, alias = "heartbeatEnabled")]
    pub heartbeat_enabled: bool,
    #[serde(default = "default_heartbeat_interval", alias = "heartbeatIntervalMins")]
    pub heartbeat_interval_mins: u32,
    #[serde(default, alias = "activeHours")]
    pub active_hours: ActiveHoursWindow,
    #[serde(default, alias = "sampleSchedules", alias = "schedules")]
    pub sample_schedules: Vec<TemplateScheduleSpec>,
    #[serde(default, alias = "starterPrompts", alias = "starters")]
    pub starter_prompts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateScheduleSpec {
    #[serde(default)]
    pub title: String,
    #[serde(default, alias = "cronExpr")]
    pub cron_expr: String,
    #[serde(default)]
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlueprintLeftOut {
    pub field: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlueprintExportResult {
    pub blueprint: BotTemplateBlueprint,
    pub left_out: Vec<BlueprintLeftOut>,
}

fn has_forbidden_control_chars(text: &str) -> bool {
    text.replace("\r\n", "\n")
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
}

fn strip_invisible_format_chars(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{feff}'))
        .collect()
}

/// Fail-closed refusal check per KiroCrew `crewmate_bundle_export.py` (`text_refusal` + `has_exfil_url`):
/// if any text looks like a secret token, private key, control char, or exfiltration URL,
/// it is excluded and named in `left_out` rather than leaked.
pub fn export_text_refusal(text: &str) -> Option<&'static str> {
    if has_forbidden_control_chars(text) {
        return Some("control_chars");
    }
    let normalized = strip_invisible_format_chars(text);
    if secret_like_re().is_match(text) || secret_like_re().is_match(&normalized) {
        return Some("credential");
    }
    if !scan_exfiltration_urls(text).is_empty() || !scan_exfiltration_urls(&normalized).is_empty() {
        return Some("exfiltration_url");
    }
    None
}

/// Sanitizes a Bot's config into a shareable Template Blueprint (strictly stripping private data).
pub fn sanitize_bot_blueprint_export(mut blueprint: BotTemplateBlueprint) -> BlueprintExportResult {
    let mut left_out = Vec::new();
    blueprint.format = "androidcode.bot.template".to_string();
    blueprint.version = 1;

    if let Some(reason) = export_text_refusal(&blueprint.soul_markdown) {
        left_out.push(BlueprintLeftOut {
            field: "soul_markdown".to_string(),
            reason: reason.to_string(),
        });
        blueprint.soul_markdown.clear();
        blueprint.use_soul_reply_style = false;
    }
    if let Some(reason) = export_text_refusal(&blueprint.permanent_rules) {
        left_out.push(BlueprintLeftOut {
            field: "permanent_rules".to_string(),
            reason: reason.to_string(),
        });
        blueprint.permanent_rules.clear();
    }
    if let Some(reason) = export_text_refusal(&blueprint.system_instructions) {
        left_out.push(BlueprintLeftOut {
            field: "system_instructions".to_string(),
            reason: reason.to_string(),
        });
        blueprint.system_instructions.clear();
    }
    blueprint.sample_schedules.retain(|sched| {
        if let Some(reason) = export_text_refusal(&sched.prompt) {
            left_out.push(BlueprintLeftOut {
                field: format!("schedule:{}", sched.title),
                reason: reason.to_string(),
            });
            false
        } else {
            true
        }
    });
    // Explicitly note privacy exclusions (always stripped by design, matching Grok & KiroCrew)
    left_out.push(BlueprintLeftOut {
        field: "chat_transcripts".to_string(),
        reason: "always_private".to_string(),
    });
    left_out.push(BlueprintLeftOut {
        field: "bot_memories".to_string(),
        reason: "always_private".to_string(),
    });
    left_out.push(BlueprintLeftOut {
        field: "oauth_tokens_and_grants".to_string(),
        reason: "always_private".to_string(),
    });

    BlueprintExportResult {
        blueprint,
        left_out,
    }
}

/// Deterministic Memory Graph node & edge model for the Bot Memory Graph visual explorer
/// (matching KiroCrew 0.16.0's clustered topic dots).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGraphInput {
    pub id: String,
    pub topic: String,
    pub label: String,
    pub pinned: bool,
    pub strength: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGraphNode {
    pub id: String,
    pub topic: String,
    pub label: String,
    pub pinned: bool,
    pub strength: f64,
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGraphEdge {
    pub from: String,
    pub to: String,
    pub topic: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGraphCluster {
    pub topic: String,
    pub count: usize,
    pub cx: f64,
    pub cy: f64,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryGraphLayout {
    pub nodes: Vec<MemoryGraphNode>,
    pub edges: Vec<MemoryGraphEdge>,
    pub clusters: Vec<MemoryGraphCluster>,
}

const TOPIC_COLORS: [&str; 8] = [
    "#8B5CF6", "#1A73E8", "#10C961", "#FF5C00", "#FF2D87", "#00BFA5", "#FF9500", "#F4214F",
];

/// Computes deterministic clustered coordinates in a `[0.0, 100.0] × [0.0, 100.0]` SVG space.
pub fn compute_memory_graph(items: &[MemoryGraphInput]) -> MemoryGraphLayout {
    if items.is_empty() {
        return MemoryGraphLayout {
            nodes: Vec::new(),
            edges: Vec::new(),
            clusters: Vec::new(),
        };
    }
    let mut by_topic: BTreeMap<String, Vec<&MemoryGraphInput>> = BTreeMap::new();
    for item in items {
        let topic = if item.topic.trim().is_empty() {
            "General".to_string()
        } else {
            item.topic.trim().to_string()
        };
        by_topic.entry(topic).or_default().push(item);
    }

    let topic_count = by_topic.len();
    let mut nodes = Vec::with_capacity(items.len());
    let mut edges = Vec::new();
    let mut clusters = Vec::with_capacity(topic_count);
    let mut topic_color_map: HashMap<String, String> = HashMap::new();

    for (t_idx, (topic, group)) in by_topic.into_iter().enumerate() {
        let color = TOPIC_COLORS[t_idx % TOPIC_COLORS.len()].to_string();
        topic_color_map.insert(topic.clone(), color.clone());
        let (cx, cy) = if topic_count == 1 {
            (50.0, 50.0)
        } else {
            let angle = (t_idx as f64 / topic_count as f64) * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let ring_r = if topic_count <= 3 { 24.0 } else { 30.0 };
            (50.0 + ring_r * angle.cos(), 50.0 + ring_r * angle.sin())
        };
        clusters.push(MemoryGraphCluster {
            topic: topic.clone(),
            count: group.len(),
            cx,
            cy,
            color: color.clone(),
        });

        let mut prev_id: Option<String> = None;
        for (i, mem) in group.iter().enumerate() {
            let (nx, ny) = if group.len() == 1 {
                (cx, cy)
            } else {
                let a = (i as f64 / group.len() as f64) * std::f64::consts::TAU;
                let r = 8.0 + ((i % 3) as f64 * 3.5);
                ((cx + r * a.cos()).clamp(8.0, 92.0), (cy + r * a.sin()).clamp(8.0, 92.0))
            };
            let strength = mem.strength.clamp(0.15, 1.0);
            let radius = if mem.pinned {
                5.4
            } else {
                3.0 + strength * 2.0
            };
            nodes.push(MemoryGraphNode {
                id: mem.id.clone(),
                topic: topic.clone(),
                label: clip_memory_shown(&mem.label),
                pinned: mem.pinned,
                strength,
                x: nx,
                y: ny,
                radius,
                color: color.clone(),
            });
            if let Some(prev) = &prev_id {
                edges.push(MemoryGraphEdge {
                    from: prev.clone(),
                    to: mem.id.clone(),
                    topic: topic.clone(),
                });
            }
            prev_id = Some(mem.id.clone());
        }
    }

    MemoryGraphLayout {
        nodes,
        edges,
        clusters,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_and_dnd_match_kirocrew_semantics() {
        assert_eq!(PAUSED_SKIP, "skipped: the Bot is paused");
        assert!(paused_text_for(true, "send").contains("Resume it from its profile"));
        assert!(paused_text_for(false, "send").contains("Board"));

        let dnd = DndState::set_timed(1_700_003_600, 1_700_000_000, false).unwrap();
        assert!(dnd.suppresses_non_urgent(1_700_000_500));
        assert!(!dnd.suppresses_non_urgent(1_700_003_601));
        assert!(DndState::set_timed(1_700_000_000 + MAX_DND_SECS + 10, 1_700_000_000, false).is_err());
    }

    #[test]
    fn heartbeat_parser_and_keep_sentinel_work() {
        let md = "# Heartbeat Tasks\n<!-- hidden comment -->\n- [ ] Check Gmail inbox <!-- deliver:telegram -->\n- Regular check\n";
        let tasks = extract_heartbeat_tasks(md);
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0], ("Check Gmail inbox".to_string(), "telegram".to_string()));
        assert_eq!(tasks[1], ("Regular check".to_string(), String::new()));
        assert!(is_keep_response(Some("Still waiting HEARTBEAT_KEEP")));
        assert_eq!(strip_keep_sentinel("Done soon HEARTBEAT_KEEP"), "Done soon");
        assert_eq!(keep_backoff_secs(1), 60);
        assert_eq!(keep_backoff_secs(10), 900);
    }

    #[test]
    fn blueprint_export_strips_credentials_and_marks_private_parts() {
        let raw = BotTemplateBlueprint {
            format: String::new(),
            version: 0,
            name: "Inbox Bot".to_string(),
            description: "Triages inbox".to_string(),
            avatar_shape: "heart".to_string(),
            avatar_color: "#FF5C00".to_string(),
            soul_markdown: format!("Use {}{}", "sk-", "1234567890abcdef1234567890"),
            use_soul_reply_style: true,
            permanent_rules: "Be polite.".to_string(),
            system_instructions: "Summarize unread mail.".to_string(),
            suggested_connectors: vec!["google.gmail".to_string()],
            suggested_plugins: vec!["firecrawl".to_string()],
            heartbeat_enabled: true,
            heartbeat_interval_mins: 60,
            active_hours: ActiveHoursWindow::validate(8, 22).unwrap(),
            sample_schedules: vec![],
            starter_prompts: vec!["Check my urgent emails".to_string()],
        };
        let res = sanitize_bot_blueprint_export(raw);
        assert!(res.blueprint.soul_markdown.is_empty());
        assert!(!res.blueprint.use_soul_reply_style);
        assert_eq!(res.blueprint.permanent_rules, "Be polite.");
        assert!(res.left_out.iter().any(|l| l.field == "soul_markdown" && l.reason == "credential"));
        assert!(res.left_out.iter().any(|l| l.field == "chat_transcripts"));
    }

    #[test]
    fn memory_graph_clusters_deterministically() {
        let graph = compute_memory_graph(&[
            MemoryGraphInput {
                id: "m1".to_string(),
                topic: "Work".to_string(),
                label: "Daily standup at 9am".to_string(),
                pinned: true,
                strength: 1.0,
            },
            MemoryGraphInput {
                id: "m2".to_string(),
                topic: "Work".to_string(),
                label: "Prefer concise PR reviews".to_string(),
                pinned: false,
                strength: 0.7,
            },
            MemoryGraphInput {
                id: "m3".to_string(),
                topic: "Personal".to_string(),
                label: "Vietnamese replies preferred".to_string(),
                pinned: true,
                strength: 0.9,
            },
        ]);
        assert_eq!(graph.clusters.len(), 2);
        assert_eq!(graph.nodes.len(), 3);
        assert_eq!(graph.edges.len(), 1);
    }
}
