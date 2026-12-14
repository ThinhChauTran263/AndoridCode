//! Pure-Rust port of KiroCrew's change-card catalog, sub-kind validators, preview/undo
//! planners, manual-change describers, and stale-revision comparators.
//!
//! Covers all 28 registered change-card kinds:
//! `setting.change`, `schedule.create`, `schedule.update`, `crewmate.create`,
//! `crewmate.update`, `crewmate.capabilities`, `crewmate.goal`, `crewmate.key_results`,
//! `crewmate.check_ins`, `crewmate.dashboard_page`, `crewmate.memory`, `memory.send`,
//! `template.update`, `template.mcp_server`, `mcp.install`, `mcp.add_custom`,
//! `mcp.toggle`, `mcp.server`, `hook.create`, `mcp.project_server`,
//! `connection.connect`, `secret.save`, `trust.app`, `denied_command`,
//! `folder.steering`, `workflow.save`, `workflow.update`, and `crewmate.import`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::OnceLock;

use chrono::NaiveDateTime;
use fancy_regex::Regex as FancyRegex;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

// ── Public constants ──

pub const KIND_SETTING_CHANGE: &str = "setting.change";
pub const KIND_SCHEDULE_CREATE: &str = "schedule.create";
pub const KIND_SCHEDULE_UPDATE: &str = "schedule.update";
pub const KIND_CREWMATE_CREATE: &str = "crewmate.create";
pub const KIND_CREWMATE_UPDATE: &str = "crewmate.update";
pub const KIND_CREWMATE_CAPABILITIES: &str = "crewmate.capabilities";
pub const KIND_CREWMATE_GOAL: &str = "crewmate.goal";
pub const KIND_CREWMATE_KEY_RESULTS: &str = "crewmate.key_results";
pub const KIND_CREWMATE_CHECK_INS: &str = "crewmate.check_ins";
pub const KIND_CREWMATE_DASHBOARD_PAGE: &str = "crewmate.dashboard_page";
pub const KIND_CREWMATE_MEMORY: &str = "crewmate.memory";
pub const KIND_MEMORY_SEND: &str = "memory.send";
pub const KIND_TEMPLATE_UPDATE: &str = "template.update";
pub const KIND_TEMPLATE_MCP_SERVER: &str = "template.mcp_server";
pub const KIND_MCP_INSTALL: &str = "mcp.install";
pub const KIND_MCP_ADD_CUSTOM: &str = "mcp.add_custom";
pub const KIND_MCP_TOGGLE: &str = "mcp.toggle";
pub const KIND_MCP_SERVER: &str = "mcp.server";
pub const KIND_HOOK_CREATE: &str = "hook.create";
pub const KIND_PROJECT_MCP_SERVER: &str = "mcp.project_server";
pub const KIND_CONNECTION_CONNECT: &str = "connection.connect";
pub const KIND_SECRET_SAVE: &str = "secret.save";
pub const KIND_TRUST_APP: &str = "trust.app";
pub const KIND_DENIED_COMMAND: &str = "denied_command";
pub const KIND_FOLDER_STEERING: &str = "folder.steering";
pub const KIND_WORKFLOW_SAVE: &str = "workflow.save";
pub const KIND_WORKFLOW_UPDATE: &str = "workflow.update";
pub const KIND_CREWMATE_IMPORT: &str = "crewmate.import";

pub const RISK_NORMAL: &str = "normal";
pub const RISK_TIGHTEN: &str = "tighten";
pub const RISK_WIDEN: &str = "widen";
pub const RISK_CODE_EXEC: &str = "code_exec";

pub const OP_APPLY: &str = "apply";
pub const OP_UNDO: &str = "undo";

pub const LIST_OP_ADD: &str = "add";
pub const LIST_OP_REMOVE: &str = "remove";

pub const STORE_KIROCREW: &str = "kirocrew";
pub const STORE_DASHBOARD: &str = "dashboard";

pub const DEFAULT_CREWMATE_TEMPLATE: &str = "kirocrew";
pub const DEFAULT_MODEL: &str = "auto";
pub const MEMBER_APPROVAL_MODES: &[&str] = &["normal", "trust_reads", "trust"];
pub const MEMBER_APPROVAL_MODE_UNSET_EFFECTIVE: &str = "trust";
pub const MAX_PER_CREATOR_MIN: i64 = 10;
pub const MAX_PER_CREATOR_MAX: i64 = 450;

pub const UNDO_NO_IDENTITY_CHECK: &str = "no_identity_check";
pub const HEARTBEAT_HOURS_KEY: &str = "heartbeat_hours";
pub const GOAL_HEARTBEAT_FIELD: &str = "heartbeat_offer";
pub const KR_RECORDS_KEY: &str = "key_results_records";

pub const CREWMATE_CREATE_GOAL_STEP: usize = 1;
pub const CREWMATE_CREATE_SCHEDULE_STEP: usize = 2;
pub const LEGACY_CREWMATE_CREATE_SCHEDULE_STEP: usize = 1;

pub const IMPORT_STEP_CREATE: &str = "create";
pub const IMPORT_STEP_GOAL: &str = "goal";
pub const IMPORT_STEP_RULES: &str = "rules";
pub const IMPORT_STEP_FILES: &str = "files";
pub const IMPORT_STEP_DASHBOARD: &str = "dashboard";
pub const IMPORT_STEP_CRON: &str = "cron";

pub const CHECK_IN_FIELDS: &[&str] = &[
    "daily",
    "weekly",
    "monthly",
    "heartbeat",
    "weekday",
    "month_day",
    "time",
    "interval",
];

pub const WORKFLOW_SOURCE_MAX: usize = 10_000;
pub const WORKFLOW_LINE_MAX: usize = 160;
pub const WORKFLOW_INDENT_MAX: usize = 40;
pub const FOLDER_STEERING_DIR_MAX: usize = 4096;
pub const REASON_MAX_CHARS: usize = 500;

const NAME_MAX: usize = 128;
const TEXT_MAX: usize = 4000;
const CREWMATE_NAME_MAX: usize = 24;
const CREWMATE_GOAL_MAX: usize = 200;
const CREWMATE_DESCRIPTION_MAX: usize = 1000;
const MEMBER_NAME_MAX_CHARS: usize = 500;
const MEMBER_RULES_MAX_CHARS: usize = 4000;
const LONG_TERM_GOAL_MAX: usize = 2000;
const KR_TEXT_MAX: usize = 200;
const KR_VALUE_MAX: usize = 40;
const MAX_MONTH_DAY: i64 = 28;
const HEARTBEAT_INTERVALS: &[i64] = &[30, 60, 120, 240];
const DEFAULT_HEARTBEAT_INTERVAL: i64 = 60;
const CADENCES: &[&str] = &["daily", "weekly", "monthly", "heartbeat"];
const CADENCE_HEARTBEAT: &str = "heartbeat";
const HEARTBEAT_OFFER_ACCEPTED: &str = "accepted";
const HEARTBEAT_OFFER_DECLINED: &str = "declined";

const LIST_ITEM_MAX: usize = 200;
const PATTERN_MAX: usize = 500;
const MAX_CUSTOM_SERVERS: usize = 8;
const MAX_LIST_ITEMS: usize = 300;
const MAX_CAPABILITY_OPS: usize = 100;
const PARAMS_MAX_BYTES: usize = 32 * 1024;
const WORKFLOW_GAP_MIN: usize = 8;
const WORKFLOW_MARKS_MAX: usize = 2;

const TEMPLATE_LIST_FIELDS: &[&str] = &["tools", "allowedTools", "skills"];
const TEMPLATE_SERVER_SOURCES: &[&str] = &["gateway", "registry"];
const CREWMATE_FORMAT_VERSIONS: &[i64] = &[1];
const NOT_IMPORTED_CODES: &[&str] = &[
    "crons",
    "keyResults",
    "avatar",
    "model",
    "dashboardTemplate",
];
const IMPORT_MAX_CRONS: usize = 16;
const IMPORT_MAX_SKILLS: usize = 32;

// Hook card constants
pub const HOOK_EVENT: &str = "PreToolUse";
const HOOK_PARAM_SCOPE_BOT: &str = "scope_bot";
const HOOK_PARAM_SCOPE_FOLDER: &str = "scope_folder";
const HOOK_PARAM_OFFER_BOT: &str = "offer_bot";
const HOOK_PARAM_OFFER_FOLDER: &str = "offer_folder";
const HOOK_SCOPE_OFFER_FIELD: &str = "hook_scope_offer";
const HOOK_COMMAND_FIELD: &str = "hook_command";
const HOOK_MATCHER_FIELD: &str = "hook_matcher";
const HOOK_DOES_FIELD: &str = "hook_does";
const HOOK_EFFECT_FIELD: &str = "hook_effect";
const HOOK_EFFECT_CAN_STOP: &str = "can_stop";
const HOOK_NAME_MAX: usize = 200;
const HOOK_MATCHER_MAX: usize = 500;
const HOOK_COMMAND_MAX: usize = 2000;
const HOOK_DOES_MAX: usize = 200;
const HOOK_REASON_MAX: usize = 500;

// Memory card constants
const MEMORY_ACTION_DELETE: &str = "delete";
const MEMORY_ACTION_EDIT: &str = "edit";
const MEMORY_LESSON: &str = "directive";
const MEMORY_KINDS: &[&str] = &["fact", "episode", "directive"];
const MEMORY_MAX_CHANGES: usize = 20;
const MEMORY_REASON_MAX: usize = 200;
const MEMORY_TEXT_MAX: usize = 2000;
const MEMORY_ID_MAX: usize = 512;
const MEMORY_FIELD_SKIP: &str = "skip";
const MEMORY_ROW_FIELD: &str = "memory_change";
pub const MEMORY_PREVIEW_ROUTE: &str = "/api/memory/bulk/preview";
pub const MEMORY_APPLY_ROUTE: &str = "/api/memory/bulk/apply";

// Memory send constants
const MEMORY_SEND_MAX_ITEMS: usize = 100;
const MEMORY_SEND_ID_MAX: usize = 200;
const MEMORY_SEND_SHOWN_MAX: usize = 240;
const MEMORY_SEND_ACTION: &str = "send";
pub const MEMORY_SEND_START_ROUTE: &str = "/api/memory/copy-jobs/start";
pub const MEMORY_SEND_UNDO_ROUTE: &str = "/api/memory/copy-jobs/undo";
const DEFAULT_MEMORY_STORE: &str = "default";
const MEMORY_STORE_NAME_MAX: usize = 80;

// MCP server card constants
const MCP_ACTION_ADD: &str = "add";
const MCP_ACTION_CHANGE: &str = "change";
const MCP_ACTION_REMOVE: &str = "remove";
const MCP_OPTION_USE_NOW: &str = "use_now";
const MCP_OPTION_SHARE: &str = "share";
pub const MCP_PARAM_USES_CHAT_FOLDER: &str = "uses_chat_folder";
const MCP_PARAM_TARGET: &str = "target";
const MCP_TARGET_CREW: &str = "crew";
const MCP_TARGET_KIRO_CLI: &str = "kiro-cli";
const MCP_TARGET_PROJECT: &str = "project";
const MCP_PARAM_PROJECT_FOLDER: &str = "project_folder";
const MCP_PARAM_PROJECT_FILE: &str = "project_file";
const MCP_PROJECT_FILE_ROUTE: &str = "/api/mcp/project-file";
const MCP_CWD_USES: &str = "uses_cwd";
const MCP_CWD_NOT_USED: &str = "not_used";
const MCP_SHARE_OFFER_FIELD: &str = "share_offer";
pub const REFUSED_NOT_LOCAL: &str = "not_local";
pub const REFUSED_USES_FOLDER: &str = "uses_folder";
pub const REFUSED_NO_CLAIM: &str = "no_claim";
pub const REFUSED_DECLARED_ELSEWHERE: &str = "declared_elsewhere";

const MCP_REDACTED_HEADER_VALUE: &str = "[REDACTED: credential]";
const SETTING_MASK: &str = "[REDACTED]";
const MARKER_KEY: &str = "x-kirocrew";
const INTERNAL_CLIENT_ID_KEY: &str = "clientId";
const INTERNAL_SCOPES_KEY: &str = "scopes";
const KIRO_OAUTH_KEY: &str = "oauth";
const KIRO_SCOPES_KEY: &str = "oauthScopes";
const MCP_SCOPE_UNREADABLE: &str = "unreadable";

// Project MCP server constants
const PROJECT_MCP_MAX_FOLDER_CHARS: usize = 4096;
const PROJECT_MCP_MAX_SERVER_NAME_CHARS: usize = 256;
const PROJECT_MCP_MAX_LAUNCH_CHARS: usize = 16384;

// Template MCP server notes
const TEMPLATE_SERVER_TOOLS_NOTE: &str =
    "nothing is auto-approved; this agent's existing permissions still apply";
const TEMPLATE_SERVER_UNDO_NOTE: &str = "remove it from this card any time";
const TEMPLATE_SERVER_DOES_NOTE: &str =
    "lets the agent ask a helper program to do the tasks below for it, on this machine";
const TEMPLATE_SERVER_RESTART_NOTE: &str =
    "every open chat restarts to pick it up, including chats on other agents";
const TOOLS_SHOWN: usize = 12;

// Dashboard page offer title
const DASHBOARD_PAGE_TITLE: &str = "Want me to build a Dashboard page around your goal?";

const DASHBOARD_KEYED_ENV_MAPS: &[(&str, &str)] = &[
    ("agent.strands_env", "Strands"),
    ("agent.deepseek_env", "DeepSeek Harness"),
];

const EXCLUDED_SETTING_SEGMENTS: &[&str] = &[
    "secret",
    "yolo",
    "credentials",
    "owner",
    "approve",
    "credential",
    "password",
    "key",
    "trust",
    "allowed",
    "client",
    "token",
    "autopilot",
    "who",
];

const CODE_EXEC_SETTINGS: &[&str] = &[
    "agent.acp_backend",
    "agent.kas_bundle",
    "dashboard.remote_editor.host",
    "dashboard.terminal.shell",
    "knowledge.extraction_backend",
    "session.pool_agent",
    "session_environments",
    "session_environments.coder_url",
    "session_environments.sprites_profiles",
    "session_environments.boxd_profiles",
    "agent.strands_env",
    "agent.deepseek_env",
    "agent.strands_provider",
    "agent.strands_model",
    "session_environments.kiro_cloud_profiles",
];

pub const HOOKED_ROUTES: &[(&str, &str)] = &[
    ("PATCH", "/api/config/kirocrew"),
    ("PUT", "/api/dashboard/config"),
    ("POST", "/api/crons"),
    ("PATCH", "/api/crons/{job_id}"),
    ("DELETE", "/api/crons/{job_id}"),
    ("POST", "/api/agents"),
    ("PUT", "/api/agents"),
    ("PUT", "/api/agents/{name}"),
    ("DELETE", "/api/agents/{name}"),
    ("POST", "/api/agents/{name}/capabilities/preview"),
    ("PUT", "/api/agents/{name}/capabilities"),
    ("DELETE", "/api/agents/b64/{name_b64}"),
    ("POST", "/api/agents/b64/{name_b64}/capabilities/preview"),
    ("PUT", "/api/agents/b64/{name_b64}/capabilities"),
    ("PATCH", "/api/agents/detail/{name}"),
    ("POST", "/api/agents/detail/{name}/mcp-additions"),
    ("DELETE", "/api/agents/detail/{name}/mcp-additions/{server}"),
    ("PUT", "/api/members/{slug}/goals/long-term"),
    ("PUT", "/api/members/{slug}/goals/key-results"),
    ("PUT", "/api/members/{slug}/goals/schedules"),
    ("PUT", "/api/members/{slug}/rules"),
    ("POST", "/api/members/{slug}/import-files"),
    ("DELETE", "/api/members/{slug}/import-files"),
    ("POST", "/api/members/{slug}/dashboard/page-offer"),
    ("POST", "/api/members/{slug}/dashboard/template"),
    ("DELETE", "/api/members/{slug}/dashboard/template"),
    ("POST", "/api/mcp/discover/install"),
    ("POST", "/api/mcp/custom"),
    ("POST", "/api/mcp/project-file"),
    ("POST", "/api/mcp/remove"),
    ("POST", "/api/mcp/apply"),
    ("POST", "/api/mcp/toggle"),
    ("POST", "/api/mcp/toggle-tool"),
    ("POST", "/api/mcp/project-servers/approve"),
    ("POST", "/api/connections/mint"),
    ("GET", "/api/connections/mint"),
    ("POST", "/api/connections/disconnect"),
    ("POST", "/api/secrets"),
    ("DELETE", "/api/secrets/{name}"),
    ("POST", "/api/security/trusted-apps/{name}"),
    ("DELETE", "/api/security/trusted-apps/{name}"),
    ("POST", "/api/security/denied-commands/user"),
    ("PATCH", "/api/security/denied-commands/user/{id}"),
    ("DELETE", "/api/security/denied-commands/user/{id}"),
    ("PATCH", "/api/chat/folders/{id}"),
    ("POST", "/api/workflows/definitions"),
    ("PATCH", "/api/workflows/definitions/{workflow_ref}"),
    ("POST", MEMORY_PREVIEW_ROUTE),
    ("POST", MEMORY_APPLY_ROUTE),
    ("POST", "/api/hooks"),
    ("POST", MEMORY_SEND_START_ROUTE),
    ("POST", MEMORY_SEND_UNDO_ROUTE),
];

pub const MEMORY_ROUTES: &[(&str, &str)] = &[
    ("PATCH", "/api/config/kirocrew"),
    ("PUT", "/api/dashboard/config"),
    ("POST", "/api/crons"),
    ("PATCH", "/api/crons/{job_id}"),
    ("DELETE", "/api/crons/{job_id}"),
    ("POST", "/api/agents"),
    ("PUT", "/api/agents"),
    ("PUT", "/api/agents/{name}"),
    ("DELETE", "/api/agents/{name}"),
    ("PUT", "/api/agents/{name}/capabilities"),
    ("PATCH", "/api/agents/detail/{name}"),
    ("PUT", "/api/members/{slug}/goals/long-term"),
    ("PUT", "/api/members/{slug}/goals/key-results"),
    ("PUT", "/api/members/{slug}/goals/schedules"),
    ("POST", "/api/mcp/discover/install"),
    ("POST", "/api/mcp/custom"),
    ("POST", "/api/mcp/project-file"),
    ("POST", "/api/mcp/remove"),
    ("POST", "/api/mcp/apply"),
    ("POST", "/api/mcp/toggle"),
    ("POST", "/api/mcp/toggle-tool"),
    ("POST", "/api/connections/mint"),
    ("POST", "/api/connections/disconnect"),
    ("POST", "/api/secrets"),
    ("DELETE", "/api/secrets/{name}"),
    ("POST", "/api/security/trusted-apps/{name}"),
    ("DELETE", "/api/security/trusted-apps/{name}"),
    ("POST", "/api/security/denied-commands/user"),
    ("PATCH", "/api/security/denied-commands/user/{id}"),
    ("DELETE", "/api/security/denied-commands/user/{id}"),
];

/// Dashboard keys writable via `PUT /api/dashboard/config`.
const DASHBOARD_KEYS: &[&str] = &[
    "verbosity",
    "preferred_language",
    "widget_density",
    "quick_send",
    "merge_queued_messages",
    "link_previews",
    "mcp_app_panel",
    "auto_open_git_panel",
    "session_grid",
    "tail_fork_enabled",
    "fork_inherits_pin",
    "restore_sessions",
    "restore_window_minutes",
    "session_card_source_links",
    "folder_suggestions_enabled",
    "default_memory_mode",
];

/// Dashboard string-list settings: `(stored_key, add_key, remove_key)`.
const DASHBOARD_LIST_ENTRIES: &[(&str, &str, &str)] = &[(
    "model_picker_hidden_models",
    "model_picker_hidden_models_add",
    "model_picker_hidden_models_remove",
)];

/// Custom wording for dashboard string-list settings: `(stored_key, label, add_tpl, remove_tpl)`.
const LIST_SETTING_WORDING: &[(&str, &str, &str, &str)] = &[(
    "model_picker_hidden_models",
    "Hidden models",
    "Hide “{item}” from the model picker",
    "Show “{item}” in the model picker",
)];

// ── Error and Kind definition types ──

/// Validation or preview error carrying a machine-readable `code` and human-readable `message`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardCatalogError {
    pub code: String,
    pub message: String,
}

impl CardCatalogError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for CardCatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for CardCatalogError {}

fn fail(code: &str, message: impl Into<String>) -> CardCatalogError {
    CardCatalogError::new(code, message)
}

/// Metadata definition for one registered change-card kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KindDef {
    pub id: String,
    pub summary: String,
    pub params_schema: Value,
    pub editable: Vec<String>,
}

fn is_app_only_kind(kind: &str) -> bool {
    kind == KIND_CREWMATE_IMPORT
}

fn is_self_only_kind(kind: &str) -> bool {
    matches!(kind, KIND_CREWMATE_DASHBOARD_PAGE | KIND_CREWMATE_MEMORY)
}

fn is_gateway_resolved_kind(kind: &str) -> bool {
    matches!(
        kind,
        KIND_TEMPLATE_MCP_SERVER
            | KIND_MCP_SERVER
            | KIND_MCP_ADD_CUSTOM
            | KIND_PROJECT_MCP_SERVER
            | KIND_HOOK_CREATE
    )
}

fn is_crewmate_creating_kind(kind: &str) -> bool {
    matches!(kind, KIND_CREWMATE_CREATE | KIND_CREWMATE_IMPORT)
}

fn schema_obj(props: Value, required: &[&str]) -> Value {
    let req: Vec<Value> = required
        .iter()
        .map(|s| Value::String((*s).to_owned()))
        .collect();
    let mut m = Map::new();
    m.insert("type".to_owned(), Value::String("object".to_owned()));
    m.insert("properties".to_owned(), props);
    m.insert("required".to_owned(), Value::Array(req));
    m.insert("additionalProperties".to_owned(), Value::Bool(false));
    Value::Object(m)
}

fn cron_props() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(
        "cron_expr".to_owned(),
        json!({"type": "string", "description": "5-field cron, e.g. '0 9 * * 1-5'"}),
    );
    m.insert(
        "timezone".to_owned(),
        json!({"type": "string", "description": "IANA timezone, e.g. 'America/New_York'"}),
    );
    m
}

fn at_field_schema() -> Value {
    json!({
        "type": "string",
        "description": "One-time run: ISO-8601 local date-time, e.g. '2026-10-04T09:00', read in `timezone`. Use instead of cron_expr."
    })
}

fn memory_params_schema() -> Value {
    let change = schema_obj(
        json!({
            "kind": {"type": "string", "enum": ["fact", "episode", "directive"]},
            "id": {"type": "string", "maxLength": MEMORY_ID_MAX},
            "action": {"type": "string", "enum": ["delete", "edit"]},
            "text": {"type": "string", "maxLength": MEMORY_TEXT_MAX},
            "value": {},
            "reason": {"type": "string", "maxLength": MEMORY_REASON_MAX},
        }),
        &["kind", "id", "action", "reason"],
    );
    schema_obj(
        json!({
            "member": {"type": "string"},
            "store": {"type": "string"},
            "changes": {"type": "array", "items": change, "maxItems": MEMORY_MAX_CHANGES},
            "skip": {"type": "array", "items": {"type": "integer"}},
        }),
        &["member", "store", "changes"],
    )
}

fn memory_send_params_schema() -> Value {
    let item = schema_obj(
        json!({
            "kind": {"type": "string", "enum": ["fact", "episode", "directive"]},
            "id": {
                "type": "string",
                "maxLength": MEMORY_SEND_ID_MAX,
                "description": "a fact's or lesson's key, or an experience's id",
            },
            "reason": {"type": "string", "maxLength": MEMORY_REASON_MAX},
        }),
        &["kind", "id"],
    );
    schema_obj(
        json!({
            "to": {"type": "string", "description": "the bot that receives the memories"},
            "items": {"type": "array", "items": item, "maxItems": MEMORY_SEND_MAX_ITEMS},
            "skip": {"type": "array", "items": {"type": "integer"}},
        }),
        &["to", "items"],
    )
}

fn mcp_server_params_schema() -> Value {
    schema_obj(
        json!({
            "action": {"type": "string", "enum": ["add", "change", "remove"]},
            "server": {"type": "string"},
            "entry": {"type": "object"},
            "use_now": {"type": "boolean"},
            "share": {"type": "boolean"},
            "uses_chat_folder": {"type": "boolean"},
            "target": {"type": "string", "enum": ["crew", "kiro-cli", "project"]},
            "project_folder": {"type": "string"},
            "project_file": {"type": "string"},
        }),
        &["action", "server"],
    )
}

fn hook_params_schema() -> Value {
    schema_obj(
        json!({
            "name": {"type": "string", "maxLength": HOOK_NAME_MAX},
            "matcher": {"type": "string", "maxLength": HOOK_MATCHER_MAX},
            "command": {"type": "string", "maxLength": HOOK_COMMAND_MAX},
            "does": {"type": "string", "maxLength": HOOK_DOES_MAX},
            "scope_bot": {"type": "string"},
            "scope_folder": {"type": "string"},
            "offer_bot": {"type": "string"},
            "offer_folder": {"type": "string"},
        }),
        &["name", "does", "command"],
    )
}

fn project_mcp_params_schema() -> Value {
    schema_obj(
        json!({
            "folder": {"type": "string"},
            "file": {"type": "string"},
            "server": {"type": "string"},
            "fingerprint": {"type": "string"},
        }),
        &["folder", "file", "server", "fingerprint"],
    )
}

fn build_all_kinds() -> Vec<KindDef> {
    let str_t = json!({"type": "string"});
    let bool_t = json!({"type": "boolean"});

    let mut sched_create_props = Map::new();
    sched_create_props.insert("name".to_owned(), str_t.clone());
    sched_create_props.insert("message".to_owned(), str_t.clone());
    for (k, v) in cron_props() {
        sched_create_props.insert(k, v);
    }
    sched_create_props.insert("at".to_owned(), at_field_schema());

    let mut sched_upd_fields = Map::new();
    sched_upd_fields.insert("name".to_owned(), str_t.clone());
    sched_upd_fields.insert("message".to_owned(), str_t.clone());
    for (k, v) in cron_props() {
        sched_upd_fields.insert(k, v);
    }

    let check_ins_summary = format!(
        "Turn one Bot's check-ins on or off and set when they run: daily \
         (the Daily Goal Reminder), weekly (the Weekly report, on `weekday`, \
         0 = Sunday) and monthly (the Monthly review, on `month_day`, 1-28), \
         all at `time` (HH:MM, 24-hour), and heartbeat (a wake every `interval` \
         minutes, {}, read as {}, in which the Bot moves its \
         work forward on its own; each run uses credits). Give only the fields \
         that change.",
        interval_minutes_text(),
        interval_choices(),
    );

    let kd = |id: &str, summary: String, params_schema: Value, editable: &[&str]| KindDef {
        id: id.to_owned(),
        summary,
        params_schema,
        editable: editable.iter().map(|s| (*s).to_owned()).collect(),
    };

    vec![
        kd(
            KIND_SETTING_CHANGE,
            "Change one setting. Pass `setting_id` from find_setting (preferred) \
             or a raw config `path`, and the new `value`. For a setting find_setting \
             reports as value_type 'string_list', pass `op` ('add' or 'remove') and \
             one `item` instead of `value`."
                .to_owned(),
            schema_obj(
                json!({
                    "setting_id": str_t,
                    "path": str_t,
                    "value": {},
                    "op": {"type": "string", "enum": [LIST_OP_ADD, LIST_OP_REMOVE]},
                    "item": str_t,
                }),
                &[],
            ),
            &["value"],
        ),
        kd(
            KIND_SCHEDULE_CREATE,
            "Create a scheduled job that sends `message` to an agent. Give exactly \
             one of `cron_expr` (recurring) or `at` (runs ONCE, e.g. 'remind me \
             tomorrow at 9am'), plus the `timezone` either is read in."
                .to_owned(),
            schema_obj(Value::Object(sched_create_props), &["name", "message"]),
            &["name", "message", "cron_expr", "at", "timezone"],
        ),
        kd(
            KIND_SCHEDULE_UPDATE,
            "Change an existing schedule's name, message, cron or timezone.".to_owned(),
            schema_obj(
                json!({
                    "id": str_t,
                    "fields": schema_obj(Value::Object(sched_upd_fields), &[]),
                }),
                &["id", "fields"],
            ),
            &["fields"],
        ),
        kd(
            KIND_CREWMATE_CREATE,
            "Create a Bot that owns a goal, optionally on a daily/cron schedule and \
             pinned to a `model` (an id from the model list; omitted or 'auto' inherits)."
                .to_owned(),
            schema_obj(
                json!({
                    "name": {"type": "string", "maxLength": CREWMATE_NAME_MAX},
                    "goal": {"type": "string", "maxLength": CREWMATE_GOAL_MAX},
                    "schedule": schema_obj(Value::Object(cron_props()), &["cron_expr"]),
                    "model": {"type": "string", "maxLength": 64},
                }),
                &["name", "goal"],
            ),
            &["name", "goal", "schedule"],
        ),
        kd(
            KIND_CREWMATE_UPDATE,
            "Change one Bot's description, display name, model, effort or the \
             approval mode of its own chat (normal, trust_reads, trust), or let it \
             request tools for its worker itself (dynamic_capabilities)."
                .to_owned(),
            schema_obj(
                json!({
                    "name": str_t,
                    "fields": schema_obj(
                        json!({
                            "description": str_t,
                            "display_name": str_t,
                            "model": str_t,
                            "reasoning_effort": str_t,
                            "approval_mode": str_t,
                            "dynamic_capabilities": bool_t,
                        }),
                        &[],
                    ),
                }),
                &["name", "fields"],
            ),
            &["fields"],
        ),
        kd(
            KIND_CREWMATE_CAPABILITIES,
            "Change one Bot's tools / MCP servers / skills / autoApprove. `draft` is \
             {operations:[{section,id,action:set|remove|inherit,value?}], enroll?}."
                .to_owned(),
            schema_obj(
                json!({
                    "member": str_t,
                    "draft": schema_obj(
                        json!({"operations": {"type": "array"}, "enroll": bool_t}),
                        &["operations"],
                    ),
                }),
                &["member", "draft"],
            ),
            &["draft"],
        ),
        kd(
            KIND_CREWMATE_GOAL,
            "Add one goal for a Bot, or replace one of its goals: what it works \
             toward. Without `goal_id` the text is added as a new goal; with the id of \
             one of its goals (goal_read lists them) \
             it replaces that goal's text. Goals are stored in its goal record, never \
             in its rules. While its Heartbeat is off and was never declined, the card \
             carries a Heartbeat checkbox, `heartbeat` (default true): true turns the \
             Heartbeat on at its interval with the goal, false sets only the goal and \
             no later goal card offers it again."
                .to_owned(),
            schema_obj(
                json!({
                    "member": str_t,
                    "long_term": {"type": "string", "maxLength": LONG_TERM_GOAL_MAX},
                    "goal_id": {"type": "string", "maxLength": 9},
                    "heartbeat": bool_t,
                }),
                &["member", "long_term"],
            ),
            &["long_term", "heartbeat"],
        ),
        kd(
            KIND_CREWMATE_KEY_RESULTS,
            "Set one Bot's key results: readings that show how far it \
             is from its goals, replacing the current set. `items` is \
             [{text, target, goal_ids?}], target a number or a word such as 'yes', \
             goal_ids the ids of the goals that key result serves."
                .to_owned(),
            schema_obj(
                json!({
                    "member": str_t,
                    "items": {
                        "type": "array",
                        "items": schema_obj(
                            json!({
                                "text": {"type": "string", "maxLength": KR_TEXT_MAX},
                                "target": {"type": "string", "maxLength": KR_VALUE_MAX},
                                "goal_ids": {"type": "array", "items": str_t},
                            }),
                            &["text", "target"],
                        ),
                    },
                }),
                &["member", "items"],
            ),
            &["items"],
        ),
        kd(
            KIND_CREWMATE_CHECK_INS,
            check_ins_summary,
            schema_obj(
                json!({
                    "member": str_t,
                    "daily": bool_t,
                    "weekly": bool_t,
                    "monthly": bool_t,
                    "heartbeat": bool_t,
                    "weekday": {"type": "integer", "minimum": 0, "maximum": 6},
                    "month_day": {"type": "integer", "minimum": 1, "maximum": MAX_MONTH_DAY},
                    "time": {"type": "string", "maxLength": 5},
                    "interval": {"type": "integer", "enum": HEARTBEAT_INTERVALS},
                }),
                &["member"],
            ),
            CHECK_IN_FIELDS,
        ),
        kd(
            KIND_CREWMATE_DASHBOARD_PAGE,
            "One Bot offers, once, to write its own Dashboard page around its goal \
             (the Bot's own offer_dashboard_page)."
                .to_owned(),
            schema_obj(json!({"member": str_t}), &["member"]),
            &[],
        ),
        kd(
            KIND_TEMPLATE_UPDATE,
            "Change an agent template's tools, allowedTools, skills or model. Affects \
             every member built from it. A list field is replaced whole; to empty one, \
             name it in `clear` (e.g. clear: ['allowedTools']) rather than passing [], \
             which some clients drop before it reaches the server."
                .to_owned(),
            schema_obj(
                json!({
                    "template": str_t,
                    "fields": schema_obj(
                        json!({
                            "tools": {"type": "array", "items": str_t},
                            "allowedTools": {"type": "array", "items": str_t},
                            "skills": {"type": "array", "items": str_t},
                            "model": str_t,
                        }),
                        &[],
                    ),
                    "clear": {
                        "type": "array",
                        "items": {"type": "string", "enum": TEMPLATE_LIST_FIELDS},
                    },
                }),
                &["template"],
            ),
            &["fields"],
        ),
        kd(
            KIND_MCP_INSTALL,
            "Install an MCP server from a discovery provider (runs third-party code).".to_owned(),
            schema_obj(json!({"provider": str_t, "id": str_t}), &["provider", "id"]),
            &[],
        ),
        kd(
            KIND_MCP_ADD_CUSTOM,
            "Add custom MCP server(s): {servers:{name:{command,args?,env?}|{url}}, enable}."
                .to_owned(),
            schema_obj(
                json!({"servers": {"type": "object"}, "enable": bool_t}),
                &["servers"],
            ),
            &["enable"],
        ),
        kd(
            KIND_MCP_TOGGLE,
            "Enable/disable an MCP server ({name, enabled}) or one tool ({server, tool, enabled})."
                .to_owned(),
            schema_obj(
                json!({"name": str_t, "server": str_t, "tool": str_t, "enabled": bool_t}),
                &["enabled"],
            ),
            &["enabled"],
        ),
        kd(
            KIND_CREWMATE_MEMORY,
            "Delete or edit some of one Bot's own facts, experiences and lessons. Raised \
             only by that Bot's propose_memory_changes."
                .to_owned(),
            memory_params_schema(),
            &[MEMORY_FIELD_SKIP],
        ),
        kd(
            KIND_MEMORY_SEND,
            "Send some of this chat's memories (facts and lessons by key, experiences by \
             id) to another bot's memory; the user unticks rows and presses Send. On \
             card_too_large, send the set on several cards."
                .to_owned(),
            memory_send_params_schema(),
            &[MEMORY_FIELD_SKIP],
        ),
        kd(
            KIND_MCP_SERVER,
            "Add, change or remove one MCP server on the MCP page. Raised only by \
             request_server."
                .to_owned(),
            mcp_server_params_schema(),
            &[MCP_OPTION_USE_NOW, MCP_OPTION_SHARE],
        ),
        kd(
            KIND_HOOK_CREATE,
            "Create one PreToolUse hook. Raised only by propose_hook.".to_owned(),
            hook_params_schema(),
            &[HOOK_PARAM_SCOPE_BOT, HOOK_PARAM_SCOPE_FOLDER],
        ),
        kd(
            KIND_PROJECT_MCP_SERVER,
            "Start one server a folder's own MCP file names. Raised by the chat only.".to_owned(),
            project_mcp_params_schema(),
            &[],
        ),
        kd(
            KIND_TEMPLATE_MCP_SERVER,
            "Add one MCP server to an agent template, for every session on it. Raised \
             only by request_server; the gateway resolves the server entry."
                .to_owned(),
            schema_obj(
                json!({
                    "template": str_t,
                    "server": str_t,
                    "entry": {"type": "object"},
                    "origin": {"type": "object"},
                    "mount_only": bool_t,
                }),
                &["template", "server", "entry", "origin"],
            ),
            &[],
        ),
        kd(
            KIND_CONNECTION_CONNECT,
            "Connect an account (OAuth) from the Connections registry by slug.".to_owned(),
            schema_obj(json!({"slug": str_t}), &["slug"]),
            &[],
        ),
        kd(
            KIND_SECRET_SAVE,
            "Ask the user to store a secret under `name`. The user types the value into the \
             card; you never see or send it."
                .to_owned(),
            schema_obj(json!({"name": str_t}), &["name"]),
            &[],
        ),
        kd(
            KIND_TRUST_APP,
            "Allow a third-party app's code to run (widens permissions).".to_owned(),
            schema_obj(json!({"name": str_t, "repository": str_t}), &["name"]),
            &[],
        ),
        kd(
            KIND_DENIED_COMMAND,
            "Add a user denied-command rule ({action:'add', pattern, note?}) or toggle one \
             ({action:'toggle', id, enabled})."
                .to_owned(),
            schema_obj(
                json!({
                    "action": {"type": "string", "enum": ["add", "toggle"]},
                    "pattern": str_t,
                    "note": str_t,
                    "id": str_t,
                    "enabled": bool_t,
                }),
                &["action"],
            ),
            &["note", "enabled"],
        ),
        kd(
            KIND_FOLDER_STEERING,
            "Replace a sidebar folder's additional steering directories (Folder settings \
             -> Additional steering). `folder` is a folder id from chat_folder_tree; \
             `steering_dirs` is the COMPLETE new list of absolute directory paths. To \
             empty it, pass `clear: true` with no steering_dirs ([] means the same, but \
             some clients drop it before it reaches the server)."
                .to_owned(),
            schema_obj(
                json!({
                    "folder": str_t,
                    "steering_dirs": {"type": "array", "items": str_t},
                    "clear": bool_t,
                }),
                &["folder"],
            ),
            &["steering_dirs"],
        ),
        kd(
            KIND_WORKFLOW_SAVE,
            "Save a Python workflow script to the workflow library (Customize -> \
             Workflows), so it runs as `/workflow <slug>`. `source` is the whole \
             script, validated before the card is shown; `name` is required, \
             `description` and `slug` (lowercase words joined by '-', not already \
             used) are optional. Nothing is saved until the user presses the card's \
             button."
                .to_owned(),
            schema_obj(
                json!({
                    "source": {"type": "string", "maxLength": WORKFLOW_SOURCE_MAX},
                    "name": str_t,
                    "description": str_t,
                    "slug": str_t,
                }),
                &["source", "name"],
            ),
            &[],
        ),
        kd(
            KIND_WORKFLOW_UPDATE,
            "Save a new revision of a saved Python workflow. `workflow` is its id or \
             slug from workflow_library_list; `source` is the whole new script. \
             `name` and `description` are optional. The card shows the change to the \
             script; earlier revisions stay in the library."
                .to_owned(),
            schema_obj(
                json!({
                    "workflow": str_t,
                    "source": {"type": "string", "maxLength": WORKFLOW_SOURCE_MAX},
                    "name": str_t,
                    "description": str_t,
                }),
                &["workflow", "source"],
            ),
            &[],
        ),
        kd(
            KIND_CREWMATE_IMPORT,
            "Import one Bot from a .kirobot file (owner only).".to_owned(),
            schema_obj(
                json!({
                    "name": {"type": "string", "maxLength": CREWMATE_NAME_MAX},
                    "description": str_t,
                    "goal": str_t,
                    "sender": str_t,
                    "format_version": {"type": "integer"},
                    "rules": str_t,
                    "crons": {"type": "array", "items": {"type": "object"}},
                    "skills": {"type": "array", "items": {"type": "object"}},
                    "avatar_traits": {"type": "object"},
                    "model_hint": str_t,
                    "reasoning_effort_hint": str_t,
                    "dashboard_template": str_t,
                    "bundle_sha256": str_t,
                    "not_imported": {"type": "array", "items": str_t},
                    "carried": {"type": "object"},
                }),
                &["name", "format_version"],
            ),
            &["name"],
        ),
    ]
}

fn all_kinds() -> &'static [KindDef] {
    static KINDS: OnceLock<Vec<KindDef>> = OnceLock::new();
    KINDS.get_or_init(build_all_kinds)
}

fn get_kind(kind: &str) -> Option<&'static KindDef> {
    all_kinds().iter().find(|k| k.id == kind)
}

/// Public change-card catalog (app-only, self-only, and gateway-resolved kinds omitted).
pub fn list_kinds() -> Vec<Value> {
    all_kinds()
        .iter()
        .filter(|k| {
            !is_app_only_kind(&k.id)
                && !is_self_only_kind(&k.id)
                && !is_gateway_resolved_kind(&k.id)
        })
        .map(|k| {
            let mut m = Map::new();
            m.insert("id".to_owned(), Value::String(k.id.clone()));
            m.insert("summary".to_owned(), Value::String(k.summary.clone()));
            m.insert("params_schema".to_owned(), k.params_schema.clone());
            m.insert(
                "editable".to_owned(),
                Value::Array(
                    k.editable
                        .iter()
                        .map(|e| Value::String(e.clone()))
                        .collect(),
                ),
            );
            Value::Object(m)
        })
        .collect()
}

// ── Core Python-compatible helpers ──

fn py_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i != 0
            } else if let Some(u) = n.as_u64() {
                u != 0
            } else if let Some(f) = n.as_f64() {
                f != 0.0
            } else {
                false
            }
        }
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

fn py_num_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Number(n) => n.as_f64(),
        _ => None,
    }
}

fn py_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Bool(_) | Value::Number(_), Value::Bool(_) | Value::Number(_)) => {
            if let (Value::Number(x), Value::Number(y)) = (a, b) {
                if let (Some(xi), Some(yi)) = (x.as_i64(), y.as_i64()) {
                    return xi == yi;
                }
                if let (Some(xu), Some(yu)) = (x.as_u64(), y.as_u64()) {
                    return xu == yu;
                }
            }
            match (py_num_f64(a), py_num_f64(b)) {
                (Some(x), Some(y)) => x == y,
                _ => false,
            }
        }
        (Value::Array(xs), Value::Array(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| py_eq(x, y))
        }
        (Value::Object(xm), Value::Object(ym)) => {
            xm.len() == ym.len()
                && xm
                    .iter()
                    .all(|(k, xv)| ym.get(k).is_some_and(|yv| py_eq(xv, yv)))
        }
        _ => false,
    }
}

/// Exact Python `int` check (rejects booleans and floats).
fn as_strict_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) if !n.is_f64() => n.as_i64(),
        _ => None,
    }
}

fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".to_owned(),
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                py_float_str(f)
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        Value::Array(arr) => {
            let parts: Vec<String> = arr.iter().map(py_repr).collect();
            format!("[{}]", parts.join(", "))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(k, val)| format!("{}: {}", py_repr_str(k), py_repr(val)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

fn py_float_str(f: f64) -> String {
    if f.is_nan() {
        return "nan".to_owned();
    }
    if f.is_infinite() {
        return if f.is_sign_positive() {
            "inf".to_owned()
        } else {
            "-inf".to_owned()
        };
    }
    serde_json::to_string(&Value::from(f)).unwrap_or_else(|_| f.to_string())
}

fn py_repr_str(s: &str) -> String {
    let use_double = s.contains('\'') && !s.contains('"');
    let q = if use_double { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(q);
            }
            c if (c as u32) < 0x20 || c == '\x7f' => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

fn py_repr(v: &Value) -> String {
    match v {
        Value::String(s) => py_repr_str(s),
        _ => py_str(v),
    }
}

fn py_isspace(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\x1c'..='\x1f')
}

fn py_strip(s: &str) -> &str {
    s.trim_matches(py_isspace)
}

fn py_split_whitespace(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start: Option<usize> = None;
    for (i, ch) in s.char_indices() {
        if py_isspace(ch) {
            if let Some(st) = start.take() {
                parts.push(&s[st..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(st) = start {
        parts.push(&s[st..]);
    }
    parts
}

fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut start = 0;
    while i < bytes.len() {
        let Some(ch) = s[i..].chars().next() else {
            break;
        };
        let len = ch.len_utf8();
        if ch == '\r' {
            out.push(&s[start..i]);
            i += len;
            if i < bytes.len() && bytes[i] == b'\n' {
                i += 1;
            }
            start = i;
        } else if matches!(
            ch,
            '\n' | '\x0b'
                | '\x0c'
                | '\x1c'
                | '\x1d'
                | '\x1e'
                | '\u{0085}'
                | '\u{2028}'
                | '\u{2029}'
        ) {
            out.push(&s[start..i]);
            i += len;
            start = i;
        } else {
            i += len;
        }
    }
    if start < bytes.len() {
        out.push(&s[start..]);
    }
    out
}

fn py_json_escape_str(s: &str, ensure_ascii: bool, out: &mut String) {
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
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c if ensure_ascii && (c as u32) >= 0x80 => {
                let cp = c as u32;
                if cp <= 0xFFFF {
                    out.push_str(&format!("\\u{:04x}", cp));
                } else {
                    let v = cp - 0x10000;
                    let hi = 0xD800 + (v >> 10);
                    let lo = 0xDC00 + (v & 0x3FF);
                    out.push_str(&format!("\\u{:04x}\\u{:04x}", hi, lo));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn py_json_write(v: &Value, sort_keys: bool, ensure_ascii: bool, compact: bool, out: &mut String) {
    let item_sep = if compact { "," } else { ", " };
    let kv_sep = if compact { ":" } else { ": " };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else if let Some(f) = n.as_f64() {
                out.push_str(&py_float_str(f));
            } else {
                out.push_str(&n.to_string());
            }
        }
        Value::String(s) => py_json_escape_str(s, ensure_ascii, out),
        Value::Array(arr) => {
            out.push('[');
            for (idx, item) in arr.iter().enumerate() {
                if idx > 0 {
                    out.push_str(item_sep);
                }
                py_json_write(item, sort_keys, ensure_ascii, compact, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            out.push('{');
            if sort_keys {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort();
                for (idx, k) in keys.into_iter().enumerate() {
                    if idx > 0 {
                        out.push_str(item_sep);
                    }
                    py_json_escape_str(k, ensure_ascii, out);
                    out.push_str(kv_sep);
                    if let Some(val) = map.get(k) {
                        py_json_write(val, sort_keys, ensure_ascii, compact, out);
                    }
                }
            } else {
                for (idx, (k, val)) in map.iter().enumerate() {
                    if idx > 0 {
                        out.push_str(item_sep);
                    }
                    py_json_escape_str(k, ensure_ascii, out);
                    out.push_str(kv_sep);
                    py_json_write(val, sort_keys, ensure_ascii, compact, out);
                }
            }
            out.push('}');
        }
    }
}

fn py_json_dumps(v: &Value, sort_keys: bool, ensure_ascii: bool, compact: bool) -> String {
    let mut out = String::new();
    py_json_write(v, sort_keys, ensure_ascii, compact, &mut out);
    out
}

/// Canonical JSON serialization used for state/snapshot equality comparisons.
pub fn canonical_json(value: &Value) -> String {
    py_json_dumps(value, true, false, true)
}

fn json_digest_ascii(value: &Value) -> String {
    let text = py_json_dumps(value, true, true, true);
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hex::encode(hasher.finalize())
}

fn take_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn short_val(value: &Value, limit: usize) -> String {
    let raw = match value {
        Value::String(s) => s.clone(),
        other => py_json_dumps(other, false, false, false),
    };
    let collapsed = py_split_whitespace(&raw).join(" ");
    if collapsed.chars().count() <= limit {
        collapsed
    } else {
        let mut s: String = collapsed.chars().take(limit.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn plain_val(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => py_json_dumps(other, false, false, false),
    }
}

/// Display redaction hook (matches default `security.redact` for common Bearer tokens while
/// keeping non-secret strings untouched).
fn display_text(text: &str) -> String {
    redact_display_text(text)
}

fn scrub_goal_text(text: &str) -> String {
    redact_display_text(text)
}

fn redact_display_text(text: &str) -> String {
    static BEARER_RE: OnceLock<Option<Regex>> = OnceLock::new();
    match BEARER_RE
        .get_or_init(|| {
            Regex::new(r"(?i)(Authorization\s*:\s*Bearer\s+)([^\s,;\x22'\r\n]{4,})").ok()
        })
        .as_ref()
    {
        Some(re) => re
            .replace_all(text, "${1}[REDACTED: credential]")
            .into_owned(),
        None => text.to_owned(),
    }
}

// ── URL quoting & proxy-safe agent path encoding ──

fn url_quote_unreserved(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn url_quote_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b == b' ' {
            out.push('+');
        } else if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn url_encode_one(k: &str, v: &str) -> String {
    format!("{}={}", url_quote_plus(k), url_quote_plus(v))
}

const B64URL_ALPHA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Unpadded canonical base64url encoding of UTF-8 bytes of `name`.
pub fn encode_agent_name(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = String::with_capacity((bytes.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out.push(B64URL_ALPHA[((n >> 18) & 63) as usize] as char);
        out.push(B64URL_ALPHA[((n >> 12) & 63) as usize] as char);
        out.push(B64URL_ALPHA[((n >> 6) & 63) as usize] as char);
        out.push(B64URL_ALPHA[(n & 63) as usize] as char);
        i += 3;
    }
    let rem = bytes.len() - i;
    if rem == 1 {
        let n = (bytes[i] as u32) << 16;
        out.push(B64URL_ALPHA[((n >> 18) & 63) as usize] as char);
        out.push(B64URL_ALPHA[((n >> 12) & 63) as usize] as char);
    } else if rem == 2 {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
        out.push(B64URL_ALPHA[((n >> 18) & 63) as usize] as char);
        out.push(B64URL_ALPHA[((n >> 12) & 63) as usize] as char);
        out.push(B64URL_ALPHA[((n >> 6) & 63) as usize] as char);
    }
    out
}

fn b64url_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

/// Decode a canonical unpadded base64url crew name segment, or `None` if non-canonical/invalid.
pub fn decode_agent_name(segment: &str) -> Option<String> {
    if segment.is_empty() || segment.len() % 4 == 1 {
        return None;
    }
    let bytes = segment.as_bytes();
    let mut vals = Vec::with_capacity(bytes.len());
    for &b in bytes {
        vals.push(b64url_val(b)?);
    }
    let mut decoded = Vec::with_capacity((vals.len() * 3) / 4);
    let mut i = 0;
    while i + 4 <= vals.len() {
        let n = (vals[i] << 18) | (vals[i + 1] << 12) | (vals[i + 2] << 6) | vals[i + 3];
        decoded.push(((n >> 16) & 0xFF) as u8);
        decoded.push(((n >> 8) & 0xFF) as u8);
        decoded.push((n & 0xFF) as u8);
        i += 4;
    }
    let rem = vals.len() - i;
    if rem == 2 {
        let n = (vals[i] << 18) | (vals[i + 1] << 12);
        decoded.push(((n >> 16) & 0xFF) as u8);
    } else if rem == 3 {
        let n = (vals[i] << 18) | (vals[i + 1] << 12) | (vals[i + 2] << 6);
        decoded.push(((n >> 16) & 0xFF) as u8);
        decoded.push(((n >> 8) & 0xFF) as u8);
    }
    let name = String::from_utf8(decoded).ok()?;
    if name.is_empty() || encode_agent_name(&name) != segment {
        return None;
    }
    Some(name)
}

pub fn needs_proxy_safe_path(name: &str) -> bool {
    url_quote_unreserved(name) != name
}

/// `/api/agents/<name><suffix>`, switching to `/api/agents/b64/<b64><suffix>` when needed.
pub fn agent_path(name: &str, suffix: &str) -> String {
    if needs_proxy_safe_path(name) {
        format!("/api/agents/b64/{}{}", encode_agent_name(name), suffix)
    } else {
        format!("/api/agents/{}{}", name, suffix)
    }
}

/// `(path, body)` for a crew-record `PUT`, moving `name` into the body when proxy-encoding is needed.
pub fn agent_record_write(name: &str, body: Map<String, Value>) -> (String, Value) {
    if needs_proxy_safe_path(name) {
        let mut out = body;
        out.insert("name".to_owned(), Value::String(name.to_owned()));
        ("/api/agents".to_owned(), Value::Object(out))
    } else {
        (format!("/api/agents/{}", name), Value::Object(body))
    }
}

// ── Shell quoting & OS path helpers ──

fn shlex_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".to_owned();
    }
    let safe = s.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'_' | b'@' | b'%' | b'+' | b'=' | b':' | b',' | b'.' | b'/' | b'-'
            )
    });
    if safe {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', "'\"'\"'"))
    }
}

fn shlex_join(parts: &[String]) -> String {
    parts
        .iter()
        .map(|p| shlex_quote(p))
        .collect::<Vec<_>>()
        .join(" ")
}

fn project_mcp_files() -> &'static [&'static str] {
    if cfg!(windows) {
        &[".kiro\\settings\\mcp.json", ".mcp.json"]
    } else {
        &[".kiro/settings/mcp.json", ".mcp.json"]
    }
}

fn os_isabs(path: &str) -> bool {
    let bytes = path.as_bytes();
    if cfg!(windows) {
        if bytes.is_empty() {
            return false;
        }
        // Python ntpath.isabs: starts with / or \, or drive letter + : + (/ or \)
        if bytes[0] == b'/' || bytes[0] == b'\\' {
            return true;
        }
        bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'/' || bytes[2] == b'\\')
    } else {
        bytes.first() == Some(&b'/')
    }
}

fn os_expanduser(path: &str) -> String {
    if !path.starts_with('~') {
        return path.to_owned();
    }
    let bytes = path.as_bytes();
    let sep_ok = bytes.len() == 1 || bytes[1] == b'/' || (cfg!(windows) && bytes[1] == b'\\');
    if !sep_ok {
        return path.to_owned();
    }
    let home = if cfg!(windows) {
        std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_default()
    } else {
        std::env::var("HOME").unwrap_or_default()
    };
    if home.is_empty() {
        return path.to_owned();
    }
    let home_trimmed = home.trim_end_matches(|c| c == '/' || (cfg!(windows) && c == '\\'));
    format!("{}{}", home_trimmed, &path[1..])
}

fn os_normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".to_owned();
    }
    if cfg!(windows) {
        let p = path.replace('/', "\\");
        let (prefix, rest) = if let Some(after) = p.strip_prefix("\\\\") {
            // UNC or extended path: keep \\server\share or \\
            let mut split_iter = after.split('\\');
            if let (Some(h), Some(s)) = (split_iter.next(), split_iter.next())
                && !h.is_empty()
                && !s.is_empty()
            {
                let pref = format!("\\\\{}\\{}\\", h, s);
                let consumed = 2 + h.len() + 1 + s.len();
                let r = if consumed < p.len() {
                    &p[consumed + 1..]
                } else {
                    ""
                };
                (pref, r)
            } else {
                ("\\\\".to_owned(), after.trim_start_matches('\\'))
            }
        } else if p.len() >= 2 && p.as_bytes()[0].is_ascii_alphabetic() && p.as_bytes()[1] == b':' {
            if p.len() >= 3 && p.as_bytes()[2] == b'\\' {
                (p[..3].to_owned(), p[3..].trim_start_matches('\\'))
            } else {
                (p[..2].to_owned(), &p[2..])
            }
        } else if let Some(stripped) = p.strip_prefix('\\') {
            ("\\".to_owned(), stripped.trim_start_matches('\\'))
        } else {
            (String::new(), p.as_str())
        };
        let is_rooted = prefix.ends_with('\\');
        let mut comps: Vec<&str> = Vec::new();
        for seg in rest.split('\\') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." {
                if let Some(&last) = comps.last()
                    && last != ".."
                {
                    comps.pop();
                } else if !is_rooted {
                    comps.push("..");
                }
            } else {
                comps.push(seg);
            }
        }
        if prefix.is_empty() && comps.is_empty() {
            return ".".to_owned();
        }
        format!("{}{}", prefix, comps.join("\\"))
    } else {
        let initial_slashes = if path.starts_with("//") && !path.starts_with("///") {
            2
        } else if path.starts_with('/') {
            1
        } else {
            0
        };
        let mut comps: Vec<&str> = Vec::new();
        for seg in path.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." {
                if let Some(&last) = comps.last()
                    && last != ".."
                {
                    comps.pop();
                } else if initial_slashes == 0 {
                    comps.push("..");
                }
            } else {
                comps.push(seg);
            }
        }
        let prefix = "/".repeat(initial_slashes);
        if prefix.is_empty() && comps.is_empty() {
            ".".to_owned()
        } else {
            format!("{}{}", prefix, comps.join("/"))
        }
    }
}

fn os_join(a: &str, b: &str) -> String {
    if b.is_empty() {
        return if a.is_empty() {
            String::new()
        } else if a.ends_with('/') || (cfg!(windows) && a.ends_with('\\')) {
            a.to_owned()
        } else {
            format!("{}{}", a, if cfg!(windows) { '\\' } else { '/' })
        };
    }
    if os_isabs(b) {
        return b.to_owned();
    }
    if a.is_empty() {
        return b.to_owned();
    }
    let sep = if cfg!(windows) { '\\' } else { '/' };
    if a.ends_with('/') || (cfg!(windows) && a.ends_with('\\')) {
        format!("{}{}", a, b)
    } else {
        format!("{}{}{}", a, sep, b)
    }
}

fn os_basename(path: &str) -> &str {
    if cfg!(windows) {
        let p = if path.len() >= 2
            && path.as_bytes()[0].is_ascii_alphabetic()
            && path.as_bytes()[1] == b':'
        {
            &path[2..]
        } else {
            path
        };
        match p.rfind(['/', '\\']) {
            Some(idx) => &p[idx + 1..],
            None => p,
        }
    } else {
        match path.rfind('/') {
            Some(idx) => &path[idx + 1..],
            None => path,
        }
    }
}

// ── Unicode categories, hidden chars, and exact NFC normalization ──

fn is_cc(ch: char) -> bool {
    let cp = ch as u32;
    cp <= 0x1F || (0x7F..=0x9F).contains(&cp)
}

fn is_zl_or_zp(ch: char) -> bool {
    matches!(ch, '\u{2028}' | '\u{2029}')
}

fn is_cf(ch: char) -> bool {
    static CF_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let mut buf = [0u8; 4];
    CF_RE
        .get_or_init(|| Regex::new(r"^\p{Cf}$").ok())
        .as_ref()
        .is_some_and(|re| re.is_match(ch.encode_utf8(&mut buf)))
}

fn is_mn_or_me(ch: char) -> bool {
    static MNME_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let mut buf = [0u8; 4];
    MNME_RE
        .get_or_init(|| Regex::new(r"^[\p{Mn}\p{Me}]$").ok())
        .as_ref()
        .is_some_and(|re| re.is_match(ch.encode_utf8(&mut buf)))
}

fn is_category_c(ch: char) -> bool {
    if is_cc(ch) {
        return true;
    }
    static C_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let mut buf = [0u8; 4];
    C_RE.get_or_init(|| Regex::new(r"^\p{C}$").ok())
        .as_ref()
        .is_some_and(|re| re.is_match(ch.encode_utf8(&mut buf)))
}

fn is_invisible_non_cf(ch: char) -> bool {
    matches!(
        ch as u32,
        0x034F
            | 0x115F
            | 0x1160
            | 0x17B4
            | 0x17B5
            | 0x180B
            | 0x180C
            | 0x180D
            | 0x180F
            | 0x2065
            | 0x3164
            | 0xFE00..=0xFE0F
            | 0xFFA0
            | 0xFFF0..=0xFFF8
    )
}

fn is_invisible(ch: char) -> bool {
    let cp = ch as u32;
    (0xE0000..0xE1000).contains(&cp) || is_invisible_non_cf(ch) || is_cf(ch)
}

/// Spell out invisible/control/format characters as `\uXXXX` or `\UXXXXXXXX`.
pub fn escape_hidden_characters(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let hide = is_zl_or_zp(ch) || (is_cc(ch) && ch != '\t') || is_cf(ch) || is_invisible(ch);
        if hide {
            let cp = ch as u32;
            if cp <= 0xFFFF {
                out.push_str(&format!("\\u{:04X}", cp));
            } else {
                out.push_str(&format!("\\U{:08X}", cp));
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_allowed_format(ch: char) -> bool {
    matches!(ch, '\u{200C}' | '\u{200D}' | '\u{200E}' | '\u{200F}')
}

fn drop_hidden_except_marks(text: &str) -> Vec<char> {
    text.chars()
        .filter(|&ch| {
            matches!(ch, '\r' | '\t' | '\n') || is_allowed_format(ch) || (!is_cc(ch) && !is_cf(ch))
        })
        .collect()
}

fn strip_hidden_unicode(text: &str) -> String {
    let kept = drop_hidden_except_marks(text);
    let total = kept.len();
    let mut out = String::with_capacity(text.len());
    for (i, &ch) in kept.iter().enumerate() {
        if !is_allowed_format(ch) {
            out.push(ch);
            continue;
        }
        let mut left = i as isize - 1;
        while left >= 0 && is_allowed_format(kept[left as usize]) {
            left -= 1;
        }
        let mut right = i + 1;
        while right < total && is_allowed_format(kept[right]) {
            right += 1;
        }
        let prev_non_ascii = left >= 0 && !kept[left as usize].is_ascii();
        let next_non_ascii = right < total && !kept[right].is_ascii();
        if prev_non_ascii || next_non_ascii {
            out.push(ch);
        }
    }
    out
}

fn trim_edges_sanitized(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let trimmable = |c: char| py_isspace(c) || is_allowed_format(c);
    let mut start = 0usize;
    let mut end = chars.len();
    while start < end && trimmable(chars[start]) {
        start += 1;
    }
    while end > start && trimmable(chars[end - 1]) {
        end -= 1;
    }
    if start == end {
        return String::new();
    }
    if !chars[start].is_ascii() {
        while start > 0 && is_allowed_format(chars[start - 1]) {
            start -= 1;
        }
    }
    if !chars[end - 1].is_ascii() {
        while end < chars.len() && is_allowed_format(chars[end]) {
            end += 1;
        }
    }
    chars[start..end].iter().collect()
}

fn sanitize_string(text: &str) -> String {
    let dropped: String = drop_hidden_except_marks(text).into_iter().collect();
    let norm = nfc_normalize(&dropped);
    trim_edges_sanitized(&strip_hidden_unicode(&norm))
}

fn nfc_ccc(cp: u32) -> u8 {
    let idx = NFC_CCC.binary_search_by(|&entry| {
        let start = (entry >> 29) as u32;
        let end = ((entry >> 8) & 0x1F_FFFF) as u32;
        if cp < start {
            std::cmp::Ordering::Greater
        } else if cp > end {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    });
    match idx {
        Ok(i) => (NFC_CCC[i] & 0xFF) as u8,
        Err(_) => 0,
    }
}

fn nfc_decompose_char(cp: u32, out: &mut Vec<u32>) {
    // Hangul syllables: U+AC00..=U+D7A3
    if (0xAC00..=0xD7A3).contains(&cp) {
        let s_index = cp - 0xAC00;
        let l = 0x1100 + s_index / 588;
        let v = 0x1161 + (s_index % 588) / 28;
        let t = s_index % 28;
        out.push(l);
        out.push(v);
        if t != 0 {
            out.push(0x11A7 + t);
        }
        return;
    }
    if let Ok(i) = NFC_D1.binary_search_by_key(&cp, |&e| (e >> 21) as u32) {
        let target = (NFC_D1[i] & 0x1F_FFFF) as u32;
        nfc_decompose_char(target, out);
        return;
    }
    if let Ok(i) = NFC_D2.binary_search_by_key(&cp, |&e| (e >> 42) as u32) {
        let p0 = ((NFC_D2[i] >> 21) & 0x1F_FFFF) as u32;
        let p1 = (NFC_D2[i] & 0x1F_FFFF) as u32;
        nfc_decompose_char(p0, out);
        nfc_decompose_char(p1, out);
        return;
    }
    out.push(cp);
}

fn nfc_compose_pair(a: u32, b: u32) -> Option<u32> {
    // Hangul L + V -> LV
    if (0x1100..=0x1112).contains(&a) && (0x1161..=0x1175).contains(&b) {
        let l_idx = a - 0x1100;
        let v_idx = b - 0x1161;
        return Some(0xAC00 + (l_idx * 21 + v_idx) * 28);
    }
    // Hangul LV + T -> LVT
    if (0xAC00..=0xD7A3).contains(&a)
        && (a - 0xAC00).is_multiple_of(28)
        && (0x11A8..=0x11C2).contains(&b)
    {
        return Some(a + (b - 0x11A7));
    }
    let key = ((a as u64) << 21) | (b as u64);
    if let Ok(i) = NFC_COMP.binary_search_by_key(&key, |&e| e >> 21) {
        return Some((NFC_COMP[i] & 0x1F_FFFF) as u32);
    }
    None
}

fn nfc_normalize(s: &str) -> String {
    if s.is_ascii() {
        return s.to_owned();
    }
    // Step 1: Canonical decomposition (NFD)
    let mut buf: Vec<u32> = Vec::with_capacity(s.len());
    for ch in s.chars() {
        nfc_decompose_char(ch as u32, &mut buf);
    }
    // Step 2: Canonical ordering algorithm
    let mut i = 1;
    while i < buf.len() {
        let c_curr = nfc_ccc(buf[i]);
        if c_curr != 0 {
            let mut j = i;
            while j > 0 {
                let c_prev = nfc_ccc(buf[j - 1]);
                if c_prev > c_curr {
                    buf.swap(j - 1, j);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
        i += 1;
    }
    // Step 3: Canonical composition
    if buf.is_empty() {
        return String::new();
    }
    let mut starter_idx: Option<usize> = None;
    let mut last_ccc: u8 = 0;
    let mut write_idx = 0usize;
    for read_idx in 0..buf.len() {
        let ch = buf[read_idx];
        let ccc = nfc_ccc(ch);
        if let Some(st) = starter_idx {
            let blocked = last_ccc != 0 && last_ccc >= ccc;
            if !blocked && let Some(composed) = nfc_compose_pair(buf[st], ch) {
                buf[st] = composed;
                continue;
            }
        }
        if ccc == 0 {
            starter_idx = Some(write_idx);
            last_ccc = 0;
        } else {
            last_ccc = ccc;
        }
        buf[write_idx] = ch;
        write_idx += 1;
    }
    buf.truncate(write_idx);
    buf.into_iter().filter_map(char::from_u32).collect()
}

#[rustfmt::skip]
const NFC_CCC: &[u64] = &[
    0x60000314E6, 0x62A00315E8, 0x62C00319DC, 0x6340031AE8, 0x6360031BD8, 0x63800320DC,
    0x64200322CA, 0x64600326DC, 0x64E00328CA, 0x65200333DC, 0x6680033801, 0x6720033CDC,
    0x67A00344E6, 0x68A00345F0, 0x68C00346E6, 0x68E00349DC, 0x6940034CE6, 0x69A0034EDC,
    0x6A000352E6, 0x6A600356DC, 0x6AE00357E6, 0x6B000358E8, 0x6B20035ADC, 0x6B60035BE6,
    0x6B80035CE9, 0x6BA0035EEA, 0x6BE0035FE9, 0x6C000361EA, 0x6C400362E9, 0x6C60036FE6,
    0x90600487E6, 0xB2200591DC, 0xB2400595E6, 0xB2C00596DC, 0xB2E00599E6, 0xB340059ADE,
    0xB360059BDC, 0xB38005A1E6, 0xB44005A7DC, 0xB50005A9E6, 0xB54005AADC, 0xB56005ACE6,
    0xB5A005ADDE, 0xB5C005AEE4, 0xB5E005AFE6, 0xB60005B00A, 0xB62005B10B, 0xB64005B20C,
    0xB66005B30D, 0xB68005B40E, 0xB6A005B50F, 0xB6C005B610, 0xB6E005B711, 0xB70005B812,
    0xB72005BA13, 0xB76005BB14, 0xB78005BC15, 0xB7A005BD16, 0xB7E005BF17, 0xB82005C118,
    0xB84005C219, 0xB88005C4E6, 0xB8A005C5DC, 0xB8E005C712, 0xC2000617E6, 0xC30006181E,
    0xC32006191F, 0xC340061A20, 0xC960064B1B, 0xC980064C1C, 0xC9A0064D1D, 0xC9C0064E1E,
    0xC9E0064F1F, 0xCA00065020, 0xCA20065121, 0xCA40065222, 0xCA600654E6, 0xCAA00656DC,
    0xCAE0065BE6, 0xCB80065CDC, 0xCBA0065EE6, 0xCBE0065FDC, 0xCE00067023, 0xDAC006DCE6,
    0xDBE006E2E6, 0xDC6006E3DC, 0xDC8006E4E6, 0xDCE006E8E6, 0xDD4006EADC, 0xDD6006ECE6,
    0xDDA006EDDC, 0xE220071124, 0xE6000730E6, 0xE6200731DC, 0xE6400733E6, 0xE6800734DC,
    0xE6A00736E6, 0xE6E00739DC, 0xE740073AE6, 0xE760073CDC, 0xE7A0073DE6, 0xE7C0073EDC,
    0xE7E00741E6, 0xE8400742DC, 0xE8600743E6, 0xE8800744DC, 0xE8A00745E6, 0xE8C00746DC,
    0xE8E00747E6, 0xE9000748DC, 0xE920074AE6, 0xFD6007F1E6, 0xFE4007F2DC, 0xFE6007F3E6,
    0xFFA007FDDC, 0x102C00819E6, 0x103600823E6, 0x104A00827E6, 0x10520082DE6, 0x10B20085BDC,
    0x113000898E6, 0x11320089BDC, 0x11380089FE6, 0x1194008CEE6, 0x119E008D3DC, 0x11A8008E1E6,
    0x11C6008E3DC, 0x11C8008E5E6, 0x11CC008E6DC, 0x11CE008E8E6, 0x11D2008E9DC, 0x11D4008ECE6,
    0x11DA008EFDC, 0x11E0008F01B, 0x11E2008F11C, 0x11E4008F21D, 0x11E6008F5E6, 0x11EC008F6DC,
    0x11EE008F8E6, 0x11F2008FADC, 0x11F6008FFE6, 0x12780093C07, 0x129A0094D09, 0x12A200951E6,
    0x12A400952DC, 0x12A600954E6, 0x1378009BC07, 0x139A009CD09, 0x13FC009FEE6, 0x147800A3C07,
    0x149A00A4D09, 0x157800ABC07, 0x159A00ACD09, 0x167800B3C07, 0x169A00B4D09, 0x179A00BCD09,
    0x187800C3C07, 0x189A00C4D09, 0x18AA00C5554, 0x18AC00C565B, 0x197800CBC07, 0x199A00CCD09,
    0x1A7600D3C09, 0x1A9A00D4D09, 0x1B9400DCA09, 0x1C7000E3967, 0x1C7400E3A09, 0x1C9000E4B6B,
    0x1D7000EB976, 0x1D7400EBA09, 0x1D9000ECB7A, 0x1E3000F19DC, 0x1E6A00F35DC, 0x1E6E00F37DC,
    0x1E7200F39D8, 0x1EE200F7181, 0x1EE400F7282, 0x1EE800F7484, 0x1EF400F7D82, 0x1F0000F8082,
    0x1F0400F83E6, 0x1F0800F8409, 0x1F0C00F87E6, 0x1F8C00FC6DC, 0x206E0103707, 0x20720103A09,
    0x211A0108DDC, 0x26BA0135FE6, 0x2E280171509, 0x2E680173409, 0x2FA4017D209, 0x2FBA017DDE6,
    0x3152018A9E4, 0x327201939DE, 0x32740193AE6, 0x32760193BDC, 0x342E01A17E6, 0x343001A18DC,
    0x34C001A6009, 0x34EA01A7CE6, 0x34FE01A7FDC, 0x356001AB4E6, 0x356A01ABADC, 0x357601ABCE6,
    0x357A01ABDDC, 0x357E01AC0DC, 0x358201AC2E6, 0x358601AC4DC, 0x358A01AC9E6, 0x359401ACADC,
    0x359601ACEE6, 0x366801B3407, 0x368801B4409, 0x36D601B6BE6, 0x36D801B6CDC, 0x36DA01B73E6,
    0x375401BAB09, 0x37CC01BE607, 0x37E401BF309, 0x386E01C3707, 0x39A001CD2E6, 0x39A801CD401,
    0x39AA01CD9DC, 0x39B401CDBE6, 0x39B801CDFDC, 0x39C001CE0E6, 0x39C401CE801, 0x39DA01CEDDC,
    0x39E801CF4E6, 0x39F001CF9E6, 0x3B8001DC1E6, 0x3B8401DC2DC, 0x3B8601DC9E6, 0x3B9401DCADC,
    0x3B9601DCCE6, 0x3B9A01DCDEA, 0x3B9C01DCED6, 0x3B9E01DCFDC, 0x3BA001DD0CA, 0x3BA201DF5E6,
    0x3BEC01DF6E8, 0x3BEE01DF8E4, 0x3BF201DF9DC, 0x3BF401DFADA, 0x3BF601DFBE6, 0x3BF801DFCE9,
    0x3BFA01DFDDC, 0x3BFC01DFEE6, 0x3BFE01DFFDC, 0x41A0020D1E6, 0x41A4020D301, 0x41A8020D7E6,
    0x41B0020DA01, 0x41B6020DCE6, 0x41C2020E1E6, 0x41CA020E601, 0x41CE020E7E6, 0x41D0020E8DC,
    0x41D2020E9E6, 0x41D4020EB01, 0x41D8020EFDC, 0x41E0020F0E6, 0x59DE02CF1E6, 0x5AFE02D7F09,
    0x5BC002DFFE6, 0x60540302ADA, 0x60560302BE4, 0x60580302CE8, 0x605A0302DDE, 0x605C0302FE0,
    0x61320309A08, 0x14CDE0A66FE6, 0x14CE80A67DE6, 0x14D3C0A69FE6, 0x14DE00A6F1E6, 0x1500C0A80609,
    0x150580A82C09, 0x151880A8C409, 0x151C00A8F1E6, 0x152560A92DDC, 0x152A60A95309, 0x153660A9B307,
    0x153800A9C009, 0x155600AAB0E6, 0x155640AAB3E6, 0x155680AAB4DC, 0x1556E0AAB8E6, 0x1557C0AABFE6,
    0x155820AAC1E6, 0x155EC0AAF609, 0x157DA0ABED09, 0x1F63C0FB1E1A, 0x1FC400FE26E6, 0x1FC4E0FE2DDC,
    0x1FC5C0FE2FE6, 0x203FA101FDDC, 0x205C0102E0DC, 0x206EC1037AE6, 0x2141A10A0DDC, 0x2141E10A0FE6,
    0x2147010A38E6, 0x2147210A3901, 0x2147410A3ADC, 0x2147E10A3F09, 0x215CA10AE5E6, 0x215CC10AE6DC,
    0x21A4810D27E6, 0x21D5610EACE6, 0x21DFA10EFFDC, 0x21E8C10F47DC, 0x21E9010F4AE6, 0x21E9610F4BDC,
    0x21E9810F4CE6, 0x21E9A10F50DC, 0x21F0410F82E6, 0x21F0610F83DC, 0x21F0810F84E6, 0x21F0A10F85DC,
    0x2208C1104609, 0x220E01107009, 0x220FE1107F09, 0x22172110B909, 0x22174110BA07, 0x2220011102E6,
    0x222661113409, 0x222E61117307, 0x22380111C009, 0x22394111CA07, 0x2246A1123509, 0x2246C1123607,
    0x225D2112E907, 0x225D4112EA09, 0x226761133C07, 0x2269A1134D09, 0x226CC1136CE6, 0x226E011374E6,
    0x228841144209, 0x2288C1144607, 0x228BC1145EE6, 0x22984114C209, 0x22986114C307, 0x22B7E115BF09,
    0x22B80115C007, 0x22C7E1163F09, 0x22D6C116B609, 0x22D6E116B707, 0x22E561172B09, 0x230721183909,
    0x230741183A07, 0x2327A1193E09, 0x232861194307, 0x233C0119E009, 0x2346811A3409, 0x2348E11A4709,
    0x2353211A9909, 0x2387E11C3F09, 0x23A8411D4207, 0x23A8811D4509, 0x23B2E11D9709, 0x23E8211F4209,
    0x2D5E016AF401, 0x2D66016B36E6, 0x2DFE016FF106, 0x3793C1BC9E01, 0x3A2CA1D166D8, 0x3A2CE1D16901,
    0x3A2DA1D16DE2, 0x3A2DC1D172D8, 0x3A2F61D182DC, 0x3A30A1D189E6, 0x3A3141D18BDC, 0x3A3541D1ADE6,
    0x3A4841D244E6, 0x3C0001E006E6, 0x3C0101E018E6, 0x3C0361E021E6, 0x3C0461E024E6, 0x3C04C1E02AE6,
    0x3C11E1E08FE6, 0x3C2601E136E6, 0x3C55C1E2AEE6, 0x3C5D81E2EFE6, 0x3C9D81E4EDE8, 0x3C9DC1E4EEDC,
    0x3C9DE1E4EFE6, 0x3D1A01E8D6DC, 0x3D2881E949E6, 0x3D2941E94A07,
];

#[rustfmt::skip]
const NFC_D1: &[u64] = &[
    0x68000300, 0x68200301, 0x68600313, 0x6E8002B9, 0x6FC0003B, 0x70E000B7,
    0x3EE2003AC, 0x3EE6003AD, 0x3EEA003AE, 0x3EEE003AF, 0x3EF2003CC, 0x3EF6003CD,
    0x3EFA003CE, 0x3F7600386, 0x3F7C003B9, 0x3F9200388, 0x3F9600389, 0x3FA600390,
    0x3FB60038A, 0x3FC6003B0, 0x3FD60038E, 0x3FDC00385, 0x3FDE00060, 0x3FF20038C,
    0x3FF60038F, 0x3FFA000B4, 0x400002002, 0x400202003, 0x424C003A9, 0x42540004B,
    0x4256000C5, 0x465203008, 0x465403009, 0x1F20008C48, 0x1F202066F4, 0x1F20408ECA,
    0x1F20608CC8, 0x1F20806ED1, 0x1F20A04E32, 0x1F20C053E5, 0x1F20E09F9C, 0x1F21009F9C,
    0x1F21205951, 0x1F214091D1, 0x1F21605587, 0x1F21805948, 0x1F21A061F6, 0x1F21C07669,
    0x1F21E07F85, 0x1F2200863F, 0x1F222087BA, 0x1F224088F8, 0x1F2260908F, 0x1F22806A02,
    0x1F22A06D1B, 0x1F22C070D9, 0x1F22E073DE, 0x1F2300843D, 0x1F2320916A, 0x1F234099F1,
    0x1F23604E82, 0x1F23805375, 0x1F23A06B04, 0x1F23C0721B, 0x1F23E0862D, 0x1F24009E1E,
    0x1F24205D50, 0x1F24406FEB, 0x1F246085CD, 0x1F24808964, 0x1F24A062C9, 0x1F24C081D8,
    0x1F24E0881F, 0x1F25005ECA, 0x1F25206717, 0x1F25406D6A, 0x1F256072FC, 0x1F258090CE,
    0x1F25A04F86, 0x1F25C051B7, 0x1F25E052DE, 0x1F260064C4, 0x1F26206AD3, 0x1F26407210,
    0x1F266076E7, 0x1F26808001, 0x1F26A08606, 0x1F26C0865C, 0x1F26E08DEF, 0x1F27009732,
    0x1F27209B6F, 0x1F27409DFA, 0x1F2760788C, 0x1F2780797F, 0x1F27A07DA0, 0x1F27C083C9,
    0x1F27E09304, 0x1F28009E7F, 0x1F28208AD6, 0x1F284058DF, 0x1F28605F04, 0x1F28807C60,
    0x1F28A0807E, 0x1F28C07262, 0x1F28E078CA, 0x1F29008CC2, 0x1F292096F7, 0x1F294058D8,
    0x1F29605C62, 0x1F29806A13, 0x1F29A06DDA, 0x1F29C06F0F, 0x1F29E07D2F, 0x1F2A007E37,
    0x1F2A20964B, 0x1F2A4052D2, 0x1F2A60808B, 0x1F2A8051DC, 0x1F2AA051CC, 0x1F2AC07A1C,
    0x1F2AE07DBE, 0x1F2B0083F1, 0x1F2B209675, 0x1F2B408B80, 0x1F2B6062CF, 0x1F2B806A02,
    0x1F2BA08AFE, 0x1F2BC04E39, 0x1F2BE05BE7, 0x1F2C006012, 0x1F2C207387, 0x1F2C407570,
    0x1F2C605317, 0x1F2C8078FB, 0x1F2CA04FBF, 0x1F2CC05FA9, 0x1F2CE04E0D, 0x1F2D006CCC,
    0x1F2D206578, 0x1F2D407D22, 0x1F2D6053C3, 0x1F2D80585E, 0x1F2DA07701, 0x1F2DC08449,
    0x1F2DE08AAA, 0x1F2E006BBA, 0x1F2E208FB0, 0x1F2E406C88, 0x1F2E6062FE, 0x1F2E8082E5,
    0x1F2EA063A0, 0x1F2EC07565, 0x1F2EE04EAE, 0x1F2F005169, 0x1F2F2051C9, 0x1F2F406881,
    0x1F2F607CE7, 0x1F2F80826F, 0x1F2FA08AD2, 0x1F2FC091CF, 0x1F2FE052F5, 0x1F30005442,
    0x1F30205973, 0x1F30405EEC, 0x1F306065C5, 0x1F30806FFE, 0x1F30A0792A, 0x1F30C095AD,
    0x1F30E09A6A, 0x1F31009E97, 0x1F31209ECE, 0x1F3140529B, 0x1F316066C6, 0x1F31806B77,
    0x1F31A08F62, 0x1F31C05E74, 0x1F31E06190, 0x1F32006200, 0x1F3220649A, 0x1F32406F23,
    0x1F32607149, 0x1F32807489, 0x1F32A079CA, 0x1F32C07DF4, 0x1F32E0806F, 0x1F33008F26,
    0x1F332084EE, 0x1F33409023, 0x1F3360934A, 0x1F33805217, 0x1F33A052A3, 0x1F33C054BD,
    0x1F33E070C8, 0x1F340088C2, 0x1F34208AAA, 0x1F34405EC9, 0x1F34605FF5, 0x1F3480637B,
    0x1F34A06BAE, 0x1F34C07C3E, 0x1F34E07375, 0x1F35004EE4, 0x1F352056F9, 0x1F35405BE7,
    0x1F35605DBA, 0x1F3580601C, 0x1F35A073B2, 0x1F35C07469, 0x1F35E07F9A, 0x1F36008046,
    0x1F36209234, 0x1F364096F6, 0x1F36609748, 0x1F36809818, 0x1F36A04F8B, 0x1F36C079AE,
    0x1F36E091B4, 0x1F370096B8, 0x1F372060E1, 0x1F37404E86, 0x1F376050DA, 0x1F37805BEE,
    0x1F37A05C3F, 0x1F37C06599, 0x1F37E06A02, 0x1F380071CE, 0x1F38207642, 0x1F384084FC,
    0x1F3860907C, 0x1F38809F8D, 0x1F38A06688, 0x1F38C0962E, 0x1F38E05289, 0x1F3900677B,
    0x1F392067F3, 0x1F39406D41, 0x1F39606E9C, 0x1F39807409, 0x1F39A07559, 0x1F39C0786B,
    0x1F39E07D10, 0x1F3A00985E, 0x1F3A20516D, 0x1F3A40622E, 0x1F3A609678, 0x1F3A80502B,
    0x1F3AA05D19, 0x1F3AC06DEA, 0x1F3AE08F2A, 0x1F3B005F8B, 0x1F3B206144, 0x1F3B406817,
    0x1F3B607387, 0x1F3B809686, 0x1F3BA05229, 0x1F3BC0540F, 0x1F3BE05C65, 0x1F3C006613,
    0x1F3C20674E, 0x1F3C4068A8, 0x1F3C606CE5, 0x1F3C807406, 0x1F3CA075E2, 0x1F3CC07F79,
    0x1F3CE088CF, 0x1F3D0088E1, 0x1F3D2091CC, 0x1F3D4096E2, 0x1F3D60533F, 0x1F3D806EBA,
    0x1F3DA0541D, 0x1F3DC071D0, 0x1F3DE07498, 0x1F3E0085FA, 0x1F3E2096A3, 0x1F3E409C57,
    0x1F3E609E9F, 0x1F3E806797, 0x1F3EA06DCB, 0x1F3EC081E8, 0x1F3EE07ACB, 0x1F3F007B20,
    0x1F3F207C92, 0x1F3F4072C0, 0x1F3F607099, 0x1F3F808B58, 0x1F3FA04EC0, 0x1F3FC08336,
    0x1F3FE0523A, 0x1F40005207, 0x1F40205EA6, 0x1F404062D3, 0x1F40607CD6, 0x1F40805B85,
    0x1F40A06D1E, 0x1F40C066B4, 0x1F40E08F3B, 0x1F4100884C, 0x1F4120964D, 0x1F4140898B,
    0x1F41605ED3, 0x1F41805140, 0x1F41A055C0, 0x1F4200585A, 0x1F42406674, 0x1F42A051DE,
    0x1F42C0732A, 0x1F42E076CA, 0x1F4300793C, 0x1F4320795E, 0x1F43407965, 0x1F4360798F,
    0x1F43809756, 0x1F43A07CBE, 0x1F43C07FBD, 0x1F44008612, 0x1F44408AF8, 0x1F44A09038,
    0x1F44C090FD, 0x1F454098EF, 0x1F456098FC, 0x1F45809928, 0x1F45A09DB4, 0x1F45C090DE,
    0x1F45E096B7, 0x1F46004FAE, 0x1F462050E7, 0x1F4640514D, 0x1F466052C9, 0x1F468052E4,
    0x1F46A05351, 0x1F46C0559D, 0x1F46E05606, 0x1F47005668, 0x1F47205840, 0x1F474058A8,
    0x1F47605C64, 0x1F47805C6E, 0x1F47A06094, 0x1F47C06168, 0x1F47E0618E, 0x1F480061F2,
    0x1F4820654F, 0x1F484065E2, 0x1F48606691, 0x1F48806885, 0x1F48A06D77, 0x1F48C06E1A,
    0x1F48E06F22, 0x1F4900716E, 0x1F4920722B, 0x1F49407422, 0x1F49607891, 0x1F4980793E,
    0x1F49A07949, 0x1F49C07948, 0x1F49E07950, 0x1F4A007956, 0x1F4A20795D, 0x1F4A40798D,
    0x1F4A60798E, 0x1F4A807A40, 0x1F4AA07A81, 0x1F4AC07BC0, 0x1F4AE07DF4, 0x1F4B007E09,
    0x1F4B207E41, 0x1F4B407F72, 0x1F4B608005, 0x1F4B8081ED, 0x1F4BA08279, 0x1F4BC08279,
    0x1F4BE08457, 0x1F4C008910, 0x1F4C208996, 0x1F4C408B01, 0x1F4C608B39, 0x1F4C808CD3,
    0x1F4CA08D08, 0x1F4CC08FB6, 0x1F4CE09038, 0x1F4D0096E3, 0x1F4D2097FF, 0x1F4D40983B,
    0x1F4D606075, 0x1F4D8242EE, 0x1F4DA08218, 0x1F4E004E26, 0x1F4E2051B5, 0x1F4E405168,
    0x1F4E604F80, 0x1F4E805145, 0x1F4EA05180, 0x1F4EC052C7, 0x1F4EE052FA, 0x1F4F00559D,
    0x1F4F205555, 0x1F4F405599, 0x1F4F6055E2, 0x1F4F80585A, 0x1F4FA058B3, 0x1F4FC05944,
    0x1F4FE05954, 0x1F50005A62, 0x1F50205B28, 0x1F50405ED2, 0x1F50605ED9, 0x1F50805F69,
    0x1F50A05FAD, 0x1F50C060D8, 0x1F50E0614E, 0x1F51006108, 0x1F5120618E, 0x1F51406160,
    0x1F516061F2, 0x1F51806234, 0x1F51A063C4, 0x1F51C0641C, 0x1F51E06452, 0x1F52006556,
    0x1F52206674, 0x1F52406717, 0x1F5260671B, 0x1F52806756, 0x1F52A06B79, 0x1F52C06BBA,
    0x1F52E06D41, 0x1F53006EDB, 0x1F53206ECB, 0x1F53406F22, 0x1F5360701E, 0x1F5380716E,
    0x1F53A077A7, 0x1F53C07235, 0x1F53E072AF, 0x1F5400732A, 0x1F54207471, 0x1F54407506,
    0x1F5460753B, 0x1F5480761D, 0x1F54A0761F, 0x1F54C076CA, 0x1F54E076DB, 0x1F550076F4,
    0x1F5520774A, 0x1F55407740, 0x1F556078CC, 0x1F55807AB1, 0x1F55A07BC0, 0x1F55C07C7B,
    0x1F55E07D5B, 0x1F56007DF4, 0x1F56207F3E, 0x1F56408005, 0x1F56608352, 0x1F568083EF,
    0x1F56A08779, 0x1F56C08941, 0x1F56E08986, 0x1F57008996, 0x1F57208ABF, 0x1F57408AF8,
    0x1F57608ACB, 0x1F57808B01, 0x1F57A08AFE, 0x1F57C08AED, 0x1F57E08B39, 0x1F58008B8A,
    0x1F58208D08, 0x1F58408F38, 0x1F58609072, 0x1F58809199, 0x1F58A09276, 0x1F58C0967C,
    0x1F58E096E3, 0x1F59009756, 0x1F592097DB, 0x1F594097FF, 0x1F5960980B, 0x1F5980983B,
    0x1F59A09B12, 0x1F59C09F9C, 0x1F59E2284A, 0x1F5A022844, 0x1F5A2233D5, 0x1F5A403B9D,
    0x1F5A604018, 0x1F5A804039, 0x1F5AA25249, 0x1F5AC25CD0, 0x1F5AE27ED3, 0x1F5B009F43,
    0x1F5B209F8E, 0x5F00004E3D, 0x5F00204E38, 0x5F00404E41, 0x5F00620122, 0x5F00804F60,
    0x5F00A04FAE, 0x5F00C04FBB, 0x5F00E05002, 0x5F0100507A, 0x5F01205099, 0x5F014050E7,
    0x5F016050CF, 0x5F0180349E, 0x5F01A2063A, 0x5F01C0514D, 0x5F01E05154, 0x5F02005164,
    0x5F02205177, 0x5F0242051C, 0x5F026034B9, 0x5F02805167, 0x5F02A0518D, 0x5F02C2054B,
    0x5F02E05197, 0x5F030051A4, 0x5F03204ECC, 0x5F034051AC, 0x5F036051B5, 0x5F038291DF,
    0x5F03A051F5, 0x5F03C05203, 0x5F03E034DF, 0x5F0400523B, 0x5F04205246, 0x5F04405272,
    0x5F04605277, 0x5F04803515, 0x5F04A052C7, 0x5F04C052C9, 0x5F04E052E4, 0x5F050052FA,
    0x5F05205305, 0x5F05405306, 0x5F05605317, 0x5F05805349, 0x5F05A05351, 0x5F05C0535A,
    0x5F05E05373, 0x5F0600537D, 0x5F0620537F, 0x5F0640537F, 0x5F0660537F, 0x5F06820A2C,
    0x5F06A07070, 0x5F06C053CA, 0x5F06E053DF, 0x5F07020B63, 0x5F072053EB, 0x5F074053F1,
    0x5F07605406, 0x5F0780549E, 0x5F07A05438, 0x5F07C05448, 0x5F07E05468, 0x5F080054A2,
    0x5F082054F6, 0x5F08405510, 0x5F08605553, 0x5F08805563, 0x5F08A05584, 0x5F08C05584,
    0x5F08E05599, 0x5F090055AB, 0x5F092055B3, 0x5F094055C2, 0x5F09605716, 0x5F09805606,
    0x5F09A05717, 0x5F09C05651, 0x5F09E05674, 0x5F0A005207, 0x5F0A2058EE, 0x5F0A4057CE,
    0x5F0A6057F4, 0x5F0A80580D, 0x5F0AA0578B, 0x5F0AC05832, 0x5F0AE05831, 0x5F0B0058AC,
    0x5F0B2214E4, 0x5F0B4058F2, 0x5F0B6058F7, 0x5F0B805906, 0x5F0BA0591A, 0x5F0BC05922,
    0x5F0BE05962, 0x5F0C0216A8, 0x5F0C2216EA, 0x5F0C4059EC, 0x5F0C605A1B, 0x5F0C805A27,
    0x5F0CA059D8, 0x5F0CC05A66, 0x5F0CE036EE, 0x5F0D0036FC, 0x5F0D205B08, 0x5F0D405B3E,
    0x5F0D605B3E, 0x5F0D8219C8, 0x5F0DA05BC3, 0x5F0DC05BD8, 0x5F0DE05BE7, 0x5F0E005BF3,
    0x5F0E221B18, 0x5F0E405BFF, 0x5F0E605C06, 0x5F0E805F53, 0x5F0EA05C22, 0x5F0EC03781,
    0x5F0EE05C60, 0x5F0F005C6E, 0x5F0F205CC0, 0x5F0F405C8D, 0x5F0F621DE4, 0x5F0F805D43,
    0x5F0FA21DE6, 0x5F0FC05D6E, 0x5F0FE05D6B, 0x5F10005D7C, 0x5F10205DE1, 0x5F10405DE2,
    0x5F1060382F, 0x5F10805DFD, 0x5F10A05E28, 0x5F10C05E3D, 0x5F10E05E69, 0x5F11003862,
    0x5F11222183, 0x5F1140387C, 0x5F11605EB0, 0x5F11805EB3, 0x5F11A05EB6, 0x5F11C05ECA,
    0x5F11E2A392, 0x5F12005EFE, 0x5F12222331, 0x5F12422331, 0x5F12608201, 0x5F12805F22,
    0x5F12A05F22, 0x5F12C038C7, 0x5F12E232B8, 0x5F130261DA, 0x5F13205F62, 0x5F13405F6B,
    0x5F136038E3, 0x5F13805F9A, 0x5F13A05FCD, 0x5F13C05FD7, 0x5F13E05FF9, 0x5F14006081,
    0x5F1420393A, 0x5F1440391C, 0x5F14606094, 0x5F148226D4, 0x5F14A060C7, 0x5F14C06148,
    0x5F14E0614C, 0x5F1500614E, 0x5F1520614C, 0x5F1540617A, 0x5F1560618E, 0x5F158061B2,
    0x5F15A061A4, 0x5F15C061AF, 0x5F15E061DE, 0x5F160061F2, 0x5F162061F6, 0x5F16406210,
    0x5F1660621B, 0x5F1680625D, 0x5F16A062B1, 0x5F16C062D4, 0x5F16E06350, 0x5F17022B0C,
    0x5F1720633D, 0x5F174062FC, 0x5F17606368, 0x5F17806383, 0x5F17A063E4, 0x5F17C22BF1,
    0x5F17E06422, 0x5F180063C5, 0x5F182063A9, 0x5F18403A2E, 0x5F18606469, 0x5F1880647E,
    0x5F18A0649D, 0x5F18C06477, 0x5F18E03A6C, 0x5F1900654F, 0x5F1920656C, 0x5F1942300A,
    0x5F196065E3, 0x5F198066F8, 0x5F19A06649, 0x5F19C03B19, 0x5F19E06691, 0x5F1A003B08,
    0x5F1A203AE4, 0x5F1A405192, 0x5F1A605195, 0x5F1A806700, 0x5F1AA0669C, 0x5F1AC080AD,
    0x5F1AE043D9, 0x5F1B006717, 0x5F1B20671B, 0x5F1B406721, 0x5F1B60675E, 0x5F1B806753,
    0x5F1BA233C3, 0x5F1BC03B49, 0x5F1BE067FA, 0x5F1C006785, 0x5F1C206852, 0x5F1C406885,
    0x5F1C62346D, 0x5F1C80688E, 0x5F1CA0681F, 0x5F1CC06914, 0x5F1CE03B9D, 0x5F1D006942,
    0x5F1D2069A3, 0x5F1D4069EA, 0x5F1D606AA8, 0x5F1D8236A3, 0x5F1DA06ADB, 0x5F1DC03C18,
    0x5F1DE06B21, 0x5F1E0238A7, 0x5F1E206B54, 0x5F1E403C4E, 0x5F1E606B72, 0x5F1E806B9F,
    0x5F1EA06BBA, 0x5F1EC06BBB, 0x5F1EE23A8D, 0x5F1F021D0B, 0x5F1F223AFA, 0x5F1F406C4E,
    0x5F1F623CBC, 0x5F1F806CBF, 0x5F1FA06CCD, 0x5F1FC06C67, 0x5F1FE06D16, 0x5F20006D3E,
    0x5F20206D77, 0x5F20406D41, 0x5F20606D69, 0x5F20806D78, 0x5F20A06D85, 0x5F20C23D1E,
    0x5F20E06D34, 0x5F21006E2F, 0x5F21206E6E, 0x5F21403D33, 0x5F21606ECB, 0x5F21806EC7,
    0x5F21A23ED1, 0x5F21C06DF9, 0x5F21E06F6E, 0x5F22023F5E, 0x5F22223F8E, 0x5F22406FC6,
    0x5F22607039, 0x5F2280701E, 0x5F22A0701B, 0x5F22C03D96, 0x5F22E0704A, 0x5F2300707D,
    0x5F23207077, 0x5F234070AD, 0x5F23620525, 0x5F23807145, 0x5F23A24263, 0x5F23C0719C,
    0x5F23E243AB, 0x5F24007228, 0x5F24207235, 0x5F24407250, 0x5F24624608, 0x5F24807280,
    0x5F24A07295, 0x5F24C24735, 0x5F24E24814, 0x5F2500737A, 0x5F2520738B, 0x5F25403EAC,
    0x5F256073A5, 0x5F25803EB8, 0x5F25A03EB8, 0x5F25C07447, 0x5F25E0745C, 0x5F26007471,
    0x5F26207485, 0x5F264074CA, 0x5F26603F1B, 0x5F26807524, 0x5F26A24C36, 0x5F26C0753E,
    0x5F26E24C92, 0x5F27007570, 0x5F2722219F, 0x5F27407610, 0x5F27624FA1, 0x5F27824FB8,
    0x5F27A25044, 0x5F27C03FFC, 0x5F27E04008, 0x5F280076F4, 0x5F282250F3, 0x5F284250F2,
    0x5F28625119, 0x5F28825133, 0x5F28A0771E, 0x5F28C0771F, 0x5F28E0771F, 0x5F2900774A,
    0x5F29204039, 0x5F2940778B, 0x5F29604046, 0x5F29804096, 0x5F29A2541D, 0x5F29C0784E,
    0x5F29E0788C, 0x5F2A0078CC, 0x5F2A2040E3, 0x5F2A425626, 0x5F2A607956, 0x5F2A82569A,
    0x5F2AA256C5, 0x5F2AC0798F, 0x5F2AE079EB, 0x5F2B00412F, 0x5F2B207A40, 0x5F2B407A4A,
    0x5F2B607A4F, 0x5F2B82597C, 0x5F2BA25AA7, 0x5F2BC25AA7, 0x5F2BE07AEE, 0x5F2C004202,
    0x5F2C225BAB, 0x5F2C407BC6, 0x5F2C607BC9, 0x5F2C804227, 0x5F2CA25C80, 0x5F2CC07CD2,
    0x5F2CE042A0, 0x5F2D007CE8, 0x5F2D207CE3, 0x5F2D407D00, 0x5F2D625F86, 0x5F2D807D63,
    0x5F2DA04301, 0x5F2DC07DC7, 0x5F2DE07E02, 0x5F2E007E45, 0x5F2E204334, 0x5F2E426228,
    0x5F2E626247, 0x5F2E804359, 0x5F2EA262D9, 0x5F2EC07F7A, 0x5F2EE2633E, 0x5F2F007F95,
    0x5F2F207FFA, 0x5F2F408005, 0x5F2F6264DA, 0x5F2F826523, 0x5F2FA08060, 0x5F2FC265A8,
    0x5F2FE08070, 0x5F3002335F, 0x5F302043D5, 0x5F304080B2, 0x5F30608103, 0x5F3080440B,
    0x5F30A0813E, 0x5F30C05AB5, 0x5F30E267A7, 0x5F310267B5, 0x5F31223393, 0x5F3142339C,
    0x5F31608201, 0x5F31808204, 0x5F31A08F9E, 0x5F31C0446B, 0x5F31E08291, 0x5F3200828B,
    0x5F3220829D, 0x5F324052B3, 0x5F326082B1, 0x5F328082B3, 0x5F32A082BD, 0x5F32C082E6,
    0x5F32E26B3C, 0x5F330082E5, 0x5F3320831D, 0x5F33408363, 0x5F336083AD, 0x5F33808323,
    0x5F33A083BD, 0x5F33C083E7, 0x5F33E08457, 0x5F34008353, 0x5F342083CA, 0x5F344083CC,
    0x5F346083DC, 0x5F34826C36, 0x5F34A26D6B, 0x5F34C26CD5, 0x5F34E0452B, 0x5F350084F1,
    0x5F352084F3, 0x5F35408516, 0x5F356273CA, 0x5F35808564, 0x5F35A26F2C, 0x5F35C0455D,
    0x5F35E04561, 0x5F36026FB1, 0x5F362270D2, 0x5F3640456B, 0x5F36608650, 0x5F3680865C,
    0x5F36A08667, 0x5F36C08669, 0x5F36E086A9, 0x5F37008688, 0x5F3720870E, 0x5F374086E2,
    0x5F37608779, 0x5F37808728, 0x5F37A0876B, 0x5F37C08786, 0x5F37E045D7, 0x5F380087E1,
    0x5F38208801, 0x5F384045F9, 0x5F38608860, 0x5F38808863, 0x5F38A27667, 0x5F38C088D7,
    0x5F38E088DE, 0x5F39004635, 0x5F392088FA, 0x5F394034BB, 0x5F396278AE, 0x5F39827966,
    0x5F39A046BE, 0x5F39C046C7, 0x5F39E08AA0, 0x5F3A008AED, 0x5F3A208B8A, 0x5F3A408C55,
    0x5F3A627CA8, 0x5F3A808CAB, 0x5F3AA08CC1, 0x5F3AC08D1B, 0x5F3AE08D77, 0x5F3B027F2F,
    0x5F3B220804, 0x5F3B408DCB, 0x5F3B608DBC, 0x5F3B808DF0, 0x5F3BA208DE, 0x5F3BC08ED4,
    0x5F3BE08F38, 0x5F3C0285D2, 0x5F3C2285ED, 0x5F3C409094, 0x5F3C6090F1, 0x5F3C809111,
    0x5F3CA2872E, 0x5F3CC0911B, 0x5F3CE09238, 0x5F3D0092D7, 0x5F3D2092D8, 0x5F3D40927C,
    0x5F3D6093F9, 0x5F3D809415, 0x5F3DA28BFA, 0x5F3DC0958B, 0x5F3DE04995, 0x5F3E0095B7,
    0x5F3E228D77, 0x5F3E4049E6, 0x5F3E6096C3, 0x5F3E805DB2, 0x5F3EA09723, 0x5F3EC29145,
    0x5F3EE2921A, 0x5F3F004A6E, 0x5F3F204A76, 0x5F3F4097E0, 0x5F3F62940A, 0x5F3F804AB2,
    0x5F3FA29496, 0x5F3FC0980B, 0x5F3FE0980B, 0x5F40009829, 0x5F402295B6, 0x5F404098E2,
    0x5F40604B33, 0x5F40809929, 0x5F40A099A7, 0x5F40C099C2, 0x5F40E099FE, 0x5F41004BCE,
    0x5F41229B30, 0x5F41409B12, 0x5F41609C40, 0x5F41809CFD, 0x5F41A04CCE, 0x5F41C04CED,
    0x5F41E09D67, 0x5F4202A0CE, 0x5F42204CF8, 0x5F4242A105, 0x5F4262A20E, 0x5F4282A291,
    0x5F42A09EBB, 0x5F42C04D56, 0x5F42E09EF9, 0x5F43009EFE, 0x5F43209F05, 0x5F43409F0F,
    0x5F43609F16, 0x5F43809F3B, 0x5F43A2A600,
];

#[rustfmt::skip]
const NFC_D2: &[u64] = &[
    0x3000008200300, 0x3040008200301, 0x3080008200302, 0x30C0008200303, 0x3100008200308, 0x314000820030A,
    0x31C0008600327, 0x3200008A00300, 0x3240008A00301, 0x3280008A00302, 0x32C0008A00308, 0x3300009200300,
    0x3340009200301, 0x3380009200302, 0x33C0009200308, 0x3440009C00303, 0x3480009E00300, 0x34C0009E00301,
    0x3500009E00302, 0x3540009E00303, 0x3580009E00308, 0x364000AA00300, 0x368000AA00301, 0x36C000AA00302,
    0x370000AA00308, 0x374000B200301, 0x380000C200300, 0x384000C200301, 0x388000C200302, 0x38C000C200303,
    0x390000C200308, 0x394000C20030A, 0x39C000C600327, 0x3A0000CA00300, 0x3A4000CA00301, 0x3A8000CA00302,
    0x3AC000CA00308, 0x3B0000D200300, 0x3B4000D200301, 0x3B8000D200302, 0x3BC000D200308, 0x3C4000DC00303,
    0x3C8000DE00300, 0x3CC000DE00301, 0x3D0000DE00302, 0x3D4000DE00303, 0x3D8000DE00308, 0x3E4000EA00300,
    0x3E8000EA00301, 0x3EC000EA00302, 0x3F0000EA00308, 0x3F4000F200301, 0x3FC000F200308, 0x4000008200304,
    0x404000C200304, 0x4080008200306, 0x40C000C200306, 0x4100008200328, 0x414000C200328, 0x4180008600301,
    0x41C000C600301, 0x4200008600302, 0x424000C600302, 0x4280008600307, 0x42C000C600307, 0x430000860030C,
    0x434000C60030C, 0x438000880030C, 0x43C000C80030C, 0x4480008A00304, 0x44C000CA00304, 0x4500008A00306,
    0x454000CA00306, 0x4580008A00307, 0x45C000CA00307, 0x4600008A00328, 0x464000CA00328, 0x4680008A0030C,
    0x46C000CA0030C, 0x4700008E00302, 0x474000CE00302, 0x4780008E00306, 0x47C000CE00306, 0x4800008E00307,
    0x484000CE00307, 0x4880008E00327, 0x48C000CE00327, 0x4900009000302, 0x494000D000302, 0x4A00009200303,
    0x4A4000D200303, 0x4A80009200304, 0x4AC000D200304, 0x4B00009200306, 0x4B4000D200306, 0x4B80009200328,
    0x4BC000D200328, 0x4C00009200307, 0x4D00009400302, 0x4D4000D400302, 0x4D80009600327, 0x4DC000D600327,
    0x4E40009800301, 0x4E8000D800301, 0x4EC0009800327, 0x4F0000D800327, 0x4F4000980030C, 0x4F8000D80030C,
    0x50C0009C00301, 0x510000DC00301, 0x5140009C00327, 0x518000DC00327, 0x51C0009C0030C, 0x520000DC0030C,
    0x5300009E00304, 0x534000DE00304, 0x5380009E00306, 0x53C000DE00306, 0x5400009E0030B, 0x544000DE0030B,
    0x550000A400301, 0x554000E400301, 0x558000A400327, 0x55C000E400327, 0x560000A40030C, 0x564000E40030C,
    0x568000A600301, 0x56C000E600301, 0x570000A600302, 0x574000E600302, 0x578000A600327, 0x57C000E600327,
    0x580000A60030C, 0x584000E60030C, 0x588000A800327, 0x58C000E800327, 0x590000A80030C, 0x594000E80030C,
    0x5A0000AA00303, 0x5A4000EA00303, 0x5A8000AA00304, 0x5AC000EA00304, 0x5B0000AA00306, 0x5B4000EA00306,
    0x5B8000AA0030A, 0x5BC000EA0030A, 0x5C0000AA0030B, 0x5C4000EA0030B, 0x5C8000AA00328, 0x5CC000EA00328,
    0x5D0000AE00302, 0x5D4000EE00302, 0x5D8000B200302, 0x5DC000F200302, 0x5E0000B200308, 0x5E4000B400301,
    0x5E8000F400301, 0x5EC000B400307, 0x5F0000F400307, 0x5F4000B40030C, 0x5F8000F40030C, 0x6800009E0031B,
    0x684000DE0031B, 0x6BC000AA0031B, 0x6C0000EA0031B, 0x734000820030C, 0x738000C20030C, 0x73C000920030C,
    0x740000D20030C, 0x7440009E0030C, 0x748000DE0030C, 0x74C000AA0030C, 0x750000EA0030C, 0x754001B800304,
    0x758001F800304, 0x75C001B800301, 0x760001F800301, 0x764001B80030C, 0x768001F80030C, 0x76C001B800300,
    0x770001F800300, 0x7780018800304, 0x77C001C800304, 0x7800044C00304, 0x7840044E00304, 0x7880018C00304,
    0x78C001CC00304, 0x7980008E0030C, 0x79C000CE0030C, 0x7A0000960030C, 0x7A4000D60030C, 0x7A80009E00328,
    0x7AC000DE00328, 0x7B0003D400304, 0x7B4003D600304, 0x7B80036E0030C, 0x7BC005240030C, 0x7C0000D40030C,
    0x7D00008E00301, 0x7D4000CE00301, 0x7E00009C00300, 0x7E4000DC00300, 0x7E80018A00301, 0x7EC001CA00301,
    0x7F00018C00301, 0x7F4001CC00301, 0x7F8001B000301, 0x7FC001F000301, 0x800000820030F, 0x804000C20030F,
    0x8080008200311, 0x80C000C200311, 0x8100008A0030F, 0x814000CA0030F, 0x8180008A00311, 0x81C000CA00311,
    0x820000920030F, 0x824000D20030F, 0x8280009200311, 0x82C000D200311, 0x8300009E0030F, 0x834000DE0030F,
    0x8380009E00311, 0x83C000DE00311, 0x840000A40030F, 0x844000E40030F, 0x848000A400311, 0x84C000E400311,
    0x850000AA0030F, 0x854000EA0030F, 0x858000AA00311, 0x85C000EA00311, 0x860000A600326, 0x864000E600326,
    0x868000A800326, 0x86C000E800326, 0x878000900030C, 0x87C000D00030C, 0x8980008200307, 0x89C000C200307,
    0x8A00008A00327, 0x8A4000CA00327, 0x8A8001AC00304, 0x8AC001EC00304, 0x8B0001AA00304, 0x8B4001EA00304,
    0x8B80009E00307, 0x8BC000DE00307, 0x8C00045C00304, 0x8C40045E00304, 0x8C8000B200304, 0x8CC000F200304,
    0xD100061000301, 0xE140015000301, 0xE180072200301, 0xE200072A00301, 0xE240072E00301, 0xE280073200301,
    0xE300073E00301, 0xE380074A00301, 0xE3C0075200301, 0xE400079400301, 0xEA80073200308, 0xEAC0074A00308,
    0xEB00076200301, 0xEB40076A00301, 0xEB80076E00301, 0xEBC0077200301, 0xEC00079600301, 0xF280077200308,
    0xF2C0078A00308, 0xF300077E00301, 0xF340078A00301, 0xF380079200301, 0xF4C007A400301, 0xF50007A400308,
    0x10000082A00300, 0x10040082A00308, 0x100C0082600301, 0x101C0080C00308, 0x10300083400301, 0x10340083000300,
    0x10380084600306, 0x10640083000306, 0x10E40087000306, 0x11400086A00300, 0x11440086A00308, 0x114C0086600301,
    0x115C008AC00308, 0x11700087400301, 0x11740087000300, 0x11780088600306, 0x11D8008E80030F, 0x11DC008EA0030F,
    0x13040082C00306, 0x13080086C00306, 0x13400082000306, 0x13440086000306, 0x13480082000308, 0x134C0086000308,
    0x13580082A00306, 0x135C0086A00306, 0x1368009B000308, 0x136C009B200308, 0x13700082C00308, 0x13740086C00308,
    0x13780082E00308, 0x137C0086E00308, 0x13880083000304, 0x138C0087000304, 0x13900083000308, 0x13940087000308,
    0x13980083C00308, 0x139C0087C00308, 0x13A8009D000308, 0x13AC009D200308, 0x13B00085A00308, 0x13B40089A00308,
    0x13B80084600304, 0x13BC0088600304, 0x13C00084600308, 0x13C40088600308, 0x13C8008460030B, 0x13CC008860030B,
    0x13D00084E00308, 0x13D40088E00308, 0x13E00085600308, 0x13E40089600308, 0x188800C4E00653, 0x188C00C4E00654,
    0x189000C9000654, 0x189400C4E00655, 0x189800C9400654, 0x1B0000DAA00654, 0x1B0800D8200654, 0x1B4C00DA400654,
    0x24A4012500093C, 0x24C4012600093C, 0x24D0012660093C, 0x25600122A0093C, 0x25640122C0093C, 0x25680122E0093C,
    0x256C012380093C, 0x2570012420093C, 0x2574012440093C, 0x2578012560093C, 0x257C0125E0093C, 0x272C0138E009BE,
    0x27300138E009D7, 0x277001342009BC, 0x277401344009BC, 0x277C0135E009BC, 0x28CC0146400A3C, 0x28D80147000A3C,
    0x29640142C00A3C, 0x29680142E00A3C, 0x296C0143800A3C, 0x29780145600A3C, 0x2D200168E00B56, 0x2D2C0168E00B3E,
    0x2D300168E00B57, 0x2D700164200B3C, 0x2D740164400B3C, 0x2E500172400BD7, 0x2F280178C00BBE, 0x2F2C0178E00BBE,
    0x2F300178C00BD7, 0x31200188C00C56, 0x33000197E00CD5, 0x331C0198C00CD5, 0x33200198C00CD6, 0x33280198C00CC2,
    0x332C0199400CD5, 0x352801A8C00D3E, 0x352C01A8E00D3E, 0x353001A8C00D57, 0x376801BB200DCA, 0x377001BB200DCF,
    0x377401BB800DCA, 0x377801BB200DDF, 0x3D0C01E8400FB7, 0x3D3401E9800FB7, 0x3D4801EA200FB7, 0x3D5C01EAC00FB7,
    0x3D7001EB600FB7, 0x3DA401E8000FB5, 0x3DCC01EE200F72, 0x3DD401EE200F74, 0x3DD801F6400F80, 0x3DE001F6600F80,
    0x3E0401EE200F80, 0x3E4C01F2400FB7, 0x3E7401F3800FB7, 0x3E8801F4200FB7, 0x3E9C01F4C00FB7, 0x3EB001F5600FB7,
    0x3EE401F2000FB5, 0x40980204A0102E, 0x6C180360A01B35, 0x6C200360E01B35, 0x6C280361201B35, 0x6C300361601B35,
    0x6C380361A01B35, 0x6C480362201B35, 0x6CEC0367401B35, 0x6CF40367801B35, 0x6D000367C01B35, 0x6D040367E01B35,
    0x6D0C0368401B35, 0x78000008200325, 0x7804000C200325, 0x78080008400307, 0x780C000C400307, 0x78100008400323,
    0x7814000C400323, 0x78180008400331, 0x781C000C400331, 0x78200018E00301, 0x7824001CE00301, 0x78280008800307,
    0x782C000C800307, 0x78300008800323, 0x7834000C800323, 0x78380008800331, 0x783C000C800331, 0x78400008800327,
    0x7844000C800327, 0x7848000880032D, 0x784C000C80032D, 0x78500022400300, 0x78540022600300, 0x78580022400301,
    0x785C0022600301, 0x78600008A0032D, 0x7864000CA0032D, 0x78680008A00330, 0x786C000CA00330, 0x78700045000306,
    0x78740045200306, 0x78780008C00307, 0x787C000CC00307, 0x78800008E00304, 0x7884000CE00304, 0x78880009000307,
    0x788C000D000307, 0x78900009000323, 0x7894000D000323, 0x78980009000308, 0x789C000D000308, 0x78A00009000327,
    0x78A4000D000327, 0x78A8000900032E, 0x78AC000D00032E, 0x78B00009200330, 0x78B4000D200330, 0x78B80019E00301,
    0x78BC001DE00301, 0x78C00009600301, 0x78C4000D600301, 0x78C80009600323, 0x78CC000D600323, 0x78D00009600331,
    0x78D4000D600331, 0x78D80009800323, 0x78DC000D800323, 0x78E003C6C00304, 0x78E403C6E00304, 0x78E80009800331,
    0x78EC000D800331, 0x78F0000980032D, 0x78F4000D80032D, 0x78F80009A00301, 0x78FC000DA00301, 0x79000009A00307,
    0x7904000DA00307, 0x79080009A00323, 0x790C000DA00323, 0x79100009C00307, 0x7914000DC00307, 0x79180009C00323,
    0x791C000DC00323, 0x79200009C00331, 0x7924000DC00331, 0x79280009C0032D, 0x792C000DC0032D, 0x7930001AA00301,
    0x7934001EA00301, 0x7938001AA00308, 0x793C001EA00308, 0x79400029800300, 0x79440029A00300, 0x79480029800301,
    0x794C0029A00301, 0x7950000A000301, 0x7954000E000301, 0x7958000A000307, 0x795C000E000307, 0x7960000A400307,
    0x7964000E400307, 0x7968000A400323, 0x796C000E400323, 0x797003CB400304, 0x797403CB600304, 0x7978000A400331,
    0x797C000E400331, 0x7980000A600307, 0x7984000E600307, 0x7988000A600323, 0x798C000E600323, 0x7990002B400307,
    0x7994002B600307, 0x7998002C000307, 0x799C002C200307, 0x79A003CC400307, 0x79A403CC600307, 0x79A8000A800307,
    0x79AC000E800307, 0x79B0000A800323, 0x79B4000E800323, 0x79B8000A800331, 0x79BC000E800331, 0x79C0000A80032D,
    0x79C4000E80032D, 0x79C8000AA00324, 0x79CC000EA00324, 0x79D0000AA00330, 0x79D4000EA00330, 0x79D8000AA0032D,
    0x79DC000EA0032D, 0x79E0002D000301, 0x79E4002D200301, 0x79E8002D400308, 0x79EC002D600308, 0x79F0000AC00303,
    0x79F4000EC00303, 0x79F8000AC00323, 0x79FC000EC00323, 0x7A00000AE00300, 0x7A04000EE00300, 0x7A08000AE00301,
    0x7A0C000EE00301, 0x7A10000AE00308, 0x7A14000EE00308, 0x7A18000AE00307, 0x7A1C000EE00307, 0x7A20000AE00323,
    0x7A24000EE00323, 0x7A28000B000307, 0x7A2C000F000307, 0x7A30000B000308, 0x7A34000F000308, 0x7A38000B200307,
    0x7A3C000F200307, 0x7A40000B400302, 0x7A44000F400302, 0x7A48000B400323, 0x7A4C000F400323, 0x7A50000B400331,
    0x7A54000F400331, 0x7A58000D000331, 0x7A5C000E800308, 0x7A60000EE0030A, 0x7A64000F20030A, 0x7A6C002FE00307,
    0x7A800008200323, 0x7A84000C200323, 0x7A880008200309, 0x7A8C000C200309, 0x7A900018400301, 0x7A94001C400301,
    0x7A980018400300, 0x7A9C001C400300, 0x7AA00018400309, 0x7AA4001C400309, 0x7AA80018400303, 0x7AAC001C400303,
    0x7AB003D4000302, 0x7AB403D4200302, 0x7AB80020400301, 0x7ABC0020600301, 0x7AC00020400300, 0x7AC40020600300,
    0x7AC80020400309, 0x7ACC0020600309, 0x7AD00020400303, 0x7AD40020600303, 0x7AD803D4000306, 0x7ADC03D4200306,
    0x7AE00008A00323, 0x7AE4000CA00323, 0x7AE80008A00309, 0x7AEC000CA00309, 0x7AF00008A00303, 0x7AF4000CA00303,
    0x7AF80019400301, 0x7AFC001D400301, 0x7B000019400300, 0x7B04001D400300, 0x7B080019400309, 0x7B0C001D400309,
    0x7B100019400303, 0x7B14001D400303, 0x7B1803D7000302, 0x7B1C03D7200302, 0x7B200009200309, 0x7B24000D200309,
    0x7B280009200323, 0x7B2C000D200323, 0x7B300009E00323, 0x7B34000DE00323, 0x7B380009E00309, 0x7B3C000DE00309,
    0x7B40001A800301, 0x7B44001E800301, 0x7B48001A800300, 0x7B4C001E800300, 0x7B50001A800309, 0x7B54001E800309,
    0x7B58001A800303, 0x7B5C001E800303, 0x7B6003D9800302, 0x7B6403D9A00302, 0x7B680034000301, 0x7B6C0034200301,
    0x7B700034000300, 0x7B740034200300, 0x7B780034000309, 0x7B7C0034200309, 0x7B800034000303, 0x7B840034200303,
    0x7B880034000323, 0x7B8C0034200323, 0x7B90000AA00323, 0x7B94000EA00323, 0x7B98000AA00309, 0x7B9C000EA00309,
    0x7BA00035E00301, 0x7BA40036000301, 0x7BA80035E00300, 0x7BAC0036000300, 0x7BB00035E00309, 0x7BB40036000309,
    0x7BB80035E00303, 0x7BBC0036000303, 0x7BC00035E00323, 0x7BC40036000323, 0x7BC8000B200300, 0x7BCC000F200300,
    0x7BD0000B200323, 0x7BD4000F200323, 0x7BD8000B200309, 0x7BDC000F200309, 0x7BE0000B200303, 0x7BE4000F200303,
    0x7C000076200313, 0x7C040076200314, 0x7C0803E0000300, 0x7C0C03E0200300, 0x7C1003E0000301, 0x7C1403E0200301,
    0x7C1803E0000342, 0x7C1C03E0200342, 0x7C200072200313, 0x7C240072200314, 0x7C2803E1000300, 0x7C2C03E1200300,
    0x7C3003E1000301, 0x7C3403E1200301, 0x7C3803E1000342, 0x7C3C03E1200342, 0x7C400076A00313, 0x7C440076A00314,
    0x7C4803E2000300, 0x7C4C03E2200300, 0x7C5003E2000301, 0x7C5403E2200301, 0x7C600072A00313, 0x7C640072A00314,
    0x7C6803E3000300, 0x7C6C03E3200300, 0x7C7003E3000301, 0x7C7403E3200301, 0x7C800076E00313, 0x7C840076E00314,
    0x7C8803E4000300, 0x7C8C03E4200300, 0x7C9003E4000301, 0x7C9403E4200301, 0x7C9803E4000342, 0x7C9C03E4200342,
    0x7CA00072E00313, 0x7CA40072E00314, 0x7CA803E5000300, 0x7CAC03E5200300, 0x7CB003E5000301, 0x7CB403E5200301,
    0x7CB803E5000342, 0x7CBC03E5200342, 0x7CC00077200313, 0x7CC40077200314, 0x7CC803E6000300, 0x7CCC03E6200300,
    0x7CD003E6000301, 0x7CD403E6200301, 0x7CD803E6000342, 0x7CDC03E6200342, 0x7CE00073200313, 0x7CE40073200314,
    0x7CE803E7000300, 0x7CEC03E7200300, 0x7CF003E7000301, 0x7CF403E7200301, 0x7CF803E7000342, 0x7CFC03E7200342,
    0x7D000077E00313, 0x7D040077E00314, 0x7D0803E8000300, 0x7D0C03E8200300, 0x7D1003E8000301, 0x7D1403E8200301,
    0x7D200073E00313, 0x7D240073E00314, 0x7D2803E9000300, 0x7D2C03E9200300, 0x7D3003E9000301, 0x7D3403E9200301,
    0x7D400078A00313, 0x7D440078A00314, 0x7D4803EA000300, 0x7D4C03EA200300, 0x7D5003EA000301, 0x7D5403EA200301,
    0x7D5803EA000342, 0x7D5C03EA200342, 0x7D640074A00314, 0x7D6C03EB200300, 0x7D7403EB200301, 0x7D7C03EB200342,
    0x7D800079200313, 0x7D840079200314, 0x7D8803EC000300, 0x7D8C03EC200300, 0x7D9003EC000301, 0x7D9403EC200301,
    0x7D9803EC000342, 0x7D9C03EC200342, 0x7DA00075200313, 0x7DA40075200314, 0x7DA803ED000300, 0x7DAC03ED200300,
    0x7DB003ED000301, 0x7DB403ED200301, 0x7DB803ED000342, 0x7DBC03ED200342, 0x7DC00076200300, 0x7DC80076A00300,
    0x7DD00076E00300, 0x7DD80077200300, 0x7DE00077E00300, 0x7DE80078A00300, 0x7DF00079200300, 0x7E0003E0000345,
    0x7E0403E0200345, 0x7E0803E0400345, 0x7E0C03E0600345, 0x7E1003E0800345, 0x7E1403E0A00345, 0x7E1803E0C00345,
    0x7E1C03E0E00345, 0x7E2003E1000345, 0x7E2403E1200345, 0x7E2803E1400345, 0x7E2C03E1600345, 0x7E3003E1800345,
    0x7E3403E1A00345, 0x7E3803E1C00345, 0x7E3C03E1E00345, 0x7E4003E4000345, 0x7E4403E4200345, 0x7E4803E4400345,
    0x7E4C03E4600345, 0x7E5003E4800345, 0x7E5403E4A00345, 0x7E5803E4C00345, 0x7E5C03E4E00345, 0x7E6003E5000345,
    0x7E6403E5200345, 0x7E6803E5400345, 0x7E6C03E5600345, 0x7E7003E5800345, 0x7E7403E5A00345, 0x7E7803E5C00345,
    0x7E7C03E5E00345, 0x7E8003EC000345, 0x7E8403EC200345, 0x7E8803EC400345, 0x7E8C03EC600345, 0x7E9003EC800345,
    0x7E9403ECA00345, 0x7E9803ECC00345, 0x7E9C03ECE00345, 0x7EA003ED000345, 0x7EA403ED200345, 0x7EA803ED400345,
    0x7EAC03ED600345, 0x7EB003ED800345, 0x7EB403EDA00345, 0x7EB803EDC00345, 0x7EBC03EDE00345, 0x7EC00076200306,
    0x7EC40076200304, 0x7EC803EE000345, 0x7ECC0076200345, 0x7ED00075800345, 0x7ED80076200342, 0x7EDC03F6C00345,
    0x7EE00072200306, 0x7EE40072200304, 0x7EE80072200300, 0x7EF00072200345, 0x7F040015000342, 0x7F0803EE800345,
    0x7F0C0076E00345, 0x7F100075C00345, 0x7F180076E00342, 0x7F1C03F8C00345, 0x7F200072A00300, 0x7F280072E00300,
    0x7F300072E00345, 0x7F3403F7E00300, 0x7F3803F7E00301, 0x7F3C03F7E00342, 0x7F400077200306, 0x7F440077200304,
    0x7F480079400300, 0x7F580077200342, 0x7F5C0079400342, 0x7F600073200306, 0x7F640073200304, 0x7F680073200300,
    0x7F7403FFC00300, 0x7F7803FFC00301, 0x7F7C03FFC00342, 0x7F800078A00306, 0x7F840078A00304, 0x7F880079600300,
    0x7F900078200313, 0x7F940078200314, 0x7F980078A00342, 0x7F9C0079600342, 0x7FA00074A00306, 0x7FA40074A00304,
    0x7FA80074A00300, 0x7FB00074200314, 0x7FB40015000300, 0x7FC803EF800345, 0x7FCC0079200345, 0x7FD00079C00345,
    0x7FD80079200342, 0x7FDC03FEC00345, 0x7FE00073E00300, 0x7FE80075200300, 0x7FF00075200345, 0x86680432000338,
    0x866C0432400338, 0x86B80432800338, 0x8734043A000338, 0x8738043A800338, 0x873C043A400338, 0x88100440600338,
    0x88240441000338, 0x88300441600338, 0x88900444600338, 0x88980444A00338, 0x89040447800338, 0x89100448600338,
    0x891C0448A00338, 0x89240449000338, 0x89800007A00338, 0x8988044C200338, 0x89B40449A00338, 0x89B80007800338,
    0x89BC0007C00338, 0x89C0044C800338, 0x89C4044CA00338, 0x89D0044E400338, 0x89D4044E600338, 0x89E0044EC00338,
    0x89E4044EE00338, 0x8A00044F400338, 0x8A04044F600338, 0x8A100450400338, 0x8A140450600338, 0x8A200450C00338,
    0x8A240450E00338, 0x8AB00454400338, 0x8AB40455000338, 0x8AB80455200338, 0x8ABC0455600338, 0x8B80044F800338,
    0x8B84044FA00338, 0x8B880452200338, 0x8B8C0452400338, 0x8BA80456400338, 0x8BAC0456600338, 0x8BB00456800338,
    0x8BB40456A00338, 0xAB70055BA00338, 0xC1300609603099, 0xC1380609A03099, 0xC1400609E03099, 0xC148060A203099,
    0xC150060A603099, 0xC158060AA03099, 0xC160060AE03099, 0xC168060B203099, 0xC170060B603099, 0xC178060BA03099,
    0xC180060BE03099, 0xC188060C203099, 0xC194060C803099, 0xC19C060CC03099, 0xC1A4060D003099, 0xC1C0060DE03099,
    0xC1C4060DE0309A, 0xC1CC060E403099, 0xC1D0060E40309A, 0xC1D8060EA03099, 0xC1DC060EA0309A, 0xC1E4060F003099,
    0xC1E8060F00309A, 0xC1F0060F603099, 0xC1F4060F60309A, 0xC2500608C03099, 0xC2780613A03099, 0xC2B00615603099,
    0xC2B80615A03099, 0xC2C00615E03099, 0xC2C80616203099, 0xC2D00616603099, 0xC2D80616A03099, 0xC2E00616E03099,
    0xC2E80617203099, 0xC2F00617603099, 0xC2F80617A03099, 0xC3000617E03099, 0xC3080618203099, 0xC3140618803099,
    0xC31C0618C03099, 0xC3240619003099, 0xC3400619E03099, 0xC3440619E0309A, 0xC34C061A403099, 0xC350061A40309A,
    0xC358061AA03099, 0xC35C061AA0309A, 0xC364061B003099, 0xC368061B00309A, 0xC370061B603099, 0xC374061B60309A,
    0xC3D00614C03099, 0xC3DC061DE03099, 0xC3E0061E003099, 0xC3E4061E203099, 0xC3E8061E403099, 0xC3F8061FA03099,
    0x3EC7400BB2005B4, 0x3EC7C00BE4005B7, 0x3ECA800BD2005C1, 0x3ECAC00BD2005C2, 0x3ECB01F692005C1, 0x3ECB41F692005C2,
    0x3ECB800BA0005B7, 0x3ECBC00BA0005B8, 0x3ECC000BA0005BC, 0x3ECC400BA2005BC, 0x3ECC800BA4005BC, 0x3ECCC00BA6005BC,
    0x3ECD000BA8005BC, 0x3ECD400BAA005BC, 0x3ECD800BAC005BC, 0x3ECE000BB0005BC, 0x3ECE400BB2005BC, 0x3ECE800BB4005BC,
    0x3ECEC00BB6005BC, 0x3ECF000BB8005BC, 0x3ECF800BBC005BC, 0x3ED0000BC0005BC, 0x3ED0400BC2005BC, 0x3ED0C00BC6005BC,
    0x3ED1000BC8005BC, 0x3ED1800BCC005BC, 0x3ED1C00BCE005BC, 0x3ED2000BD0005BC, 0x3ED2400BD2005BC, 0x3ED2800BD4005BC,
    0x3ED2C00BAA005B9, 0x3ED3000BA2005BF, 0x3ED3400BB6005BF, 0x3ED3800BC8005BF, 0x4426822132110BA, 0x4427022136110BA,
    0x442AC2214A110BA, 0x444B82226211127, 0x444BC2226411127, 0x44D2C2268E1133E, 0x44D302268E11357, 0x452EC22972114BA,
    0x452F022972114B0, 0x452F822972114BD, 0x456E822B70115AF, 0x456EC22B72115AF, 0x464E02326A11930, 0x745783A2AE1D165,
    0x7457C3A2B01D165, 0x745803A2BE1D16E, 0x745843A2BE1D16F, 0x745883A2BE1D170, 0x7458C3A2BE1D171, 0x745903A2BE1D172,
    0x746EC3A3721D165, 0x746F03A3741D165, 0x746F43A3761D16E, 0x746F83A3781D16E, 0x746FC3A3761D16F, 0x747003A3781D16F,
];

#[rustfmt::skip]
const NFC_COMP: &[u64] = &[
    0xF0006700226E, 0xF40067002260, 0xF8006700226F, 0x10400600000C0, 0x10400602000C1, 0x10400604000C2,
    0x10400606000C3, 0x1040060800100, 0x1040060C00102, 0x1040060E00226, 0x10400610000C4, 0x1040061201EA2,
    0x10400614000C5, 0x10400618001CD, 0x1040061E00200, 0x1040062200202, 0x1040064601EA0, 0x1040064A01E00,
    0x1040065000104, 0x1080060E01E02, 0x1080064601E04, 0x1080066201E06, 0x10C0060200106, 0x10C0060400108,
    0x10C0060E0010A, 0x10C006180010C, 0x10C0064E000C7, 0x1100060E01E0A, 0x110006180010E, 0x1100064601E0C,
    0x1100064E01E10, 0x1100065A01E12, 0x1100066201E0E, 0x11400600000C8, 0x11400602000C9, 0x11400604000CA,
    0x1140060601EBC, 0x1140060800112, 0x1140060C00114, 0x1140060E00116, 0x11400610000CB, 0x1140061201EBA,
    0x114006180011A, 0x1140061E00204, 0x1140062200206, 0x1140064601EB8, 0x1140064E00228, 0x1140065000118,
    0x1140065A01E18, 0x1140066001E1A, 0x1180060E01E1E, 0x11C00602001F4, 0x11C006040011C, 0x11C0060801E20,
    0x11C0060C0011E, 0x11C0060E00120, 0x11C00618001E6, 0x11C0064E00122, 0x1200060400124, 0x1200060E01E22,
    0x1200061001E26, 0x120006180021E, 0x1200064601E24, 0x1200064E01E28, 0x1200065C01E2A, 0x12400600000CC,
    0x12400602000CD, 0x12400604000CE, 0x1240060600128, 0x124006080012A, 0x1240060C0012C, 0x1240060E00130,
    0x12400610000CF, 0x1240061201EC8, 0x12400618001CF, 0x1240061E00208, 0x124006220020A, 0x1240064601ECA,
    0x124006500012E, 0x1240066001E2C, 0x1280060400134, 0x12C0060201E30, 0x12C00618001E8, 0x12C0064601E32,
    0x12C0064E00136, 0x12C0066201E34, 0x1300060200139, 0x130006180013D, 0x1300064601E36, 0x1300064E0013B,
    0x1300065A01E3C, 0x1300066201E3A, 0x1340060201E3E, 0x1340060E01E40, 0x1340064601E42, 0x13800600001F8,
    0x1380060200143, 0x13800606000D1, 0x1380060E01E44, 0x1380061800147, 0x1380064601E46, 0x1380064E00145,
    0x1380065A01E4A, 0x1380066201E48, 0x13C00600000D2, 0x13C00602000D3, 0x13C00604000D4, 0x13C00606000D5,
    0x13C006080014C, 0x13C0060C0014E, 0x13C0060E0022E, 0x13C00610000D6, 0x13C0061201ECE, 0x13C0061600150,
    0x13C00618001D1, 0x13C0061E0020C, 0x13C006220020E, 0x13C00636001A0, 0x13C0064601ECC, 0x13C00650001EA,
    0x1400060201E54, 0x1400060E01E56, 0x1480060200154, 0x1480060E01E58, 0x1480061800158, 0x1480061E00210,
    0x1480062200212, 0x1480064601E5A, 0x1480064E00156, 0x1480066201E5E, 0x14C006020015A, 0x14C006040015C,
    0x14C0060E01E60, 0x14C0061800160, 0x14C0064601E62, 0x14C0064C00218, 0x14C0064E0015E, 0x1500060E01E6A,
    0x1500061800164, 0x1500064601E6C, 0x1500064C0021A, 0x1500064E00162, 0x1500065A01E70, 0x1500066201E6E,
    0x15400600000D9, 0x15400602000DA, 0x15400604000DB, 0x1540060600168, 0x154006080016A, 0x1540060C0016C,
    0x15400610000DC, 0x1540061201EE6, 0x154006140016E, 0x1540061600170, 0x15400618001D3, 0x1540061E00214,
    0x1540062200216, 0x15400636001AF, 0x1540064601EE4, 0x1540064801E72, 0x1540065000172, 0x1540065A01E76,
    0x1540066001E74, 0x1580060601E7C, 0x1580064601E7E, 0x15C0060001E80, 0x15C0060201E82, 0x15C0060400174,
    0x15C0060E01E86, 0x15C0061001E84, 0x15C0064601E88, 0x1600060E01E8A, 0x1600061001E8C, 0x1640060001EF2,
    0x16400602000DD, 0x1640060400176, 0x1640060601EF8, 0x1640060800232, 0x1640060E01E8E, 0x1640061000178,
    0x1640061201EF6, 0x1640064601EF4, 0x1680060200179, 0x1680060401E90, 0x1680060E0017B, 0x168006180017D,
    0x1680064601E92, 0x1680066201E94, 0x18400600000E0, 0x18400602000E1, 0x18400604000E2, 0x18400606000E3,
    0x1840060800101, 0x1840060C00103, 0x1840060E00227, 0x18400610000E4, 0x1840061201EA3, 0x18400614000E5,
    0x18400618001CE, 0x1840061E00201, 0x1840062200203, 0x1840064601EA1, 0x1840064A01E01, 0x1840065000105,
    0x1880060E01E03, 0x1880064601E05, 0x1880066201E07, 0x18C0060200107, 0x18C0060400109, 0x18C0060E0010B,
    0x18C006180010D, 0x18C0064E000E7, 0x1900060E01E0B, 0x190006180010F, 0x1900064601E0D, 0x1900064E01E11,
    0x1900065A01E13, 0x1900066201E0F, 0x19400600000E8, 0x19400602000E9, 0x19400604000EA, 0x1940060601EBD,
    0x1940060800113, 0x1940060C00115, 0x1940060E00117, 0x19400610000EB, 0x1940061201EBB, 0x194006180011B,
    0x1940061E00205, 0x1940062200207, 0x1940064601EB9, 0x1940064E00229, 0x1940065000119, 0x1940065A01E19,
    0x1940066001E1B, 0x1980060E01E1F, 0x19C00602001F5, 0x19C006040011D, 0x19C0060801E21, 0x19C0060C0011F,
    0x19C0060E00121, 0x19C00618001E7, 0x19C0064E00123, 0x1A00060400125, 0x1A00060E01E23, 0x1A00061001E27,
    0x1A0006180021F, 0x1A00064601E25, 0x1A00064E01E29, 0x1A00065C01E2B, 0x1A00066201E96, 0x1A400600000EC,
    0x1A400602000ED, 0x1A400604000EE, 0x1A40060600129, 0x1A4006080012B, 0x1A40060C0012D, 0x1A400610000EF,
    0x1A40061201EC9, 0x1A400618001D0, 0x1A40061E00209, 0x1A4006220020B, 0x1A40064601ECB, 0x1A4006500012F,
    0x1A40066001E2D, 0x1A80060400135, 0x1A800618001F0, 0x1AC0060201E31, 0x1AC00618001E9, 0x1AC0064601E33,
    0x1AC0064E00137, 0x1AC0066201E35, 0x1B0006020013A, 0x1B0006180013E, 0x1B00064601E37, 0x1B00064E0013C,
    0x1B00065A01E3D, 0x1B00066201E3B, 0x1B40060201E3F, 0x1B40060E01E41, 0x1B40064601E43, 0x1B800600001F9,
    0x1B80060200144, 0x1B800606000F1, 0x1B80060E01E45, 0x1B80061800148, 0x1B80064601E47, 0x1B80064E00146,
    0x1B80065A01E4B, 0x1B80066201E49, 0x1BC00600000F2, 0x1BC00602000F3, 0x1BC00604000F4, 0x1BC00606000F5,
    0x1BC006080014D, 0x1BC0060C0014F, 0x1BC0060E0022F, 0x1BC00610000F6, 0x1BC0061201ECF, 0x1BC0061600151,
    0x1BC00618001D2, 0x1BC0061E0020D, 0x1BC006220020F, 0x1BC00636001A1, 0x1BC0064601ECD, 0x1BC00650001EB,
    0x1C00060201E55, 0x1C00060E01E57, 0x1C80060200155, 0x1C80060E01E59, 0x1C80061800159, 0x1C80061E00211,
    0x1C80062200213, 0x1C80064601E5B, 0x1C80064E00157, 0x1C80066201E5F, 0x1CC006020015B, 0x1CC006040015D,
    0x1CC0060E01E61, 0x1CC0061800161, 0x1CC0064601E63, 0x1CC0064C00219, 0x1CC0064E0015F, 0x1D00060E01E6B,
    0x1D00061001E97, 0x1D00061800165, 0x1D00064601E6D, 0x1D00064C0021B, 0x1D00064E00163, 0x1D00065A01E71,
    0x1D00066201E6F, 0x1D400600000F9, 0x1D400602000FA, 0x1D400604000FB, 0x1D40060600169, 0x1D4006080016B,
    0x1D40060C0016D, 0x1D400610000FC, 0x1D40061201EE7, 0x1D4006140016F, 0x1D40061600171, 0x1D400618001D4,
    0x1D40061E00215, 0x1D40062200217, 0x1D400636001B0, 0x1D40064601EE5, 0x1D40064801E73, 0x1D40065000173,
    0x1D40065A01E77, 0x1D40066001E75, 0x1D80060601E7D, 0x1D80064601E7F, 0x1DC0060001E81, 0x1DC0060201E83,
    0x1DC0060400175, 0x1DC0060E01E87, 0x1DC0061001E85, 0x1DC0061401E98, 0x1DC0064601E89, 0x1E00060E01E8B,
    0x1E00061001E8D, 0x1E40060001EF3, 0x1E400602000FD, 0x1E40060400177, 0x1E40060601EF9, 0x1E40060800233,
    0x1E40060E01E8F, 0x1E400610000FF, 0x1E40061201EF7, 0x1E40061401E99, 0x1E40064601EF5, 0x1E8006020017A,
    0x1E80060401E91, 0x1E80060E0017C, 0x1E8006180017E, 0x1E80064601E93, 0x1E80066201E95, 0x2A00060001FED,
    0x2A00060200385, 0x2A00068401FC1, 0x3080060001EA6, 0x3080060201EA4, 0x3080060601EAA, 0x3080061201EA8,
    0x31000608001DE, 0x31400602001FA, 0x31800602001FC, 0x31800608001E2, 0x31C0060201E08, 0x3280060001EC0,
    0x3280060201EBE, 0x3280060601EC4, 0x3280061201EC2, 0x33C0060201E2E, 0x3500060001ED2, 0x3500060201ED0,
    0x3500060601ED6, 0x3500061201ED4, 0x3540060201E4C, 0x354006080022C, 0x3540061001E4E, 0x358006080022A,
    0x36000602001FE, 0x37000600001DB, 0x37000602001D7, 0x37000608001D5, 0x37000618001D9, 0x3880060001EA7,
    0x3880060201EA5, 0x3880060601EAB, 0x3880061201EA9, 0x39000608001DF, 0x39400602001FB, 0x39800602001FD,
    0x39800608001E3, 0x39C0060201E09, 0x3A80060001EC1, 0x3A80060201EBF, 0x3A80060601EC5, 0x3A80061201EC3,
    0x3BC0060201E2F, 0x3D00060001ED3, 0x3D00060201ED1, 0x3D00060601ED7, 0x3D00061201ED5, 0x3D40060201E4D,
    0x3D4006080022D, 0x3D40061001E4F, 0x3D8006080022B, 0x3E000602001FF, 0x3F000600001DC, 0x3F000602001D8,
    0x3F000608001D6, 0x3F000618001DA, 0x4080060001EB0, 0x4080060201EAE, 0x4080060601EB4, 0x4080061201EB2,
    0x40C0060001EB1, 0x40C0060201EAF, 0x40C0060601EB5, 0x40C0061201EB3, 0x4480060001E14, 0x4480060201E16,
    0x44C0060001E15, 0x44C0060201E17, 0x5300060001E50, 0x5300060201E52, 0x5340060001E51, 0x5340060201E53,
    0x5680060E01E64, 0x56C0060E01E65, 0x5800060E01E66, 0x5840060E01E67, 0x5A00060201E78, 0x5A40060201E79,
    0x5A80061001E7A, 0x5AC0061001E7B, 0x5FC0060E01E9B, 0x6800060001EDC, 0x6800060201EDA, 0x6800060601EE0,
    0x6800061201EDE, 0x6800064601EE2, 0x6840060001EDD, 0x6840060201EDB, 0x6840060601EE1, 0x6840061201EDF,
    0x6840064601EE3, 0x6BC0060001EEA, 0x6BC0060201EE8, 0x6BC0060601EEE, 0x6BC0061201EEC, 0x6BC0064601EF0,
    0x6C00060001EEB, 0x6C00060201EE9, 0x6C00060601EEF, 0x6C00061201EED, 0x6C00064601EF1, 0x6DC00618001EE,
    0x7A800608001EC, 0x7AC00608001ED, 0x89800608001E0, 0x89C00608001E1, 0x8A00060C01E1C, 0x8A40060C01E1D,
    0x8B80060800230, 0x8BC0060800231, 0xA4800618001EF, 0xE440060001FBA, 0xE440060200386, 0xE440060801FB9,
    0xE440060C01FB8, 0xE440062601F08, 0xE440062801F09, 0xE440068A01FBC, 0xE540060001FC8, 0xE540060200388,
    0xE540062601F18, 0xE540062801F19, 0xE5C0060001FCA, 0xE5C0060200389, 0xE5C0062601F28, 0xE5C0062801F29,
    0xE5C0068A01FCC, 0xE640060001FDA, 0xE64006020038A, 0xE640060801FD9, 0xE640060C01FD8, 0xE6400610003AA,
    0xE640062601F38, 0xE640062801F39, 0xE7C0060001FF8, 0xE7C006020038C, 0xE7C0062601F48, 0xE7C0062801F49,
    0xE840062801FEC, 0xE940060001FEA, 0xE94006020038E, 0xE940060801FE9, 0xE940060C01FE8, 0xE9400610003AB,
    0xE940062801F59, 0xEA40060001FFA, 0xEA4006020038F, 0xEA40062601F68, 0xEA40062801F69, 0xEA40068A01FFC,
    0xEB00068A01FB4, 0xEB80068A01FC4, 0xEC40060001F70, 0xEC400602003AC, 0xEC40060801FB1, 0xEC40060C01FB0,
    0xEC40062601F00, 0xEC40062801F01, 0xEC40068401FB6, 0xEC40068A01FB3, 0xED40060001F72, 0xED400602003AD,
    0xED40062601F10, 0xED40062801F11, 0xEDC0060001F74, 0xEDC00602003AE, 0xEDC0062601F20, 0xEDC0062801F21,
    0xEDC0068401FC6, 0xEDC0068A01FC3, 0xEE40060001F76, 0xEE400602003AF, 0xEE40060801FD1, 0xEE40060C01FD0,
    0xEE400610003CA, 0xEE40062601F30, 0xEE40062801F31, 0xEE40068401FD6, 0xEFC0060001F78, 0xEFC00602003CC,
    0xEFC0062601F40, 0xEFC0062801F41, 0xF040062601FE4, 0xF040062801FE5, 0xF140060001F7A, 0xF1400602003CD,
    0xF140060801FE1, 0xF140060C01FE0, 0xF1400610003CB, 0xF140062601F50, 0xF140062801F51, 0xF140068401FE6,
    0xF240060001F7C, 0xF2400602003CE, 0xF240062601F60, 0xF240062801F61, 0xF240068401FF6, 0xF240068A01FF3,
    0xF280060001FD2, 0xF280060200390, 0xF280068401FD7, 0xF2C0060001FE2, 0xF2C00602003B0, 0xF2C0068401FE7,
    0xF380068A01FF4, 0xF4800602003D3, 0xF4800610003D4, 0x10180061000407, 0x10400060C004D0, 0x104000610004D2,
    0x104C0060200403, 0x10540060000400, 0x10540060C004D6, 0x10540061000401, 0x10580060C004C1, 0x105800610004DC,
    0x105C00610004DE, 0x1060006000040D, 0x106000608004E2, 0x10600060C00419, 0x106000610004E4, 0x1068006020040C,
    0x107800610004E6, 0x108C00608004EE, 0x108C0060C0040E, 0x108C00610004F0, 0x108C00616004F2, 0x109C00610004F4,
    0x10AC00610004F8, 0x10B400610004EC, 0x10C00060C004D1, 0x10C000610004D3, 0x10CC0060200453, 0x10D40060000450,
    0x10D40060C004D7, 0x10D40061000451, 0x10D80060C004C2, 0x10D800610004DD, 0x10DC00610004DF, 0x10E0006000045D,
    0x10E000608004E3, 0x10E00060C00439, 0x10E000610004E5, 0x10E8006020045C, 0x10F800610004E7, 0x110C00608004EF,
    0x110C0060C0045E, 0x110C00610004F1, 0x110C00616004F3, 0x111C00610004F5, 0x112C00610004F9, 0x113400610004ED,
    0x11580061000457, 0x11D00061E00476, 0x11D40061E00477, 0x136000610004DA, 0x136400610004DB, 0x13A000610004EA,
    0x13A400610004EB, 0x189C00CA600622, 0x189C00CA800623, 0x189C00CAA00625, 0x192000CA800624, 0x192800CA800626,
    0x1B0400CA8006C2, 0x1B4800CA8006D3, 0x1B5400CA8006C0, 0x24A00127800929, 0x24C00127800931, 0x24CC0127800934,
    0x271C0137C009CB, 0x271C013AE009CC, 0x2D1C0167C00B4B, 0x2D1C016AC00B48, 0x2D1C016AE00B4C, 0x2E48017AE00B94,
    0x2F180177C00BCA, 0x2F18017AE00BCC, 0x2F1C0177C00BCB, 0x3118018AC00C48, 0x32FC019AA00CC0, 0x33180198400CCA,
    0x3318019AA00CC7, 0x3318019AC00CC8, 0x3328019AA00CCB, 0x351801A7C00D4A, 0x351801AAE00D4C, 0x351C01A7C00D4B,
    0x376401B9400DDA, 0x376401B9E00DDC, 0x376401BBE00DDE, 0x377001B9400DDD, 0x40940205C01026, 0x6C140366A01B06,
    0x6C1C0366A01B08, 0x6C240366A01B0A, 0x6C2C0366A01B0C, 0x6C340366A01B0E, 0x6C440366A01B12, 0x6CE80366A01B3B,
    0x6CF00366A01B3D, 0x6CF80366A01B40, 0x6CFC0366A01B41, 0x6D080366A01B43, 0x78D80060801E38, 0x78DC0060801E39,
    0x79680060801E5C, 0x796C0060801E5D, 0x79880060E01E68, 0x798C0060E01E69, 0x7A800060401EAC, 0x7A800060C01EB6,
    0x7A840060401EAD, 0x7A840060C01EB7, 0x7AE00060401EC6, 0x7AE40060401EC7, 0x7B300060401ED8, 0x7B340060401ED9,
    0x7C000060001F02, 0x7C000060201F04, 0x7C000068401F06, 0x7C000068A01F80, 0x7C040060001F03, 0x7C040060201F05,
    0x7C040068401F07, 0x7C040068A01F81, 0x7C080068A01F82, 0x7C0C0068A01F83, 0x7C100068A01F84, 0x7C140068A01F85,
    0x7C180068A01F86, 0x7C1C0068A01F87, 0x7C200060001F0A, 0x7C200060201F0C, 0x7C200068401F0E, 0x7C200068A01F88,
    0x7C240060001F0B, 0x7C240060201F0D, 0x7C240068401F0F, 0x7C240068A01F89, 0x7C280068A01F8A, 0x7C2C0068A01F8B,
    0x7C300068A01F8C, 0x7C340068A01F8D, 0x7C380068A01F8E, 0x7C3C0068A01F8F, 0x7C400060001F12, 0x7C400060201F14,
    0x7C440060001F13, 0x7C440060201F15, 0x7C600060001F1A, 0x7C600060201F1C, 0x7C640060001F1B, 0x7C640060201F1D,
    0x7C800060001F22, 0x7C800060201F24, 0x7C800068401F26, 0x7C800068A01F90, 0x7C840060001F23, 0x7C840060201F25,
    0x7C840068401F27, 0x7C840068A01F91, 0x7C880068A01F92, 0x7C8C0068A01F93, 0x7C900068A01F94, 0x7C940068A01F95,
    0x7C980068A01F96, 0x7C9C0068A01F97, 0x7CA00060001F2A, 0x7CA00060201F2C, 0x7CA00068401F2E, 0x7CA00068A01F98,
    0x7CA40060001F2B, 0x7CA40060201F2D, 0x7CA40068401F2F, 0x7CA40068A01F99, 0x7CA80068A01F9A, 0x7CAC0068A01F9B,
    0x7CB00068A01F9C, 0x7CB40068A01F9D, 0x7CB80068A01F9E, 0x7CBC0068A01F9F, 0x7CC00060001F32, 0x7CC00060201F34,
    0x7CC00068401F36, 0x7CC40060001F33, 0x7CC40060201F35, 0x7CC40068401F37, 0x7CE00060001F3A, 0x7CE00060201F3C,
    0x7CE00068401F3E, 0x7CE40060001F3B, 0x7CE40060201F3D, 0x7CE40068401F3F, 0x7D000060001F42, 0x7D000060201F44,
    0x7D040060001F43, 0x7D040060201F45, 0x7D200060001F4A, 0x7D200060201F4C, 0x7D240060001F4B, 0x7D240060201F4D,
    0x7D400060001F52, 0x7D400060201F54, 0x7D400068401F56, 0x7D440060001F53, 0x7D440060201F55, 0x7D440068401F57,
    0x7D640060001F5B, 0x7D640060201F5D, 0x7D640068401F5F, 0x7D800060001F62, 0x7D800060201F64, 0x7D800068401F66,
    0x7D800068A01FA0, 0x7D840060001F63, 0x7D840060201F65, 0x7D840068401F67, 0x7D840068A01FA1, 0x7D880068A01FA2,
    0x7D8C0068A01FA3, 0x7D900068A01FA4, 0x7D940068A01FA5, 0x7D980068A01FA6, 0x7D9C0068A01FA7, 0x7DA00060001F6A,
    0x7DA00060201F6C, 0x7DA00068401F6E, 0x7DA00068A01FA8, 0x7DA40060001F6B, 0x7DA40060201F6D, 0x7DA40068401F6F,
    0x7DA40068A01FA9, 0x7DA80068A01FAA, 0x7DAC0068A01FAB, 0x7DB00068A01FAC, 0x7DB40068A01FAD, 0x7DB80068A01FAE,
    0x7DBC0068A01FAF, 0x7DC00068A01FB2, 0x7DD00068A01FC2, 0x7DF00068A01FF2, 0x7ED80068A01FB7, 0x7EFC0060001FCD,
    0x7EFC0060201FCE, 0x7EFC0068401FCF, 0x7F180068A01FC7, 0x7FD80068A01FF7, 0x7FF80060001FDD, 0x7FF80060201FDE,
    0x7FF80068401FDF, 0x8640006700219A, 0x8648006700219B, 0x865000670021AE, 0x874000670021CD, 0x874800670021CF,
    0x875000670021CE, 0x880C0067002204, 0x88200067002209, 0x882C006700220C, 0x888C0067002224, 0x88940067002226,
    0x88F00067002241, 0x890C0067002244, 0x89140067002247, 0x89200067002249, 0x8934006700226D, 0x89840067002262,
    0x89900067002270, 0x89940067002271, 0x89C80067002274, 0x89CC0067002275, 0x89D80067002278, 0x89DC0067002279,
    0x89E80067002280, 0x89EC0067002281, 0x89F000670022E0, 0x89F400670022E1, 0x8A080067002284, 0x8A0C0067002285,
    0x8A180067002288, 0x8A1C0067002289, 0x8A4400670022E2, 0x8A4800670022E3, 0x8A8800670022AC, 0x8AA000670022AD,
    0x8AA400670022AE, 0x8AAC00670022AF, 0x8AC800670022EA, 0x8ACC00670022EB, 0x8AD000670022EC, 0x8AD400670022ED,
    0xC1180613203094, 0xC12C061320304C, 0xC134061320304E, 0xC13C0613203050, 0xC1440613203052, 0xC14C0613203054,
    0xC1540613203056, 0xC15C0613203058, 0xC164061320305A, 0xC16C061320305C, 0xC174061320305E, 0xC17C0613203060,
    0xC1840613203062, 0xC1900613203065, 0xC1980613203067, 0xC1A00613203069, 0xC1BC0613203070, 0xC1BC0613403071,
    0xC1C80613203073, 0xC1C80613403074, 0xC1D40613203076, 0xC1D40613403077, 0xC1E00613203079, 0xC1E0061340307A,
    0xC1EC061320307C, 0xC1EC061340307D, 0xC274061320309E, 0xC29806132030F4, 0xC2AC06132030AC, 0xC2B406132030AE,
    0xC2BC06132030B0, 0xC2C406132030B2, 0xC2CC06132030B4, 0xC2D406132030B6, 0xC2DC06132030B8, 0xC2E406132030BA,
    0xC2EC06132030BC, 0xC2F406132030BE, 0xC2FC06132030C0, 0xC30406132030C2, 0xC31006132030C5, 0xC31806132030C7,
    0xC32006132030C9, 0xC33C06132030D0, 0xC33C06134030D1, 0xC34806132030D3, 0xC34806134030D4, 0xC35406132030D6,
    0xC35406134030D7, 0xC36006132030D9, 0xC36006134030DA, 0xC36C06132030DC, 0xC36C06134030DD, 0xC3BC06132030F7,
    0xC3C006132030F8, 0xC3C406132030F9, 0xC3C806132030FA, 0xC3F406132030FE, 0x44264221741109A, 0x4426C221741109C,
    0x4429422174110AB, 0x444C42224E1112E, 0x444C82224E1112F, 0x44D1C2267C1134B, 0x44D1C226AE1134C, 0x452E422960114BC,
    0x452E422974114BB, 0x452E42297A114BE, 0x456E022B5E115BA, 0x456E422B5E115BB, 0x464D42326011938,
];

// ── Regex helpers (compiled once) ──

fn re_compile(pat: &str) -> Option<Regex> {
    Regex::new(pat).ok()
}

fn re_template_name() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^(?:[A-Za-z0-9][A-Za-z0-9_.-]{0,61}[A-Za-z0-9]|[A-Za-z0-9])$"))
        .as_ref()
}

fn re_app_name() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[a-z0-9][a-z0-9_-]{0,63}$"))
        .as_ref()
}

fn re_slug() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[a-z0-9][a-z0-9_-]{0,63}$"))
        .as_ref()
}

fn re_id() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[A-Za-z0-9][A-Za-z0-9_.:-]{0,127}$"))
        .as_ref()
}

fn re_mcp_name() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[@a-zA-Z0-9][@a-zA-Z0-9/_.:-]*$"))
        .as_ref()
}

fn re_config_path() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[a-z][a-z0-9_]*(\.[A-Za-z0-9_-]+)+$"))
        .as_ref()
}

fn re_setting_id() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[a-z0-9][a-z0-9._-]*$"))
        .as_ref()
}

fn re_cron_expr() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[0-9*/,\- A-Za-z?#LW]{1,100}$"))
        .as_ref()
}

fn re_at() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2})?$"))
        .as_ref()
}

fn re_workflow_slug() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[a-z0-9]+(?:-[a-z0-9]+)*$"))
        .as_ref()
}

fn re_goal_id() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^g[0-9a-f]{8}$")).as_ref()
}

fn re_check_in_time() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^([01]\d|2[0-3]):([0-5]\d)$"))
        .as_ref()
}

fn re_import_part() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$"))
        .as_ref()
}

fn re_import_script() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| {
        re_compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}\.py:[A-Za-z_][A-Za-z0-9_]{0,63}$")
    })
    .as_ref()
}

fn re_import_skill_source() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^(?:bundled|app:[a-z0-9][a-z0-9_-]{0,63})$"))
        .as_ref()
}

fn re_import_template() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^builtin:[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$"))
        .as_ref()
}

fn re_sha256() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[0-9a-f]{64}$")).as_ref()
}

fn re_template_server() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^(?:[A-Za-z0-9][A-Za-z0-9_.:-]{0,62}[A-Za-z0-9]|[A-Za-z0-9])$"))
        .as_ref()
}

fn re_store_name() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^[a-z0-9](?:[a-z0-9-]{0,78}[a-z0-9])?$"))
        .as_ref()
}

fn re_segment_split() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"[-._%:]+")).as_ref()
}

fn re_time_zone_name() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| {
        re_compile(
            r"^(?:Africa|America|Antarctica|Arctic|Asia|Atlantic|Australia|Europe|Indian|Pacific|Etc)(?:/[A-Za-z][A-Za-z0-9_+\-]*){1,2}$",
        )
    })
    .as_ref()
}

fn re_color_hex() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"^#[0-9a-fA-F]{6}$")).as_ref()
}

fn re_word_slug() -> Option<&'static Regex> {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    R.get_or_init(|| re_compile(r"[a-z0-9]+")).as_ref()
}

/// Full-string match matching Python `re.Pattern.fullmatch` (unlike `$` which allows trailing `\n`).
fn py_fullmatch(re: Option<&Regex>, text: &str) -> bool {
    re.is_some_and(|r| !text.ends_with('\n') && r.is_match(text))
}

// ── Member goals, members, memory stores, scope, and carried-file helpers ──

fn interval_label(minutes: i64) -> String {
    let value = if HEARTBEAT_INTERVALS.contains(&minutes) {
        minutes
    } else {
        DEFAULT_HEARTBEAT_INTERVAL
    };
    if value < 60 {
        format!("{} min", value)
    } else {
        format!("{} hr", value / 60)
    }
}

fn interval_minutes_text() -> String {
    let nums: Vec<String> = HEARTBEAT_INTERVALS
        .iter()
        .map(ToString::to_string)
        .collect();
    if nums.len() <= 1 {
        return nums.join("");
    }
    format!(
        "{} or {}",
        nums[..nums.len() - 1].join(", "),
        nums[nums.len() - 1]
    )
}

fn interval_choices() -> String {
    let words: Vec<String> = HEARTBEAT_INTERVALS
        .iter()
        .map(|&m| {
            let lbl = interval_label(m);
            if m == DEFAULT_HEARTBEAT_INTERVAL {
                format!("{} (the default)", lbl)
            } else {
                lbl
            }
        })
        .collect();
    if words.len() <= 1 {
        return words.join("");
    }
    format!(
        "{} or {}",
        words[..words.len() - 1].join(", "),
        words[words.len() - 1]
    )
}

fn is_heartbeat_interval_val(v: &Value) -> Option<i64> {
    let n = as_strict_int(v)?;
    HEARTBEAT_INTERVALS.contains(&n).then_some(n)
}

fn active_hours_window(hours: Option<&Value>) -> (i64, i64) {
    if let Some(Value::Array(arr)) = hours
        && arr.len() == 2
        && let (Some(start), Some(end)) = (as_strict_int(&arr[0]), as_strict_int(&arr[1]))
        && (0..=23).contains(&start)
        && (1..=24).contains(&end)
        && start < end
    {
        return (start, end);
    }
    (0, 24)
}

fn wakes_per_day(minutes: Option<&Value>, hours: Option<&Value>) -> i64 {
    let value = minutes
        .and_then(is_heartbeat_interval_val)
        .unwrap_or(DEFAULT_HEARTBEAT_INTERVAL);
    let (start, end) = active_hours_window(hours);
    let total_mins = (end - start) * 60;
    (total_mins + value - 1) / value
}

fn is_goal_id_val(v: &Value) -> bool {
    v.as_str().is_some_and(|s| py_fullmatch(re_goal_id(), s))
}

fn is_check_in_time_str(s: &str) -> bool {
    py_fullmatch(re_check_in_time(), s)
}

fn strip_controls(raw: &str, keep_newlines: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch == '\n' && keep_newlines {
            out.push('\n');
        } else if py_isspace(ch) {
            out.push(' ');
        } else if !is_category_c(ch) {
            out.push(ch);
        }
    }
    out
}

fn goal_clean_text(
    raw: &str,
    max_chars: usize,
    multiline: bool,
    what: &str,
) -> Result<String, CardCatalogError> {
    let text = py_strip(&strip_controls(raw, multiline)).to_owned();
    if text.chars().count() > max_chars {
        return Err(fail(
            "invalid_param",
            format!(
                "'{}': {} is longer than {} characters",
                what, what, max_chars
            ),
        ));
    }
    if text.is_empty() {
        return Err(fail(
            "invalid_param",
            format!("'{}' must not be empty", what),
        ));
    }
    Ok(text)
}

fn key_result_shape(items: Option<&Value>) -> Vec<Value> {
    let Some(Value::Array(arr)) = items else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|v| v.as_object())
        .map(|obj| {
            let mut m = Map::new();
            m.insert(
                "text".to_owned(),
                Value::String(obj.get("text").map(py_str).unwrap_or_default()),
            );
            m.insert(
                "target".to_owned(),
                Value::String(obj.get("target").map(py_str).unwrap_or_default()),
            );
            Value::Object(m)
        })
        .collect()
}

fn scrub_kr_shape(items: Option<&Value>) -> Vec<Value> {
    key_result_shape(items)
        .into_iter()
        .map(|v| {
            if let Value::Object(map) = v {
                let mut out = Map::new();
                for (k, val) in map {
                    out.insert(k, Value::String(scrub_goal_text(&py_str(&val))));
                }
                Value::Object(out)
            } else {
                v
            }
        })
        .collect()
}

fn scrub_kr_records(records: Option<&Value>) -> Vec<Value> {
    let Some(Value::Array(arr)) = records else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for rec in arr {
        let Some(obj) = rec.as_object() else {
            continue;
        };
        let mut clean = Map::new();
        for (k, v) in obj {
            let nv = match v {
                Value::String(s) => Value::String(scrub_goal_text(s)),
                other => other.clone(),
            };
            clean.insert(k.clone(), nv);
        }
        clean.insert(
            "id".to_owned(),
            obj.get("id").cloned().unwrap_or(Value::Null),
        );
        let mut readings_out = Vec::new();
        if let Some(Value::Array(readings)) = obj.get("readings") {
            for r in readings {
                if let Some(rm) = r.as_object() {
                    let mut nr = rm.clone();
                    let val_str = rm.get("value").map(py_str).unwrap_or_default();
                    nr.insert("value".to_owned(), Value::String(scrub_goal_text(&val_str)));
                    readings_out.push(Value::Object(nr));
                }
            }
        }
        clean.insert("readings".to_owned(), Value::Array(readings_out));
        out.push(Value::Object(clean));
    }
    out
}

fn kr_line(
    item: &Map<String, Value>,
    links: &[String],
    numbers: &HashMap<String, usize>,
) -> String {
    let text = item.get("text").and_then(Value::as_str).unwrap_or("");
    let target = item.get("target").and_then(Value::as_str).unwrap_or("");
    let mut line = format!("{} → {}", text, target);
    let mut served: Vec<usize> = links
        .iter()
        .filter_map(|g| numbers.get(g).copied())
        .collect();
    if !served.is_empty() {
        served.sort_unstable();
        let tags: Vec<String> = served.into_iter().map(|n| format!("#{}", n)).collect();
        line.push_str(" · ");
        line.push_str(&tags.join(" "));
    }
    line
}

fn validate_member_name(name: &str) -> Result<String, String> {
    if name.is_empty() {
        return Err("name must be a non-empty string".to_owned());
    }
    if name.chars().count() > MEMBER_NAME_MAX_CHARS {
        return Err(format!(
            "name must be at most {} characters",
            MEMBER_NAME_MAX_CHARS
        ));
    }
    if name != py_strip(name) {
        return Err("name must not start or end with whitespace".to_owned());
    }
    if py_splitlines(name).len() != 1 || name.contains('\t') {
        return Err("name must not contain line breaks or tabs".to_owned());
    }
    if sanitize_string(name) != name {
        return Err("name must not contain hidden or non-canonical characters".to_owned());
    }
    if name.trim_matches('.').is_empty() {
        return Err("name must not consist only of periods".to_owned());
    }
    Ok(name.to_owned())
}

fn memory_store_name_defect(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("empty");
    }
    if name.chars().count() > MEMORY_STORE_NAME_MAX {
        return Some("too_long");
    }
    if name != name.to_lowercase() {
        return Some("not lowercase");
    }
    if os_basename(name) != name || name.contains('/') || name.contains('\\') {
        return Some("not a single path segment");
    }
    const RESERVED: &[&str] = &[
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    if RESERVED.contains(&name) {
        return Some("a Windows reserved device basename");
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Some("ends with a dot or a space");
    }
    if !py_fullmatch(re_store_name(), name) {
        return Some("does not match store name pattern");
    }
    None
}

fn validate_hook_scope(scope_bot: &str, scope_folder: &str) -> Result<(), String> {
    if !scope_bot.is_empty() && !py_fullmatch(re_id(), scope_bot) {
        return Err("scope_bot must be a bot's id".to_owned());
    }
    if !scope_folder.is_empty() {
        if scope_folder.chars().count() > 4096 {
            return Err("scope_folder is too long".to_owned());
        }
        let expanded = os_expanduser(scope_folder);
        if scope_folder.contains('\0') || !os_isabs(&expanded) {
            return Err("scope_folder must be an absolute path".to_owned());
        }
    }
    Ok(())
}

fn effective_pin_scope(raw: &Value) -> &'static str {
    let s = if py_truthy(raw) {
        py_str(raw)
    } else {
        "node".to_owned()
    };
    let lower = py_strip(&s).to_lowercase();
    if lower == "login" { "login" } else { "node" }
}

fn normalize_agent_model(model: Option<&Value>) -> String {
    let Some(Value::String(s)) = model else {
        return String::new();
    };
    let m = py_strip(s);
    if m == DEFAULT_MODEL {
        String::new()
    } else {
        m.to_owned()
    }
}

fn safe_color(v: Option<&Value>) -> String {
    let Some(Value::String(s)) = v else {
        return String::new();
    };
    if s.is_empty() {
        return String::new();
    }
    let lowered = py_strip(s).to_lowercase();
    if py_fullmatch(re_color_hex(), &lowered) {
        lowered
    } else {
        String::new()
    }
}

fn safe_avatar_traits(raw: &Map<String, Value>) -> Option<Map<String, Value>> {
    const STR_TRAITS: &[&str] = &["eyes", "brows", "mouth", "accessory", "prop"];
    const BOOL_TRAITS: &[&str] = &["blush", "flip"];
    const MAX_LEN: usize = 32;
    let mut traits = Map::new();
    for &key in STR_TRAITS {
        let val = raw
            .get(key)
            .and_then(Value::as_str)
            .map(|s| take_chars(s, MAX_LEN))
            .unwrap_or_default();
        traits.insert(key.to_owned(), Value::String(val));
    }
    for &key in BOOL_TRAITS {
        let b = raw.get(key) == Some(&Value::Bool(true));
        traits.insert(key.to_owned(), Value::Bool(b));
    }
    traits.insert(
        "tile".to_owned(),
        Value::String(safe_color(raw.get("tile"))),
    );
    if traits.values().all(|v| !py_truthy(v)) {
        None
    } else {
        Some(traits)
    }
}

fn slug_hash_fallback(original: &str, prefix: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(original.as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("{}-{}", prefix, &digest[..16])
}

fn derived_workflow_slug(name: &str) -> String {
    let r1 = redact_display_text(name);
    let r2 = redact_display_text(&r1);
    let lowered = r2.to_lowercase();
    let words: Vec<&str> = re_word_slug()
        .map(|re| re.find_iter(&lowered).map(|m| m.as_str()).collect())
        .unwrap_or_default();
    let joined = words.join("-");
    let trimmed = take_chars(&joined, 64);
    let slug = trimmed.trim_matches('-');
    if slug.is_empty() {
        slug_hash_fallback(&r2, "workflow")
    } else {
        slug.to_owned()
    }
}

fn workflow_save_slug(params: &Map<String, Value>) -> String {
    if let Some(slug) = params.get("slug")
        && py_truthy(slug)
    {
        return py_str(slug);
    }
    let name = params
        .get("name")
        .filter(|v| py_truthy(v))
        .map(py_str)
        .unwrap_or_default();
    derived_workflow_slug(&name)
}

// ── Python workflow source validator & comment tokenizer ──

fn tokenize_python_comments(source: &str) -> Result<HashMap<usize, Vec<(usize, usize)>>, String> {
    let mut comments: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    let chars: Vec<char> = source.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 0usize;
    let mut paren_depth: usize = 0;

    while i < n {
        let ch = chars[i];
        if ch == '\n' {
            line += 1;
            col = 0;
            i += 1;
            continue;
        }
        if ch == '#' {
            let start_col = col;
            while i < n && chars[i] != '\n' {
                i += 1;
                col += 1;
            }
            comments.entry(line).or_default().push((start_col, col));
            continue;
        }
        if matches!(ch, '(' | '[' | '{') {
            paren_depth += 1;
            i += 1;
            col += 1;
            continue;
        }
        if matches!(ch, ')' | ']' | '}') {
            paren_depth = paren_depth.saturating_sub(1);
            i += 1;
            col += 1;
            continue;
        }
        // Check string prefix (r, b, f, u, combinations up to 2 chars) followed by ' or "
        let quote_start = if ch == '\'' || ch == '"' {
            Some(i)
        } else if ch.is_ascii_alphabetic() {
            let is_prefix1 = matches!(ch.to_ascii_lowercase(), 'r' | 'b' | 'f' | 'u');
            if is_prefix1 && i + 1 < n && (chars[i + 1] == '\'' || chars[i + 1] == '"') {
                Some(i + 1)
            } else if is_prefix1
                && i + 2 < n
                && matches!(chars[i + 1].to_ascii_lowercase(), 'r' | 'b' | 'f' | 'u')
                && (chars[i + 2] == '\'' || chars[i + 2] == '"')
            {
                Some(i + 2)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(qpos) = quote_start {
            let adv = qpos - i;
            i = qpos;
            col += adv;
            let q = chars[i];
            let triple = i + 2 < n && chars[i + 1] == q && chars[i + 2] == q;
            let start_line = line;
            let start_col = col;
            if triple {
                i += 3;
                col += 3;
                let mut closed = false;
                while i < n {
                    if chars[i] == '\\' && i + 1 < n {
                        i += 1;
                        col += 1;
                        if chars[i] == '\n' {
                            line += 1;
                            col = 0;
                        } else {
                            col += 1;
                        }
                        i += 1;
                        continue;
                    }
                    if chars[i] == q && i + 2 < n && chars[i + 1] == q && chars[i + 2] == q {
                        i += 3;
                        col += 3;
                        closed = true;
                        break;
                    }
                    if chars[i] == '\n' {
                        line += 1;
                        col = 0;
                    } else {
                        col += 1;
                    }
                    i += 1;
                }
                if !closed {
                    return Err(format!(
                        "('EOF in multi-line string', ({}, {}))",
                        start_line,
                        start_col + 1
                    ));
                }
            } else {
                i += 1;
                col += 1;
                let mut closed = false;
                while i < n {
                    if chars[i] == '\\' && i + 1 < n {
                        i += 1;
                        col += 1;
                        if chars[i] == '\n' {
                            line += 1;
                            col = 0;
                        } else {
                            col += 1;
                        }
                        i += 1;
                        continue;
                    }
                    if chars[i] == '\n' {
                        break;
                    }
                    if chars[i] == q {
                        i += 1;
                        col += 1;
                        closed = true;
                        break;
                    }
                    i += 1;
                    col += 1;
                }
                if !closed {
                    return Err(format!(
                        "('unterminated string literal (detected at line {})', ({}, {}))",
                        start_line,
                        start_line,
                        start_col + 1
                    ));
                }
            }
            continue;
        }
        // Identifiers / other characters
        if ch.is_alphanumeric() || ch == '_' {
            while i < n && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
                col += 1;
            }
            continue;
        }
        i += 1;
        col += 1;
    }
    if paren_depth > 0 {
        return Err(format!(
            "('unexpected EOF in multi-line statement', ({}, 0))",
            line
        ));
    }
    Ok(comments)
}

fn refuse_non_ascii_code(source: &str) -> Result<(), CardCatalogError> {
    let comments = tokenize_python_comments(source).map_err(|exc| {
        fail(
            "invalid_param",
            format!(
                "'source' cannot be read as Python tokens, so which text is a comment is unknown: {}",
                take_chars(&exc, 200)
            ),
        )
    })?;
    for (idx, line) in source.split('\n').enumerate() {
        let number = idx + 1;
        let mut marks = 0usize;
        let line_comments = comments.get(&number);
        for (col, ch) in line.chars().enumerate() {
            if is_mn_or_me(ch) {
                marks += 1;
            } else {
                marks = 0;
            }
            if marks > WORKFLOW_MARKS_MAX {
                return Err(fail(
                    "invalid_param",
                    format!(
                        "'source' line {} stacks more than {} combining marks in a row, which draw over the lines around it on the card; remove them",
                        number, WORKFLOW_MARKS_MAX
                    ),
                ));
            }
            if ch.is_ascii() {
                continue;
            }
            let in_comment = line_comments
                .is_some_and(|spans| spans.iter().any(|&(lo, hi)| lo <= col && col < hi));
            if in_comment {
                continue;
            }
            return Err(fail(
                "invalid_param",
                format!(
                    "'source' has U+{:04X} on line {} outside a comment; non-ASCII text in code or strings is not accepted on an agent-proposed workflow card; save it from the Workflows tab instead",
                    ch as u32, number
                ),
            ));
        }
    }
    Ok(())
}

fn expand_tabs_cols(prefix: &str, tabsize: usize) -> usize {
    let mut col = 0usize;
    for ch in prefix.chars() {
        if ch == '\t' {
            col += tabsize - (col % tabsize);
        } else {
            col += 1;
        }
    }
    col
}

fn refuse_hidden_line_tails(source: &str) -> Result<(), CardCatalogError> {
    let gap = " ".repeat(WORKFLOW_GAP_MIN);
    for (idx, line) in source.split('\n').enumerate() {
        let number = idx + 1;
        let line_len = line.chars().count();
        if line_len > WORKFLOW_LINE_MAX {
            return Err(fail(
                "invalid_param",
                format!(
                    "'source' line {} is {} characters long; a card shows lines of at most {} so nothing runs past its edge; split the line",
                    number, line_len, WORKFLOW_LINE_MAX
                ),
            ));
        }
        let body = line.trim_start_matches([' ', '\t']);
        let lead = &line[..line.len() - body.len()];
        let indent = expand_tabs_cols(lead, 8);
        if indent > WORKFLOW_INDENT_MAX {
            return Err(fail(
                "invalid_param",
                format!(
                    "'source' line {} is indented {} columns; a card accepts at most {} so the line never starts out of sight; indent less",
                    number, indent, WORKFLOW_INDENT_MAX
                ),
            ));
        }
        if body.contains('\t') {
            return Err(fail(
                "invalid_param",
                format!(
                    "'source' line {} has a tab after its first non-blank character, which can push the rest of the line out of sight on the card; use one space",
                    number
                ),
            ));
        }
        if body.contains(&gap) {
            return Err(fail(
                "invalid_param",
                format!(
                    "'source' line {} has a run of {} or more spaces after its first non-blank character, which can push the rest of the line out of sight on the card; use one space",
                    number, WORKFLOW_GAP_MIN
                ),
            ));
        }
    }
    Ok(())
}

fn clean_workflow_source(params: &Map<String, Value>) -> Result<String, CardCatalogError> {
    let mut owned = params.clone();
    if let Some(Value::String(raw)) = owned.get("source") {
        owned.insert(
            "source".to_owned(),
            Value::String(raw.replace("\r\n", "\n")),
        );
    }
    let value = clean_str_req(&owned, "source", WORKFLOW_SOURCE_MAX, None, false)?;
    let mut line = 1usize;
    for ch in value.chars() {
        if ch == '\n' {
            line += 1;
            continue;
        }
        let where_str = format!("'source' has U+{:04X} on line {}", ch as u32, line);
        if matches!(ch, '\u{2028}' | '\u{2029}' | '\u{0085}') {
            return Err(fail(
                "invalid_param",
                format!(
                    "{}, a line separator Python does not end a line at; use a plain line break",
                    where_str
                ),
            ));
        }
        if is_cf(ch) {
            return Err(fail(
                "invalid_param",
                format!(
                    "{}, an invisible formatting character (a bidi control or zero-width character) that makes the script read differently from how it runs; remove it",
                    where_str
                ),
            ));
        }
        if is_invisible(ch) {
            return Err(fail(
                "invalid_param",
                format!(
                    "{}, a character that draws as nothing or as blank space (a variation selector, filler or joiner), so the script reads differently from how it runs; remove it",
                    where_str
                ),
            ));
        }
        if is_cc(ch) && ch != '\t' {
            return Err(fail(
                "invalid_param",
                format!(
                    "{}, a control character the card cannot draw; remove it",
                    where_str
                ),
            ));
        }
    }
    if nfc_normalize(&value) != value {
        let number = value
            .split('\n')
            .enumerate()
            .find(|(_, text)| nfc_normalize(text) != *text)
            .map(|(i, _)| i + 1)
            .unwrap_or(1);
        return Err(fail(
            "invalid_param",
            format!(
                "'source' line {} is not in Unicode NFC form (a letter and its accent are stored apart), so it can draw like other text; save it composed",
                number
            ),
        ));
    }
    refuse_non_ascii_code(&value)?;
    refuse_hidden_line_tails(&value)?;
    let encoded_len = py_json_dumps(&Value::String(value.clone()), false, true, false).len();
    if encoded_len.saturating_sub(2) > WORKFLOW_SOURCE_MAX {
        return Err(fail(
            "invalid_param",
            format!(
                "'source' is too large for a card (at most {} bytes once encoded); save it from Customize -> Workflows",
                WORKFLOW_SOURCE_MAX
            ),
        ));
    }
    Ok(value)
}

// ── Crewmate carried, template MCP additions, mate capability catalog, project MCP approvals ──

fn crewmate_carried_entry(item: &Value, key: &str) -> Result<Value, CardCatalogError> {
    let Some(obj) = item.as_object() else {
        return Err(fail(
            "invalid_param",
            "'carried' lists a file in an unknown shape",
        ));
    };
    if obj.len() != 3
        || !obj.contains_key(key)
        || !obj.contains_key("size")
        || !obj.contains_key("sha256")
    {
        return Err(fail(
            "invalid_param",
            "'carried' lists a file in an unknown shape",
        ));
    }
    let Some(name) = obj.get(key).and_then(Value::as_str) else {
        return Err(fail(
            "invalid_param",
            "'carried' names a file outside the bundle's rules",
        ));
    };
    if !py_fullmatch(re_import_part(), name) || name.contains("..") {
        return Err(fail(
            "invalid_param",
            "'carried' names a file outside the bundle's rules",
        ));
    }
    let Some(size) = obj.get("size").and_then(as_strict_int) else {
        return Err(fail(
            "invalid_param",
            "'carried' gives a file a size it cannot have",
        ));
    };
    if !(0..=1024 * 1024).contains(&size) {
        return Err(fail(
            "invalid_param",
            "'carried' gives a file a size it cannot have",
        ));
    }
    let Some(sha) = obj.get("sha256").and_then(Value::as_str) else {
        return Err(fail(
            "invalid_param",
            "'carried' gives a file a digest it cannot have",
        ));
    };
    if !py_fullmatch(re_sha256(), sha) {
        return Err(fail(
            "invalid_param",
            "'carried' gives a file a digest it cannot have",
        ));
    }
    let mut m = Map::new();
    m.insert(key.to_owned(), Value::String(name.to_owned()));
    m.insert("size".to_owned(), Value::from(size));
    m.insert("sha256".to_owned(), Value::String(sha.to_owned()));
    Ok(Value::Object(m))
}

fn crewmate_carried_validate(
    value: Option<&Value>,
) -> Result<Map<String, Value>, CardCatalogError> {
    const SKILL_FILE: &str = "SKILL.md";
    const MAX_SKILLS: usize = 32;
    const MAX_FILES: usize = 64;
    const AVATAR_TYPES: &[&str] = &["png", "jpg", "webp"];
    let Some(v) = value else {
        return Ok(Map::new());
    };
    if v.is_null() {
        return Ok(Map::new());
    }
    let Some(obj) = v.as_object() else {
        return Err(fail(
            "invalid_param",
            "'carried' must list skills, scripts or an avatar",
        ));
    };
    if obj.is_empty() {
        return Ok(Map::new());
    }
    if obj
        .keys()
        .any(|k| !matches!(k.as_str(), "skills" | "scripts" | "avatar"))
    {
        return Err(fail(
            "invalid_param",
            "'carried' must list skills, scripts or an avatar",
        ));
    }
    let mut out = Map::new();
    let mut count = 0usize;
    if let Some(skills_val) = obj.get("skills")
        && !skills_val.is_null()
    {
        let Some(skills) = skills_val.as_array() else {
            return Err(fail(
                "invalid_param",
                "'carried.skills' must be a short list",
            ));
        };
        if skills.is_empty() || skills.len() > MAX_SKILLS {
            return Err(fail(
                "invalid_param",
                "'carried.skills' must be a short list",
            ));
        }
        let mut clean = Vec::new();
        for skill in skills {
            let Some(sm) = skill.as_object() else {
                return Err(fail(
                    "invalid_param",
                    "'carried.skills' items are {name, files}",
                ));
            };
            if sm.len() != 2 || !sm.contains_key("name") || !sm.contains_key("files") {
                return Err(fail(
                    "invalid_param",
                    "'carried.skills' items are {name, files}",
                ));
            }
            let Some(name) = sm.get("name").and_then(Value::as_str) else {
                return Err(fail(
                    "invalid_param",
                    "'carried.skills' names a skill outside the rules",
                ));
            };
            if !py_fullmatch(re_import_part(), name) || name.contains("..") {
                return Err(fail(
                    "invalid_param",
                    "'carried.skills' names a skill outside the rules",
                ));
            }
            let Some(entries) = sm.get("files").and_then(Value::as_array) else {
                return Err(fail("invalid_param", "each carried skill lists its files"));
            };
            if entries.is_empty() {
                return Err(fail("invalid_param", "each carried skill lists its files"));
            }
            let mut listed = Vec::with_capacity(entries.len());
            for f in entries {
                listed.push(crewmate_carried_entry(f, "path")?);
            }
            let has_skill_file = listed
                .iter()
                .any(|f| f.get("path").and_then(Value::as_str) == Some(SKILL_FILE));
            if !has_skill_file {
                return Err(fail(
                    "invalid_param",
                    format!("each carried skill has a {}", SKILL_FILE),
                ));
            }
            count += listed.len();
            let mut item = Map::new();
            item.insert("name".to_owned(), Value::String(name.to_owned()));
            item.insert("files".to_owned(), Value::Array(listed));
            clean.push(Value::Object(item));
        }
        out.insert("skills".to_owned(), Value::Array(clean));
    }
    if let Some(scripts_val) = obj.get("scripts")
        && !scripts_val.is_null()
    {
        let Some(scripts) = scripts_val.as_array() else {
            return Err(fail("invalid_param", "'carried.scripts' must be a list"));
        };
        if scripts.is_empty() {
            return Err(fail("invalid_param", "'carried.scripts' must be a list"));
        }
        let mut listed = Vec::with_capacity(scripts.len());
        for s in scripts {
            let entry = crewmate_carried_entry(s, "file")?;
            if !entry
                .get("file")
                .and_then(Value::as_str)
                .is_some_and(|f| f.ends_with(".py"))
            {
                return Err(fail("invalid_param", "a carried script is a .py file"));
            }
            listed.push(entry);
        }
        count += listed.len();
        out.insert("scripts".to_owned(), Value::Array(listed));
    }
    if let Some(avatar_val) = obj.get("avatar")
        && !avatar_val.is_null()
    {
        let clean_avatar = crewmate_carried_entry(avatar_val, "type")?;
        let t = clean_avatar
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("");
        if !AVATAR_TYPES.contains(&t) {
            return Err(fail(
                "invalid_param",
                "a carried picture is a png, jpg or webp",
            ));
        }
        out.insert("avatar".to_owned(), clean_avatar);
    }
    if count > MAX_FILES {
        return Err(fail(
            "invalid_param",
            "'carried' lists more files than a bundle holds",
        ));
    }
    Ok(out)
}

fn crewmate_carried_code_exec(carried: &Map<String, Value>) -> bool {
    if carried.get("scripts").is_some_and(py_truthy) {
        return true;
    }
    if let Some(Value::Array(skills)) = carried.get("skills") {
        for skill in skills {
            if let Some(Value::Array(files)) = skill.get("files") {
                for f in files {
                    if f.get("path").and_then(Value::as_str) != Some("SKILL.md") {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn template_addition_check_text(
    val: &Value,
    what: &str,
    limit: usize,
    allow_empty: bool,
) -> Result<String, String> {
    let Some(s) = val.as_str() else {
        return Err(format!("{}_invalid", what));
    };
    if (s.is_empty() && !allow_empty) || s.chars().count() > limit || s.contains('\0') {
        return Err(format!("{}_invalid", what));
    }
    Ok(s.to_owned())
}

fn template_addition_check_str_map(val: &Value, what: &str) -> Result<Value, String> {
    let Some(map) = val.as_object() else {
        return Err(format!("{}_invalid", what));
    };
    if map.len() > 64 {
        return Err(format!("{}_invalid", what));
    }
    let mut out = Map::new();
    for (k, v) in map {
        let ck = template_addition_check_text(&Value::String(k.clone()), what, 256, false)?;
        let cv = template_addition_check_text(v, what, 4096, true)?;
        out.insert(ck, Value::String(cv));
    }
    Ok(Value::Object(out))
}

fn template_addition_validate_entry(entry: &Map<String, Value>) -> Result<Value, String> {
    const TRUST_KEYS: &[&str] = &[
        "trust",
        "tools",
        "alwaysAllow",
        "toolsSettings",
        "allowedTools",
        "autoApprove",
    ];
    const ENTRY_KEYS: &[&str] = &[
        "args",
        "command",
        "waitForReady",
        "env",
        "type",
        "headers",
        "timeout",
        "url",
    ];
    for k in entry.keys() {
        if TRUST_KEYS.contains(&k.as_str()) {
            return Err(format!("trust_key:{}", k));
        }
        if !ENTRY_KEYS.contains(&k.as_str()) {
            return Err(format!("unknown_key:{}", k));
        }
    }
    let mut clean = Map::new();
    let command = entry.get("command").filter(|v| !v.is_null());
    let url = entry.get("url").filter(|v| !v.is_null());
    if command.is_some() == url.is_some() {
        return Err("entry_needs_command_or_url".to_owned());
    }
    if let Some(cmd) = command {
        clean.insert(
            "command".to_owned(),
            Value::String(template_addition_check_text(cmd, "command", 4096, false)?),
        );
        let args = entry.get("args");
        let mut clean_args = Vec::new();
        if let Some(a_val) = args {
            let Some(arr) = a_val.as_array() else {
                return Err("args_invalid".to_owned());
            };
            if arr.len() > 128 {
                return Err("args_invalid".to_owned());
            }
            for item in arr {
                clean_args.push(Value::String(template_addition_check_text(
                    item, "args", 4096, true,
                )?));
            }
        }
        clean.insert("args".to_owned(), Value::Array(clean_args));
    } else if let Some(u) = url {
        if entry.contains_key("args") {
            return Err("args_without_command".to_owned());
        }
        clean.insert(
            "url".to_owned(),
            Value::String(template_addition_check_text(u, "url", 4096, false)?),
        );
    }
    for key in ["env", "headers"] {
        if let Some(v) = entry.get(key) {
            clean.insert(key.to_owned(), template_addition_check_str_map(v, key)?);
        }
    }
    if let Some(v) = entry.get("type") {
        clean.insert(
            "type".to_owned(),
            Value::String(template_addition_check_text(v, "type", 256, false)?),
        );
    }
    if let Some(v) = entry.get("timeout") {
        let Some(t) = as_strict_int(v) else {
            return Err("timeout_invalid".to_owned());
        };
        if !(1..=3_600_000).contains(&t) {
            return Err("timeout_invalid".to_owned());
        }
        clean.insert("timeout".to_owned(), Value::from(t));
    }
    if let Some(v) = entry.get("waitForReady") {
        let Some(b) = v.as_bool() else {
            return Err("wait_for_ready_invalid".to_owned());
        };
        clean.insert("waitForReady".to_owned(), Value::Bool(b));
    }
    Ok(Value::Object(clean))
}

fn clean_mate_origins(value: &Value) -> Result<Value, String> {
    let Some(obj) = value.as_object() else {
        return Err("'origins' maps each added server to where it comes from".to_owned());
    };
    if obj.len() > 8 {
        return Err("'origins' maps each added server to where it comes from".to_owned());
    }
    let mut out = Map::new();
    for (name, origin) in obj {
        if name.is_empty() {
            return Err("'origins' maps each added server to where it comes from".to_owned());
        }
        let Some(om) = origin.as_object() else {
            return Err("'origins' maps each added server to where it comes from".to_owned());
        };
        let source = om.get("source").and_then(Value::as_str);
        if source == Some("gateway") && om.len() == 1 {
            out.insert(name.clone(), json!({"source": "gateway"}));
            continue;
        }
        if source == Some("registry")
            && om.len() == 2
            && let Some(rid) = om.get("registry_id").and_then(Value::as_str)
            && !rid.is_empty()
            && rid.chars().count() <= 200
        {
            out.insert(
                name.clone(),
                json!({"source": "registry", "registry_id": rid}),
            );
            continue;
        }
        return Err("an origin is {source: gateway} or {source: registry, registry_id}".to_owned());
    }
    Ok(Value::Object(out))
}

fn mate_granted(impact: &[Value]) -> (HashMap<String, Vec<String>>, HashSet<String>) {
    let mut granted: HashMap<String, Vec<String>> = HashMap::new();
    let mut whole: HashSet<String> = HashSet::new();
    for item in impact {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let ref_str = obj
            .get("id")
            .filter(|v| py_truthy(v))
            .map(py_str)
            .unwrap_or_default();
        let section = obj.get("section").and_then(Value::as_str);
        let change = obj.get("change").and_then(Value::as_str);
        if matches!(section, Some("allowedTools" | "autoApprove"))
            && change == Some("added")
            && let Some(rest) = ref_str.strip_prefix('@')
        {
            if let Some((server, tool)) = rest.split_once('/') {
                if !tool.is_empty() {
                    granted
                        .entry(server.to_owned())
                        .or_default()
                        .push(tool.to_owned());
                }
            } else {
                whole.insert(rest.to_owned());
            }
        }
    }
    (granted, whole)
}

fn mate_origin_rows(
    draft: &Map<String, Value>,
    origins: &Map<String, Value>,
    gateway_matches: &HashSet<String>,
    impact: &[Value],
) -> Vec<Value> {
    if origins.is_empty() {
        return Vec::new();
    }
    let added: Vec<String> = draft
        .get("operations")
        .and_then(Value::as_array)
        .map(|ops| {
            ops.iter()
                .filter_map(|op| {
                    let om = op.as_object()?;
                    if om.get("section").and_then(Value::as_str) == Some("mcpServers")
                        && om.get("action").and_then(Value::as_str) == Some("set")
                    {
                        Some(
                            om.get("id")
                                .filter(|v| py_truthy(v))
                                .map(py_str)
                                .unwrap_or_default(),
                        )
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let (granted, whole) = mate_granted(impact);
    let mut rows = Vec::new();
    for name in added {
        let Some(origin_val) = origins.get(&name) else {
            continue;
        };
        let om = origin_val.as_object();
        let where_str = if gateway_matches.contains(&name) {
            "this gateway's MCP servers (already loaded here)".to_owned()
        } else if om.and_then(|m| m.get("source")).and_then(Value::as_str) == Some("registry") {
            let rid = om
                .and_then(|m| m.get("registry_id"))
                .and_then(Value::as_str)
                .unwrap_or("");
            format!(
                "the MCP registry ({}), installed into this Bot only",
                display_text(rid)
            )
        } else {
            "defined on this card, for this Bot only".to_owned()
        };
        rows.push(json!({"label": format!("{}: comes from", name), "after": where_str}));
        if whole.contains(&name) {
            rows.push(
                json!({"label": format!("{}: runs without asking", name), "after": "every tool"}),
            );
        } else if let Some(tools) = granted.get(&name)
            && !tools.is_empty()
        {
            let mut sorted_tools = tools.clone();
            sorted_tools.sort();
            rows.push(
                json!({"label": format!("{}: runs without asking", name), "add": sorted_tools}),
            );
        } else {
            rows.push(json!({
                "label": format!("{}: runs without asking", name),
                "after": "no new per-tool grant; current approval settings apply",
            }));
        }
    }
    rows
}

fn mate_addition_summary(
    draft: &Map<String, Value>,
    origins: &Map<String, Value>,
    gateway_matches: &HashSet<String>,
    impact: &[Value],
) -> Vec<Value> {
    if origins.is_empty() {
        return Vec::new();
    }
    let (granted, whole) = mate_granted(impact);
    let mut rows = Vec::new();
    let Some(ops) = draft.get("operations").and_then(Value::as_array) else {
        return rows;
    };
    for op in ops {
        let Some(om) = op.as_object() else {
            continue;
        };
        if om.get("action").and_then(Value::as_str) != Some("set") {
            continue;
        }
        let name = om
            .get("id")
            .filter(|v| py_truthy(v))
            .map(py_str)
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        match om.get("section").and_then(Value::as_str) {
            Some("mcpServers") => {
                let om_orig = origins.get(&name).and_then(Value::as_object);
                let mut addition = Map::new();
                addition.insert("kind".to_owned(), Value::String("server".to_owned()));
                addition.insert("name".to_owned(), Value::String(name.clone()));
                if gateway_matches.contains(&name) {
                    addition.insert("origin".to_owned(), Value::String("gateway".to_owned()));
                } else if om_orig
                    .and_then(|m| m.get("source"))
                    .and_then(Value::as_str)
                    == Some("registry")
                {
                    addition.insert("origin".to_owned(), Value::String("registry".to_owned()));
                    let rid = om_orig
                        .and_then(|m| m.get("registry_id"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    addition.insert("registry_id".to_owned(), Value::String(display_text(rid)));
                } else {
                    addition.insert("origin".to_owned(), Value::String("card".to_owned()));
                }
                let mut tools = granted.get(&name).cloned().unwrap_or_default();
                tools.sort();
                addition.insert(
                    "auto_approve".to_owned(),
                    Value::Array(tools.into_iter().map(Value::String).collect()),
                );
                if whole.contains(&name) {
                    addition.insert("auto_approve_all".to_owned(), Value::Bool(true));
                }
                let mut row = Map::new();
                row.insert("label".to_owned(), Value::String(name));
                row.insert("addition".to_owned(), Value::Object(addition));
                rows.push(Value::Object(row));
            }
            Some("skills") => {
                rows.push(json!({"label": name, "addition": {"kind": "skill", "name": name}}));
            }
            _ => {}
        }
    }
    rows
}

fn mate_only_gateway_servers(
    draft: &Map<String, Value>,
    gateway_matches: &HashSet<String>,
) -> bool {
    let Some(ops) = draft.get("operations").and_then(Value::as_array) else {
        return true;
    };
    ops.iter().all(|op| {
        let Some(om) = op.as_object() else {
            return true;
        };
        if om.get("section").and_then(Value::as_str) == Some("mcpServers")
            && om.get("action").and_then(Value::as_str) == Some("set")
        {
            let name = om
                .get("id")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_default();
            gateway_matches.contains(&name)
        } else {
            true
        }
    })
}

fn mask_settings_transport(transport: &Value) -> Value {
    let Some(obj) = transport.as_object() else {
        return transport.clone();
    };
    let mut out = Map::new();
    for (k, v) in obj {
        if matches!(k.as_str(), "env" | "headers")
            && let Some(sub) = v.as_object()
        {
            let mut masked = Map::new();
            for (n, x) in sub {
                if py_truthy(x) {
                    masked.insert(n.clone(), Value::String(SETTING_MASK.to_owned()));
                } else {
                    masked.insert(n.clone(), x.clone());
                }
            }
            out.insert(k.clone(), Value::Object(masked));
        } else {
            out.insert(k.clone(), v.clone());
        }
    }
    Value::Object(out)
}

// ── Pure MCP custom spec validator/cleaner/merger (from dashboard.handlers.mcp_custom) ──

fn mcp_redact_headers(headers: &Value) -> Map<String, Value> {
    let Some(obj) = headers.as_object() else {
        return Map::new();
    };
    let mut out = Map::new();
    for k in obj.keys() {
        out.insert(
            k.clone(),
            Value::String(MCP_REDACTED_HEADER_VALUE.to_owned()),
        );
    }
    out
}

fn mcp_is_stdio_key(k: &str) -> bool {
    matches!(k, "command" | "args" | "env")
}

fn mcp_is_remote_only_key(k: &str) -> bool {
    matches!(k, "scopes" | "clientId" | "headers")
}

fn mcp_is_allowed_spec_key(k: &str) -> bool {
    mcp_is_stdio_key(k) || k == "url" || mcp_is_remote_only_key(k)
}

fn mcp_validate_spec(spec: &Value, carried_keys: &HashSet<String>) -> Option<String> {
    let Some(obj) = spec.as_object() else {
        return Some("spec must be an object".to_owned());
    };
    let mut unknown: Vec<&String> = obj
        .keys()
        .filter(|k| {
            !mcp_is_allowed_spec_key(k) && k.as_str() != "disabled" && !carried_keys.contains(*k)
        })
        .collect();
    unknown.sort();
    if let Some(first) = unknown.first() {
        return Some(format!("unknown spec key '{}'", first));
    }
    let has_command = obj.contains_key("command");
    let has_url = obj.contains_key("url");
    if has_command && has_url {
        return Some("spec cannot have both 'command' and 'url'".to_owned());
    }
    if !has_command && !has_url {
        return Some("spec needs 'command' (stdio) or 'url' (remote)".to_owned());
    }
    if has_url {
        let url_ok = obj.get("url").and_then(Value::as_str).is_some_and(|u| {
            let low = u.to_lowercase();
            low.starts_with("http://") || low.starts_with("https://")
        });
        if !url_ok {
            return Some("'url' must be an http(s) URL".to_owned());
        }
        for key in ["command", "args", "env"] {
            if obj.contains_key(key) {
                return Some(format!("'{}' is not valid on a remote (url) server", key));
            }
        }
        for scopes_key in ["scopes", KIRO_SCOPES_KEY] {
            if let Some(scopes) = obj.get(scopes_key) {
                let valid = scopes.as_array().is_some_and(|arr| {
                    arr.iter()
                        .all(|s| s.as_str().is_some_and(|st| !py_strip(st).is_empty()))
                });
                if !valid {
                    return Some(format!(
                        "'{}' must be a list of non-empty strings",
                        scopes_key
                    ));
                }
            }
        }
        if let Some(cid) = obj.get("clientId")
            && !cid.as_str().is_some_and(|s| !py_strip(s).is_empty())
        {
            return Some("'clientId' must be a non-empty string".to_owned());
        }
        if let Some(oauth_val) = obj.get(KIRO_OAUTH_KEY) {
            let Some(oauth) = oauth_val.as_object() else {
                return Some(format!("'{}' must be an object", KIRO_OAUTH_KEY));
            };
            if let Some(nid) = oauth.get(INTERNAL_CLIENT_ID_KEY)
                && !nid.as_str().is_some_and(|s| !py_strip(s).is_empty())
            {
                return Some(format!(
                    "'{}.clientId' must be a non-empty string",
                    KIRO_OAUTH_KEY
                ));
            }
            if let Some(nested) = oauth.get(KIRO_SCOPES_KEY) {
                let valid = nested.as_array().is_some_and(|arr| {
                    arr.iter()
                        .all(|s| s.as_str().is_some_and(|st| !py_strip(st).is_empty()))
                });
                if !valid {
                    return Some(format!(
                        "'{}.{}' must be a list of non-empty strings",
                        KIRO_OAUTH_KEY, KIRO_SCOPES_KEY
                    ));
                }
            }
        }
        if let Some(headers_val) = obj.get("headers") {
            let Some(headers) = headers_val.as_object() else {
                return Some("'headers' must be an object of string values".to_owned());
            };
            for (k, v) in headers {
                if py_strip(k).is_empty() || !v.is_string() {
                    return Some("'headers' must be an object of string values".to_owned());
                }
            }
            for (k, v) in headers {
                let vs = v.as_str().unwrap_or("");
                if k.chars()
                    .chain(vs.chars())
                    .any(|ch| (ch as u32) < 0x20 || ch == '\x7f')
                {
                    return Some("'headers' must not contain control characters".to_owned());
                }
            }
            if !carried_keys.contains("headers")
                && headers
                    .values()
                    .any(|v| v.as_str() == Some(MCP_REDACTED_HEADER_VALUE))
            {
                return Some(
                    "'headers' values are redacted in copied specs — enter the real value"
                        .to_owned(),
                );
            }
        }
        return None;
    }

    if !obj
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|c| !py_strip(c).is_empty())
    {
        return Some("'command' must be a non-empty string".to_owned());
    }
    let mut bad_remote: Vec<&str> = ["clientId", "headers", "scopes"]
        .into_iter()
        .filter(|k| obj.contains_key(*k))
        .collect();
    bad_remote.sort_unstable();
    if let Some(k) = bad_remote.first() {
        return Some(format!("'{}' is not valid on a stdio (command) server", k));
    }
    if let Some(args) = obj.get("args")
        && !args
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_string))
    {
        return Some("'args' must be a list of strings".to_owned());
    }
    if let Some(env) = obj.get("env") {
        let Some(em) = env.as_object() else {
            return Some("'env' must be an object of string values".to_owned());
        };
        if !em.values().all(Value::is_string) {
            return Some("'env' must be an object of string values".to_owned());
        }
        if !carried_keys.contains("env")
            && em
                .values()
                .any(|v| v.as_str() == Some(MCP_REDACTED_HEADER_VALUE))
        {
            return Some(
                "'env' values are redacted in copied specs — enter the real value".to_owned(),
            );
        }
    }
    None
}

fn mcp_stored_env(existing: &Map<String, Value>) -> Map<String, Value> {
    match existing.get("env").and_then(Value::as_object) {
        Some(em) if !em.is_empty() => em.clone(),
        _ => Map::new(),
    }
}

fn mcp_update_carried(existing: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, v) in existing {
        let keep = (!mcp_is_allowed_spec_key(k) || (k == "headers" && py_truthy(v)))
            && k != "disabled"
            && k != MARKER_KEY
            && k != KIRO_SCOPES_KEY
            && k != KIRO_OAUTH_KEY;
        if keep {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

fn mcp_update_refusal(
    submitted: &Value,
    existing: &Map<String, Value>,
) -> Option<(String, &'static str)> {
    let carried = mcp_update_carried(existing);
    let mut allowed: HashSet<String> = carried.keys().cloned().collect();
    allowed.insert(KIRO_SCOPES_KEY.to_owned());
    allowed.insert(KIRO_OAUTH_KEY.to_owned());
    allowed.insert(MARKER_KEY.to_owned());
    if !mcp_stored_env(existing).is_empty() {
        allowed.insert("env".to_owned());
    }
    if let Some(err) = mcp_validate_spec(submitted, &allowed) {
        return Some((err, "invalid_spec"));
    }
    let sub = submitted.as_object()?;
    for (k, on_disk) in &carried {
        if k != "headers"
            && let Some(sv) = sub.get(k)
            && !py_eq(sv, on_disk)
        {
            return Some((
                format!(
                    "'{}' is managed by other flows and cannot be edited here — revert it to save",
                    k
                ),
                "managed_field_not_editable",
            ));
        }
    }
    if carried.contains_key("headers") {
        let sub_url = sub
            .get("url")
            .cloned()
            .unwrap_or_else(|| Value::String(String::new()));
        let ex_url = existing
            .get("url")
            .cloned()
            .unwrap_or_else(|| Value::String(String::new()));
        if !py_eq(&sub_url, &ex_url) {
            return Some((
                "cannot change 'url' while stored header credentials exist — they were issued for the current URL. Remove this server and re-add it with the new URL and fresh headers."
                    .to_owned(),
                "url_change_with_stored_headers",
            ));
        }
    }
    None
}

fn mcp_clean_spec(spec: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(url) = spec.get("url") {
        out.insert("url".to_owned(), url.clone());
        if let Some(h) = spec.get("headers")
            && py_truthy(h)
        {
            out.insert("headers".to_owned(), h.clone());
        }
        if let Some(sc) = spec.get("scopes")
            && py_truthy(sc)
        {
            out.insert("scopes".to_owned(), sc.clone());
        }
        if let Some(cid) = spec.get("clientId")
            && py_truthy(cid)
        {
            out.insert("clientId".to_owned(), cid.clone());
        }
        return out;
    }
    let cmd = spec
        .get("command")
        .and_then(Value::as_str)
        .map(py_strip)
        .unwrap_or("");
    out.insert("command".to_owned(), Value::String(cmd.to_owned()));
    if let Some(args) = spec.get("args")
        && py_truthy(args)
    {
        out.insert("args".to_owned(), args.clone());
    }
    if let Some(env) = spec.get("env")
        && py_truthy(env)
    {
        out.insert("env".to_owned(), env.clone());
    }
    out
}

fn mcp_merge_stored_headers(
    stored: &Map<String, Value>,
    submitted: &Value,
) -> Result<Map<String, Value>, String> {
    let marker = MCP_REDACTED_HEADER_VALUE;
    let Some(sub) = submitted.as_object() else {
        return Err(
            "Header names can't change here. Adding, removing or renaming a header means removing and re-adding this server, which brings it back disabled and without its tool restrictions."
                .to_owned(),
        );
    };
    let stored_keys: HashSet<&String> = stored.keys().collect();
    let sub_keys: HashSet<&String> = sub.keys().collect();
    if stored_keys != sub_keys {
        return Err(
            "Header names can't change here. Adding, removing or renaming a header means removing and re-adding this server, which brings it back disabled and without its tool restrictions."
                .to_owned(),
        );
    }
    let mut merged = Map::new();
    for (name, val) in sub {
        if val.as_str() == Some(marker) {
            if let Some(orig) = stored.get(name) {
                merged.insert(name.clone(), orig.clone());
            }
        } else if let Some(s) = val.as_str()
            && !py_strip(s).is_empty()
            && !s.contains(marker)
        {
            merged.insert(name.clone(), Value::String(s.to_owned()));
        } else if val
            .as_str()
            .map(|s| py_strip(s).is_empty())
            .unwrap_or(!py_truthy(val))
        {
            return Err(format!(
                "'{}' can't be empty. Put back \"{}\" exactly to keep its saved value, or type a new value.",
                name, marker
            ));
        } else {
            return Err(format!(
                "'{}' mixes \"{}\" with other text. Put back \"{}\" exactly to keep its saved value, or type a new value.",
                name, marker, marker
            ));
        }
    }
    Ok(merged)
}

fn mcp_merge_stored_env(
    stored: &Map<String, Value>,
    submitted: &Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    let marker = MCP_REDACTED_HEADER_VALUE;
    let mut merged = Map::new();
    for (name, val) in submitted {
        let s = val.as_str().unwrap_or("");
        if s == marker {
            let Some(orig) = stored.get(name) else {
                return Err(format!(
                    "'{}' has no saved value to keep. Type its value instead of \"{}\".",
                    name, marker
                ));
            };
            merged.insert(name.clone(), orig.clone());
        } else if s.contains(marker) {
            return Err(format!(
                "'{}' mixes \"{}\" with other text. Put back \"{}\" exactly to keep its saved value, or type a new value.",
                name, marker, marker
            ));
        } else {
            merged.insert(name.clone(), val.clone());
        }
    }
    Ok(merged)
}

fn mcp_resolve_oauth_hints(
    spec: &mut Map<String, Value>,
    submitted: &Map<String, Value>,
    existing: &Map<String, Value>,
) -> Option<String> {
    if !spec.contains_key("url") {
        return None;
    }
    let submitted_oauth = submitted.get(KIRO_OAUTH_KEY).and_then(Value::as_object);
    let prior = existing.get(KIRO_OAUTH_KEY).and_then(Value::as_object);
    let mut prior_others = Map::new();
    if let Some(pm) = prior {
        for (k, v) in pm {
            if k != INTERNAL_CLIENT_ID_KEY && k != KIRO_SCOPES_KEY {
                prior_others.insert(k.clone(), v.clone());
            }
        }
    }
    if let Some(so) = submitted_oauth {
        for (k, v) in so {
            if k == INTERNAL_CLIENT_ID_KEY || k == KIRO_SCOPES_KEY {
                continue;
            }
            if !prior_others.get(k).is_some_and(|pv| py_eq(pv, v)) {
                return Some(format!(
                    "'{}.{}' is managed by other flows and cannot be edited here — revert it to save",
                    KIRO_OAUTH_KEY, k
                ));
            }
        }
    }
    let scopes_stated = submitted.contains_key(INTERNAL_SCOPES_KEY)
        || submitted.contains_key(KIRO_SCOPES_KEY)
        || submitted_oauth.is_some_and(|so| so.contains_key(KIRO_SCOPES_KEY));
    if !scopes_stated {
        spec.shift_remove(KIRO_SCOPES_KEY);
    } else if submitted.contains_key(KIRO_SCOPES_KEY)
        && !submitted.contains_key(INTERNAL_SCOPES_KEY)
        && let Some(ks) = submitted.get(KIRO_SCOPES_KEY)
    {
        spec.insert(KIRO_SCOPES_KEY.to_owned(), ks.clone());
    }
    let mut siblings = prior_others;
    if let Some(so) = submitted_oauth {
        if let Some(cid) = so.get(INTERNAL_CLIENT_ID_KEY)
            && !submitted.contains_key(INTERNAL_CLIENT_ID_KEY)
        {
            siblings.insert(INTERNAL_CLIENT_ID_KEY.to_owned(), cid.clone());
        }
        if let Some(sc) = so.get(KIRO_SCOPES_KEY)
            && !submitted.contains_key(INTERNAL_SCOPES_KEY)
        {
            siblings.insert(KIRO_SCOPES_KEY.to_owned(), sc.clone());
        }
    }
    if !siblings.is_empty() {
        spec.insert(KIRO_OAUTH_KEY.to_owned(), Value::Object(siblings));
    } else {
        spec.shift_remove(KIRO_OAUTH_KEY);
    }
    None
}

fn mcp_build_update_spec(
    submitted: &Value,
    existing: &Map<String, Value>,
) -> Result<Map<String, Value>, (String, &'static str)> {
    if let Some(refusal) = mcp_update_refusal(submitted, existing) {
        return Err(refusal);
    }
    let Some(sub) = submitted.as_object() else {
        return Err(("spec must be an object".to_owned(), "invalid_spec"));
    };
    let carried = mcp_update_carried(existing);
    let mut replaced_headers: Option<Map<String, Value>> = None;
    if let Some(on_disk) = carried.get("headers")
        && let Some(sub_headers) = sub.get("headers")
    {
        let redacted = Value::Object(mcp_redact_headers(on_disk));
        if !py_eq(sub_headers, &redacted) {
            let on_disk_map = on_disk.as_object().cloned().unwrap_or_default();
            match mcp_merge_stored_headers(&on_disk_map, sub_headers) {
                Ok(merged) => replaced_headers = Some(merged),
                Err(msg) => return Err((msg, "stored_headers_not_editable")),
            }
        }
    }
    let mut spec = mcp_clean_spec(sub);
    let stored_env = mcp_stored_env(existing);
    if !stored_env.is_empty()
        && let Some(env_map) = spec.get("env").and_then(Value::as_object).cloned()
        && !env_map.is_empty()
    {
        match mcp_merge_stored_env(&stored_env, &env_map) {
            Ok(merged) => {
                spec.insert("env".to_owned(), Value::Object(merged));
            }
            Err(msg) => return Err((msg, "env_placeholder_refused")),
        }
    }
    for (k, v) in carried {
        spec.insert(k, v);
    }
    if let Some(hdrs) = replaced_headers {
        spec.insert("headers".to_owned(), Value::Object(hdrs));
    }
    if let Some(oauth_err) = mcp_resolve_oauth_hints(&mut spec, sub, existing) {
        return Err((oauth_err, "oauth_field_not_editable"));
    }
    Ok(spec)
}

// ── Project MCP approvals helpers ──

fn project_mcp_launch_digest(entry: &Map<String, Value>) -> String {
    let mut sub = Map::new();
    for k in ["command", "args", "url"] {
        if let Some(v) = entry.get(k) {
            sub.insert(k.to_owned(), v.clone());
        }
    }
    json_digest_ascii(&Value::Object(sub))
}

fn project_mcp_launch_rows(
    entry: &Map<String, Value>,
) -> Vec<(&'static str, &'static str, String)> {
    let command = entry.get("command");
    let url = entry.get("url");
    let has_url = url.and_then(Value::as_str).is_some_and(|s| !s.is_empty());
    let mut rows = Vec::new();
    let blank = match command {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => py_strip(s).is_empty(),
        _ => false,
    };
    if !blank || !has_url {
        let mut parts: Vec<String> = match command {
            None | Some(Value::Null) => Vec::new(),
            Some(v) => vec![py_str(v)],
        };
        if let Some(Value::Array(args)) = entry.get("args") {
            for a in args {
                parts.push(py_str(a));
            }
        }
        rows.push(("Runs", "launch", shlex_join(&parts)));
    }
    if has_url && let Some(u) = url.and_then(Value::as_str) {
        rows.push(("URL", "url", u.to_owned()));
    }
    rows
}

fn project_mcp_extra_fields(entry: &Map<String, Value>) -> BTreeMap<String, Value> {
    const LAUNCH_KEYS: &[&str] = &["command", "args", "env", "url", "type", "headers", "cwd"];
    const NOT_LAUNCH_KEYS: &[&str] = &[
        "x-kirocrew-app-source",
        "timeoutMs",
        "timeout",
        "disabled",
        "poolable",
        "disabledTools",
        "autoApprove",
    ];
    let mut out = BTreeMap::new();
    for (k, v) in entry {
        if !LAUNCH_KEYS.contains(&k.as_str()) && !NOT_LAUNCH_KEYS.contains(&k.as_str()) {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

// ── Public helpers: valid_mcp_name, setting_risk, mcp_server sharing, hook, memory_send ──

/// Whether `name` is a valid MCP server identifier.
pub fn valid_mcp_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= NAME_MAX
        && !name.contains("..")
        && py_fullmatch(re_mcp_name(), name)
}

fn order_risk_strs(order: &[&str], before: &str, after: &str) -> &'static str {
    let bi = order.iter().position(|&x| x == before);
    let ai = order.iter().position(|&x| x == after);
    match (bi, ai) {
        (Some(b), Some(a)) if a > b => RISK_WIDEN,
        (Some(b), Some(a)) if a < b => RISK_TIGHTEN,
        _ => RISK_NORMAL,
    }
}

fn setting_order_rank(path: &str, val: &Value) -> Option<usize> {
    match path {
        "agent.approval_mode" => match val.as_str() {
            Some("interactive") => Some(0),
            Some("auto") => Some(1),
            _ => None,
        },
        "agent.sandbox" => match val.as_str() {
            Some("strict") => Some(0),
            Some("auto") => Some(1),
            Some("off") => Some(2),
            _ => None,
        },
        "agent.yolo_duration" => match val.as_str() {
            Some("30m") => Some(0),
            Some("1h") => Some(1),
            Some("6h") => Some(2),
            Some("12h") => Some(3),
            Some("24h") => Some(4),
            Some("until_shutdown") => Some(5),
            _ => None,
        },
        "app_updates.mode" => match val.as_str() {
            Some("off") => Some(0),
            Some("on") => Some(1),
            _ => None,
        },
        "dashboard.tailscale.pin_scope" => match val.as_str() {
            Some("node") => Some(0),
            Some("login") => Some(1),
            _ => None,
        },
        "memory.pinned_memory" => match val.as_str() {
            Some("off") => Some(0),
            Some("enforce") => Some(1),
            _ => None,
        },
        "browser.choice" => match val.as_str() {
            Some("headless") => Some(0),
            Some("kiro_chromium") => Some(1),
            Some("auto") => Some(2),
            Some("user_chrome") => Some(3),
            _ => None,
        },
        "browser.isolation" => match val.as_str() {
            Some("per_session") => Some(0),
            Some("shared") => Some(1),
            _ => None,
        },
        "agent.sandbox_allow_no_isolation"
        | "agent.session_control"
        | "dashboard.tailscale.enabled"
        | "dashboard.tailscale.trust_identity"
        | "instances.enabled"
        | "knowledge.auto_add_documents"
        | "agent.orchestrator_memory"
        | "dashboard.shared_crew.tailnet_direct"
        | "dashboard.shared_crew.ssm"
        | "taskrunner.enabled"
        | "telemetry.beacon_enabled"
        | "browser.credentials.enabled"
        | "work_ledger.remote_dispatch"
        | "agent.kas_persist_mcp_sign_in" => {
            if py_eq(val, &Value::Bool(false)) {
                Some(0)
            } else if py_eq(val, &Value::Bool(true)) {
                Some(1)
            } else {
                None
            }
        }
        "dashboard.tailscale.bind_refresh_chains"
        | "dashboard.shared_crew.admission_enabled"
        | "skills.approval_required"
        | "browser.live.mask_passwords" => {
            if py_eq(val, &Value::Bool(true)) {
                Some(0)
            } else if py_eq(val, &Value::Bool(false)) {
                Some(1)
            } else {
                None
            }
        }
        "session.max_per_creator" => {
            let f = py_num_f64(val)?;
            if f.is_finite() && f.fract() == 0.0 {
                let n = f as i64;
                if (MAX_PER_CREATOR_MIN..=MAX_PER_CREATOR_MAX).contains(&n) {
                    return Some((n - MAX_PER_CREATOR_MIN) as usize);
                }
            }
            None
        }
        _ => None,
    }
}

/// Compute the risk level (`normal`, `tighten`, `widen`, `code_exec`) for changing setting `path`.
pub fn setting_risk(path: &str, before: &Value, after: &Value) -> &'static str {
    if CODE_EXEC_SETTINGS.contains(&path) {
        return RISK_CODE_EXEC;
    }
    let mut eff_before = before.clone();
    let mut eff_after = after.clone();
    if path == "session.max_per_creator"
        && let Value::Number(n) = after
        && n.is_f64()
        && let Some(f) = n.as_f64()
        && f.is_finite()
    {
        eff_after = Value::from(f as i64);
    }
    if path == "dashboard.tailscale.pin_scope" {
        eff_before = Value::String(effective_pin_scope(before).to_owned());
        eff_after = Value::String(effective_pin_scope(after).to_owned());
    }
    if let (Some(b), Some(a)) = (
        setting_order_rank(path, &eff_before),
        setting_order_rank(path, &eff_after),
    ) {
        return if a > b {
            RISK_WIDEN
        } else if a < b {
            RISK_TIGHTEN
        } else {
            RISK_NORMAL
        };
    }
    let lowered = path.to_lowercase();
    if let Some(re) = re_segment_split() {
        for seg in re.split(&lowered) {
            if EXCLUDED_SETTING_SEGMENTS.contains(&seg) {
                return RISK_WIDEN;
            }
        }
    }
    RISK_NORMAL
}

// ── MCP server chat-folder detection and sharing helpers ──

const FOLDER_PLACEHOLDERS: &[&str] = &[
    "${workspacefolder}",
    "${workspaceroot}",
    "${pwd}",
    "$pwd",
    "${cwd}",
    "${projectdir}",
    "${project_dir}",
];

fn has_glob_char_class(s: &str) -> bool {
    let bytes = s.as_bytes();
    let Some(last_rb) = bytes.iter().rposition(|&b| b == b']') else {
        return false;
    };
    let slice = &bytes[..=last_rb];
    let mut i = 0;
    while i < slice.len() {
        if slice[i] == b'[' {
            let mut j = i + 1;
            if j < slice.len() && slice[j] == b'!' {
                j += 1;
            }
            if j < slice.len() && slice[j] == b']' {
                j += 1;
            }
            return slice[j..].contains(&b']');
        }
        i += 1;
    }
    false
}

fn unescape_glob_backslashes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next_ch) = chars.next() {
                if next_ch == '\n' {
                    out.push('\\');
                    out.push('\n');
                } else {
                    out.push('_');
                }
            } else {
                out.push('\\');
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn names_the_chat_folder(value: &str, filter_value: bool) -> bool {
    let mut text = py_strip(value);
    if text.starts_with('-')
        && let Some((_, rhs)) = text.split_once('=')
    {
        text = py_strip(rhs);
    }
    let low = text.to_lowercase();
    if matches!(text, "." | ".." | "~")
        || text.starts_with("./")
        || text.starts_with("../")
        || text.starts_with(".\\")
        || text.starts_with("..\\")
    {
        return true;
    }
    if FOLDER_PLACEHOLDERS.iter().any(|p| low.contains(p)) {
        return true;
    }
    if text.is_empty()
        || text.starts_with('-')
        || text.starts_with('@')
        || text.starts_with('/')
        || text.starts_with("~/")
        || text.starts_with('$')
        || text.contains("://")
    {
        return false;
    }
    if text.chars().count() > 2 && text.chars().nth(1) == Some(':') {
        return false;
    }
    if py_fullmatch(re_time_zone_name(), text) {
        return false;
    }
    if filter_value && !text.chars().any(py_isspace) {
        let unescaped = unescape_glob_backslashes(text);
        if unescaped.contains('*') || unescaped.contains('?') || has_glob_char_class(&unescaped) {
            return false;
        }
    }
    !text.contains('@')
        && (text.contains('/')
            || low.ends_with(".js")
            || low.ends_with(".mjs")
            || low.ends_with(".cjs")
            || low.ends_with(".ts")
            || low.ends_with(".py"))
}

fn command_is_folder_relative(command: Option<&Value>) -> bool {
    let Some(Value::String(cmd)) = command else {
        return false;
    };
    let text = py_strip(cmd);
    if text.is_empty() || (!text.contains('/') && !text.contains('\\')) {
        return false;
    }
    if text.starts_with('/')
        || text.starts_with('\\')
        || text.starts_with('~')
        || text.starts_with('$')
        || (text.chars().count() > 2 && text.chars().nth(1) == Some(':'))
    {
        return false;
    }
    !text.contains("://")
}

fn sh_execs_a_fixed_path(entry: &Map<String, Value>) -> bool {
    let Some(cmd) = entry.get("command").and_then(Value::as_str) else {
        return false;
    };
    let base = os_basename(py_strip(cmd));
    if !matches!(base, "sh" | "dash") {
        return false;
    }
    let Some(args) = entry.get("args").and_then(Value::as_array) else {
        return false;
    };
    if args.len() != 2 || args[0].as_str() != Some("-c") {
        return false;
    }
    if let Some(env) = entry.get("env").and_then(Value::as_object)
        && (env.contains_key("HOME") || env.contains_key("ENV") || env.contains_key("BASH_ENV"))
    {
        return false;
    }
    let script = py_str(&args[1]);
    let Some(rest) = script.strip_prefix("exec ") else {
        return false;
    };
    let quoted = rest.len() > 1 && rest.starts_with('"') && rest.ends_with('"');
    let body = if quoted {
        &rest[1..rest.len() - 1]
    } else {
        rest
    };
    let starts = ["/", "~/", "$HOME/", "${HOME}/"];
    let Some(&start) = starts.iter().find(|&&s| body.starts_with(s)) else {
        return false;
    };
    if quoted && start == "~/" {
        return false;
    }
    let tail = &body[start.len()..];
    let inert = tail.bytes().all(|b| {
        b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'+' | b'-' | b'=' | b' ')
    });
    if !inert || (quoted && tail.contains(' ')) {
        return false;
    }
    let words = py_split_whitespace(body);
    !words
        .into_iter()
        .skip(1)
        .any(|w| names_the_chat_folder(w, false))
}

/// Whether the MCP server entry appears to read or write the chat's working folder.
pub fn detects_chat_folder(_name: &str, entry: Option<&Value>) -> bool {
    let Some(obj) = entry.and_then(Value::as_object) else {
        return true;
    };
    if obj.get("url").is_some_and(py_truthy) {
        return false;
    }
    let args_val = obj.get("args");
    let env_val = obj.get("env");
    let args: &[Value] = match args_val {
        None | Some(Value::Null) => &[],
        Some(Value::Array(a)) => a.as_slice(),
        Some(v) if !py_truthy(v) => &[],
        _ => return true,
    };
    let empty_map = Map::new();
    let env: &Map<String, Value> = match env_val {
        None | Some(Value::Null) => &empty_map,
        Some(Value::Object(m)) => m,
        Some(v) if !py_truthy(v) => &empty_map,
        _ => return true,
    };
    if command_is_folder_relative(obj.get("command")) {
        return true;
    }
    if sh_execs_a_fixed_path(obj) {
        return env
            .values()
            .any(|v| names_the_chat_folder(&py_str(v), false));
    }
    let mut options = true;
    let mut next_is_filter_value = false;
    for arg in args {
        let text = py_str(arg);
        if text == "--" {
            options = false;
        }
        let (flag, has_eq) = match text.split_once('=') {
            Some((f, _)) => (f, true),
            None => (text.as_str(), false),
        };
        let is_flag = options && flag.starts_with('-');
        let is_filter =
            is_flag && flag.to_lowercase().contains("filter") && !flag.chars().any(py_isspace);
        let filter_value = if is_flag {
            is_filter && has_eq
        } else {
            next_is_filter_value
        };
        if names_the_chat_folder(&text, filter_value) {
            return true;
        }
        next_is_filter_value = is_filter && !has_eq;
    }
    env.values()
        .any(|v| names_the_chat_folder(&py_str(v), false))
}

/// Reason why an MCP server may not be shared across chats, or `None` when safe to share.
pub fn share_refusal(
    server: &str,
    uses_chat_folder: Option<&Value>,
    entry: Option<&Value>,
    snapshot: &Map<String, Value>,
) -> Option<&'static str> {
    let obj = entry.and_then(Value::as_object)?;
    if !obj.get("command").is_some_and(py_truthy) || obj.get("url").is_some_and(py_truthy) {
        return Some(REFUSED_NOT_LOCAL);
    }
    let claim = uses_chat_folder.unwrap_or(&Value::Null);
    if claim == &Value::Bool(true)
        || snapshot.get("cwd_use").and_then(Value::as_str) == Some(MCP_CWD_USES)
    {
        return Some(REFUSED_USES_FOLDER);
    }
    if detects_chat_folder(server, entry) {
        return Some(REFUSED_USES_FOLDER);
    }
    if claim != &Value::Bool(false) {
        return Some(REFUSED_NO_CLAIM);
    }
    if snapshot.get("share_exclusive") != Some(&Value::Bool(true)) {
        return Some(REFUSED_DECLARED_ELSEWHERE);
    }
    None
}

fn share_refusal_from_params(
    p: &Map<String, Value>,
    entry: Option<&Value>,
    snapshot: &Map<String, Value>,
) -> Option<&'static str> {
    let Some(obj) = entry.and_then(Value::as_object) else {
        return Some(REFUSED_NOT_LOCAL);
    };
    if !obj.get("command").is_some_and(py_truthy) || obj.get("url").is_some_and(py_truthy) {
        return Some(REFUSED_NOT_LOCAL);
    }
    let server = p.get("server").and_then(Value::as_str).unwrap_or("");
    share_refusal(server, p.get(MCP_PARAM_USES_CHAT_FOLDER), entry, snapshot)
}

/// Whether an MCP server is safe to share across chats.
pub fn safe_to_share(
    server: &str,
    uses_chat_folder: Option<&Value>,
    entry: Option<&Value>,
    snapshot: &Map<String, Value>,
) -> bool {
    let Some(obj) = entry.and_then(Value::as_object) else {
        return false;
    };
    if !obj.get("command").is_some_and(py_truthy) || obj.get("url").is_some_and(py_truthy) {
        return false;
    }
    share_refusal(server, uses_chat_folder, entry, snapshot).is_none()
}

/// Deterministic copy-job `action_id` derived from card `nonce` and `skip` indices.
pub fn memory_send_action_id(nonce: &str, skip: Option<&[i64]>) -> String {
    let ticks = match skip {
        Some(items) if !items.is_empty() => items
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(","),
        _ => String::new(),
    };
    let mut hasher = Sha256::new();
    hasher.update(format!("{}|{}", nonce, ticks).as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("send_{}", &digest[..40])
}

// ── Hook card helpers ──

const HOOK_SENTENCE_END: &[char] = &['.', '!', '?', '।', '。', '！', '？'];
const HOOK_MID_SENTENCE: &[&str] = &[". ", "! ", "? ", "। ", "。", "！", "？"];

fn hook_hidden_character(text: &str) -> Option<String> {
    for ch in text.chars() {
        if matches!(ch, '\t' | '\n') {
            continue;
        }
        if is_cc(ch) || is_cf(ch) || is_zl_or_zp(ch) {
            return Some(format!("U+{:04X}", ch as u32));
        }
    }
    None
}

fn hook_words(text: &str) -> Vec<String> {
    let mut folded = String::new();
    for ch in text.chars() {
        for lc in ch.to_lowercase() {
            if lc.is_alphanumeric() {
                folded.push(lc);
            } else {
                folded.push(' ');
            }
        }
    }
    py_split_whitespace(&folded)
        .into_iter()
        .map(ToOwned::to_owned)
        .collect()
}

/// Validate and normalize the `hook.create` card's `reason` sentence.
pub fn hook_reason_line(reason: &Value) -> Result<String, CardCatalogError> {
    let text = reason.as_str().map(py_strip).unwrap_or("").to_owned();
    let example = "e.g. 'I ran git fetch in the live checkout twice today.'";
    if text.is_empty() {
        return Err(fail(
            "invalid_param",
            format!("'reason' is required: say what you did wrong, {}", example),
        ));
    }
    if text.chars().count() > HOOK_REASON_MAX || text.contains('\n') {
        return Err(fail(
            "invalid_param",
            format!("'reason' is one sentence on one line, {}", example),
        ));
    }
    if let Some(hidden) = hook_hidden_character(&text) {
        return Err(fail(
            "invalid_param",
            format!("'reason' holds {}, which the card cannot show", hidden),
        ));
    }
    let body = text.trim_end_matches(HOOK_SENTENCE_END);
    if HOOK_MID_SENTENCE.iter().any(|m| body.contains(m)) {
        return Err(fail(
            "invalid_param",
            format!("'reason' is one sentence, {}", example),
        ));
    }
    if !text
        .chars()
        .last()
        .is_some_and(|c| HOOK_SENTENCE_END.contains(&c))
    {
        return Err(fail(
            "invalid_param",
            format!(
                "'reason' is one full sentence that ends with a full stop, {}",
                example
            ),
        ));
    }
    Ok(text)
}

/// Human-readable description of where a `hook.create` hook runs.
pub fn hook_scope_words(params: &Map<String, Value>, bot_name: &str) -> String {
    let mut parts = Vec::new();
    if params.get(HOOK_PARAM_SCOPE_BOT).is_some_and(py_truthy) {
        parts.push(format!("{} and its tasks", bot_name));
    }
    if let Some(folder) = params.get(HOOK_PARAM_SCOPE_FOLDER)
        && py_truthy(folder)
    {
        parts.push(format!("chats working in {}", py_str(folder)));
    }
    if parts.is_empty() {
        "all chats".to_owned()
    } else {
        parts.join(" and ")
    }
}

/// The `POST /api/hooks` request body built for a `hook.create` card.
pub fn hook_create_body(params: &Map<String, Value>) -> Value {
    let mut m = Map::new();
    m.insert(
        "name".to_owned(),
        params.get("name").cloned().unwrap_or(Value::Null),
    );
    m.insert("event".to_owned(), Value::String(HOOK_EVENT.to_owned()));
    m.insert(
        "matcher".to_owned(),
        params.get("matcher").cloned().unwrap_or(Value::Null),
    );
    m.insert("matcher_mode".to_owned(), Value::String("glob".to_owned()));
    m.insert(
        "command".to_owned(),
        params.get("command").cloned().unwrap_or(Value::Null),
    );
    m.insert("timeout".to_owned(), Value::from(30));
    m.insert("enabled".to_owned(), Value::Bool(true));
    m.insert(
        "scope_bot".to_owned(),
        params
            .get(HOOK_PARAM_SCOPE_BOT)
            .cloned()
            .unwrap_or(Value::Null),
    );
    m.insert(
        "scope_folder".to_owned(),
        params
            .get(HOOK_PARAM_SCOPE_FOLDER)
            .cloned()
            .unwrap_or(Value::Null),
    );
    Value::Object(m)
}

// ── Parameter cleaning helpers ──

fn only_keys(
    params: &Map<String, Value>,
    allowed: &[&str],
    where_str: &str,
) -> Result<(), CardCatalogError> {
    let mut unknown: Vec<&String> = params
        .keys()
        .filter(|k| !allowed.contains(&k.as_str()))
        .collect();
    unknown.sort();
    if let Some(first) = unknown.first() {
        return Err(fail(
            "unknown_param",
            format!("unknown field '{}' in {}", take_chars(first, 64), where_str),
        ));
    }
    Ok(())
}

fn clean_str_opt(
    params: &Map<String, Value>,
    key: &str,
    required: bool,
    max_len: usize,
    pattern: Option<&Regex>,
    allow_empty: bool,
) -> Result<Option<String>, CardCatalogError> {
    let value = params.get(key);
    match value {
        None | Some(Value::Null) => {
            if required {
                Err(fail("missing_param", format!("'{}' is required", key)))
            } else {
                Ok(None)
            }
        }
        Some(Value::String(s)) => {
            let trimmed = py_strip(s);
            if trimmed.is_empty() && !allow_empty {
                return Err(fail(
                    "invalid_param",
                    format!("'{}' must not be empty", key),
                ));
            }
            if trimmed.chars().count() > max_len {
                return Err(fail(
                    "invalid_param",
                    format!("'{}' must be at most {} characters", key, max_len),
                ));
            }
            if trimmed
                .chars()
                .any(|ch| (ch as u32) < 0x20 && ch != '\n' && ch != '\t')
            {
                return Err(fail(
                    "invalid_param",
                    format!("'{}' has control characters", key),
                ));
            }
            if pattern.is_some() && !trimmed.is_empty() && !py_fullmatch(pattern, trimmed) {
                return Err(fail(
                    "invalid_param",
                    format!("'{}' has invalid characters", key),
                ));
            }
            Ok(Some(trimmed.to_owned()))
        }
        Some(_) => Err(fail("invalid_param", format!("'{}' must be a string", key))),
    }
}

fn clean_str_req(
    params: &Map<String, Value>,
    key: &str,
    max_len: usize,
    pattern: Option<&Regex>,
    allow_empty: bool,
) -> Result<String, CardCatalogError> {
    Ok(clean_str_opt(params, key, true, max_len, pattern, allow_empty)?.unwrap_or_default())
}

fn clean_goal_text_param(
    params: &Map<String, Value>,
    key: &str,
    max_len: usize,
    multiline: bool,
) -> Result<String, CardCatalogError> {
    let raw = clean_str_req(params, key, max_len, None, false)?;
    goal_clean_text(&raw, max_len, multiline, key)
}

fn clean_member_name(
    params: &Map<String, Value>,
    key: &str,
    max_len: usize,
) -> Result<String, CardCatalogError> {
    let value = clean_str_req(params, key, max_len, None, false)?;
    validate_member_name(&value).map_err(|e| fail("invalid_param", format!("'{}': {}", key, e)))
}

fn clean_bool_opt(
    params: &Map<String, Value>,
    key: &str,
    required: bool,
) -> Result<Option<bool>, CardCatalogError> {
    match params.get(key) {
        None | Some(Value::Null) if !required => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        _ => Err(fail(
            "invalid_param",
            format!("'{}' must be a boolean", key),
        )),
    }
}

fn clean_cron(
    params: &Map<String, Value>,
    required: bool,
) -> Result<(Option<String>, Option<String>), CardCatalogError> {
    let expr = clean_str_opt(params, "cron_expr", required, 100, re_cron_expr(), false)?;
    if let Some(ref e) = expr
        && py_split_whitespace(e).len() != 5
    {
        return Err(fail("invalid_cron", "'cron_expr' must have 5 fields"));
    }
    let tz = clean_str_opt(params, "timezone", false, 64, None, true)?;
    Ok((expr, tz.filter(|t| !t.is_empty())))
}

fn clean_at(params: &Map<String, Value>) -> Result<String, CardCatalogError> {
    let value = clean_str_req(params, "at", 32, re_at(), false)?;
    let parsed = NaiveDateTime::parse_from_str(&value, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(&value, "%Y-%m-%dT%H:%M"))
        .map_err(|_| fail("invalid_at", "'at' is not a real date and time"))?;
    if parsed.and_utc().timestamp() == 0 && value.is_empty() {
        return Err(fail("invalid_at", "'at' is not a real date and time"));
    }
    use chrono::Timelike;
    if parsed.second() == 0 {
        Ok(parsed.format("%Y-%m-%dT%H:%M").to_string())
    } else {
        Ok(parsed.format("%Y-%m-%dT%H:%M:%S").to_string())
    }
}

fn clean_str_list(
    value: Option<&Value>,
    key: &str,
    max_len: usize,
) -> Result<Vec<String>, CardCatalogError> {
    let Some(Value::Array(arr)) = value else {
        return Err(fail(
            "invalid_param",
            format!("'{}' must be a list of at most {}", key, MAX_LIST_ITEMS),
        ));
    };
    if arr.len() > MAX_LIST_ITEMS {
        return Err(fail(
            "invalid_param",
            format!("'{}' must be a list of at most {}", key, MAX_LIST_ITEMS),
        ));
    }
    let mut out = Vec::new();
    for item in arr {
        let Some(s) = item.as_str() else {
            return Err(fail(
                "invalid_param",
                format!("'{}' items must be non-empty strings", key),
            ));
        };
        if s.is_empty() || s.chars().count() > max_len {
            return Err(fail(
                "invalid_param",
                format!("'{}' items must be non-empty strings", key),
            ));
        }
        if !out.iter().any(|existing| existing == s) {
            out.push(s.to_owned());
        }
    }
    Ok(out)
}

fn check_mcp_spec_shapes(name: &str, spec: &Map<String, Value>) -> Result<(), CardCatalogError> {
    for key in ["command", "url"] {
        if let Some(v) = spec.get(key)
            && !v.is_string()
        {
            return Err(fail(
                "invalid_param",
                format!("server '{}' {} must be a string", name, key),
            ));
        }
    }
    if let Some(args) = spec.get("args")
        && !args
            .as_array()
            .is_some_and(|a| a.iter().all(Value::is_string))
    {
        return Err(fail(
            "invalid_param",
            format!("server '{}' args must be a list of strings", name),
        ));
    }
    for key in ["env", "headers"] {
        if let Some(vals) = spec.get(key)
            && !vals
                .as_object()
                .is_some_and(|m| m.values().all(Value::is_string))
        {
            return Err(fail(
                "invalid_param",
                format!("server '{}' {} must map strings to strings", name, key),
            ));
        }
    }
    Ok(())
}

// ── Sub-kind parameter cleaners ──

fn clean_mcp_server_params(p: &Map<String, Value>) -> Result<Value, CardCatalogError> {
    only_keys(
        p,
        &[
            "action",
            "server",
            "entry",
            MCP_OPTION_USE_NOW,
            MCP_OPTION_SHARE,
            MCP_PARAM_USES_CHAT_FOLDER,
            MCP_PARAM_TARGET,
            MCP_PARAM_PROJECT_FOLDER,
            MCP_PARAM_PROJECT_FILE,
        ],
        "params",
    )?;
    let action = p.get("action").and_then(Value::as_str).unwrap_or("");
    if !matches!(
        action,
        MCP_ACTION_ADD | MCP_ACTION_CHANGE | MCP_ACTION_REMOVE
    ) {
        return Err(fail(
            "invalid_param",
            "'action' must be add, change or remove",
        ));
    }
    let Some(server) = p.get("server").and_then(Value::as_str) else {
        return Err(fail("invalid_param", "invalid MCP server name"));
    };
    if !valid_mcp_name(server) {
        return Err(fail("invalid_param", "invalid MCP server name"));
    }
    let mut out = Map::new();
    out.insert("action".to_owned(), Value::String(action.to_owned()));
    out.insert("server".to_owned(), Value::String(server.to_owned()));
    let target = match p.get(MCP_PARAM_TARGET) {
        None => MCP_TARGET_CREW,
        Some(Value::String(s)) => s.as_str(),
        Some(_) => "",
    };
    if !matches!(
        target,
        MCP_TARGET_CREW | MCP_TARGET_KIRO_CLI | MCP_TARGET_PROJECT
    ) {
        return Err(fail(
            "invalid_param",
            "'target' must be crew, kiro-cli or project",
        ));
    }
    if target != MCP_TARGET_CREW && action != MCP_ACTION_ADD {
        return Err(fail(
            "invalid_param",
            "'target' is only for adding a server",
        ));
    }
    if target != MCP_TARGET_CREW {
        out.insert(
            MCP_PARAM_TARGET.to_owned(),
            Value::String(target.to_owned()),
        );
    }
    if target == MCP_TARGET_PROJECT {
        let folder = p.get(MCP_PARAM_PROJECT_FOLDER).and_then(Value::as_str);
        let file = p.get(MCP_PARAM_PROJECT_FILE).and_then(Value::as_str);
        let Some(f_str) = folder else {
            return Err(fail(
                "invalid_param",
                "a project add needs the chat's folder",
            ));
        };
        if !os_isabs(f_str) || f_str.contains('\0') {
            return Err(fail(
                "invalid_param",
                "a project add needs the chat's folder",
            ));
        }
        let Some(name_str) = file else {
            return Err(fail(
                "invalid_param",
                "a project add writes .kiro/settings/mcp.json or .mcp.json",
            ));
        };
        if !project_mcp_files().contains(&name_str) {
            return Err(fail(
                "invalid_param",
                "a project add writes .kiro/settings/mcp.json or .mcp.json",
            ));
        }
        out.insert(
            MCP_PARAM_PROJECT_FOLDER.to_owned(),
            Value::String(os_normpath(f_str)),
        );
        out.insert(
            MCP_PARAM_PROJECT_FILE.to_owned(),
            Value::String(name_str.to_owned()),
        );
    } else if p.contains_key(MCP_PARAM_PROJECT_FOLDER) || p.contains_key(MCP_PARAM_PROJECT_FILE) {
        return Err(fail(
            "invalid_param",
            "a project folder is only for target 'project'",
        ));
    }

    let entry = p.get("entry");
    if action == MCP_ACTION_REMOVE {
        if entry.is_some_and(|v| !v.is_null()) {
            return Err(fail(
                "invalid_param",
                "'entry' is not used to remove a server",
            ));
        }
    } else {
        let Some(entry_val) = entry else {
            return Err(fail(
                "invalid_param",
                format!("server '{}' needs a command or a url", server),
            ));
        };
        let Some(em) = entry_val.as_object() else {
            return Err(fail(
                "invalid_param",
                format!("server '{}' needs a command or a url", server),
            ));
        };
        if !em.get("command").is_some_and(Value::is_string)
            && !em.get("url").is_some_and(Value::is_string)
        {
            return Err(fail(
                "invalid_param",
                format!("server '{}' needs a command or a url", server),
            ));
        }
        check_mcp_spec_shapes(server, em)?;
        if action == MCP_ACTION_ADD {
            if em.contains_key("disabled") {
                return Err(fail(
                    "invalid_param",
                    "'disabled' is not supported when adding a server",
                ));
            }
            if let Some(err) = mcp_validate_spec(entry_val, &HashSet::new()) {
                return Err(fail(
                    "invalid_param",
                    format!("server '{}': {}", server, err),
                ));
            }
        }
        let mut entry_copy = em.clone();
        let all_keys: HashSet<String> = em.keys().cloned().collect();
        if mcp_validate_spec(entry_val, &all_keys).is_none() {
            for (k, v) in mcp_clean_spec(em) {
                entry_copy.insert(k, v);
            }
        }
        out.insert("entry".to_owned(), Value::Object(entry_copy));
    }

    let use_now = clean_bool_opt(p, MCP_OPTION_USE_NOW, false)?;
    out.insert(
        MCP_OPTION_USE_NOW.to_owned(),
        Value::Bool(use_now.unwrap_or(true)),
    );
    if let Some(share) = clean_bool_opt(p, MCP_OPTION_SHARE, false)? {
        out.insert(MCP_OPTION_SHARE.to_owned(), Value::Bool(share));
    }
    if action != MCP_ACTION_REMOVE {
        let Some(Value::Bool(uses_folder)) = p.get(MCP_PARAM_USES_CHAT_FOLDER) else {
            return Err(fail(
                "invalid_param",
                format!(
                    "'{}' is required: true if the server reads or writes files in the chat's folder, false if it does not",
                    MCP_PARAM_USES_CHAT_FOLDER
                ),
            ));
        };
        out.insert(
            MCP_PARAM_USES_CHAT_FOLDER.to_owned(),
            Value::Bool(*uses_folder),
        );
    }
    Ok(Value::Object(out))
}

fn hook_clean_text(
    p: &Map<String, Value>,
    key: &str,
    max_len: usize,
    required: bool,
) -> Result<String, CardCatalogError> {
    let val = match p.get(key) {
        None => "",
        Some(Value::String(s)) => s.as_str(),
        Some(_) => return Err(fail("invalid_param", format!("'{}' must be text", key))),
    };
    if required && py_strip(val).is_empty() {
        return Err(fail("invalid_param", format!("'{}' is required", key)));
    }
    if val.chars().count() > max_len {
        return Err(fail(
            "invalid_param",
            format!("'{}' is longer than {} characters", key, max_len),
        ));
    }
    if let Some(hidden) = hook_hidden_character(val) {
        return Err(fail(
            "invalid_param",
            format!(
                "'{}' holds {}, which the card cannot show as itself; remove it",
                key, hidden
            ),
        ));
    }
    Ok(val.to_owned())
}

fn hook_stored_as_shown(body: &Value) -> Result<(), CardCatalogError> {
    let Some(bm) = body.as_object() else {
        return Err(fail("invalid_param", "args: must be a JSON object"));
    };
    let checks: &[(&str, usize, bool)] = &[
        ("name", HOOK_NAME_MAX, true),
        ("matcher", HOOK_MATCHER_MAX, false),
        ("command", HOOK_COMMAND_MAX, false),
        ("scope_bot", 128, false),
        ("scope_folder", 4096, false),
    ];
    for &(key, max_len, req) in checks {
        let orig = bm.get(key).and_then(Value::as_str).unwrap_or("");
        let sanitized = sanitize_string(orig);
        if req && sanitized.is_empty() {
            return Err(fail("invalid_param", format!("{}: must be non-empty", key)));
        }
        if sanitized.chars().count() > max_len {
            return Err(fail(
                "invalid_param",
                format!("{}: exceeds maximum length of {}", key, max_len),
            ));
        }
        if sanitized != orig {
            return Err(fail(
                "invalid_param",
                format!(
                    "'{}' would be saved differently from how the card shows it (for example a space at the end, or a character written two ways); write it plainly",
                    key
                ),
            ));
        }
    }
    Ok(())
}

fn clean_hook_create_params(p: &Map<String, Value>) -> Result<Value, CardCatalogError> {
    only_keys(
        p,
        &[
            "name",
            "matcher",
            "command",
            "does",
            HOOK_PARAM_SCOPE_BOT,
            HOOK_PARAM_SCOPE_FOLDER,
            HOOK_PARAM_OFFER_BOT,
            HOOK_PARAM_OFFER_FOLDER,
        ],
        "params",
    )?;
    if let Some(Value::String(m)) = p.get("matcher")
        && m.chars().any(py_isspace)
    {
        return Err(fail(
            "invalid_param",
            "'matcher' names tools, so it holds no spaces",
        ));
    }
    if let Some(Value::String(cmd)) = p.get("command")
        && cmd
            .split('\n')
            .any(|line| line != line.trim_end_matches([' ', '\t']))
    {
        return Err(fail(
            "invalid_param",
            "'command' has a space or tab at the end of a line",
        ));
    }
    let name = hook_clean_text(p, "name", HOOK_NAME_MAX, true)?;
    let matcher = hook_clean_text(p, "matcher", HOOK_MATCHER_MAX, false)?;
    let command = hook_clean_text(p, "command", HOOK_COMMAND_MAX, true)?;
    let does_raw = hook_clean_text(p, "does", HOOK_DOES_MAX, true)?;
    let does = py_strip(&does_raw).to_owned();
    if does.contains('\n') || does.contains('\t') {
        return Err(fail("invalid_param", "'does' is one sentence on one line"));
    }
    let does_body = does.trim_end_matches(HOOK_SENTENCE_END);
    if HOOK_MID_SENTENCE.iter().any(|m| does_body.contains(m)) {
        return Err(fail("invalid_param", "'does' is one sentence"));
    }
    let d_words = hook_words(&does);
    let n_words: HashSet<String> = hook_words(&name).into_iter().collect();
    if d_words.is_empty() || d_words.iter().all(|w| n_words.contains(w)) {
        return Err(fail(
            "invalid_param",
            "'does' must say in plain words what the person will see this hook stop or do, for someone who will not read the command, not list commands or repeat its name; e.g. 'Stops the agent from switching or resetting branches in /work/app'",
        ));
    }
    let mut out = Map::new();
    out.insert("name".to_owned(), Value::String(name));
    out.insert("matcher".to_owned(), Value::String(matcher));
    out.insert("command".to_owned(), Value::String(command));
    out.insert("does".to_owned(), Value::String(does));
    for key in [
        HOOK_PARAM_OFFER_BOT,
        HOOK_PARAM_OFFER_FOLDER,
        HOOK_PARAM_SCOPE_BOT,
        HOOK_PARAM_SCOPE_FOLDER,
    ] {
        let val = match p.get(key) {
            None => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(_) => return Err(fail("invalid_param", format!("'{}' must be text", key))),
        };
        out.insert(key.to_owned(), Value::String(val));
    }
    let offer_bot = out
        .get(HOOK_PARAM_OFFER_BOT)
        .and_then(Value::as_str)
        .unwrap_or("");
    let offer_folder = out
        .get(HOOK_PARAM_OFFER_FOLDER)
        .and_then(Value::as_str)
        .unwrap_or("");
    let scope_bot = out
        .get(HOOK_PARAM_SCOPE_BOT)
        .and_then(Value::as_str)
        .unwrap_or("");
    let scope_folder = out
        .get(HOOK_PARAM_SCOPE_FOLDER)
        .and_then(Value::as_str)
        .unwrap_or("");
    validate_hook_scope(offer_bot, offer_folder).map_err(|e| fail("invalid_param", e))?;
    if !offer_folder.is_empty() && os_normpath(&os_expanduser(offer_folder)) != offer_folder {
        return Err(fail(
            "invalid_param",
            "the offered folder is not a resolved path",
        ));
    }
    if !scope_bot.is_empty() && scope_bot != offer_bot {
        return Err(fail(
            "invalid_param",
            "the bot tick can only name the bot the card offers",
        ));
    }
    if !scope_folder.is_empty() && scope_folder != offer_folder {
        return Err(fail(
            "invalid_param",
            "the folder tick can only name the folder the card offers",
        ));
    }
    hook_stored_as_shown(&hook_create_body(&out))?;
    Ok(Value::Object(out))
}

fn clean_project_mcp_params(p: &Map<String, Value>) -> Result<Value, CardCatalogError> {
    only_keys(p, &["folder", "file", "server", "fingerprint"], "params")?;
    let Some(folder) = p.get("folder").and_then(Value::as_str) else {
        return Err(fail("invalid_param", "'folder' must be an absolute path"));
    };
    if !os_isabs(folder) || folder.chars().count() > PROJECT_MCP_MAX_FOLDER_CHARS {
        return Err(fail("invalid_param", "'folder' must be an absolute path"));
    }
    let Some(file) = p.get("file").and_then(Value::as_str) else {
        return Err(fail("invalid_param", "'file' must be a project MCP file"));
    };
    if !project_mcp_files().contains(&file) {
        return Err(fail("invalid_param", "'file' must be a project MCP file"));
    }
    let Some(server) = p.get("server").and_then(Value::as_str) else {
        return Err(fail("invalid_param", "'server' must name a server"));
    };
    if server.is_empty() || server.chars().count() > PROJECT_MCP_MAX_SERVER_NAME_CHARS {
        return Err(fail("invalid_param", "'server' must name a server"));
    }
    let Some(fp) = p.get("fingerprint").and_then(Value::as_str) else {
        return Err(fail(
            "invalid_param",
            "'fingerprint' must be a sha256 digest",
        ));
    };
    if fp.len() != 64
        || !fp
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(fail(
            "invalid_param",
            "'fingerprint' must be a sha256 digest",
        ));
    }
    let mut out = Map::new();
    out.insert("folder".to_owned(), Value::String(folder.to_owned()));
    out.insert("file".to_owned(), Value::String(file.to_owned()));
    out.insert("server".to_owned(), Value::String(server.to_owned()));
    out.insert("fingerprint".to_owned(), Value::String(fp.to_owned()));
    Ok(Value::Object(out))
}

fn clean_crewmate_memory_params(p: &Map<String, Value>) -> Result<Value, CardCatalogError> {
    only_keys(
        p,
        &["member", "store", "changes", MEMORY_FIELD_SKIP],
        "params",
    )?;
    let member = clean_member_name(p, "member", NAME_MAX)?;
    let Some(store) = p.get("store").and_then(Value::as_str) else {
        return Err(fail(
            "invalid_param",
            "'store' must be the bot's own memory store",
        ));
    };
    if store == DEFAULT_MEMORY_STORE || memory_store_name_defect(store).is_some() {
        return Err(fail(
            "invalid_param",
            "'store' must be the bot's own memory store",
        ));
    }
    let Some(raw) = p.get("changes").and_then(Value::as_array) else {
        return Err(fail(
            "invalid_param",
            format!("'changes' holds 1-{} changes", MEMORY_MAX_CHANGES),
        ));
    };
    if raw.is_empty() || raw.len() > MEMORY_MAX_CHANGES {
        return Err(fail(
            "invalid_param",
            format!("'changes' holds 1-{} changes", MEMORY_MAX_CHANGES),
        ));
    }
    let mut changes = Vec::with_capacity(raw.len());
    let mut seen_keys = HashSet::new();
    for (at, item) in raw.iter().enumerate() {
        let where_str = format!("change {}", at + 1);
        let Some(cm) = item.as_object() else {
            return Err(fail(
                "invalid_param",
                format!("{} must be an object", where_str),
            ));
        };
        only_keys(
            cm,
            &["kind", "id", "action", "text", "value", "reason"],
            &where_str,
        )?;
        let kind = cm.get("kind").and_then(Value::as_str).unwrap_or("");
        if !MEMORY_KINDS.contains(&kind) {
            return Err(fail(
                "invalid_param",
                format!("{}: 'kind' must be fact, episode or directive", where_str),
            ));
        }
        let Some(rid) = cm.get("id").and_then(Value::as_str) else {
            return Err(fail(
                "invalid_param",
                format!("{}: 'id' must be the id memory_list gave", where_str),
            ));
        };
        if rid.is_empty() || rid.chars().count() > MEMORY_ID_MAX {
            return Err(fail(
                "invalid_param",
                format!("{}: 'id' must be the id memory_list gave", where_str),
            ));
        }
        let action = cm.get("action").and_then(Value::as_str).unwrap_or("");
        if !matches!(action, MEMORY_ACTION_DELETE | MEMORY_ACTION_EDIT) {
            return Err(fail(
                "invalid_param",
                format!("{}: 'action' must be delete or edit", where_str),
            ));
        }
        let Some(reason) = cm.get("reason").and_then(Value::as_str) else {
            return Err(fail(
                "invalid_param",
                format!(
                    "{}: 'reason' is one line of at most {}",
                    where_str, MEMORY_REASON_MAX
                ),
            ));
        };
        if py_strip(reason).is_empty() || reason.chars().count() > MEMORY_REASON_MAX {
            return Err(fail(
                "invalid_param",
                format!(
                    "{}: 'reason' is one line of at most {}",
                    where_str, MEMORY_REASON_MAX
                ),
            ));
        }
        let mut entry = Map::new();
        entry.insert("kind".to_owned(), Value::String(kind.to_owned()));
        entry.insert("id".to_owned(), Value::String(rid.to_owned()));
        entry.insert("action".to_owned(), Value::String(action.to_owned()));
        entry.insert(
            "reason".to_owned(),
            Value::String(py_split_whitespace(reason).join(" ")),
        );
        if action == MEMORY_ACTION_DELETE {
            if cm.contains_key("text") || cm.contains_key("value") {
                return Err(fail(
                    "invalid_param",
                    format!("{}: a delete takes no text or value", where_str),
                ));
            }
        } else if matches!(kind, "episode" | MEMORY_LESSON) {
            let shortest = if kind == "episode" { 10 } else { 1 };
            let text_ok = !cm.contains_key("value")
                && cm.get("text").and_then(Value::as_str).is_some_and(|t| {
                    let len = py_strip(t).chars().count();
                    (shortest..=MEMORY_TEXT_MAX).contains(&len)
                });
            if !text_ok {
                let what = if kind == "episode" {
                    "an experience"
                } else {
                    "a lesson"
                };
                return Err(fail(
                    "invalid_param",
                    format!(
                        "{}: {} edit takes 'text' of {}-{} chars",
                        where_str, what, shortest, MEMORY_TEXT_MAX
                    ),
                ));
            }
            let cleaned = py_strip(cm.get("text").and_then(Value::as_str).unwrap_or("")).to_owned();
            entry.insert("text".to_owned(), Value::String(cleaned));
        } else {
            if cm.contains_key("text") || !cm.contains_key("value") {
                return Err(fail(
                    "invalid_param",
                    format!("{}: a fact edit takes the new 'value'", where_str),
                ));
            }
            if let Some(v) = cm.get("value") {
                entry.insert("value".to_owned(), v.clone());
            }
        }
        seen_keys.insert(format!("{}:{}", kind, rid));
        changes.push(Value::Object(entry));
    }
    if seen_keys.len() != changes.len() {
        return Err(fail(
            "invalid_param",
            "each memory may appear in only one change",
        ));
    }
    let mut skip_set = BTreeSet::new();
    if let Some(skip_val) = p.get(MEMORY_FIELD_SKIP) {
        let Some(arr) = skip_val.as_array() else {
            return Err(fail(
                "invalid_param",
                "'skip' lists row numbers of this card",
            ));
        };
        for item in arr {
            let Some(idx) = as_strict_int(item) else {
                return Err(fail(
                    "invalid_param",
                    "'skip' lists row numbers of this card",
                ));
            };
            if idx < 0 || (idx as usize) >= changes.len() {
                return Err(fail(
                    "invalid_param",
                    "'skip' lists row numbers of this card",
                ));
            }
            skip_set.insert(idx);
        }
    }
    let mut out = Map::new();
    out.insert("member".to_owned(), Value::String(member));
    out.insert("store".to_owned(), Value::String(store.to_owned()));
    out.insert("changes".to_owned(), Value::Array(changes));
    if !skip_set.is_empty() {
        out.insert(
            MEMORY_FIELD_SKIP.to_owned(),
            Value::Array(skip_set.into_iter().map(Value::from).collect()),
        );
    }
    Ok(Value::Object(out))
}

fn clean_memory_send_params(p: &Map<String, Value>) -> Result<Value, CardCatalogError> {
    only_keys(
        p,
        &[
            "to",
            "items",
            MEMORY_FIELD_SKIP,
            "source",
            "sender",
            "nonce",
        ],
        "params",
    )?;
    let to = clean_member_name(p, "to", NAME_MAX)?;
    let Some(source) = p.get("source").and_then(Value::as_str) else {
        return Err(fail(
            "invalid_param",
            "this chat has no memory to send from",
        ));
    };
    if memory_store_name_defect(source).is_some() {
        return Err(fail(
            "invalid_param",
            "this chat has no memory to send from",
        ));
    }
    let sender = match p.get("sender") {
        None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err(fail("invalid_param", "'sender' is set by the gateway")),
    };
    let Some(nonce) = p.get("nonce").and_then(Value::as_str) else {
        return Err(fail("invalid_param", "'nonce' is set by the gateway"));
    };
    let nlen = nonce.chars().count();
    if !(16..=64).contains(&nlen) || !nonce.chars().all(char::is_alphanumeric) {
        return Err(fail("invalid_param", "'nonce' is set by the gateway"));
    }
    let Some(raw) = p.get("items").and_then(Value::as_array) else {
        return Err(fail(
            "invalid_param",
            format!(
                "'items' holds 1-{} memories; send a larger set on several cards",
                MEMORY_SEND_MAX_ITEMS
            ),
        ));
    };
    if raw.is_empty() || raw.len() > MEMORY_SEND_MAX_ITEMS {
        return Err(fail(
            "invalid_param",
            format!(
                "'items' holds 1-{} memories; send a larger set on several cards",
                MEMORY_SEND_MAX_ITEMS
            ),
        ));
    }
    let mut items = Vec::with_capacity(raw.len());
    let mut seen = HashSet::new();
    for (at, item) in raw.iter().enumerate() {
        let where_str = format!("item {}", at + 1);
        let Some(im) = item.as_object() else {
            return Err(fail(
                "invalid_param",
                format!("{} must be an object", where_str),
            ));
        };
        only_keys(im, &["kind", "id", "reason"], &where_str)?;
        let kind = im.get("kind").and_then(Value::as_str).unwrap_or("");
        if !MEMORY_KINDS.contains(&kind) {
            return Err(fail(
                "invalid_param",
                format!("{}: 'kind' must be fact, episode or directive", where_str),
            ));
        }
        let Some(rid) = im.get("id").and_then(Value::as_str) else {
            return Err(fail(
                "invalid_param",
                format!(
                    "{}: 'id' must be the key or id memory_recall, learn_list or memory_list gave",
                    where_str
                ),
            ));
        };
        if rid.is_empty() || rid.chars().count() > MEMORY_SEND_ID_MAX {
            return Err(fail(
                "invalid_param",
                format!(
                    "{}: 'id' must be the key or id memory_recall, learn_list or memory_list gave",
                    where_str
                ),
            ));
        }
        let mut entry = Map::new();
        entry.insert("kind".to_owned(), Value::String(kind.to_owned()));
        entry.insert("id".to_owned(), Value::String(rid.to_owned()));
        if let Some(rv) = im.get("reason")
            && !rv.is_null()
        {
            let Some(rs) = rv.as_str() else {
                return Err(fail(
                    "invalid_param",
                    format!(
                        "{}: 'reason' is one line of at most {}",
                        where_str, MEMORY_REASON_MAX
                    ),
                ));
            };
            if rs.chars().count() > MEMORY_REASON_MAX {
                return Err(fail(
                    "invalid_param",
                    format!(
                        "{}: 'reason' is one line of at most {}",
                        where_str, MEMORY_REASON_MAX
                    ),
                ));
            }
            let norm = py_split_whitespace(rs).join(" ");
            if !norm.is_empty() {
                entry.insert("reason".to_owned(), Value::String(norm));
            }
        }
        seen.insert(format!("{}:{}", kind, rid));
        items.push(Value::Object(entry));
    }
    if seen.len() != items.len() {
        return Err(fail("invalid_param", "each memory may appear only once"));
    }
    let mut skip_set = BTreeSet::new();
    if let Some(skip_val) = p.get(MEMORY_FIELD_SKIP) {
        let Some(arr) = skip_val.as_array() else {
            return Err(fail(
                "invalid_param",
                "'skip' lists row numbers of this card",
            ));
        };
        for item in arr {
            let Some(idx) = as_strict_int(item) else {
                return Err(fail(
                    "invalid_param",
                    "'skip' lists row numbers of this card",
                ));
            };
            if idx < 0 || (idx as usize) >= items.len() {
                return Err(fail(
                    "invalid_param",
                    "'skip' lists row numbers of this card",
                ));
            }
            skip_set.insert(idx);
        }
    }
    let mut out = Map::new();
    out.insert("to".to_owned(), Value::String(to));
    out.insert("items".to_owned(), Value::Array(items));
    out.insert("source".to_owned(), Value::String(source.to_owned()));
    out.insert("sender".to_owned(), Value::String(sender));
    out.insert("nonce".to_owned(), Value::String(nonce.to_owned()));
    if !skip_set.is_empty() {
        out.insert(
            MEMORY_FIELD_SKIP.to_owned(),
            Value::Array(skip_set.into_iter().map(Value::from).collect()),
        );
    }
    Ok(Value::Object(out))
}

fn clean_import_parts(p: &Map<String, Value>) -> Result<Map<String, Value>, CardCatalogError> {
    let mut out = Map::new();
    if let Some(rules) = clean_str_opt(p, "rules", false, MEMBER_RULES_MAX_CHARS, None, true)?
        && !rules.is_empty()
    {
        out.insert("rules".to_owned(), Value::String(rules));
    }
    if let Some(crons_val) = p.get("crons")
        && !crons_val.is_null()
    {
        let Some(crons) = crons_val.as_array() else {
            return Err(fail(
                "invalid_param",
                format!("'crons' must be a list of at most {}", IMPORT_MAX_CRONS),
            ));
        };
        if crons.len() > IMPORT_MAX_CRONS {
            return Err(fail(
                "invalid_param",
                format!("'crons' must be a list of at most {}", IMPORT_MAX_CRONS),
            ));
        }
        let mut clean_crons = Vec::new();
        for job in crons {
            let Some(jm) = job.as_object() else {
                return Err(fail("invalid_param", "each cron must be an object"));
            };
            only_keys(
                jm,
                &["name", "message", "cron_expr", "timezone", "script"],
                "crons",
            )?;
            let (expr, tz) = clean_cron(jm, true)?;
            let mut c = Map::new();
            c.insert(
                "name".to_owned(),
                Value::String(clean_str_req(jm, "name", NAME_MAX, None, false)?),
            );
            c.insert(
                "cron_expr".to_owned(),
                Value::String(expr.unwrap_or_default()),
            );
            if let Some(t) = tz {
                c.insert("timezone".to_owned(), Value::String(t));
            }
            let script = clean_str_opt(jm, "script", false, NAME_MAX, re_import_script(), false)?;
            if let Some(ref sc) = script
                && !sc.is_empty()
            {
                c.insert("script".to_owned(), Value::String(sc.clone()));
            }
            let msg_required = script.as_deref().is_none_or(str::is_empty);
            if let Some(msg) = clean_str_opt(jm, "message", msg_required, TEXT_MAX, None, false)?
                && !msg.is_empty()
            {
                c.insert("message".to_owned(), Value::String(msg));
            }
            clean_crons.push(Value::Object(c));
        }
        if !clean_crons.is_empty() {
            out.insert("crons".to_owned(), Value::Array(clean_crons));
        }
    }
    if let Some(skills_val) = p.get("skills")
        && !skills_val.is_null()
    {
        let Some(skills) = skills_val.as_array() else {
            return Err(fail(
                "invalid_param",
                format!("'skills' must be a list of at most {}", IMPORT_MAX_SKILLS),
            ));
        };
        if skills.len() > IMPORT_MAX_SKILLS {
            return Err(fail(
                "invalid_param",
                format!("'skills' must be a list of at most {}", IMPORT_MAX_SKILLS),
            ));
        }
        let mut refs = Vec::new();
        let mut seen = HashSet::new();
        for rf in skills {
            let Some(rm) = rf.as_object() else {
                return Err(fail("invalid_param", "each skill must be an object"));
            };
            only_keys(rm, &["name", "source"], "skills")?;
            let name = clean_str_req(rm, "name", NAME_MAX, re_import_part(), false)?;
            let source = clean_str_req(rm, "source", NAME_MAX, re_import_skill_source(), false)?;
            seen.insert(name.clone());
            let mut item = Map::new();
            item.insert("name".to_owned(), Value::String(name));
            item.insert("source".to_owned(), Value::String(source));
            refs.push(Value::Object(item));
        }
        if seen.len() != refs.len() {
            return Err(fail("invalid_param", "'skills' names one skill twice"));
        }
        if !refs.is_empty() {
            out.insert("skills".to_owned(), Value::Array(refs));
        }
    }
    if let Some(traits_val) = p.get("avatar_traits")
        && !traits_val.is_null()
    {
        let Some(tm) = traits_val.as_object() else {
            return Err(fail("invalid_param", "'avatar_traits' must be an object"));
        };
        if let Some(face) = safe_avatar_traits(tm) {
            out.insert("avatar_traits".to_owned(), Value::Object(face));
        }
    }
    for key in ["model_hint", "reasoning_effort_hint"] {
        if let Some(hint) = clean_str_opt(p, key, false, 72, None, true)?
            && !hint.is_empty()
        {
            out.insert(key.to_owned(), Value::String(hint));
        }
    }
    if let Some(tpl) = clean_str_opt(
        p,
        "dashboard_template",
        false,
        NAME_MAX,
        re_import_template(),
        false,
    )? && !tpl.is_empty()
    {
        out.insert("dashboard_template".to_owned(), Value::String(tpl));
    }
    if let Some(dig) = clean_str_opt(p, "bundle_sha256", false, NAME_MAX, re_sha256(), false)?
        && !dig.is_empty()
    {
        out.insert("bundle_sha256".to_owned(), Value::String(dig));
    }
    Ok(out)
}

fn clean_template_clear(p: &Map<String, Value>) -> Result<Vec<String>, CardCatalogError> {
    let Some(val) = p.get("clear") else {
        return Ok(Vec::new());
    };
    let Some(arr) = val.as_array() else {
        return Err(fail(
            "invalid_param",
            format!(
                "'clear' must list template fields to empty: {}",
                TEMPLATE_LIST_FIELDS.join(", ")
            ),
        ));
    };
    let mut out = Vec::new();
    for item in arr {
        let Some(s) = item.as_str() else {
            return Err(fail(
                "invalid_param",
                format!(
                    "'clear' must list template fields to empty: {}",
                    TEMPLATE_LIST_FIELDS.join(", ")
                ),
            ));
        };
        if !TEMPLATE_LIST_FIELDS.contains(&s) {
            return Err(fail(
                "invalid_param",
                format!(
                    "'clear' must list template fields to empty: {}",
                    TEMPLATE_LIST_FIELDS.join(", ")
                ),
            ));
        }
        if !out.iter().any(|x| x == s) {
            out.push(s.to_owned());
        }
    }
    Ok(out)
}

/// Normalize and validate `params` for change-card `kind`.
pub fn validate_params(kind: &str, params: &Value) -> Result<Value, CardCatalogError> {
    if get_kind(kind).is_none() {
        return Err(fail(
            "unknown_kind",
            format!("unknown card kind '{}'", take_chars(kind, 64)),
        ));
    }
    let Some(p) = params.as_object() else {
        return Err(fail("invalid_params", "params must be an object"));
    };
    let size = py_json_dumps(params, false, false, false).chars().count();
    if size > PARAMS_MAX_BYTES {
        return Err(fail("invalid_params", "params are too large"));
    }

    match kind {
        KIND_SETTING_CHANGE => {
            only_keys(p, &["setting_id", "path", "value", "op", "item"], "params")?;
            if p.contains_key("setting_id") == p.contains_key("path") {
                return Err(fail(
                    "invalid_param",
                    "give exactly one of 'setting_id' or 'path'",
                ));
            }
            let mut out = Map::new();
            if p.contains_key("setting_id") {
                out.insert(
                    "setting_id".to_owned(),
                    Value::String(clean_str_req(p, "setting_id", 200, re_setting_id(), false)?),
                );
            } else {
                out.insert(
                    "path".to_owned(),
                    Value::String(clean_str_req(p, "path", 200, re_config_path(), false)?),
                );
            }
            if p.contains_key("op") || p.contains_key("item") {
                if p.contains_key("value") {
                    return Err(fail(
                        "invalid_param",
                        "give either 'value' or 'op' with 'item', not both",
                    ));
                }
                let op = p.get("op").and_then(Value::as_str).unwrap_or("");
                if !matches!(op, LIST_OP_ADD | LIST_OP_REMOVE) {
                    return Err(fail("invalid_param", "'op' must be 'add' or 'remove'"));
                }
                if !p.get("item").is_some_and(Value::is_string) {
                    return Err(fail("invalid_param", "'item' must be a string"));
                }
                out.insert("op".to_owned(), Value::String(op.to_owned()));
                out.insert(
                    "item".to_owned(),
                    Value::String(clean_str_req(p, "item", LIST_ITEM_MAX, None, false)?),
                );
                return Ok(Value::Object(out));
            }
            let Some(val) = p.get("value") else {
                return Err(fail("missing_param", "'value' is required"));
            };
            if val.is_array() {
                return Err(fail(
                    "invalid_param",
                    "'value' must be a scalar or a record",
                ));
            }
            out.insert("value".to_owned(), val.clone());
            Ok(Value::Object(out))
        }
        KIND_SCHEDULE_CREATE => {
            only_keys(
                p,
                &["name", "message", "cron_expr", "at", "timezone"],
                "params",
            )?;
            if p.contains_key("cron_expr") == p.contains_key("at") {
                return Err(fail(
                    "invalid_param",
                    "give exactly one of 'cron_expr' or 'at'",
                ));
            }
            let mut out = Map::new();
            out.insert(
                "name".to_owned(),
                Value::String(clean_str_req(p, "name", NAME_MAX, None, false)?),
            );
            out.insert(
                "message".to_owned(),
                Value::String(clean_str_req(p, "message", TEXT_MAX, None, false)?),
            );
            let tz = if p.contains_key("at") {
                out.insert("at".to_owned(), Value::String(clean_at(p)?));
                clean_str_opt(p, "timezone", false, 64, None, true)?.filter(|t| !t.is_empty())
            } else {
                let (expr, t) = clean_cron(p, true)?;
                out.insert(
                    "cron_expr".to_owned(),
                    Value::String(expr.unwrap_or_default()),
                );
                t
            };
            if let Some(t) = tz {
                out.insert("timezone".to_owned(), Value::String(t));
            }
            Ok(Value::Object(out))
        }
        KIND_SCHEDULE_UPDATE => {
            only_keys(p, &["id", "fields"], "params")?;
            let job_id = clean_str_req(p, "id", NAME_MAX, re_id(), false)?;
            let Some(fields) = p.get("fields").and_then(Value::as_object) else {
                return Err(fail("invalid_param", "'fields' must be a non-empty object"));
            };
            if fields.is_empty() {
                return Err(fail("invalid_param", "'fields' must be a non-empty object"));
            }
            only_keys(
                fields,
                &["name", "message", "cron_expr", "timezone"],
                "fields",
            )?;
            let mut f = Map::new();
            if fields.contains_key("name") {
                f.insert(
                    "name".to_owned(),
                    Value::String(clean_str_req(fields, "name", NAME_MAX, None, false)?),
                );
            }
            if fields.contains_key("message") {
                f.insert(
                    "message".to_owned(),
                    Value::String(clean_str_req(fields, "message", TEXT_MAX, None, false)?),
                );
            }
            if fields.contains_key("cron_expr") {
                let (expr, _) = clean_cron(fields, true)?;
                f.insert(
                    "cron_expr".to_owned(),
                    Value::String(expr.unwrap_or_default()),
                );
            }
            if fields.contains_key("timezone") {
                let tz = clean_str_req(fields, "timezone", 64, None, true)?;
                f.insert("timezone".to_owned(), Value::String(tz));
            }
            let mut out = Map::new();
            out.insert("id".to_owned(), Value::String(job_id));
            out.insert("fields".to_owned(), Value::Object(f));
            Ok(Value::Object(out))
        }
        KIND_CREWMATE_CREATE => {
            only_keys(p, &["name", "goal", "schedule", "model"], "params")?;
            let mut out = Map::new();
            out.insert(
                "name".to_owned(),
                Value::String(clean_member_name(p, "name", CREWMATE_NAME_MAX)?),
            );
            out.insert(
                "goal".to_owned(),
                Value::String(clean_str_req(p, "goal", CREWMATE_GOAL_MAX, None, false)?),
            );
            if let Some(model) = clean_str_opt(p, "model", false, 64, None, true)?
                && !model.is_empty()
            {
                out.insert("model".to_owned(), Value::String(model));
            }
            if let Some(sched_val) = p.get("schedule")
                && !sched_val.is_null()
            {
                let Some(sm) = sched_val.as_object() else {
                    return Err(fail("invalid_param", "'schedule' must be an object"));
                };
                only_keys(sm, &["cron_expr", "timezone"], "schedule")?;
                let (expr, tz) = clean_cron(sm, true)?;
                let mut sc = Map::new();
                sc.insert(
                    "cron_expr".to_owned(),
                    Value::String(expr.unwrap_or_default()),
                );
                if let Some(t) = tz {
                    sc.insert("timezone".to_owned(), Value::String(t));
                }
                out.insert("schedule".to_owned(), Value::Object(sc));
            }
            Ok(Value::Object(out))
        }
        KIND_CREWMATE_IMPORT => {
            only_keys(
                p,
                &[
                    "name",
                    "description",
                    "goal",
                    "sender",
                    "format_version",
                    "rules",
                    "crons",
                    "skills",
                    "avatar_traits",
                    "model_hint",
                    "reasoning_effort_hint",
                    "dashboard_template",
                    "bundle_sha256",
                    "not_imported",
                    "carried",
                ],
                "params",
            )?;
            let fv = p.get("format_version");
            let fv_ok = fv.is_some_and(|v| {
                CREWMATE_FORMAT_VERSIONS
                    .iter()
                    .any(|&ver| py_eq(v, &Value::from(ver)))
            });
            if !fv_ok {
                return Err(fail(
                    "invalid_param",
                    "'format_version' is not one this version reads",
                ));
            }
            let mut out = Map::new();
            out.insert(
                "name".to_owned(),
                Value::String(clean_member_name(p, "name", CREWMATE_NAME_MAX)?),
            );
            if let Some(fv_val) = fv {
                out.insert("format_version".to_owned(), fv_val.clone());
            }
            for (key, max_len) in [("description", CREWMATE_DESCRIPTION_MAX), ("sender", 64)] {
                if let Some(text) = clean_str_opt(p, key, false, max_len, None, true)?
                    && !text.is_empty()
                {
                    out.insert(key.to_owned(), Value::String(text));
                }
            }
            if p.get("goal").is_some_and(|v| !v.is_null()) {
                out.insert(
                    "goal".to_owned(),
                    Value::String(clean_goal_text_param(p, "goal", LONG_TERM_GOAL_MAX, true)?),
                );
            }
            for (k, v) in clean_import_parts(p)? {
                out.insert(k, v);
            }
            let default_empty = Value::Array(Vec::new());
            let left_out = clean_str_list(
                Some(p.get("not_imported").unwrap_or(&default_empty)),
                "not_imported",
                32,
            )?;
            if left_out
                .iter()
                .any(|c| !NOT_IMPORTED_CODES.contains(&c.as_str()))
            {
                return Err(fail(
                    "invalid_param",
                    "'not_imported' names a part this version does not know",
                ));
            }
            if !left_out.is_empty() {
                out.insert(
                    "not_imported".to_owned(),
                    Value::Array(left_out.into_iter().map(Value::String).collect()),
                );
            }
            let carried = crewmate_carried_validate(p.get("carried"))?;
            if !carried.is_empty() {
                if !out.contains_key("bundle_sha256") {
                    return Err(fail(
                        "invalid_param",
                        "carried files need the file they came from",
                    ));
                }
                out.insert("carried".to_owned(), Value::Object(carried));
            }
            Ok(Value::Object(out))
        }
        KIND_CREWMATE_UPDATE => {
            only_keys(p, &["name", "fields"], "params")?;
            let name = clean_member_name(p, "name", NAME_MAX)?;
            let Some(fields) = p.get("fields").and_then(Value::as_object) else {
                return Err(fail("invalid_param", "'fields' must be a non-empty object"));
            };
            if fields.is_empty() {
                return Err(fail("invalid_param", "'fields' must be a non-empty object"));
            }
            only_keys(
                fields,
                &[
                    "description",
                    "display_name",
                    "model",
                    "reasoning_effort",
                    "approval_mode",
                    "dynamic_capabilities",
                ],
                "fields",
            )?;
            let mut f = Map::new();
            for key in fields.keys() {
                if key == "dynamic_capabilities" {
                    let b = clean_bool_opt(fields, key, true)?.unwrap_or(false);
                    f.insert(key.clone(), Value::Bool(b));
                    continue;
                }
                let max_len = if key == "description" { TEXT_MAX } else { 64 };
                let s = clean_str_req(fields, key, max_len, None, true)?;
                f.insert(key.clone(), Value::String(s));
            }
            if let Some(am) = f.get("approval_mode")
                && !am
                    .as_str()
                    .is_some_and(|s| MEMBER_APPROVAL_MODES.contains(&s))
            {
                return Err(fail(
                    "invalid_param",
                    format!(
                        "'approval_mode' must be one of {}",
                        MEMBER_APPROVAL_MODES.join(", ")
                    ),
                ));
            }
            let mut out = Map::new();
            out.insert("name".to_owned(), Value::String(name));
            out.insert("fields".to_owned(), Value::Object(f));
            Ok(Value::Object(out))
        }
        KIND_CREWMATE_CAPABILITIES => {
            only_keys(p, &["member", "draft", "origins"], "params")?;
            let member = clean_member_name(p, "member", NAME_MAX)?;
            let Some(draft) = p.get("draft").and_then(Value::as_object) else {
                return Err(fail("invalid_param", "'draft' must be an object"));
            };
            only_keys(draft, &["operations", "enroll"], "draft")?;
            let Some(ops) = draft.get("operations").and_then(Value::as_array) else {
                return Err(fail(
                    "invalid_param",
                    "'draft.operations' must be a non-empty list",
                ));
            };
            if ops.is_empty() || ops.len() > MAX_CAPABILITY_OPS {
                return Err(fail(
                    "invalid_param",
                    "'draft.operations' must be a non-empty list",
                ));
            }
            let mut clean_ops = Vec::with_capacity(ops.len());
            for op in ops {
                let Some(om) = op.as_object() else {
                    return Err(fail("invalid_param", "each operation must be an object"));
                };
                only_keys(om, &["section", "id", "action", "value"], "operation")?;
                let action = om.get("action").and_then(Value::as_str).unwrap_or("");
                if !matches!(action, "set" | "remove" | "inherit") {
                    return Err(fail(
                        "invalid_param",
                        "operation action must be set, remove or inherit",
                    ));
                }
                let Some(section) = om.get("section").and_then(Value::as_str) else {
                    return Err(fail("invalid_param", "operation needs section and id"));
                };
                if !om.get("id").is_some_and(Value::is_string) {
                    return Err(fail("invalid_param", "operation needs section and id"));
                }
                if section == "toolsSettings" {
                    return Err(fail(
                        "invalid_param",
                        "a Bot's tool settings are not changed by a card",
                    ));
                }
                if action == "set" && !om.contains_key("value") {
                    return Err(fail("invalid_param", "a set operation needs a value"));
                }
                clean_ops.push(op.clone());
            }
            let mut clean_draft = Map::new();
            clean_draft.insert("operations".to_owned(), Value::Array(clean_ops));
            if draft.contains_key("enroll") {
                let b = clean_bool_opt(draft, "enroll", true)?.unwrap_or(false);
                clean_draft.insert("enroll".to_owned(), Value::Bool(b));
            }
            let mut out = Map::new();
            out.insert("member".to_owned(), Value::String(member));
            out.insert("draft".to_owned(), Value::Object(clean_draft));
            if let Some(orig) = p.get("origins") {
                let cleaned = clean_mate_origins(orig).map_err(|e| fail("invalid_param", e))?;
                out.insert("origins".to_owned(), cleaned);
            }
            Ok(Value::Object(out))
        }
        KIND_CREWMATE_GOAL => {
            only_keys(
                p,
                &["member", "long_term", "goal_id", "heartbeat"],
                "params",
            )?;
            let mut out = Map::new();
            out.insert(
                "member".to_owned(),
                Value::String(clean_member_name(p, "member", NAME_MAX)?),
            );
            out.insert(
                "long_term".to_owned(),
                Value::String(clean_goal_text_param(
                    p,
                    "long_term",
                    LONG_TERM_GOAL_MAX,
                    true,
                )?),
            );
            if p.contains_key("heartbeat") {
                let b = clean_bool_opt(p, "heartbeat", true)?.unwrap_or(false);
                out.insert("heartbeat".to_owned(), Value::Bool(b));
            }
            if let Some(gid) = p.get("goal_id") {
                if !is_goal_id_val(gid) {
                    return Err(fail(
                        "invalid_param",
                        "'goal_id' must be one of the Bot's goal ids",
                    ));
                }
                out.insert("goal_id".to_owned(), gid.clone());
            }
            Ok(Value::Object(out))
        }
        KIND_CREWMATE_KEY_RESULTS => {
            only_keys(p, &["member", "items"], "params")?;
            let Some(raw) = p.get("items").and_then(Value::as_array) else {
                return Err(fail(
                    "invalid_param",
                    "'items' must hold at least one key result",
                ));
            };
            if raw.is_empty() {
                return Err(fail(
                    "invalid_param",
                    "'items' must hold at least one key result",
                ));
            }
            let mut items: Vec<Value> = Vec::with_capacity(raw.len());
            let mut seen_pairs: Vec<(String, String)> = Vec::new();
            for item in raw {
                let Some(im) = item.as_object() else {
                    return Err(fail(
                        "invalid_param",
                        "each key result is {text, target, goal_ids?}",
                    ));
                };
                only_keys(im, &["text", "target", "goal_ids"], "key result")?;
                let text = clean_goal_text_param(im, "text", KR_TEXT_MAX, false)?;
                let target = clean_goal_text_param(im, "target", KR_VALUE_MAX, false)?;
                if seen_pairs.iter().any(|(t, tg)| t == &text && tg == &target) {
                    return Err(fail(
                        "invalid_param",
                        "two key results have the same text and target",
                    ));
                }
                seen_pairs.push((text.clone(), target.clone()));
                let mut kr = Map::new();
                kr.insert("text".to_owned(), Value::String(text));
                kr.insert("target".to_owned(), Value::String(target));
                if let Some(links_val) = im.get("goal_ids") {
                    let Some(links) = links_val.as_array() else {
                        return Err(fail(
                            "invalid_param",
                            "'goal_ids' is a list of the Bot's goal ids",
                        ));
                    };
                    if !links.iter().all(is_goal_id_val) {
                        return Err(fail(
                            "invalid_param",
                            "'goal_ids' is a list of the Bot's goal ids",
                        ));
                    }
                    let mut dedup: Vec<Value> = Vec::new();
                    for g in links {
                        if !dedup.contains(g) {
                            dedup.push(g.clone());
                        }
                    }
                    kr.insert("goal_ids".to_owned(), Value::Array(dedup));
                }
                items.push(Value::Object(kr));
            }
            let mut out = Map::new();
            out.insert(
                "member".to_owned(),
                Value::String(clean_member_name(p, "member", NAME_MAX)?),
            );
            out.insert("items".to_owned(), Value::Array(items));
            Ok(Value::Object(out))
        }
        KIND_CREWMATE_CHECK_INS => {
            only_keys(
                p,
                &[
                    "member",
                    "daily",
                    "weekly",
                    "monthly",
                    "heartbeat",
                    "weekday",
                    "month_day",
                    "time",
                    "interval",
                ],
                "params",
            )?;
            let mut out = Map::new();
            out.insert(
                "member".to_owned(),
                Value::String(clean_member_name(p, "member", NAME_MAX)?),
            );
            for key in ["daily", "weekly", "monthly", "heartbeat"] {
                if p.contains_key(key) {
                    let b = clean_bool_opt(p, key, true)?.unwrap_or(false);
                    out.insert(key.to_owned(), Value::Bool(b));
                }
            }
            for (key, low, high) in [
                ("weekday", 0_i64, 6_i64),
                ("month_day", 1_i64, MAX_MONTH_DAY),
            ] {
                if let Some(v) = p.get(key) {
                    let Some(n) = as_strict_int(v) else {
                        return Err(fail(
                            "invalid_param",
                            format!("'{}' must be {} to {}", key, low, high),
                        ));
                    };
                    if !(low..=high).contains(&n) {
                        return Err(fail(
                            "invalid_param",
                            format!("'{}' must be {} to {}", key, low, high),
                        ));
                    }
                    out.insert(key.to_owned(), Value::from(n));
                }
            }
            if let Some(tv) = p.get("time") {
                let Some(t) = tv.as_str() else {
                    return Err(fail("invalid_param", "'time' must be HH:MM (24-hour)"));
                };
                if !is_check_in_time_str(t) {
                    return Err(fail("invalid_param", "'time' must be HH:MM (24-hour)"));
                }
                out.insert("time".to_owned(), Value::String(t.to_owned()));
            }
            if let Some(iv) = p.get("interval") {
                let Some(n) = is_heartbeat_interval_val(iv) else {
                    let list = HEARTBEAT_INTERVALS
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(fail(
                        "invalid_param",
                        format!("'interval' must be one of {}", list),
                    ));
                };
                out.insert("interval".to_owned(), Value::from(n));
            }
            if out.len() == 1 {
                return Err(fail(
                    "invalid_param",
                    "give at least one check-in or its timing",
                ));
            }
            Ok(Value::Object(out))
        }
        KIND_CREWMATE_DASHBOARD_PAGE => {
            only_keys(p, &["member"], "params")?;
            let mut out = Map::new();
            out.insert(
                "member".to_owned(),
                Value::String(clean_member_name(p, "member", NAME_MAX)?),
            );
            Ok(Value::Object(out))
        }
        KIND_TEMPLATE_UPDATE => {
            only_keys(p, &["template", "fields", "clear"], "params")?;
            let template = clean_str_req(p, "template", NAME_MAX, re_template_name(), false)?;
            let clear = clean_template_clear(p)?;
            let empty_map = Map::new();
            let fields_opt = p.get("fields");
            let fields: &Map<String, Value> = match fields_opt {
                None | Some(Value::Null) if !clear.is_empty() => &empty_map,
                Some(Value::Object(m)) if !m.is_empty() || !clear.is_empty() => m,
                _ => {
                    return Err(fail(
                        "invalid_param",
                        "'fields' must be a non-empty object; to empty a list field, name it in 'clear'",
                    ));
                }
            };
            only_keys(
                fields,
                &["tools", "allowedTools", "skills", "model"],
                "fields",
            )?;
            let mut f = Map::new();
            for &key in TEMPLATE_LIST_FIELDS {
                if let Some(v) = fields.get(key) {
                    let items = clean_str_list(Some(v), key, 512)?;
                    f.insert(
                        key.to_owned(),
                        Value::Array(items.into_iter().map(Value::String).collect()),
                    );
                }
                if clear.iter().any(|c| c == key) {
                    if f.get(key).is_some_and(py_truthy) {
                        return Err(fail(
                            "invalid_param",
                            format!("'{}' is named in 'clear' and given items in 'fields'", key),
                        ));
                    }
                    f.insert(key.to_owned(), Value::Array(Vec::new()));
                }
            }
            if fields.contains_key("model") {
                f.insert(
                    "model".to_owned(),
                    Value::String(clean_str_req(fields, "model", 64, None, true)?),
                );
            }
            let mut out = Map::new();
            out.insert("template".to_owned(), Value::String(template));
            out.insert("fields".to_owned(), Value::Object(f));
            Ok(Value::Object(out))
        }
        KIND_TEMPLATE_MCP_SERVER => {
            only_keys(
                p,
                &["template", "server", "entry", "origin", "mount_only"],
                "params",
            )?;
            let template = clean_str_req(p, "template", NAME_MAX, re_template_name(), false)?;
            let server = clean_str_req(p, "server", NAME_MAX, None, false)?;
            if !py_fullmatch(re_template_server(), &server) {
                return Err(fail(
                    "invalid_param",
                    "'server' can't be added to an agent template: use up to 64 letters, digits, '.', '_', '-' or ':', starting and ending with a letter or digit",
                ));
            }
            let mut out = Map::new();
            out.insert("template".to_owned(), Value::String(template));
            out.insert("server".to_owned(), Value::String(server));
            if let Some(mo) = p.get("mount_only") {
                let Some(b) = mo.as_bool() else {
                    return Err(fail("invalid_param", "'mount_only' must be a boolean"));
                };
                if b {
                    out.insert("mount_only".to_owned(), Value::Bool(true));
                }
            }
            let Some(entry_map) = p.get("entry").and_then(Value::as_object) else {
                return Err(fail("invalid_param", "'entry' must be an object"));
            };
            let clean_entry = template_addition_validate_entry(entry_map)
                .map_err(|e| fail("invalid_param", format!("'entry' refused: {}", e)))?;
            out.insert("entry".to_owned(), clean_entry);
            let Some(origin) = p.get("origin").and_then(Value::as_object) else {
                return Err(fail("invalid_param", "'origin' must be an object"));
            };
            only_keys(origin, &["source", "registry_id"], "origin")?;
            let source = origin.get("source").and_then(Value::as_str).unwrap_or("");
            if !TEMPLATE_SERVER_SOURCES.contains(&source) {
                return Err(fail(
                    "invalid_param",
                    "'origin.source' must be gateway or registry",
                ));
            }
            if source == "registry" {
                let rid = clean_str_req(origin, "registry_id", 200, None, false)?;
                out.insert(
                    "origin".to_owned(),
                    json!({"source": source, "registry_id": rid}),
                );
            } else {
                if origin.contains_key("registry_id") {
                    return Err(fail(
                        "invalid_param",
                        "'origin.registry_id' is only for a registry server",
                    ));
                }
                out.insert("origin".to_owned(), json!({"source": source}));
            }
            Ok(Value::Object(out))
        }
        KIND_MCP_INSTALL => {
            only_keys(p, &["provider", "id"], "params")?;
            let mut out = Map::new();
            out.insert(
                "provider".to_owned(),
                Value::String(clean_str_req(p, "provider", 32, re_slug(), false)?),
            );
            out.insert(
                "id".to_owned(),
                Value::String(clean_str_req(p, "id", 256, re_mcp_name(), false)?),
            );
            Ok(Value::Object(out))
        }
        KIND_MCP_ADD_CUSTOM => {
            only_keys(p, &["servers", "enable"], "params")?;
            let Some(servers) = p.get("servers").and_then(Value::as_object) else {
                return Err(fail(
                    "invalid_param",
                    "'servers' must be a non-empty object of servers",
                ));
            };
            if servers.is_empty() || servers.len() > MAX_CUSTOM_SERVERS {
                return Err(fail(
                    "invalid_param",
                    "'servers' must be a non-empty object of servers",
                ));
            }
            let mut clean = Map::new();
            for (name, spec) in servers {
                if !valid_mcp_name(name) {
                    return Err(fail("invalid_param", "invalid MCP server name"));
                }
                let Some(sm) = spec.as_object() else {
                    return Err(fail(
                        "invalid_param",
                        format!("server '{}' needs a command or a url", name),
                    ));
                };
                if !sm.get("command").is_some_and(Value::is_string)
                    && !sm.get("url").is_some_and(Value::is_string)
                {
                    return Err(fail(
                        "invalid_param",
                        format!("server '{}' needs a command or a url", name),
                    ));
                }
                check_mcp_spec_shapes(name, sm)?;
                clean.insert(name.clone(), spec.clone());
            }
            let enable = match p.get("enable") {
                None => true,
                Some(Value::Bool(b)) => *b,
                Some(_) => return Err(fail("invalid_param", "'enable' must be a boolean")),
            };
            let mut out = Map::new();
            out.insert("servers".to_owned(), Value::Object(clean));
            out.insert("enable".to_owned(), Value::Bool(enable));
            Ok(Value::Object(out))
        }
        KIND_MCP_SERVER => clean_mcp_server_params(p),
        KIND_HOOK_CREATE => clean_hook_create_params(p),
        KIND_PROJECT_MCP_SERVER => clean_project_mcp_params(p),
        KIND_CREWMATE_MEMORY => clean_crewmate_memory_params(p),
        KIND_MEMORY_SEND => clean_memory_send_params(p),
        KIND_MCP_TOGGLE => {
            only_keys(p, &["name", "server", "tool", "enabled"], "params")?;
            let enabled = clean_bool_opt(p, "enabled", true)?.unwrap_or(false);
            if p.contains_key("tool") || p.contains_key("server") {
                if p.contains_key("name") {
                    return Err(fail(
                        "invalid_param",
                        "give either name, or server and tool",
                    ));
                }
                let mut out = Map::new();
                out.insert(
                    "server".to_owned(),
                    Value::String(clean_str_req(p, "server", NAME_MAX, re_mcp_name(), false)?),
                );
                out.insert(
                    "tool".to_owned(),
                    Value::String(clean_str_req(p, "tool", 256, re_mcp_name(), false)?),
                );
                out.insert("enabled".to_owned(), Value::Bool(enabled));
                return Ok(Value::Object(out));
            }
            let mut out = Map::new();
            out.insert(
                "name".to_owned(),
                Value::String(clean_str_req(p, "name", NAME_MAX, re_mcp_name(), false)?),
            );
            out.insert("enabled".to_owned(), Value::Bool(enabled));
            Ok(Value::Object(out))
        }
        KIND_CONNECTION_CONNECT => {
            only_keys(p, &["slug"], "params")?;
            let mut out = Map::new();
            out.insert(
                "slug".to_owned(),
                Value::String(clean_str_req(p, "slug", 64, re_slug(), false)?),
            );
            Ok(Value::Object(out))
        }
        KIND_SECRET_SAVE => {
            only_keys(p, &["name"], "params")?;
            let mut out = Map::new();
            out.insert(
                "name".to_owned(),
                Value::String(clean_str_req(p, "name", NAME_MAX, None, false)?),
            );
            Ok(Value::Object(out))
        }
        KIND_TRUST_APP => {
            only_keys(p, &["name", "repository"], "params")?;
            let mut out = Map::new();
            out.insert(
                "name".to_owned(),
                Value::String(clean_str_req(p, "name", 64, re_app_name(), false)?),
            );
            if let Some(repo) = clean_str_opt(p, "repository", false, 512, None, false)?
                && !repo.is_empty()
            {
                out.insert("repository".to_owned(), Value::String(repo));
            }
            Ok(Value::Object(out))
        }
        KIND_FOLDER_STEERING => {
            only_keys(p, &["folder", "steering_dirs", "clear"], "params")?;
            let folder = clean_str_req(p, "folder", NAME_MAX, re_id(), false)?;
            if clean_bool_opt(p, "clear", false)?.unwrap_or(false) {
                if p.get("steering_dirs").is_some_and(py_truthy) {
                    return Err(fail(
                        "invalid_param",
                        "'clear' empties the list, so give it without 'steering_dirs'",
                    ));
                }
                let mut out = Map::new();
                out.insert("folder".to_owned(), Value::String(folder));
                out.insert("steering_dirs".to_owned(), Value::Array(Vec::new()));
                return Ok(Value::Object(out));
            }
            if !p.contains_key("steering_dirs") {
                return Err(fail(
                    "invalid_param",
                    "'steering_dirs' is required; to empty the list, pass 'clear': true",
                ));
            }
            let dirs = clean_str_list(
                p.get("steering_dirs"),
                "steering_dirs",
                FOLDER_STEERING_DIR_MAX,
            )?;
            let mut out = Map::new();
            out.insert("folder".to_owned(), Value::String(folder));
            out.insert(
                "steering_dirs".to_owned(),
                Value::Array(dirs.into_iter().map(Value::String).collect()),
            );
            Ok(Value::Object(out))
        }
        KIND_WORKFLOW_SAVE => {
            only_keys(p, &["source", "name", "description", "slug"], "params")?;
            let source = clean_workflow_source(p)?;
            let name = clean_str_req(p, "name", NAME_MAX, None, false)?;
            let description =
                clean_str_opt(p, "description", false, TEXT_MAX, None, true)?.unwrap_or_default();
            let mut out = Map::new();
            out.insert("source".to_owned(), Value::String(source));
            out.insert("name".to_owned(), Value::String(name));
            out.insert("description".to_owned(), Value::String(description));
            if let Some(slug) = clean_str_opt(p, "slug", false, 64, re_workflow_slug(), true)?
                && !slug.is_empty()
            {
                out.insert("slug".to_owned(), Value::String(slug));
            }
            Ok(Value::Object(out))
        }
        KIND_WORKFLOW_UPDATE => {
            only_keys(p, &["workflow", "source", "name", "description"], "params")?;
            let workflow = clean_str_req(p, "workflow", 128, re_slug(), false)?;
            let source = clean_workflow_source(p)?;
            let mut out = Map::new();
            out.insert("workflow".to_owned(), Value::String(workflow));
            out.insert("source".to_owned(), Value::String(source));
            if p.contains_key("name") {
                out.insert(
                    "name".to_owned(),
                    Value::String(clean_str_req(p, "name", NAME_MAX, None, false)?),
                );
            }
            if p.contains_key("description") {
                let d = clean_str_req(p, "description", TEXT_MAX, None, true)?;
                out.insert("description".to_owned(), Value::String(d));
            }
            Ok(Value::Object(out))
        }
        _ => {
            // KIND_DENIED_COMMAND
            let action = p.get("action").and_then(Value::as_str);
            if action == Some("add") {
                only_keys(p, &["action", "pattern", "note"], "params")?;
                let pattern = clean_str_req(p, "pattern", PATTERN_MAX, None, false)?;
                if FancyRegex::new(&pattern).is_err() {
                    return Err(fail("invalid_param", "'pattern' is not a valid regex"));
                }
                let note = clean_str_opt(p, "note", false, 200, None, true)?.unwrap_or_default();
                let mut out = Map::new();
                out.insert("action".to_owned(), Value::String("add".to_owned()));
                out.insert("pattern".to_owned(), Value::String(pattern));
                out.insert("note".to_owned(), Value::String(note));
                return Ok(Value::Object(out));
            }
            if action == Some("toggle") {
                only_keys(p, &["action", "id", "enabled"], "params")?;
                let id = clean_str_req(p, "id", NAME_MAX, re_id(), false)?;
                let enabled = clean_bool_opt(p, "enabled", true)?.unwrap_or(false);
                let mut out = Map::new();
                out.insert("action".to_owned(), Value::String("toggle".to_owned()));
                out.insert("id".to_owned(), Value::String(id));
                out.insert("enabled".to_owned(), Value::Bool(enabled));
                return Ok(Value::Object(out));
            }
            Err(fail("invalid_param", "'action' must be 'add' or 'toggle'"))
        }
    }
}

/// Refuse a re-preview that modifies any parameter field not marked editable for `kind`.
pub fn check_editable(kind: &str, old: &Value, new: &Value) -> Result<(), CardCatalogError> {
    let Some(kd) = get_kind(kind) else {
        return Err(fail(
            "unknown_kind",
            format!("unknown card kind '{}'", take_chars(kind, 64)),
        ));
    };
    let (Some(old_m), Some(new_m)) = (old.as_object(), new.as_object()) else {
        return Err(fail("invalid_params", "old and new must be objects"));
    };
    let editable: HashSet<&str> = kd.editable.iter().map(String::as_str).collect();
    let mut all_keys: Vec<&String> = old_m.keys().chain(new_m.keys()).collect();
    all_keys.sort();
    all_keys.dedup();
    for key in all_keys {
        if !editable.contains(key.as_str()) {
            let ov = old_m.get(key).unwrap_or(&Value::Null);
            let nv = new_m.get(key).unwrap_or(&Value::Null);
            if !py_eq(ov, nv) {
                return Err(fail(
                    "field_not_editable",
                    format!("'{}' cannot be changed on this card", key),
                ));
            }
        }
    }
    Ok(())
}

// ── Plan steps, fills, and preview builders ──

/// Build one request step in an apply or undo plan.
pub fn step(
    method: &str,
    path: &str,
    body: Option<Value>,
    fill: Option<Vec<Value>>,
    repeat: bool,
) -> Value {
    let mut m = Map::new();
    m.insert("method".to_owned(), Value::String(method.to_owned()));
    m.insert("path".to_owned(), Value::String(path.to_owned()));
    m.insert("body".to_owned(), body.unwrap_or(Value::Null));
    if let Some(f) = fill
        && !f.is_empty()
    {
        m.insert("fill".to_owned(), Value::Array(f));
    }
    if repeat {
        m.insert("repeat".to_owned(), Value::Bool(true));
    }
    Value::Object(m)
}

fn step_simple(method: &str, path: &str, body: Option<Value>) -> Value {
    step(method, path, body, None, false)
}

fn user_fill(field: &str) -> Value {
    json!({"field": field, "source": "user"})
}

fn step_fill(field: &str, step_index: usize, key: &str) -> Value {
    json!({"field": field, "source": "step", "step": step_index, "key": key})
}

fn step_path_fill(field: &str, step_index: usize, key: &str) -> Value {
    json!({"field": field, "source": "step", "step": step_index, "key": key, "in": "path"})
}

/// Format the `{{...}}` placeholder string for a fill descriptor.
pub fn placeholder(fill: &Value) -> String {
    let source = fill.get("source").and_then(Value::as_str).unwrap_or("");
    if source == "user" {
        let field = fill.get("field").and_then(Value::as_str).unwrap_or("");
        format!("{{{{user:{}}}}}", field)
    } else {
        let step_idx = fill.get("step").map(py_str).unwrap_or_default();
        let key = fill.get("key").and_then(Value::as_str).unwrap_or("");
        format!("{{{{step{}.{}}}}}", step_idx, key)
    }
}

fn with_fills(mut body: Map<String, Value>, fills: &[Value]) -> Value {
    for f in fills {
        if let Some(field) = f.get("field").and_then(Value::as_str) {
            body.insert(field.to_owned(), Value::String(placeholder(f)));
        }
    }
    Value::Object(body)
}

fn cron_body(fields: &Map<String, Value>) -> Map<String, Value> {
    let mut body = Map::new();
    for key in ["name", "message", "timezone"] {
        if let Some(v) = fields.get(key) {
            body.insert(key.to_owned(), v.clone());
        }
    }
    if let Some(expr) = fields.get("cron_expr") {
        body.insert("cron".to_owned(), expr.clone());
    }
    body
}

fn list_diff(before: &[String], after: &[String]) -> (Vec<String>, Vec<String>) {
    let add: Vec<String> = after
        .iter()
        .filter(|x| !before.contains(x))
        .cloned()
        .collect();
    let remove: Vec<String> = before
        .iter()
        .filter(|x| !after.contains(x))
        .cloned()
        .collect();
    (add, remove)
}

fn string_items(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(ToOwned::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn list_after(before: Option<&Value>, op: &str, item: &str) -> Vec<String> {
    let mut items = string_items(before);
    if op == LIST_OP_ADD {
        if !items.iter().any(|x| x == item) {
            items.push(item.to_owned());
        }
        items
    } else {
        items.into_iter().filter(|x| x != item).collect()
    }
}

fn dashboard_list_entry(key: &str) -> Option<(&'static str, &'static str, &'static str)> {
    DASHBOARD_LIST_ENTRIES
        .iter()
        .copied()
        .find(|&(k, _, _)| k == key)
}

fn list_op_step(target: &Map<String, Value>, op: &str, item: &str) -> Option<Value> {
    let key = target
        .get("key")
        .map(py_str)
        .unwrap_or_else(|| "None".to_owned());
    let (_, add_key, remove_key) = dashboard_list_entry(&key)?;
    let body_key = if op == LIST_OP_ADD {
        add_key
    } else {
        remove_key
    };
    let mut body = Map::new();
    body.insert(body_key.to_owned(), json!([item]));
    Some(step_simple(
        "PUT",
        "/api/dashboard/config",
        Some(Value::Object(body)),
    ))
}

fn setting_write_step(p: &Map<String, Value>, target: &Map<String, Value>, value: Value) -> Value {
    let key = target
        .get("key")
        .filter(|v| py_truthy(v))
        .or_else(|| p.get("path"))
        .cloned()
        .unwrap_or(Value::Null);
    if target.get("store").and_then(Value::as_str) == Some(STORE_DASHBOARD) {
        let mut body = Map::new();
        let k_str = key
            .as_str()
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| py_str(&key));
        body.insert(k_str, value);
        step_simple("PUT", "/api/dashboard/config", Some(Value::Object(body)))
    } else {
        let mut body = Map::new();
        body.insert("path".to_owned(), key);
        body.insert("value".to_owned(), value);
        step_simple("PATCH", "/api/config/kirocrew", Some(Value::Object(body)))
    }
}

fn setting_risk_key(p: &Map<String, Value>, snapshot: &Map<String, Value>) -> String {
    let key = snapshot
        .get("key")
        .filter(|v| py_truthy(v))
        .or_else(|| p.get("path").filter(|v| py_truthy(v)))
        .map(py_str)
        .unwrap_or_default();
    if snapshot.get("store").and_then(Value::as_str) == Some(STORE_DASHBOARD) {
        format!("dashboard.{}", key)
    } else {
        key
    }
}

fn server_spec_rows(name: &str, spec: &Map<String, Value>) -> Vec<Value> {
    let launch = if let Some(u) = spec.get("url")
        && py_truthy(u)
    {
        py_str(u)
    } else {
        let cmd = spec
            .get("command")
            .map(py_str)
            .unwrap_or_else(|| "None".to_owned());
        let mut parts = vec![cmd];
        if let Some(Value::Array(args)) = spec.get("args") {
            for a in args {
                parts.push(py_str(a));
            }
        }
        shlex_join(&parts)
    };
    let mut rows = vec![json!({"label": name, "after": display_text(&launch)})];
    for (field, sep) in [("env", "="), ("headers", ": ")] {
        if let Some(Value::Object(vals)) = spec.get(field)
            && !vals.is_empty()
        {
            let mut keys: Vec<&String> = vals.keys().collect();
            keys.sort();
            let add_list: Vec<Value> = keys
                .into_iter()
                .map(|k| {
                    let v = vals.get(k).map(plain_val).unwrap_or_default();
                    Value::String(format!("{}{}{}", k, sep, display_text(&v)))
                })
                .collect();
            rows.push(json!({"label": format!("{} {}", name, field), "add": add_list}));
        }
    }
    let mut extras: Vec<&String> = spec
        .keys()
        .filter(|k| !matches!(k.as_str(), "command" | "args" | "url" | "env" | "headers"))
        .collect();
    extras.sort();
    for field in extras {
        if let Some(v) = spec.get(field) {
            rows.push(json!({
                "label": format!("{} {}", name, field),
                "after": display_text(&plain_val(v)),
            }));
        }
    }
    rows
}

fn launched_servers(draft: &Map<String, Value>) -> Vec<(String, Map<String, Value>)> {
    let mut out = Vec::new();
    let Some(ops) = draft.get("operations").and_then(Value::as_array) else {
        return out;
    };
    for op in ops {
        let Some(om) = op.as_object() else {
            continue;
        };
        if om.get("section").and_then(Value::as_str) == Some("mcpServers")
            && om.get("action").and_then(Value::as_str) == Some("set")
            && let Some(val) = om.get("value").and_then(Value::as_object)
            && (val.contains_key("command") || val.contains_key("url"))
        {
            let id = om
                .get("id")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_default();
            out.push((id, val.clone()));
        }
    }
    out
}

fn crewmate_put_body(
    fields: &Map<String, Value>,
    expected: &Map<String, Value>,
) -> Map<String, Value> {
    let mut body = fields.clone();
    if body.contains_key("approval_mode") {
        let exp = expected
            .get("approval_mode")
            .filter(|v| py_truthy(v))
            .map(py_str)
            .unwrap_or_default();
        body.insert("expected_approval_mode".to_owned(), Value::String(exp));
    }
    body
}

fn goal_heartbeat_offer(
    p: &Map<String, Value>,
    snapshot: &Map<String, Value>,
) -> Option<(bool, i64, Option<Value>)> {
    let hb = snapshot.get("heartbeat").and_then(Value::as_object)?;
    if hb.get("on").is_some_and(py_truthy) || hb.get("declined").is_some_and(py_truthy) {
        return None;
    }
    let every = hb
        .get("interval")
        .and_then(is_heartbeat_interval_val)
        .unwrap_or(DEFAULT_HEARTBEAT_INTERVAL);
    let checked = p.get("heartbeat") != Some(&Value::Bool(false));
    Some((checked, every, hb.get("hours").cloned()))
}

fn goal_path(slug: &str) -> String {
    format!(
        "/api/members/{}/goals/long-term",
        url_quote_unreserved(slug)
    )
}

fn key_results_path(slug: &str) -> String {
    format!(
        "/api/members/{}/goals/key-results",
        url_quote_unreserved(slug)
    )
}

fn check_ins_path(slug: &str) -> String {
    format!(
        "/api/members/{}/goals/schedules",
        url_quote_unreserved(slug)
    )
}

fn template_additions_path(template: &str, server: Option<&str>) -> String {
    let base = format!(
        "/api/agents/detail/{}/mcp-additions",
        url_quote_unreserved(template)
    );
    match server {
        Some(s) => format!("{}/{}", base, url_quote_unreserved(s)),
        None => base,
    }
}

fn check_in_label(key: &str) -> &'static str {
    match key {
        "daily" => "Daily Goal Reminder",
        "weekly" => "Weekly report",
        "monthly" => "Monthly review",
        "heartbeat" => "Heartbeat (each run uses credits)",
        "weekday" => "Day of the week",
        "month_day" => "Day of the month",
        "time" => "Check-in time",
        "interval" => "Heartbeat interval",
        _ => "",
    }
}

fn check_in_value(key: &str, value: Option<&Value>, hours: Option<&Value>) -> Value {
    const WEEKDAYS: &[&str] = &[
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let Some(v) = value else {
        return Value::Null;
    };
    if v.is_null() {
        return Value::Null;
    }
    if CADENCES.contains(&key) {
        return Value::String(if py_truthy(v) { "On" } else { "Off" }.to_owned());
    }
    if key == "weekday"
        && let Some(n) = as_strict_int(v)
        && (0..=6).contains(&n)
    {
        return Value::String(WEEKDAYS[n as usize].to_owned());
    }
    if key == "month_day" {
        return Value::String(format!("Day {}", py_str(v)));
    }
    if key == "interval"
        && let Some(n) = as_strict_int(v)
    {
        return Value::String(format!(
            "Every {} (up to {} runs a day)",
            interval_label(n),
            wakes_per_day(Some(v), hours)
        ));
    }
    Value::String(py_str(v))
}

fn capability_plan(member: &str, revision: &Value, draft: &Map<String, Value>) -> Vec<Value> {
    let mut base = Map::new();
    base.insert("revision".to_owned(), revision.clone());
    for (k, v) in draft {
        base.insert(k.clone(), v.clone());
    }
    let fills = vec![step_fill("preview_token", 0, "preview_token")];
    let path = agent_path(member, "/capabilities");
    vec![
        step_simple(
            "POST",
            &format!("{}/preview", path),
            Some(Value::Object(base.clone())),
        ),
        step(
            "PUT",
            &path,
            Some(with_fills(base, &fills)),
            Some(fills),
            false,
        ),
    ]
}

fn impact_rows(impact: &[Value]) -> Vec<Value> {
    type ImpactBucket = (Vec<String>, Vec<String>, Vec<String>);
    let mut order: Vec<String> = Vec::new();
    let mut grouped: HashMap<String, ImpactBucket> = HashMap::new();
    for item in impact {
        let Some(om) = item.as_object() else {
            continue;
        };
        let section = om
            .get("section")
            .filter(|v| py_truthy(v))
            .map(py_str)
            .unwrap_or_default();
        if !grouped.contains_key(&section) {
            order.push(section.clone());
        }
        let bucket = grouped.entry(section).or_default();
        let id = om
            .get("id")
            .filter(|v| py_truthy(v))
            .map(py_str)
            .unwrap_or_default();
        match om.get("change").and_then(Value::as_str) {
            Some("added") => bucket.0.push(id),
            Some("removed") => bucket.1.push(id),
            _ => bucket.2.push(id),
        }
    }
    let mut rows = Vec::new();
    for section in order {
        if let Some((add, remove, changed)) = grouped.remove(&section) {
            let mut row = Map::new();
            row.insert("label".to_owned(), Value::String(section));
            row.insert(
                "add".to_owned(),
                Value::Array(add.into_iter().map(Value::String).collect()),
            );
            row.insert(
                "remove".to_owned(),
                Value::Array(remove.into_iter().map(Value::String).collect()),
            );
            if !changed.is_empty() {
                row.insert(
                    "after".to_owned(),
                    Value::String(format!("changed: {}", changed.join(", "))),
                );
            }
            rows.push(Value::Object(row));
        }
    }
    rows
}

fn widening_row(row: &Value, impact: &[Value]) -> bool {
    let Some(rm) = row.as_object() else {
        return false;
    };
    let Some(section) = rm.get("label").and_then(Value::as_str) else {
        return false;
    };
    if !matches!(section, "allowedTools" | "autoApprove") {
        return false;
    }
    let added: HashSet<String> = string_items(rm.get("add")).into_iter().collect();
    impact.iter().any(|i| {
        i.get("approval_expanded").is_some_and(py_truthy)
            && i.get("section").and_then(Value::as_str) == Some(section)
            && i.get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| added.contains(id))
    })
}

fn toggle_step(p: &Map<String, Value>, enabled: bool) -> Value {
    if p.contains_key("tool") {
        step_simple(
            "POST",
            "/api/mcp/toggle-tool",
            Some(json!({
                "server": p.get("server").cloned().unwrap_or(Value::Null),
                "tool": p.get("tool").cloned().unwrap_or(Value::Null),
                "enabled": enabled,
            })),
        )
    } else {
        step_simple(
            "POST",
            "/api/mcp/toggle",
            Some(json!({
                "name": p.get("name").cloned().unwrap_or(Value::Null),
                "enabled": enabled,
            })),
        )
    }
}

fn folder_steering_step(folder: &str, dirs: &[String]) -> Value {
    step_simple(
        "PATCH",
        &format!("/api/chat/folders/{}", url_quote_unreserved(folder)),
        Some(json!({"steering_dirs": dirs})),
    )
}

fn workflow_save_body(p: &Map<String, Value>) -> Value {
    let mut m = Map::new();
    m.insert(
        "source".to_owned(),
        p.get("source").cloned().unwrap_or(Value::Null),
    );
    m.insert(
        "name".to_owned(),
        p.get("name").cloned().unwrap_or(Value::Null),
    );
    m.insert(
        "description".to_owned(),
        p.get("description").cloned().unwrap_or(Value::Null),
    );
    m.insert("slug".to_owned(), Value::String(workflow_save_slug(p)));
    m.insert("exact_slug".to_owned(), Value::Bool(true));
    Value::Object(m)
}

fn create_schedule_step(p: &Map<String, Value>) -> Value {
    let fills = vec![step_fill("member_id", 0, "member_id")];
    let name = p.get("name").map(py_str).unwrap_or_default();
    let mut body = Map::new();
    body.insert(
        "name".to_owned(),
        Value::String(format!("{} schedule", name)),
    );
    body.insert(
        "message".to_owned(),
        p.get("goal").cloned().unwrap_or(Value::Null),
    );
    body.insert(
        "agent".to_owned(),
        Value::String(DEFAULT_CREWMATE_TEMPLATE.to_owned()),
    );
    body.insert("silent".to_owned(), Value::Bool(false));
    body.insert("hide_in_chat".to_owned(), Value::Bool(false));
    body.insert("strict_schedule".to_owned(), Value::Bool(true));
    if let Some(sched) = p.get("schedule").and_then(Value::as_object) {
        for (k, v) in cron_body(sched) {
            body.insert(k, v);
        }
    }
    step(
        "POST",
        "/api/crons",
        Some(with_fills(body, &fills)),
        Some(fills),
        false,
    )
}

/// Whether a kind (and params) offers no Undo action.
pub fn offers_no_undo(kind: &str, params: &Value) -> bool {
    if matches!(
        kind,
        KIND_MCP_INSTALL
            | KIND_MCP_ADD_CUSTOM
            | KIND_MCP_SERVER
            | KIND_PROJECT_MCP_SERVER
            | KIND_CONNECTION_CONNECT
            | KIND_TRUST_APP
            | KIND_SCHEDULE_UPDATE
            | KIND_CREWMATE_DASHBOARD_PAGE
            | KIND_WORKFLOW_SAVE
            | KIND_WORKFLOW_UPDATE
            | KIND_CREWMATE_MEMORY
            | KIND_HOOK_CREATE
    ) {
        return true;
    }
    kind == KIND_DENIED_COMMAND
        && params
            .as_object()
            .and_then(|m| m.get("action"))
            .and_then(Value::as_str)
            == Some("add")
}

/// Label identifier for the undo button (`"delete_secret"` for `secret.save`, else `"undo"`).
pub fn undo_label(kind: &str) -> &'static str {
    if kind == KIND_SECRET_SAVE {
        "delete_secret"
    } else {
        "undo"
    }
}

// ── Crewmate import step roles & legacy create plan ──

fn import_message_crons(p: &Map<String, Value>) -> Vec<Map<String, Value>> {
    let Some(Value::Array(crons)) = p.get("crons") else {
        return Vec::new();
    };
    crons
        .iter()
        .filter_map(|v| v.as_object())
        .filter(|jm| !jm.contains_key("script"))
        .cloned()
        .collect()
}

fn import_applies_dashboard(p: &Map<String, Value>) -> bool {
    let has_tpl = p.get("dashboard_template").is_some_and(py_truthy);
    let skipped = p
        .get("not_imported")
        .and_then(Value::as_array)
        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some("dashboardTemplate")));
    has_tpl && !skipped
}

/// Ordered role labels for each apply step of a `crewmate.import` card.
pub fn import_step_roles(params: &Value) -> Vec<String> {
    let empty = Map::new();
    let p = params.as_object().unwrap_or(&empty);
    let mut roles = vec![IMPORT_STEP_CREATE.to_owned()];
    if p.get("goal").is_some_and(py_truthy) {
        roles.push(IMPORT_STEP_GOAL.to_owned());
    }
    if p.get("rules").is_some_and(py_truthy) {
        roles.push(IMPORT_STEP_RULES.to_owned());
    }
    if p.get("carried").is_some_and(py_truthy) {
        roles.push(IMPORT_STEP_FILES.to_owned());
    }
    if import_applies_dashboard(p) {
        roles.push(IMPORT_STEP_DASHBOARD.to_owned());
    }
    for _ in 0..import_message_crons(p).len() {
        roles.push(IMPORT_STEP_CRON.to_owned());
    }
    roles
}

fn import_files_path(slug: &str) -> String {
    format!("/api/members/{}/import-files", slug)
}

fn import_member_fills() -> Vec<Value> {
    vec![
        step_path_fill("slug", 0, "member_id"),
        step_fill("member", 0, "name"),
    ]
}

fn import_rules_step(rules: &str) -> Value {
    let fills = import_member_fills();
    let path = format!("/api/members/{}/rules", placeholder(&fills[0]));
    let mut body = Map::new();
    body.insert("rules".to_owned(), Value::String(rules.to_owned()));
    step(
        "PUT",
        &path,
        Some(with_fills(body, &fills[1..])),
        Some(fills),
        false,
    )
}

fn import_files_step(sha: &str) -> Value {
    let fills = import_member_fills();
    let mut body = Map::new();
    body.insert("sha256".to_owned(), Value::String(sha.to_owned()));
    step(
        "POST",
        &import_files_path(&placeholder(&fills[0])),
        Some(with_fills(body, &fills[1..])),
        Some(fills),
        false,
    )
}

fn import_dashboard_step(template: &str) -> Value {
    let fills = import_member_fills();
    let path = format!("/api/members/{}/dashboard/template", placeholder(&fills[0]));
    let tid = template.strip_prefix("builtin:").unwrap_or(template);
    let mut body = Map::new();
    body.insert("template_id".to_owned(), Value::String(tid.to_owned()));
    step(
        "POST",
        &path,
        Some(with_fills(body, &fills[1..])),
        Some(fills),
        false,
    )
}

fn import_cron_step(job: &Map<String, Value>) -> Value {
    let fills = vec![step_fill("member_id", 0, "member_id")];
    let mut body = cron_body(job);
    body.insert(
        "agent".to_owned(),
        Value::String(DEFAULT_CREWMATE_TEMPLATE.to_owned()),
    );
    body.insert("enabled".to_owned(), Value::Bool(false));
    step(
        "POST",
        "/api/crons",
        Some(with_fills(body, &fills)),
        Some(fills),
        false,
    )
}

/// Apply plan shape used by legacy `crewmate.create` cards stored before goal records.
pub fn legacy_create_apply(params: &Value, first_greeting: bool) -> Vec<Value> {
    let Some(p) = params.as_object() else {
        return Vec::new();
    };
    if !p.get("name").is_some_and(Value::is_string) || !p.get("goal").is_some_and(Value::is_string)
    {
        return Vec::new();
    }
    if let Some(sc) = p.get("schedule")
        && !sc.is_null()
        && !sc.is_object()
    {
        return Vec::new();
    }
    let mut body = Map::new();
    body.insert(
        "name".to_owned(),
        p.get("name").cloned().unwrap_or(Value::Null),
    );
    body.insert(
        "kiro_agent".to_owned(),
        Value::String(DEFAULT_CREWMATE_TEMPLATE.to_owned()),
    );
    body.insert(
        "description".to_owned(),
        p.get("goal").cloned().unwrap_or(Value::Null),
    );
    body.insert("source".to_owned(), Value::String("kirocrew".to_owned()));
    if first_greeting {
        body.insert("first_greeting".to_owned(), Value::Bool(true));
    }
    let mut apply = vec![step_simple(
        "POST",
        "/api/agents",
        Some(Value::Object(body)),
    )];
    if p.get("schedule").is_some_and(py_truthy) {
        apply.push(create_schedule_step(p));
    }
    apply
}

fn create_schedule_index(evidence: &[Value]) -> usize {
    let legacy = evidence
        .get(1)
        .and_then(Value::as_object)
        .is_some_and(|m| m.contains_key("id"));
    if legacy {
        LEGACY_CREWMATE_CREATE_SCHEDULE_STEP
    } else {
        CREWMATE_CREATE_SCHEDULE_STEP
    }
}

/// Compute inverse capability operations that restore each row `draft` touches to `rows`.
pub fn capability_inverse(draft: &Value, rows: &Value, severed: bool) -> Option<Vec<Value>> {
    let dm = draft.as_object()?;
    let row_arr = rows.as_array()?;
    let ops_in = match dm.get("operations") {
        None | Some(Value::Null) => &[][..],
        Some(Value::Array(arr)) => {
            if !arr.iter().all(Value::is_object) {
                return None;
            }
            arr.as_slice()
        }
        Some(_) => return None,
    };
    let mut by_key: HashMap<(String, String), &Map<String, Value>> = HashMap::new();
    for r in row_arr {
        if let Some(rm) = r.as_object() {
            let sec = rm
                .get("section")
                .map(|v| py_json_dumps(v, true, false, true))
                .unwrap_or_else(|| "null".to_owned());
            let id = rm
                .get("id")
                .map(|v| py_json_dumps(v, true, false, true))
                .unwrap_or_else(|| "null".to_owned());
            by_key.insert((sec, id), rm);
        }
    }
    let mut ops = Vec::with_capacity(ops_in.len());
    for op in ops_in {
        let om = op.as_object()?;
        let sec_val = om.get("section").cloned().unwrap_or(Value::Null);
        let id_val = om.get("id").cloned().unwrap_or(Value::Null);
        let sec_k = py_json_dumps(&sec_val, true, false, true);
        let id_k = py_json_dumps(&id_val, true, false, true);
        let row = by_key.get(&(sec_k, id_k)).copied();
        let state = row
            .and_then(|r| r.get("state"))
            .filter(|v| py_truthy(v))
            .and_then(Value::as_str)
            .unwrap_or("inherited");
        if severed && row.and_then(|r| r.get("listed")).is_some_and(py_truthy) {
            return None;
        }
        let sec_str = sec_val.as_str();
        if severed && !row.and_then(|r| r.get("present")).is_some_and(py_truthy) {
            ops.push(json!({"section": sec_val, "id": id_val, "action": "remove"}));
        } else if severed
            && matches!(
                sec_str,
                Some("tools" | "allowedTools" | "autoApprove" | "skills")
            )
        {
            ops.push(json!({"section": sec_val, "id": id_val, "action": "set", "value": true}));
        } else if state == "removed" {
            ops.push(json!({"section": sec_val, "id": id_val, "action": "remove"}));
        } else if state == "local" {
            if sec_str == Some("mcpServers") {
                return None;
            }
            let val = row
                .and_then(|r| r.get("value"))
                .cloned()
                .unwrap_or(Value::Null);
            ops.push(json!({"section": sec_val, "id": id_val, "action": "set", "value": val}));
        } else {
            ops.push(json!({"section": sec_val, "id": id_val, "action": "inherit"}));
        }
    }
    Some(ops)
}

// ── Sub-kind preview helpers ──

fn mcp_server_launch(entry: Option<&Map<String, Value>>) -> Option<String> {
    let e = entry?;
    if e.is_empty() {
        return None;
    }
    if let Some(u) = e.get("url")
        && py_truthy(u)
    {
        return Some(py_str(u));
    }
    let cmd = e.get("command")?.as_str()?;
    let mut parts = vec![cmd.to_owned()];
    if let Some(Value::Array(args)) = e.get("args") {
        for a in args {
            parts.push(py_str(a));
        }
    }
    Some(shlex_join(&parts))
}

fn mcp_server_env_changed(
    before: Option<&Map<String, Value>>,
    after: Option<&Map<String, Value>>,
) -> bool {
    let empty = Map::new();
    let old = before
        .and_then(|m| m.get("env"))
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let new = after
        .and_then(|m| m.get("env"))
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    !py_eq(&Value::Object(old.clone()), &Value::Object(new.clone()))
}

fn mcp_server_entry_rows(
    before: Option<&Map<String, Value>>,
    after: Option<&Map<String, Value>>,
) -> Vec<Value> {
    let mut rows = Vec::new();
    let old_launch = mcp_server_launch(before);
    let new_launch = mcp_server_launch(after);
    if old_launch != new_launch {
        let is_url = after
            .filter(|m| !m.is_empty())
            .or_else(|| before.filter(|m| !m.is_empty()))
            .and_then(|m| m.get("url"))
            .is_some_and(py_truthy);
        let mut row = Map::new();
        row.insert(
            "label".to_owned(),
            Value::String(if is_url { "URL" } else { "Command" }.to_owned()),
        );
        if let Some(nl) = new_launch {
            if let Some(ol) = old_launch {
                row.insert("before".to_owned(), Value::String(display_text(&ol)));
            }
            row.insert("after".to_owned(), Value::String(display_text(&nl)));
        } else {
            let ol_str = old_launch.unwrap_or_else(|| "None".to_owned());
            row.insert("remove".to_owned(), json!([display_text(&ol_str)]));
        }
        rows.push(Value::Object(row));
    }
    let empty = Map::new();
    for (field, label, sep) in [("env", "Environment", "="), ("headers", "Headers", ": ")] {
        let old = before
            .and_then(|m| m.get(field))
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let new = after
            .and_then(|m| m.get(field))
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let mut removed: Vec<&String> = old
            .iter()
            .filter(|(k, ov)| !new.get(*k).is_some_and(|nv| py_eq(nv, ov)))
            .map(|(k, _)| k)
            .collect();
        let mut added: Vec<&String> = new
            .iter()
            .filter(|(k, nv)| !old.get(*k).is_some_and(|ov| py_eq(nv, ov)))
            .map(|(k, _)| k)
            .collect();
        if removed.is_empty() && added.is_empty() {
            continue;
        }
        removed.sort();
        added.sort();
        let mut diff = Map::new();
        diff.insert("label".to_owned(), Value::String(label.to_owned()));
        if !added.is_empty() {
            let vals: Vec<Value> = added
                .into_iter()
                .map(|k| {
                    let v = new.get(k).map(plain_val).unwrap_or_default();
                    Value::String(display_text(&format!("{}{}{}", k, sep, v)))
                })
                .collect();
            diff.insert("add".to_owned(), Value::Array(vals));
        }
        if !removed.is_empty() {
            let vals: Vec<Value> = removed
                .into_iter()
                .map(|k| {
                    let v = old.get(k).map(plain_val).unwrap_or_default();
                    Value::String(display_text(&format!("{}{}{}", k, sep, v)))
                })
                .collect();
            diff.insert("remove".to_owned(), Value::Array(vals));
        }
        rows.push(Value::Object(diff));
    }
    let mut other_fields: BTreeSet<String> = BTreeSet::new();
    for m in [before, after].into_iter().flatten() {
        for k in m.keys() {
            if !matches!(k.as_str(), "command" | "args" | "url" | "env" | "headers") {
                other_fields.insert(k.clone());
            }
        }
    }
    for field in other_fields {
        let old_v = before.and_then(|m| m.get(&field));
        let new_v = after.and_then(|m| m.get(&field));
        let ov_ref = old_v.unwrap_or(&Value::Null);
        let nv_ref = new_v.unwrap_or(&Value::Null);
        if py_eq(ov_ref, nv_ref) {
            continue;
        }
        let mut other = Map::new();
        other.insert("label".to_owned(), Value::String(field));
        if nv_ref.is_null() {
            other.insert(
                "remove".to_owned(),
                json!([display_text(&plain_val(ov_ref))]),
            );
        } else {
            if !ov_ref.is_null() {
                other.insert(
                    "before".to_owned(),
                    Value::String(display_text(&plain_val(ov_ref))),
                );
            }
            other.insert(
                "after".to_owned(),
                Value::String(display_text(&plain_val(nv_ref))),
            );
        }
        rows.push(Value::Object(other));
    }
    rows
}

fn mcp_server_kept_off(
    p: &Map<String, Value>,
    refusal: Option<&str>,
    snapshot: &Map<String, Value>,
) -> (Vec<Value>, Vec<Value>) {
    if p.get("action").and_then(Value::as_str) != Some(MCP_ACTION_ADD)
        || matches!(
            refusal,
            Some(REFUSED_NOT_LOCAL | REFUSED_DECLARED_ELSEWHERE)
        )
    {
        return (Vec::new(), Vec::new());
    }
    let mut body = Map::new();
    body.insert(
        "name".to_owned(),
        p.get("server").cloned().unwrap_or(Value::Null),
    );
    body.insert("stub".to_owned(), Value::Bool(false));
    if refusal == Some(REFUSED_USES_FOLDER) && snapshot.get("cwd_use").is_none_or(Value::is_null) {
        body.insert("cwd_use".to_owned(), Value::String(MCP_CWD_USES.to_owned()));
    }
    (
        vec![json!({"label": "Sharing", "after": "Off"})],
        vec![step_simple(
            "POST",
            "/api/mcp-gateway/servers/stub",
            Some(Value::Object(body)),
        )],
    )
}

fn mcp_server_share_steps(
    p: &Map<String, Value>,
    entry: Option<&Map<String, Value>>,
    snapshot: &Map<String, Value>,
    at: usize,
) -> (Vec<Value>, Vec<Value>) {
    let name = p.get("server").and_then(Value::as_str).unwrap_or("");
    let shared = snapshot.get("shared").is_some_and(py_truthy);
    let stub_path = "/api/mcp-gateway/servers/stub";
    let sharing_off_row = json!({"label": "Sharing", "before": "On", "after": "Off"});
    let mut unshare = vec![step_simple(
        "POST",
        stub_path,
        Some(json!({"name": name, "stub": false})),
    )];
    if p.get("action").and_then(Value::as_str) == Some(MCP_ACTION_REMOVE) {
        return if shared {
            (vec![sharing_off_row], unshare)
        } else {
            (Vec::new(), Vec::new())
        };
    }
    let entry_val = entry.map(|m| Value::Object(m.clone()));
    let refusal = share_refusal_from_params(p, entry_val.as_ref(), snapshot);
    if let Some(ref_code) = refusal {
        if !shared {
            return mcp_server_kept_off(p, Some(ref_code), snapshot);
        }
        if ref_code == REFUSED_USES_FOLDER && snapshot.get("cwd_use").is_none_or(Value::is_null) {
            unshare = vec![step_simple(
                "POST",
                stub_path,
                Some(json!({"name": name, "stub": false, "cwd_use": MCP_CWD_USES})),
            )];
        }
        return (vec![sharing_off_row], unshare);
    }
    let default_share = if p.get("action").and_then(Value::as_str) == Some(MCP_ACTION_ADD) {
        true
    } else {
        shared
    };
    let share = p
        .get(MCP_OPTION_SHARE)
        .and_then(Value::as_bool)
        .unwrap_or(default_share);
    if snapshot.get("disabled").is_some_and(py_truthy) {
        return if shared && !share {
            (vec![sharing_off_row], unshare)
        } else {
            (Vec::new(), Vec::new())
        };
    }
    let row = json!({"field": MCP_SHARE_OFFER_FIELD, "label": "Sharing", "after": share});
    if !share {
        if shared {
            return (vec![sharing_off_row, row], unshare);
        }
        return (vec![row], mcp_server_kept_off(p, None, snapshot).1);
    }
    let launch_url = format!(
        "/api/mcp-gateway/servers/launch?{}",
        url_encode_one("name", name)
    );
    let mut steps = Vec::new();
    if !snapshot.get("sharing_on").is_some_and(py_truthy) {
        steps.push(step_simple(
            "POST",
            "/api/mcp-gateway/enable",
            Some(json!({"enabled": true})),
        ));
    }
    let fills = vec![step_fill(
        "expected_launch",
        at + steps.len(),
        "expected_launch",
    )];
    let mut expected_entry = Map::new();
    if let Some(em) = entry {
        for k in ["command", "args", "env"] {
            if let Some(v) = em.get(k) {
                expected_entry.insert(k.to_owned(), v.clone());
            }
        }
    }
    let mut body = Map::new();
    body.insert("name".to_owned(), Value::String(name.to_owned()));
    body.insert("stub".to_owned(), Value::Bool(true));
    body.insert(
        "cwd_use".to_owned(),
        Value::String(MCP_CWD_NOT_USED.to_owned()),
    );
    body.insert("expected_entry".to_owned(), Value::Object(expected_entry));
    steps.push(step_simple("GET", &launch_url, None));
    steps.push(step(
        "POST",
        stub_path,
        Some(with_fills(body, &fills)),
        Some(fills),
        false,
    ));
    (vec![row], steps)
}

fn build_mcp_server_preview(
    p: &Map<String, Value>,
    snapshot: &Map<String, Value>,
    out: &mut Map<String, Value>,
) -> Result<(), CardCatalogError> {
    let action = p.get("action").and_then(Value::as_str).unwrap_or("");
    let name = p.get("server").and_then(Value::as_str).unwrap_or("");
    let stored = snapshot.get("entry").and_then(Value::as_object);
    if p.get(MCP_PARAM_TARGET).and_then(Value::as_str) == Some(MCP_TARGET_PROJECT) {
        let proj_folder = p
            .get(MCP_PARAM_PROJECT_FOLDER)
            .and_then(Value::as_str)
            .unwrap_or("");
        let proj_file = p
            .get(MCP_PARAM_PROJECT_FILE)
            .and_then(Value::as_str)
            .unwrap_or("");
        let file_path = os_join(proj_folder, proj_file);
        let project = snapshot.get("project").and_then(Value::as_object);
        if project
            .and_then(|m| m.get("corrupt"))
            .is_some_and(py_truthy)
        {
            return Err(fail(
                "not_editable",
                format!(
                    "{} is not a JSON object with mcpServers, or is a link; ask the user to fix the file, or use target 'crew'",
                    file_path
                ),
            ));
        }
        if project
            .and_then(|m| m.get("has_server"))
            .is_some_and(py_truthy)
        {
            return Err(fail(
                "already_exists",
                format!("'{}' is already in {}", name, file_path),
            ));
        }
        let cleaned = p
            .get("entry")
            .and_then(Value::as_object)
            .map(mcp_clean_spec)
            .unwrap_or_default();
        let mut rows = mcp_server_entry_rows(None, Some(&cleaned));
        rows.push(json!({"label": "Folder", "after": proj_folder}));
        rows.push(json!({"label": "File", "after": proj_file}));
        let body = json!({
            "folder": proj_folder,
            "file": proj_file,
            "name": name,
            "spec": p.get("entry").cloned().unwrap_or(Value::Null),
        });
        let mut apply = vec![step_simple("POST", MCP_PROJECT_FILE_ROUTE, Some(body))];
        if p.get(MCP_OPTION_USE_NOW)
            .and_then(Value::as_bool)
            .unwrap_or(true)
        {
            apply.push(step_simple(
                "POST",
                "/api/sessions/restart",
                Some(json!({})),
            ));
        }
        out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
        out.insert(
            "title".to_owned(),
            Value::String(format!("Add server: {}", name)),
        );
        out.insert("changes".to_owned(), Value::Array(rows));
        out.insert("apply".to_owned(), Value::Array(apply));
        return Ok(());
    }

    let after: Option<Map<String, Value>>;
    let mut rows: Vec<Value>;
    let mut apply: Vec<Value>;
    if action == MCP_ACTION_ADD {
        if snapshot.get("exists").is_some_and(py_truthy) {
            return Err(fail(
                "already_exists",
                format!("an MCP server '{}' already exists", name),
            ));
        }
        let cleaned = p
            .get("entry")
            .and_then(Value::as_object)
            .map(mcp_clean_spec)
            .unwrap_or_default();
        rows = mcp_server_entry_rows(None, Some(&cleaned));
        after = Some(cleaned);
        let mut servers = Map::new();
        servers.insert(
            name.to_owned(),
            p.get("entry").cloned().unwrap_or(Value::Null),
        );
        apply = vec![step_simple(
            "POST",
            "/api/mcp/custom",
            Some(json!({"servers": Value::Object(servers), "enable": true})),
        )];
        if p.get(MCP_PARAM_TARGET).and_then(Value::as_str) == Some(MCP_TARGET_KIRO_CLI) {
            rows.push(json!({"label": "Also written to", "after": "~/.kiro/settings/mcp.json"}));
            apply.push(step_simple(
                "POST",
                "/api/mcp/apply",
                Some(json!({"changes": [{"name": name, "kirocrew": true, "kiroGlobal": true}]})),
            ));
        }
        out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
    } else if action == MCP_ACTION_CHANGE {
        let Some(stored_map) = stored else {
            let code = if !snapshot.get("exists").is_some_and(py_truthy) {
                "not_found"
            } else {
                "not_editable"
            };
            return Err(fail(
                code,
                format!(
                    "'{}' is not a server this card can change; change it on the MCP page",
                    name
                ),
            ));
        };
        if !snapshot.get("editable").is_some_and(py_truthy) {
            let code = if !snapshot.get("exists").is_some_and(py_truthy) {
                "not_found"
            } else {
                "not_editable"
            };
            return Err(fail(
                code,
                format!(
                    "'{}' is not a server this card can change; change it on the MCP page",
                    name
                ),
            ));
        }
        let entry_val = p.get("entry").cloned().unwrap_or(Value::Null);
        let updated = match mcp_build_update_spec(&entry_val, stored_map) {
            Ok(spec) => spec,
            Err((msg, _)) => {
                return Err(fail("invalid_param", format!("server '{}': {}", name, msg)));
            }
        };
        let carried: Vec<String> = snapshot
            .get("carried")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(py_str)
                    .filter(|k| stored_map.contains_key(k))
                    .collect()
            })
            .unwrap_or_default();
        if carried.iter().any(|k| k == "headers")
            && entry_val
                .as_object()
                .is_some_and(|m| m.contains_key("headers"))
        {
            return Err(fail(
                "not_editable",
                format!(
                    "'{}' has stored header values; change them on the MCP page",
                    name
                ),
            ));
        }
        rows = mcp_server_entry_rows(Some(stored_map), Some(&updated));
        if rows.is_empty() {
            return Err(fail(
                "no_change",
                format!("'{}' already has that entry", name),
            ));
        }
        let path = format!("/api/mcp/custom/{}", url_quote_unreserved(name));
        apply = vec![step_simple("PUT", &path, Some(json!({"spec": entry_val})))];
        let entry_map = p.get("entry").and_then(Value::as_object);
        if mcp_server_launch(Some(stored_map)) != mcp_server_launch(entry_map)
            || mcp_server_env_changed(Some(stored_map), Some(&updated))
        {
            out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
        }
        after = Some(updated);
    } else {
        if !snapshot.get("exists").is_some_and(py_truthy) {
            return Err(fail(
                "not_found",
                format!("there is no MCP server '{}'", name),
            ));
        }
        after = None;
        rows = match stored {
            Some(sm) => mcp_server_entry_rows(Some(sm), None),
            None => Vec::new(),
        };
        apply = vec![step_simple(
            "POST",
            "/api/mcp/apply",
            Some(json!({"changes": [{"name": name, "uninstall": true}]})),
        )];
        out.insert("risk".to_owned(), Value::String(RISK_TIGHTEN.to_owned()));
    }

    let (share_rows, share_steps) =
        mcp_server_share_steps(p, after.as_ref(), snapshot, apply.len());
    let unshares = snapshot.get("shared").is_some_and(py_truthy)
        && share_steps
            .iter()
            .any(|s| s.get("body").and_then(|b| b.get("stub")) == Some(&Value::Bool(false)));
    apply.extend(share_steps);
    rows.extend(share_rows);
    if p.get(MCP_OPTION_USE_NOW)
        .and_then(Value::as_bool)
        .unwrap_or(true)
        || unshares
    {
        apply.push(step_simple(
            "POST",
            "/api/sessions/restart",
            Some(json!({})),
        ));
    }
    let title = match action {
        MCP_ACTION_ADD => format!("Add server: {}", name),
        MCP_ACTION_CHANGE => format!("Change server: {}", name),
        _ => format!("Remove server: {}", name),
    };
    out.insert("title".to_owned(), Value::String(title));
    out.insert("changes".to_owned(), Value::Array(rows));
    out.insert("apply".to_owned(), Value::Array(apply));
    Ok(())
}

fn build_hook_preview(
    p: &Map<String, Value>,
    snapshot: &Map<String, Value>,
    out: &mut Map<String, Value>,
) -> Result<(), CardCatalogError> {
    let bot_name = snapshot.get("bot_name");
    if p.get(HOOK_PARAM_OFFER_BOT).is_some_and(py_truthy) && !bot_name.is_some_and(py_truthy) {
        return Err(fail("bot_deleted", "the bot on the card was deleted"));
    }
    let label = bot_name
        .filter(|v| py_truthy(v))
        .map(py_str)
        .unwrap_or_default();
    let name = p.get("name").and_then(Value::as_str).unwrap_or("");
    out.insert(
        "title".to_owned(),
        Value::String(format!(
            "Add hook “{}” · runs in {}",
            name,
            hook_scope_words(p, &label)
        )),
    );
    out.insert(
        "changes".to_owned(),
        json!([
            {"field": HOOK_MATCHER_FIELD, "label": "Runs before", "after": p.get("matcher").cloned().unwrap_or(Value::Null)},
            {"field": HOOK_DOES_FIELD, "label": "Does", "after": p.get("does").cloned().unwrap_or(Value::Null)},
            {"field": HOOK_EFFECT_FIELD, "label": "What it does", "after": HOOK_EFFECT_CAN_STOP},
            {"field": HOOK_COMMAND_FIELD, "label": "Command", "after": p.get("command").cloned().unwrap_or(Value::Null)},
            {
                "field": HOOK_SCOPE_OFFER_FIELD,
                "label": "Runs in",
                "bot": p.get(HOOK_PARAM_OFFER_BOT).cloned().unwrap_or(Value::Null),
                "bot_name": label,
                "folder": p.get(HOOK_PARAM_OFFER_FOLDER).cloned().unwrap_or(Value::Null),
                "after": {
                    "bot": p.get(HOOK_PARAM_SCOPE_BOT).cloned().unwrap_or(Value::Null),
                    "folder": p.get(HOOK_PARAM_SCOPE_FOLDER).cloned().unwrap_or(Value::Null),
                },
            },
        ]),
    );
    out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
    out.insert(
        "apply".to_owned(),
        Value::Array(vec![step_simple(
            "POST",
            "/api/hooks",
            Some(hook_create_body(p)),
        )]),
    );
    Ok(())
}

fn project_mcp_pair_rows(
    label: &str,
    sep: &str,
    now_val: Option<&Value>,
    was_val: Option<&Value>,
) -> Vec<Value> {
    let empty = Map::new();
    let now = now_val.and_then(Value::as_object).unwrap_or(&empty);
    let was = was_val.and_then(Value::as_object);
    let (added, removed): (Vec<String>, Vec<String>) = if let Some(wm) = was {
        let mut a: Vec<String> = now
            .iter()
            .filter(|(k, v)| wm.get(*k).and_then(Value::as_str) != Some(&json_digest_ascii(v)))
            .map(|(k, _)| k.clone())
            .collect();
        a.sort();
        let mut r: Vec<String> = wm
            .keys()
            .filter(|k| !now.contains_key(*k) || a.contains(*k))
            .cloned()
            .collect();
        r.sort();
        (a, r)
    } else {
        let mut a: Vec<String> = now.keys().cloned().collect();
        a.sort();
        (a, Vec::new())
    };
    if added.is_empty() && removed.is_empty() {
        return Vec::new();
    }
    let mut row = Map::new();
    row.insert("label".to_owned(), Value::String(label.to_owned()));
    if !added.is_empty() {
        let vals: Vec<Value> = added
            .into_iter()
            .map(|k| {
                let v = now.get(&k).map(plain_val).unwrap_or_default();
                Value::String(display_text(&format!("{}{}{}", k, sep, v)))
            })
            .collect();
        row.insert("add".to_owned(), Value::Array(vals));
    }
    if !removed.is_empty() {
        let vals: Vec<Value> = removed
            .into_iter()
            .map(|k| Value::String(display_text(&k)))
            .collect();
        row.insert("remove".to_owned(), Value::Array(vals));
    }
    vec![Value::Object(row)]
}

fn build_project_mcp_preview(
    p: &Map<String, Value>,
    snapshot: &Map<String, Value>,
    out: &mut Map<String, Value>,
) -> Result<(), CardCatalogError> {
    let name = p.get("server").and_then(Value::as_str).unwrap_or("");
    let file = p.get("file").and_then(Value::as_str).unwrap_or("");
    if !snapshot.get("pending").is_some_and(py_truthy) {
        return Err(fail(
            "no_change",
            format!("'{}' in {} needs no approval now", name, file),
        ));
    }
    if snapshot.get("fingerprint").and_then(Value::as_str)
        != p.get("fingerprint").and_then(Value::as_str)
    {
        return Err(fail(
            "changed",
            format!(
                "'{}' changed in {} again; a new chat shows the new card",
                name, file
            ),
        ));
    }
    let empty = Map::new();
    let entry = snapshot
        .get("entry")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let was = snapshot
        .get("approved")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let changed = snapshot.get("status").and_then(Value::as_str) == Some("changed");
    let mut rows = vec![
        json!({"label": "File", "after": snapshot.get("path").cloned().unwrap_or_else(|| Value::String(String::new()))}),
    ];
    let launch = project_mcp_launch_rows(entry);
    if launch
        .iter()
        .any(|(_, _, text)| text.chars().count() > PROJECT_MCP_MAX_LAUNCH_CHARS)
    {
        return Err(fail(
            "card_too_large",
            "this launch is too long to show as a card",
        ));
    }
    if launch
        .iter()
        .any(|(_, _, text)| display_text(text) != *text)
    {
        return Err(fail(
            "card_hides_launch",
            "this launch cannot be shown in full as a card",
        ));
    }
    if !changed {
        for (label, _, text) in &launch {
            rows.push(json!({"label": label, "after": display_text(text)}));
        }
    } else if was.get("launch_digest").and_then(Value::as_str)
        != Some(&project_mcp_launch_digest(entry))
    {
        let moved: Vec<&(&str, &str, String)> = launch
            .iter()
            .filter(|(_, key, text)| was.get(*key).and_then(Value::as_str) != Some(text.as_str()))
            .collect();
        let now_keys: HashSet<&str> = launch.iter().map(|(_, k, _)| *k).collect();
        let gone: Vec<(&str, &str)> = [("Runs", "launch"), ("URL", "url")]
            .into_iter()
            .filter(|(_, key)| !now_keys.contains(key) && was.contains_key(*key))
            .collect();
        let to_show: Vec<&(&str, &str, String)> = if !moved.is_empty() {
            moved
        } else if gone.is_empty() {
            launch.iter().collect()
        } else {
            Vec::new()
        };
        for (label, key, text) in to_show {
            let mut row = Map::new();
            row.insert("label".to_owned(), Value::String((*label).to_owned()));
            row.insert("after".to_owned(), Value::String(display_text(text)));
            if let Some(wv) = was.get(*key) {
                row.insert(
                    "before".to_owned(),
                    Value::String(display_text(&py_str(wv))),
                );
            }
            rows.push(Value::Object(row));
        }
        for (label, key) in gone {
            if let Some(wv) = was.get(key) {
                rows.push(json!({"label": label, "remove": [display_text(&py_str(wv))]}));
            }
        }
    }
    for (label, key, sep) in [("Environment", "env", "="), ("Headers", "headers", ": ")] {
        let mut pairs = project_mcp_pair_rows(
            label,
            sep,
            entry.get(key),
            if changed { was.get(key) } else { None },
        );
        if pairs.is_empty() && changed && (key == "env" || entry.get(key).is_some_and(py_truthy)) {
            pairs.push(json!({"label": label, "after": "unchanged"}));
        }
        rows.extend(pairs);
    }
    for key in ["type", "cwd"] {
        let now = entry.get(key).filter(|v| !v.is_null());
        let before = was.get(key).filter(|v| !v.is_null());
        if let Some(nv) = now {
            let ns = py_str(nv);
            if !changed || before.and_then(Value::as_str) != Some(ns.as_str()) {
                rows.push(json!({"label": key, "after": display_text(&ns)}));
            }
        } else if changed && let Some(bv) = before {
            rows.push(json!({"label": key, "remove": [display_text(&py_str(bv))]}));
        }
    }
    let extra_now = project_mcp_extra_fields(entry);
    let extra_was = if changed {
        was.get("extra").and_then(Value::as_object)
    } else {
        None
    };
    for (k, v) in &extra_now {
        if extra_was
            .is_none_or(|wm| wm.get(k).and_then(Value::as_str) != Some(&json_digest_ascii(v)))
        {
            rows.push(json!({"label": display_text(k), "after": display_text(&plain_val(v))}));
        }
    }
    if let Some(wm) = extra_was {
        let mut wkeys: Vec<&String> = wm.keys().collect();
        wkeys.sort();
        for k in wkeys {
            if !extra_now.contains_key(k) {
                rows.push(json!({"label": display_text(k), "remove": [display_text(k)]}));
            }
        }
    }
    rows.push(json!({
        "label": "Open chats",
        "after": format!("Allowing restarts every open chat so {} loads; history is kept.", name),
    }));
    let title = if changed {
        format!("{} changed in this folder's {}. Start it?", name, file)
    } else {
        format!("Start {} from this folder's {}?", name, file)
    };
    out.insert("title".to_owned(), Value::String(title));
    out.insert("changes".to_owned(), Value::Array(rows));
    out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
    let mut body = Map::new();
    for k in ["folder", "file", "server", "fingerprint"] {
        body.insert(k.to_owned(), p.get(k).cloned().unwrap_or(Value::Null));
    }
    out.insert(
        "apply".to_owned(),
        Value::Array(vec![step_simple(
            "POST",
            "/api/mcp/project-servers/approve",
            Some(Value::Object(body)),
        )]),
    );
    Ok(())
}

fn memory_edit_operation(change: &Map<String, Value>, stored: Option<&Value>) -> Value {
    let kind = change.get("kind").and_then(Value::as_str).unwrap_or("");
    if kind == "episode" {
        json!({"type": "set", "text": change.get("text").cloned().unwrap_or(Value::Null)})
    } else if kind == MEMORY_LESSON {
        if let Some(sm) = stored.and_then(Value::as_object)
            && sm.contains_key("rule")
        {
            let mut m = sm.clone();
            m.insert(
                "rule".to_owned(),
                change.get("text").cloned().unwrap_or(Value::Null),
            );
            json!({"type": "set", "value": Value::Object(m)})
        } else {
            json!({"type": "set", "value": change.get("text").cloned().unwrap_or(Value::Null)})
        }
    } else {
        json!({"type": "set", "value": change.get("value").cloned().unwrap_or(Value::Null)})
    }
}

fn memory_group_steps(store: &str, items: Vec<Value>, operation: Value, at: usize) -> Vec<Value> {
    let preview = step_simple(
        "POST",
        MEMORY_PREVIEW_ROUTE,
        Some(json!({"store": store, "selection": {"items": items}, "operation": operation})),
    );
    let fills = vec![step_fill("preview_id", at, "preview_id")];
    let mut body = Map::new();
    body.insert("store".to_owned(), Value::String(store.to_owned()));
    let apply = step(
        "POST",
        MEMORY_APPLY_ROUTE,
        Some(with_fills(body, &fills)),
        Some(fills),
        false,
    );
    vec![preview, apply]
}

fn build_crewmate_memory_preview(
    p: &Map<String, Value>,
    snapshot: &Map<String, Value>,
    out: &mut Map<String, Value>,
    label: &str,
) -> Result<(), CardCatalogError> {
    let store = p.get("store").and_then(Value::as_str).unwrap_or("");
    if snapshot.get("store").and_then(Value::as_str) != Some(store) {
        return Err(fail(
            "not_own_store",
            "a bot can change only its own memory",
        ));
    }
    let empty_recs = Map::new();
    let records = snapshot
        .get("records")
        .and_then(Value::as_object)
        .unwrap_or(&empty_recs);
    let skip: HashSet<usize> = p
        .get(MEMORY_FIELD_SKIP)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| as_strict_int(v).and_then(|n| usize::try_from(n).ok()))
                .collect()
        })
        .unwrap_or_default();
    let changes = p
        .get("changes")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut rows = Vec::new();
    let mut deletes = Vec::new();
    let mut edits: Vec<(Value, Value)> = Vec::new();
    let empty_obj = Map::new();
    for (at, change_val) in changes.iter().enumerate() {
        let Some(change) = change_val.as_object() else {
            continue;
        };
        let kind = change.get("kind").and_then(Value::as_str).unwrap_or("");
        let id = change.get("id").and_then(Value::as_str).unwrap_or("");
        let action = change.get("action").and_then(Value::as_str).unwrap_or("");
        let rkey = format!("{}:{}", kind, id);
        let rec = match records.get(&rkey).and_then(Value::as_object) {
            Some(rm) => rm,
            None if skip.contains(&at) => &empty_obj,
            None => {
                return Err(fail(
                    "not_found",
                    format!(
                        "memory {} is gone or changed kind; call memory_list again",
                        id
                    ),
                ));
            }
        };
        let shown = rec
            .get("shown")
            .filter(|v| py_truthy(v))
            .map(py_str)
            .unwrap_or_default();
        let mut row = Map::new();
        row.insert(
            "field".to_owned(),
            Value::String(MEMORY_ROW_FIELD.to_owned()),
        );
        row.insert("index".to_owned(), Value::from(at));
        row.insert("memory_kind".to_owned(), Value::String(kind.to_owned()));
        row.insert("action".to_owned(), Value::String(action.to_owned()));
        row.insert(
            "label".to_owned(),
            change.get("reason").cloned().unwrap_or(Value::Null),
        );
        row.insert("before".to_owned(), Value::String(shown));
        row.insert("included".to_owned(), Value::Bool(!skip.contains(&at)));
        if action == MEMORY_ACTION_EDIT {
            let after_base = if let Some(t) = change.get("text") {
                py_str(t)
            } else {
                plain_val(change.get("value").unwrap_or(&Value::Null))
            };
            let kept = rec
                .get("kept")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_default();
            row.insert(
                "after".to_owned(),
                Value::String(format!("{}{}", after_base, kept)),
            );
        }
        rows.push(Value::Object(row));
        if skip.contains(&at) {
            continue;
        }
        let item = json!({
            "kind": kind,
            "id": id,
            "revision": rec.get("revision").cloned().unwrap_or(Value::Null),
        });
        if action == MEMORY_ACTION_DELETE {
            deletes.push(item);
        } else {
            edits.push((item, memory_edit_operation(change, rec.get("value"))));
        }
    }
    if deletes.is_empty() && edits.is_empty() {
        return Err(fail(
            "no_change",
            "every row is unticked; decline the card instead",
        ));
    }
    let mut apply = Vec::new();
    let edited = edits.len();
    let deleted = deletes.len();
    for (item, op) in edits {
        let at = apply.len();
        apply.extend(memory_group_steps(store, vec![item], op, at));
    }
    if !deletes.is_empty() {
        let at = apply.len();
        apply.extend(memory_group_steps(
            store,
            deletes,
            json!({"type": "forget"}),
            at,
        ));
    }
    let title = if deleted > 0 && edited > 0 {
        format!(
            "Delete {} and edit {} of {}'s memories",
            deleted, edited, label
        )
    } else if deleted > 0 {
        format!("Delete {} of {}'s memories", deleted, label)
    } else {
        format!("Edit {} of {}'s memories", edited, label)
    };
    out.insert("title".to_owned(), Value::String(title));
    out.insert(
        "scope".to_owned(),
        json!({"members": [label], "count": 1, "only_this_member": true}),
    );
    out.insert("changes".to_owned(), Value::Array(rows));
    out.insert("apply".to_owned(), Value::Array(apply));
    Ok(())
}

fn memory_send_clip(text: &str) -> String {
    if text.chars().count() <= MEMORY_SEND_SHOWN_MAX {
        text.to_owned()
    } else {
        let mut s: String = text.chars().take(MEMORY_SEND_SHOWN_MAX - 1).collect();
        s.push('…');
        s
    }
}

fn build_memory_send_preview(
    p: &Map<String, Value>,
    snapshot: &Map<String, Value>,
    out: &mut Map<String, Value>,
    context: &Map<String, Value>,
) -> Result<(), CardCatalogError> {
    let source = p.get("source").and_then(Value::as_str).unwrap_or("");
    if snapshot.get("source").and_then(Value::as_str) != Some(source) {
        return Err(fail(
            "not_own_store",
            "this chat's memory changed; propose the card again",
        ));
    }
    if snapshot.get("target").and_then(Value::as_str) == Some(source) {
        return Err(fail(
            "same_memory_store",
            "a bot cannot send memories to itself",
        ));
    }
    let empty_recs = Map::new();
    let records = snapshot
        .get("records")
        .and_then(Value::as_object)
        .unwrap_or(&empty_recs);
    let skip_vec: Vec<i64> = p
        .get(MEMORY_FIELD_SKIP)
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(as_strict_int).collect())
        .unwrap_or_default();
    let skip: HashSet<usize> = skip_vec
        .iter()
        .filter_map(|&n| usize::try_from(n).ok())
        .collect();
    let items = p
        .get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut rows = Vec::new();
    let mut send = Vec::new();
    let empty_obj = Map::new();
    for (at, item_val) in items.iter().enumerate() {
        let Some(item) = item_val.as_object() else {
            continue;
        };
        let kind = item.get("kind").and_then(Value::as_str).unwrap_or("");
        let id = item.get("id").and_then(Value::as_str).unwrap_or("");
        let rkey = format!("{}:{}", kind, id);
        let rec = match records.get(&rkey).and_then(Value::as_object) {
            Some(rm) => rm,
            None if skip.contains(&at) => &empty_obj,
            None => {
                return Err(fail(
                    "not_found",
                    format!(
                        "memory {} is not in this chat's memory; look it up again",
                        id
                    ),
                ));
            }
        };
        let shown = memory_send_clip(
            &rec.get("shown")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_default(),
        );
        let reason = item.get("reason").and_then(Value::as_str).unwrap_or("");
        rows.push(json!({
            "field": MEMORY_ROW_FIELD,
            "index": at,
            "memory_kind": kind,
            "action": MEMORY_SEND_ACTION,
            "label": reason,
            "before": shown,
            "included": !skip.contains(&at),
        }));
        if !skip.contains(&at) {
            send.push(json!({
                "kind": kind,
                "id": id,
                "revision": rec.get("revision").cloned().unwrap_or(Value::Null),
            }));
        }
    }
    if send.is_empty() {
        return Err(fail(
            "no_change",
            "every row is unticked; decline the card instead",
        ));
    }
    let to_label = context
        .get("to_label")
        .filter(|v| py_truthy(v))
        .or_else(|| p.get("to"))
        .map(py_str)
        .unwrap_or_default();
    let nonce = p.get("nonce").and_then(Value::as_str).unwrap_or("");
    let aid = memory_send_action_id(
        nonce,
        if skip_vec.is_empty() {
            None
        } else {
            Some(&skip_vec)
        },
    );
    out.insert(
        "title".to_owned(),
        Value::String(format!("Send {} memories to {}", send.len(), to_label)),
    );
    out.insert(
        "scope".to_owned(),
        json!({"members": [to_label], "count": 1, "only_this_member": true}),
    );
    out.insert("changes".to_owned(), Value::Array(rows));
    out.insert(
        "apply".to_owned(),
        Value::Array(vec![step_simple(
            "POST",
            MEMORY_SEND_START_ROUTE,
            Some(json!({
                "store": snapshot.get("target").cloned().unwrap_or(Value::Null),
                "source_store": source,
                "action_id": aid,
                "epoch": snapshot.get("epoch").filter(|v| py_truthy(v)).cloned().unwrap_or_else(|| Value::String(String::new())),
                "items": send,
            })),
        )]),
    );
    Ok(())
}

fn template_chips(templates: &[String], aliases: &HashMap<String, String>) -> Vec<String> {
    let mut old_names: HashMap<String, Vec<String>> = HashMap::new();
    for (old, new) in aliases {
        old_names.entry(new.clone()).or_default().push(old.clone());
    }
    let mut chips = Vec::new();
    for t in templates {
        if let Some(target) = aliases.get(t)
            && templates.contains(target)
        {
            continue;
        }
        if let Some(olds) = old_names.get(t)
            && !olds.is_empty()
        {
            let mut sorted = olds.clone();
            sorted.sort();
            chips.push(format!("{} (also its old name, {})", t, sorted.join(", ")));
        } else {
            chips.push(t.clone());
        }
    }
    chips
}

fn build_template_mcp_server_preview(
    p: &Map<String, Value>,
    snapshot: &Map<String, Value>,
    context: &Map<String, Value>,
    out: &mut Map<String, Value>,
) -> Result<(), CardCatalogError> {
    let server = p.get("server").and_then(Value::as_str).unwrap_or("");
    let template = p.get("template").and_then(Value::as_str).unwrap_or("");
    if snapshot.get("present").is_some_and(py_truthy) {
        return Err(fail(
            "already_exists",
            format!("'{}' is already added to '{}'", server, template),
        ));
    }
    if snapshot.get("template_has").is_some_and(py_truthy) {
        return Err(fail(
            "already_exists",
            format!(
                "the '{}' agent already has a server named '{}'",
                template, server
            ),
        ));
    }
    let origin = p.get("origin").and_then(Value::as_object);
    let registry = origin.and_then(|o| o.get("source")).and_then(Value::as_str) == Some("registry");
    let where_str = if registry {
        let rid = origin
            .and_then(|o| o.get("registry_id"))
            .map(py_str)
            .unwrap_or_else(|| "None".to_owned());
        format!("from the MCP registry ({}), new to this machine", rid)
    } else {
        "already installed on this machine".to_owned()
    };
    let reach = context.get("reach").and_then(Value::as_object);
    let templates: Vec<String> = reach
        .and_then(|r| r.get("templates"))
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .map(|a| a.iter().map(py_str).collect())
        .unwrap_or_else(|| vec![template.to_owned()]);
    let aliases: HashMap<String, String> = reach
        .and_then(|r| r.get("aliases"))
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), py_str(v))).collect())
        .unwrap_or_default();
    let sessions: Vec<String> = reach
        .and_then(|r| r.get("sessions"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(py_str).collect())
        .unwrap_or_default();
    let members: Vec<String> = reach
        .and_then(|r| r.get("members"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(py_str).collect())
        .unwrap_or_default();
    let tools: Vec<String> = context
        .get("tools")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(py_str).collect())
        .unwrap_or_default();
    let can_do = if !tools.is_empty() {
        let shown = tools[..tools.len().min(TOOLS_SHOWN)].join(", ");
        let more = tools.len().saturating_sub(TOOLS_SHOWN);
        if more > 0 {
            format!("{} and {} more", shown, more)
        } else {
            shown
        }
    } else if registry {
        "shown once it first runs; see its registry page".to_owned()
    } else {
        "shown once it first runs".to_owned()
    };
    let mut rows = vec![
        json!({"label": "Adds", "after": display_text(&format!("“{}”, a helper program {}", server, where_str))}),
        json!({"label": "What it does", "after": TEMPLATE_SERVER_DOES_NOTE}),
        json!({"label": "Its tools", "after": display_text(&can_do)}),
        json!({"label": "Agents", "add": template_chips(&templates, &aliases)}),
    ];
    if !members.is_empty() {
        rows.push(json!({"label": "Bots", "add": members}));
    }
    rows.push(json!({
        "label": "Open chats",
        "after": if context.get("live").is_some_and(py_truthy) {
            "pick it up at their next turn"
        } else {
            TEMPLATE_SERVER_RESTART_NOTE
        },
    }));
    let grants: Vec<String> = context
        .get("grants")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(py_str).collect())
        .unwrap_or_default();
    if !grants.is_empty() {
        rows.push(json!({"label": "Already approved", "after": display_text(&grants.join(", "))}));
    }
    rows.push(json!({"label": "Each tool", "after": TEMPLATE_SERVER_TOOLS_NOTE}));
    rows.push(json!({"label": "Undo", "after": TEMPLATE_SERVER_UNDO_NOTE}));
    if let Some(entry_map) = p.get("entry").and_then(Value::as_object) {
        for mut row in server_spec_rows(server, entry_map) {
            if let Some(rm) = row.as_object_mut() {
                rm.insert("detail".to_owned(), Value::Bool(true));
            }
            rows.push(row);
        }
    }
    let agents: Vec<&String> = templates
        .iter()
        .filter(|t| !aliases.contains_key(*t))
        .collect();
    let title = if agents.len() <= 1 {
        format!("Let “{}” use the “{}” helper program", template, server)
    } else {
        format!(
            "Let {} agents use the “{}” helper program",
            agents.len(),
            server
        )
    };
    out.insert("title".to_owned(), Value::String(title));
    out.insert("changes".to_owned(), Value::Array(rows));
    let mut reached = sessions;
    reached.extend(members);
    out.insert(
        "scope".to_owned(),
        json!({"members": reached, "count": reached.len(), "templates": templates}),
    );
    if registry {
        out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
    }
    let mut body = Map::new();
    body.insert("server".to_owned(), Value::String(server.to_owned()));
    body.insert(
        "entry".to_owned(),
        p.get("entry").cloned().unwrap_or(Value::Null),
    );
    if p.get("mount_only").is_some_and(py_truthy) {
        body.insert("mount_only".to_owned(), Value::Bool(true));
    }
    out.insert(
        "apply".to_owned(),
        Value::Array(vec![step_simple(
            "POST",
            &template_additions_path(template, None),
            Some(Value::Object(body)),
        )]),
    );
    Ok(())
}

fn build_import_preview(
    p: &Map<String, Value>,
    snapshot: &Map<String, Value>,
    out: &mut Map<String, Value>,
) -> Result<(), CardCatalogError> {
    let name = p.get("name").and_then(Value::as_str).unwrap_or("");
    if snapshot.get("exists").is_some_and(py_truthy) {
        return Err(fail(
            "already_exists",
            format!("a Bot named '{}' already exists", name),
        ));
    }
    let empty_map = Map::new();
    let carried = p
        .get("carried")
        .and_then(Value::as_object)
        .unwrap_or(&empty_map);
    let scripts: HashSet<String> = carried
        .get("scripts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.get("file").and_then(Value::as_str).map(ToOwned::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let named: HashSet<String> = p
        .get("crons")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|job| job.get("script").and_then(Value::as_str))
                .map(|sc| sc.split(':').next().unwrap_or("").to_owned())
                .collect()
        })
        .unwrap_or_default();
    if named != scripts {
        return Err(fail(
            "invalid_param",
            "each script cron needs its script, and each script a cron",
        ));
    }
    let bundled: HashSet<String> = p
        .get("skills")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|r| r.get("source").and_then(Value::as_str) == Some("bundled"))
                .filter_map(|r| r.get("name").and_then(Value::as_str).map(ToOwned::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let carried_skills: HashSet<String> = carried
        .get("skills")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.get("name").and_then(Value::as_str).map(ToOwned::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if bundled != carried_skills {
        return Err(fail("invalid_param", "each bundled skill needs its files"));
    }

    let mut risk = RISK_NORMAL;
    out.insert(
        "title".to_owned(),
        Value::String(format!("Import Bot “{}”", name)),
    );
    let mut changes = vec![
        json!({"field": "name", "label": "Name", "after": name}),
        json!({"field": "sender", "label": "From", "after": p.get("sender").cloned().unwrap_or_else(|| Value::String(String::new()))}),
    ];
    for (key, label) in [("description", "Description"), ("model_hint", "Model")] {
        if let Some(v) = p.get(key)
            && py_truthy(v)
        {
            changes.push(json!({"field": key, "label": label, "after": v}));
        }
    }
    let refs: Vec<Value> = p
        .get("skills")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|r| r.get("source").and_then(Value::as_str) != Some("bundled"))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if !refs.is_empty() {
        changes.push(json!({"field": "import_skills", "label": "Skills", "after": refs}));
    }
    if let Some(cs) = carried.get("skills")
        && py_truthy(cs)
    {
        changes.push(json!({"field": "carried_skills", "label": "Skills it brings", "after": cs}));
    }
    if let Some(r) = p.get("rules")
        && py_truthy(r)
    {
        changes.push(json!({"field": "rules", "label": "Rules", "after": r}));
    }
    if let Some(g) = p.get("goal")
        && py_truthy(g)
    {
        changes.push(json!({"field": "goal", "label": "Goal", "after": g}));
    }
    if let Some(c) = p.get("crons")
        && py_truthy(c)
    {
        changes.push(json!({"field": "import_crons", "label": "Crons", "after": c}));
    }
    if let Some(sc) = carried.get("scripts")
        && py_truthy(sc)
    {
        changes.push(json!({"field": "carried_scripts", "label": "Cron scripts", "after": sc}));
    }
    if let Some(av) = carried.get("avatar")
        && py_truthy(av)
    {
        changes.push(json!({"field": "carried_avatar", "label": "Picture", "after": av}));
    }
    if let Some(dt) = p.get("dashboard_template")
        && py_truthy(dt)
    {
        changes.push(json!({"field": "dashboard_template", "label": "Dashboard", "after": dt}));
    }
    let inherited: Vec<String> = snapshot
        .get("inherited_auto_approve")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.as_str().map(ToOwned::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let mode = if !inherited.is_empty() {
        "import_approval"
    } else {
        "approval_mode"
    };
    changes.push(json!({"field": mode, "label": "Approval", "after": "normal"}));
    if !inherited.is_empty() {
        let reach: Vec<Value> = snapshot
            .get("inherited_reach")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter(|r| r.is_object()).cloned().collect())
            .unwrap_or_default();
        let after_val = if !reach.is_empty() {
            Value::Array(reach)
        } else {
            Value::String(inherited.join(", "))
        };
        changes.push(json!({
            "field": "template_auto_approve",
            "label": "Your Bots use these without asking",
            "after": after_val,
        }));
        risk = RISK_WIDEN;
    }
    if crewmate_carried_code_exec(carried) {
        out.insert("widen".to_owned(), Value::Bool(risk == RISK_WIDEN));
        risk = RISK_CODE_EXEC;
    }
    changes.push(
        json!({"field": "not_included", "label": "Stays with the sender", "after": "private"}),
    );
    if let Some(ni) = p.get("not_imported")
        && py_truthy(ni)
    {
        changes.push(json!({"field": "not_imported", "label": "Not brought over", "after": ni}));
    }
    out.insert("risk".to_owned(), Value::String(risk.to_owned()));
    out.insert("changes".to_owned(), Value::Array(changes));

    let mut create = Map::new();
    create.insert("name".to_owned(), Value::String(name.to_owned()));
    create.insert(
        "kiro_agent".to_owned(),
        Value::String(DEFAULT_CREWMATE_TEMPLATE.to_owned()),
    );
    create.insert("source".to_owned(), Value::String("kirocrew".to_owned()));
    create.insert(
        "description".to_owned(),
        p.get("description")
            .cloned()
            .unwrap_or_else(|| Value::String(String::new())),
    );
    create.insert(
        "approval_mode".to_owned(),
        Value::String("normal".to_owned()),
    );
    create.insert(
        "imported".to_owned(),
        json!({
            "format_version": p.get("format_version").cloned().unwrap_or(Value::Null),
            "sender_label": p.get("sender").cloned().unwrap_or_else(|| Value::String(String::new())),
            "sha256": p.get("bundle_sha256").cloned().unwrap_or_else(|| Value::String(String::new())),
        }),
    );
    if let Some(traits) = p.get("avatar_traits")
        && py_truthy(traits)
        && !carried.get("avatar").is_some_and(py_truthy)
    {
        create.insert(
            "avatar".to_owned(),
            json!({"kind": "ghost", "traits": traits}),
        );
    }
    let mut apply = vec![step_simple(
        "POST",
        "/api/agents",
        Some(Value::Object(create)),
    )];
    if let Some(goal) = p.get("goal")
        && py_truthy(goal)
    {
        let fills = import_member_fills();
        let mut body = Map::new();
        body.insert("long_term".to_owned(), goal.clone());
        body.insert("expected".to_owned(), Value::String(String::new()));
        let path = format!("/api/members/{}/goals/long-term", placeholder(&fills[0]));
        apply.push(step(
            "PUT",
            &path,
            Some(with_fills(body, &fills[1..])),
            Some(fills),
            false,
        ));
    }
    if let Some(rules) = p.get("rules").and_then(Value::as_str)
        && !rules.is_empty()
    {
        apply.push(import_rules_step(rules));
    }
    if !carried.is_empty() {
        let sha = p.get("bundle_sha256").and_then(Value::as_str).unwrap_or("");
        apply.push(import_files_step(sha));
    }
    if import_applies_dashboard(p) {
        let tpl = p
            .get("dashboard_template")
            .and_then(Value::as_str)
            .unwrap_or("");
        apply.push(import_dashboard_step(tpl));
    }
    for job in import_message_crons(p) {
        apply.push(import_cron_step(&job));
    }
    out.insert("apply".to_owned(), Value::Array(apply));
    Ok(())
}

/// Build the preview (`title`, `changes`, `risk`, `widen`, optional `scope`/`once`, `apply`,
/// optional `undo_unavailable_reason`) for a change-card proposal.
pub fn build_preview(
    kind: &str,
    params: &Value,
    snapshot: &Value,
    context: &Value,
) -> Result<Value, CardCatalogError> {
    let clean_val = validate_params(kind, params)?;
    let (Some(snap), Some(ctx)) = (snapshot.as_object(), context.as_object()) else {
        return Err(fail(
            "invalid_params",
            "snapshot and context must be objects",
        ));
    };
    let Some(p) = clean_val.as_object() else {
        return Err(fail("invalid_params", "params must be an object"));
    };

    let mut out = Map::new();
    out.insert("risk".to_owned(), Value::String(RISK_NORMAL.to_owned()));
    out.insert("widen".to_owned(), Value::Bool(false));
    out.insert("changes".to_owned(), Value::Array(Vec::new()));

    match kind {
        KIND_SETTING_CHANGE if p.contains_key("op") => {
            let key_str = snap
                .get("key")
                .map(py_str)
                .unwrap_or_else(|| "None".to_owned());
            if snap.get("store").and_then(Value::as_str) != Some(STORE_DASHBOARD)
                || dashboard_list_entry(&key_str).is_none()
            {
                return Err(fail(
                    "not_a_list",
                    "'op'/'item' apply only to a string-list setting",
                ));
            }
            let before = snap.get("value");
            let wording = LIST_SETTING_WORDING
                .iter()
                .copied()
                .find(|&(k, _, _, _)| k == key_str);
            let label = if let Some((_, lbl, _, _)) = wording {
                lbl.to_owned()
            } else {
                snap.get("label")
                    .filter(|v| py_truthy(v))
                    .or_else(|| p.get("setting_id").filter(|v| py_truthy(v)))
                    .or_else(|| p.get("path"))
                    .map(py_str)
                    .unwrap_or_default()
            };
            let op = p.get("op").and_then(Value::as_str).unwrap_or("");
            let item = p.get("item").and_then(Value::as_str).unwrap_or("");
            let prior = string_items(before);
            let after = list_after(before, op, item);
            if after == prior {
                let state = if op == LIST_OP_ADD {
                    "already lists"
                } else {
                    "does not list"
                };
                return Err(fail(
                    "no_change",
                    format!("'{}' {} '{}'", label, state, item),
                ));
            }
            let adding = op == LIST_OP_ADD;
            let title = if let Some((_, _, add_tpl, rem_tpl)) = wording {
                (if adding { add_tpl } else { rem_tpl }).replace("{item}", item)
            } else if adding {
                format!("Add “{}” to {}", item, label)
            } else {
                format!("Remove “{}” from {}", item, label)
            };
            let (add, remove) = list_diff(&prior, &after);
            out.insert("title".to_owned(), Value::String(title));
            out.insert(
                "changes".to_owned(),
                json!([{"label": label, "before": prior, "after": after, "add": add, "remove": remove}]),
            );
            if let Some(st) = list_op_step(snap, op, item) {
                out.insert("apply".to_owned(), Value::Array(vec![st]));
            }
        }
        KIND_SETTING_CHANGE => {
            let before = snap.get("value").cloned().unwrap_or(Value::Null);
            let label = snap
                .get("label")
                .filter(|v| py_truthy(v))
                .or_else(|| p.get("setting_id").filter(|v| py_truthy(v)))
                .or_else(|| p.get("path"))
                .map(py_str)
                .unwrap_or_default();
            let key_str = snap
                .get("key")
                .map(py_str)
                .unwrap_or_else(|| "None".to_owned());
            if snap.get("store").and_then(Value::as_str) == Some(STORE_DASHBOARD)
                && dashboard_list_entry(&key_str).is_some()
            {
                return Err(fail(
                    "list_setting",
                    format!("'{}' is a list; pass 'op' and one 'item'", label),
                ));
            }
            let risk_key = setting_risk_key(p, snap);
            if let Some(&(_, section_label)) = DASHBOARD_KEYED_ENV_MAPS
                .iter()
                .find(|&&(k, _)| k == risk_key)
            {
                return Err(fail(
                    "setting_not_editable",
                    format!(
                        "{} is set in Settings > Agent Harness > {}, one key at a time",
                        risk_key, section_label
                    ),
                ));
            }
            let new_val = p.get("value").cloned().unwrap_or(Value::Null);
            if py_eq(&before, &new_val) {
                return Err(fail(
                    "no_change",
                    format!("'{}' already has that value", label),
                ));
            }
            out.insert(
                "title".to_owned(),
                Value::String(format!("Change {}", label)),
            );
            out.insert(
                "changes".to_owned(),
                json!([{"label": label, "before": before, "after": new_val}]),
            );
            out.insert(
                "risk".to_owned(),
                Value::String(setting_risk(&risk_key, &before, &new_val).to_owned()),
            );
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![setting_write_step(p, snap, new_val)]),
            );
        }
        KIND_SCHEDULE_CREATE if p.contains_key("at") => {
            let at_ts = match ctx.get("at_ts") {
                Some(Value::Number(n)) => {
                    if let Some(i) = n.as_i64() {
                        i
                    } else if let Some(f) = n.as_f64() {
                        f as i64
                    } else {
                        return Err(fail("invalid_at", "the run time could not be resolved"));
                    }
                }
                _ => return Err(fail("invalid_at", "the run time could not be resolved")),
            };
            let tz = ctx
                .get("timezone")
                .filter(|v| py_truthy(v))
                .or_else(|| p.get("timezone").filter(|v| py_truthy(v)))
                .map(py_str)
                .unwrap_or_else(|| "UTC".to_owned());
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            let at_str = p.get("at").and_then(Value::as_str).unwrap_or("");
            let msg = p.get("message").and_then(Value::as_str).unwrap_or("");
            out.insert(
                "title".to_owned(),
                Value::String(format!("Create one-time reminder “{}”", name)),
            );
            out.insert("once".to_owned(), Value::Bool(true));
            out.insert(
                "changes".to_owned(),
                json!([
                    {"label": "Name", "after": name},
                    {"field": "at", "label": "When", "after": at_str, "once": true, "timezone": tz},
                    {"label": "Message", "after": display_text(msg)},
                ]),
            );
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "POST",
                    "/api/crons",
                    Some(json!({"name": name, "message": msg, "timezone": tz, "at": at_ts})),
                )]),
            );
        }
        KIND_SCHEDULE_CREATE => {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            let expr = p.get("cron_expr").and_then(Value::as_str).unwrap_or("");
            let msg = p.get("message").and_then(Value::as_str).unwrap_or("");
            out.insert(
                "title".to_owned(),
                Value::String(format!("Create schedule “{}”", name)),
            );
            out.insert(
                "changes".to_owned(),
                json!([
                    {"label": "Name", "after": name},
                    {"field": "cron_expr", "label": "When", "after": expr},
                    {"label": "Message", "after": display_text(msg)},
                ]),
            );
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "POST",
                    "/api/crons",
                    Some(Value::Object(cron_body(p))),
                )]),
            );
        }
        KIND_SCHEDULE_UPDATE => {
            if !snap.get("exists").is_some_and(py_truthy) {
                return Err(fail("not_found", "that schedule does not exist"));
            }
            let empty_map = Map::new();
            let before = snap
                .get("fields")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let fields = p
                .get("fields")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let mut changed = Map::new();
            for (k, v) in fields {
                let bv = before.get(k).unwrap_or(&Value::Null);
                if !py_eq(bv, v) {
                    changed.insert(k.clone(), v.clone());
                }
            }
            if changed.is_empty() {
                return Err(fail("no_change", "the schedule already has those values"));
            }
            let job_id = p.get("id").and_then(Value::as_str).unwrap_or("");
            let title_name = snap
                .get("name")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| job_id.to_owned());
            out.insert(
                "title".to_owned(),
                Value::String(format!("Update schedule “{}”", title_name)),
            );
            let rows: Vec<Value> = changed
                .iter()
                .map(|(k, v)| {
                    json!({
                        "field": k,
                        "label": k,
                        "before": before.get(k).cloned().unwrap_or(Value::Null),
                        "after": v,
                    })
                })
                .collect();
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "PATCH",
                    &format!("/api/crons/{}", url_quote_unreserved(job_id)),
                    Some(Value::Object(cron_body(fields))),
                )]),
            );
        }
        KIND_CREWMATE_CREATE => {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            let goal = p.get("goal").and_then(Value::as_str).unwrap_or("");
            if snap.get("exists").is_some_and(py_truthy) {
                return Err(fail(
                    "already_exists",
                    format!("a Bot named '{}' already exists", name),
                ));
            }
            out.insert(
                "title".to_owned(),
                Value::String(format!("Create Bot “{}”", name)),
            );
            let mut changes = vec![
                json!({"label": "Name", "after": name}),
                json!({"label": "Goal", "after": goal}),
            ];
            let model = normalize_agent_model(p.get("model"));
            if !model.is_empty() {
                changes.push(json!({"field": "model", "label": "Model", "after": model}));
            }
            let inherited: Vec<String> = snap
                .get("inherited_auto_approve")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            if !inherited.is_empty() {
                changes.push(json!({
                    "field": "auto_approve",
                    "label": "Runs without asking",
                    "after": inherited.join(", "),
                }));
                out.insert("risk".to_owned(), Value::String(RISK_WIDEN.to_owned()));
            }
            let goal_fills = vec![
                step_path_fill("slug", 0, "member_id"),
                step_fill("member", 0, "name"),
            ];
            let mut create_body = Map::new();
            create_body.insert("name".to_owned(), Value::String(name.to_owned()));
            create_body.insert(
                "kiro_agent".to_owned(),
                Value::String(DEFAULT_CREWMATE_TEMPLATE.to_owned()),
            );
            create_body.insert("source".to_owned(), Value::String("kirocrew".to_owned()));
            create_body.insert("first_greeting".to_owned(), Value::Bool(true));
            if !model.is_empty() {
                create_body.insert("model".to_owned(), Value::String(model));
            }
            let mut goal_body = Map::new();
            goal_body.insert("long_term".to_owned(), Value::String(goal.to_owned()));
            goal_body.insert("expected".to_owned(), Value::String(String::new()));
            let goal_step = step(
                "PUT",
                &format!(
                    "/api/members/{}/goals/long-term",
                    placeholder(&goal_fills[0])
                ),
                Some(with_fills(goal_body, &goal_fills[1..])),
                Some(goal_fills),
                false,
            );
            let mut apply = vec![
                step_simple("POST", "/api/agents", Some(Value::Object(create_body))),
                goal_step,
            ];
            if let Some(sched) = p.get("schedule").and_then(Value::as_object) {
                changes.push(json!({
                    "field": "cron_expr",
                    "label": "When",
                    "after": sched.get("cron_expr").cloned().unwrap_or(Value::Null),
                }));
                apply.push(create_schedule_step(p));
            }
            out.insert("changes".to_owned(), Value::Array(changes));
            out.insert("apply".to_owned(), Value::Array(apply));
        }
        KIND_CREWMATE_IMPORT => {
            build_import_preview(p, snap, &mut out)?;
        }
        KIND_CREWMATE_UPDATE => {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            if !snap.get("exists").is_some_and(py_truthy) {
                return Err(fail("not_found", format!("no Bot named '{}'", name)));
            }
            let empty_map = Map::new();
            let stored = snap
                .get("fields")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let fields = p
                .get("fields")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let mut before = stored.clone();
            if fields.contains_key("approval_mode")
                && !before.get("approval_mode").is_some_and(py_truthy)
            {
                before.insert(
                    "approval_mode".to_owned(),
                    Value::String(MEMBER_APPROVAL_MODE_UNSET_EFFECTIVE.to_owned()),
                );
            }
            if fields.contains_key("model") {
                let bm = before
                    .get("model")
                    .filter(|v| py_truthy(v))
                    .cloned()
                    .unwrap_or_else(|| Value::String(DEFAULT_MODEL.to_owned()));
                before.insert("model".to_owned(), bm);
            }
            let mut changed = Map::new();
            for (k, v) in fields {
                let is_diff = if k == "model" {
                    normalize_agent_model(before.get(k)) != normalize_agent_model(Some(v))
                } else {
                    !py_eq(before.get(k).unwrap_or(&Value::Null), v)
                };
                if is_diff {
                    changed.insert(k.clone(), v.clone());
                }
            }
            if changed.is_empty() {
                return Err(fail("no_change", "the Bot already has those values"));
            }
            if let Some(new_am) = changed.get("approval_mode").and_then(Value::as_str) {
                let old_am = before
                    .get("approval_mode")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                out.insert(
                    "risk".to_owned(),
                    Value::String(
                        order_risk_strs(MEMBER_APPROVAL_MODES, old_am, new_am).to_owned(),
                    ),
                );
            }
            let label = ctx
                .get("label")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| name.to_owned());
            let title = if changed.len() == 1
                && changed.get("dynamic_capabilities") == Some(&Value::Bool(true))
            {
                format!(
                    "Allow {} to ask you for tools its worker needs? Each one still needs your approval.",
                    label
                )
            } else {
                format!("Update Bot “{}”", label)
            };
            out.insert("title".to_owned(), Value::String(title));
            let rows: Vec<Value> = changed
                .iter()
                .map(|(k, v)| {
                    json!({
                        "label": k,
                        "field": k,
                        "before": before.get(k).cloned().unwrap_or(Value::Null),
                        "after": v,
                    })
                })
                .collect();
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert(
                "scope".to_owned(),
                json!({"members": [label], "count": 1, "only_this_member": true}),
            );
            let (path, body) = agent_record_write(name, crewmate_put_body(&changed, stored));
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple("PUT", &path, Some(body))]),
            );
        }
        KIND_CREWMATE_GOAL => {
            let member = p.get("member").and_then(Value::as_str).unwrap_or("");
            let slug = snap.get("slug").filter(|v| py_truthy(v)).map(py_str);
            if !snap.get("exists").is_some_and(py_truthy) || slug.is_none() {
                return Err(fail("not_found", format!("no Bot named '{}'", member)));
            }
            let slug = slug.unwrap_or_default();
            let goals: Vec<&Map<String, Value>> = snap
                .get("goals")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_object).collect())
                .unwrap_or_default();
            let label = ctx
                .get("label")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| member.to_owned());
            let long_term = p.get("long_term").and_then(Value::as_str).unwrap_or("");
            let mut goal_body = Map::new();
            goal_body.insert("member".to_owned(), Value::String(member.to_owned()));
            goal_body.insert("long_term".to_owned(), Value::String(long_term.to_owned()));
            let (goal_shown, goal_number) = if let Some(gid) =
                p.get("goal_id").and_then(Value::as_str)
            {
                let pos = goals
                    .iter()
                    .position(|g| g.get("id").and_then(Value::as_str) == Some(gid));
                let Some(idx) = pos else {
                    return Err(fail("not_found", "the Bot has no goal with that id"));
                };
                let goal_before = goals[idx]
                    .get("text")
                    .filter(|v| py_truthy(v))
                    .map(py_str)
                    .unwrap_or_default();
                if goal_before == long_term {
                    return Err(fail("no_change", "the Bot already has that goal"));
                }
                let shown = scrub_goal_text(&goal_before);
                let num = idx + 1;
                out.insert(
                    "title".to_owned(),
                    Value::String(format!("Set goal {} for “{}”", num, label)),
                );
                goal_body.insert("goal_id".to_owned(), Value::String(gid.to_owned()));
                goal_body.insert("expected".to_owned(), Value::String(shown.clone()));
                (if shown.is_empty() { None } else { Some(shown) }, num)
            } else {
                let dup = goals.iter().any(|g| {
                    let raw = g.get("text").and_then(Value::as_str);
                    let scrubbed = scrub_goal_text(&g.get("text").map(py_str).unwrap_or_default());
                    raw == Some(long_term) || scrubbed == long_term
                });
                if dup {
                    return Err(fail("no_change", "the Bot already has that goal"));
                }
                out.insert(
                    "title".to_owned(),
                    Value::String(format!("Add a goal for “{}”", label)),
                );
                (None, goals.len() + 1)
            };
            let mut changes = vec![json!({
                "label": format!("Goal {}", goal_number),
                "number": goal_number,
                "field": "goal",
                "before": goal_shown,
                "after": long_term,
            })];
            let offer = goal_heartbeat_offer(p, snap);
            if let Some((checked, every, ref hours)) = offer {
                changes.push(json!({
                    "label": "Heartbeat (each run uses credits)",
                    "field": GOAL_HEARTBEAT_FIELD,
                    "after": checked,
                    "interval": every,
                    "per_day": wakes_per_day(Some(&Value::from(every)), hours.as_ref()),
                }));
                goal_body.insert(
                    "heartbeat_offer".to_owned(),
                    Value::String(
                        if checked {
                            HEARTBEAT_OFFER_ACCEPTED
                        } else {
                            HEARTBEAT_OFFER_DECLINED
                        }
                        .to_owned(),
                    ),
                );
            }
            out.insert("changes".to_owned(), Value::Array(changes));
            out.insert(
                "scope".to_owned(),
                json!({"members": [label], "count": 1, "only_this_member": true}),
            );
            let mut apply = vec![step_simple(
                "PUT",
                &goal_path(&slug),
                Some(Value::Object(goal_body)),
            )];
            if let Some((true, every, _)) = offer {
                apply.push(step_simple(
                    "PUT",
                    &check_ins_path(&slug),
                    Some(json!({
                        "member": member,
                        CADENCE_HEARTBEAT: true,
                        "expected": {CADENCE_HEARTBEAT: false, "interval": every},
                    })),
                ));
            }
            out.insert("apply".to_owned(), Value::Array(apply));
        }
        KIND_CREWMATE_KEY_RESULTS => {
            let member = p.get("member").and_then(Value::as_str).unwrap_or("");
            let slug = snap.get("slug").filter(|v| py_truthy(v)).map(py_str);
            if !snap.get("exists").is_some_and(py_truthy) || slug.is_none() {
                return Err(fail("not_found", format!("no Bot named '{}'", member)));
            }
            let slug = slug.unwrap_or_default();
            if !snap.get("has_goal").is_some_and(py_truthy) {
                return Err(fail("no_goal", "the Bot has no goal to measure yet"));
            }
            let mut numbers: HashMap<String, usize> = HashMap::new();
            if let Some(Value::Array(goals)) = snap.get("goals") {
                for (idx, g) in goals.iter().enumerate() {
                    if let Some(gid) = g
                        .as_object()
                        .and_then(|m| m.get("id"))
                        .and_then(Value::as_str)
                    {
                        numbers.insert(gid.to_owned(), idx + 1);
                    }
                }
            }
            let items = p
                .get("items")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            for item in items {
                if let Some(Value::Array(gids)) = item.get("goal_ids") {
                    for g in gids {
                        if !g.as_str().is_some_and(|s| numbers.contains_key(s)) {
                            return Err(fail(
                                "not_found",
                                "a key result names a goal the Bot does not have",
                            ));
                        }
                    }
                }
            }
            let before_links: Vec<Vec<String>> = snap
                .get(KR_RECORDS_KEY)
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_object)
                        .map(|r| string_items(r.get("goal_ids")))
                        .collect()
                })
                .unwrap_or_default();
            let same_links = items.iter().enumerate().all(|(n, item)| {
                match item.as_object().and_then(|m| m.get("goal_ids")) {
                    None => true,
                    Some(gids_val) => {
                        let gids = string_items(Some(gids_val));
                        let prev = before_links.get(n).map(Vec::as_slice).unwrap_or(&[]);
                        gids.as_slice() == prev
                    }
                }
            });
            if key_result_shape(snap.get("key_results")) == key_result_shape(p.get("items"))
                && same_links
            {
                return Err(fail("no_change", "the Bot already has those key results"));
            }
            let label = ctx
                .get("label")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| member.to_owned());
            let before_set = scrub_kr_shape(snap.get("key_results"));
            let old_lines: Vec<String> = before_set
                .iter()
                .enumerate()
                .map(|(n, k)| {
                    let links = before_links.get(n).map(Vec::as_slice).unwrap_or(&[]);
                    k.as_object()
                        .map(|km| kr_line(km, links, &numbers))
                        .unwrap_or_default()
                })
                .collect();
            let new_lines: Vec<String> = items
                .iter()
                .map(|k| {
                    let links = string_items(k.get("goal_ids"));
                    k.as_object()
                        .map(|km| kr_line(km, &links, &numbers))
                        .unwrap_or_default()
                })
                .collect();
            let (add, remove) = list_diff(&old_lines, &new_lines);
            out.insert(
                "title".to_owned(),
                Value::String(format!("Set the milestones for “{}”", label)),
            );
            out.insert(
                "changes".to_owned(),
                json!([{"label": "Key results", "field": "key_results", "add": add, "remove": remove}]),
            );
            out.insert(
                "scope".to_owned(),
                json!({"members": [label], "count": 1, "only_this_member": true}),
            );
            let mut expected_ids = Vec::new();
            let mut expected_links = Map::new();
            if let Some(Value::Array(recs)) = snap.get(KR_RECORDS_KEY) {
                for r in recs {
                    if let Some(rm) = r.as_object()
                        && let Some(rid) = rm.get("id")
                    {
                        expected_ids.push(rid.clone());
                        let mut gids = string_items(rm.get("goal_ids"));
                        gids.sort();
                        if let Some(rid_str) = rid.as_str() {
                            expected_links.insert(
                                rid_str.to_owned(),
                                Value::Array(gids.into_iter().map(Value::String).collect()),
                            );
                        }
                    }
                }
            }
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "PUT",
                    &key_results_path(&slug),
                    Some(json!({
                        "member": member,
                        "items": items,
                        "expected": before_set,
                        "expected_ids": expected_ids,
                        "expected_links": Value::Object(expected_links),
                    })),
                )]),
            );
        }
        KIND_CREWMATE_CHECK_INS => {
            let member = p.get("member").and_then(Value::as_str).unwrap_or("");
            let slug = snap.get("slug").filter(|v| py_truthy(v)).map(py_str);
            if !snap.get("exists").is_some_and(py_truthy) || slug.is_none() {
                return Err(fail("not_found", format!("no Bot named '{}'", member)));
            }
            let slug = slug.unwrap_or_default();
            let empty_map = Map::new();
            let before_ci = snap
                .get("schedules")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let mut changed = Map::new();
            for (k, v) in p {
                if k != "member" && !py_eq(before_ci.get(k).unwrap_or(&Value::Null), v) {
                    changed.insert(k.clone(), v.clone());
                }
            }
            if changed.is_empty() {
                return Err(fail("no_change", "the check-ins are already set that way"));
            }
            let enables_cadence = CADENCES
                .iter()
                .any(|&c| p.get(c) == Some(&Value::Bool(true)));
            if !snap.get("has_goal").is_some_and(py_truthy) && enables_cadence {
                return Err(fail("no_goal", "the Bot has no goal to check in on yet"));
            }
            let label = ctx
                .get("label")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| member.to_owned());
            let hours = snap.get(HEARTBEAT_HOURS_KEY);
            out.insert(
                "title".to_owned(),
                Value::String(format!("Set the check-ins for “{}”", label)),
            );
            let mut rows: Vec<Value> = changed
                .iter()
                .map(|(k, v)| {
                    json!({
                        "label": check_in_label(k),
                        "field": k,
                        "before": check_in_value(k, before_ci.get(k), hours),
                        "after": check_in_value(k, Some(v), hours),
                    })
                })
                .collect();
            if changed.get(CADENCE_HEARTBEAT) == Some(&Value::Bool(true)) {
                let every = p.get("interval").or_else(|| before_ci.get("interval"));
                let every_i = every
                    .and_then(is_heartbeat_interval_val)
                    .unwrap_or(DEFAULT_HEARTBEAT_INTERVAL);
                let after_str = format!(
                    "On, every {} (up to {} runs a day)",
                    interval_label(every_i),
                    wakes_per_day(every, hours)
                );
                for row in &mut rows {
                    if row.get("field").and_then(Value::as_str) == Some(CADENCE_HEARTBEAT)
                        && let Some(rm) = row.as_object_mut()
                    {
                        rm.insert("after".to_owned(), Value::String(after_str.clone()));
                    }
                }
            }
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert(
                "scope".to_owned(),
                json!({"members": [label], "count": 1, "only_this_member": true}),
            );
            let mut expected = Map::new();
            for k in changed.keys() {
                if let Some(bv) = before_ci.get(k) {
                    expected.insert(k.clone(), bv.clone());
                } else {
                    expected.insert(k.clone(), Value::Null);
                }
            }
            let mut body = Map::new();
            body.insert("member".to_owned(), Value::String(member.to_owned()));
            for (k, v) in changed {
                body.insert(k, v);
            }
            body.insert("expected".to_owned(), Value::Object(expected));
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "PUT",
                    &check_ins_path(&slug),
                    Some(Value::Object(body)),
                )]),
            );
        }
        KIND_CREWMATE_DASHBOARD_PAGE => {
            let member = p.get("member").and_then(Value::as_str).unwrap_or("");
            let slug = snap.get("slug").filter(|v| py_truthy(v)).map(py_str);
            if !snap.get("exists").is_some_and(py_truthy) || slug.is_none() {
                return Err(fail("not_found", format!("no Bot named '{}'", member)));
            }
            let slug = slug.unwrap_or_default();
            let label = ctx
                .get("label")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| member.to_owned());
            let replaces = ctx
                .get("replaces")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_default();
            let goal = ctx
                .get("goal")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_default();
            let after_text = if !goal.is_empty() {
                format!("A page {} writes around “{}”", label, goal)
            } else {
                format!("A page {} writes", label)
            };
            out.insert(
                "title".to_owned(),
                Value::String(DASHBOARD_PAGE_TITLE.to_owned()),
            );
            out.insert(
                "changes".to_owned(),
                json!([{
                    "label": "Dashboard page",
                    "before": format!("{} (template)", replaces),
                    "after": after_text,
                }]),
            );
            out.insert(
                "scope".to_owned(),
                json!({"members": [label], "count": 1, "only_this_member": true}),
            );
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "POST",
                    &format!(
                        "/api/members/{}/dashboard/page-offer",
                        url_quote_unreserved(&slug)
                    ),
                    Some(json!({"member": member})),
                )]),
            );
        }
        KIND_CREWMATE_CAPABILITIES => {
            let member = p.get("member").and_then(Value::as_str).unwrap_or("");
            let revision = snap.get("revision").filter(|v| py_truthy(v));
            let Some(rev_val) = revision else {
                return Err(fail(
                    "not_found",
                    format!("no capabilities to edit for '{}'", member),
                ));
            };
            let impact = ctx
                .get("impact")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            if impact.is_empty() {
                return Err(fail("no_change", "these operations change nothing"));
            }
            let label = ctx
                .get("label")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| member.to_owned());
            let title = if ctx.get("worker_kit").is_some_and(py_truthy) {
                format!("Change what “{}”’s worker can use", label)
            } else {
                format!("Change tools for “{}”", label)
            };
            out.insert("title".to_owned(), Value::String(title));
            let empty_map = Map::new();
            let draft = p
                .get("draft")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let mut rows = impact_rows(impact);
            let mut launched = launched_servers(draft);
            for (server, spec) in &launched {
                rows.extend(server_spec_rows(server, spec));
            }
            let origins = p
                .get("origins")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let gateway: HashSet<String> = ctx
                .get("gateway")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            rows.extend(mate_origin_rows(draft, origins, &gateway, impact));
            let summary = mate_addition_summary(draft, origins, &gateway, impact);
            let has_summary = !summary.is_empty();
            if has_summary {
                let mut combined = summary;
                for mut row in rows {
                    if !widening_row(&row, impact)
                        && let Some(rm) = row.as_object_mut()
                    {
                        rm.insert("detail".to_owned(), Value::Bool(true));
                    }
                    combined.push(row);
                }
                rows = combined;
            }
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert(
                "scope".to_owned(),
                json!({"members": [label], "count": 1, "only_this_member": true}),
            );
            let approval_expanded = impact
                .iter()
                .any(|i| i.get("approval_expanded").is_some_and(py_truthy));
            let known_code = has_summary && mate_only_gateway_servers(draft, &gateway);
            if known_code {
                launched.clear();
            }
            out.insert("widen".to_owned(), Value::Bool(approval_expanded));
            if !launched.is_empty() {
                out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
            } else if approval_expanded {
                out.insert("risk".to_owned(), Value::String(RISK_WIDEN.to_owned()));
            } else if impact
                .iter()
                .all(|i| i.get("change").and_then(Value::as_str) == Some("removed"))
            {
                out.insert("risk".to_owned(), Value::String(RISK_TIGHTEN.to_owned()));
            }
            out.insert(
                "apply".to_owned(),
                Value::Array(capability_plan(member, rev_val, draft)),
            );
        }
        KIND_TEMPLATE_UPDATE => {
            let template = p.get("template").and_then(Value::as_str).unwrap_or("");
            if !snap.get("exists").is_some_and(py_truthy) {
                return Err(fail(
                    "not_found",
                    format!("no template named '{}'", template),
                ));
            }
            let empty_map = Map::new();
            let before = snap
                .get("fields")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let fields = p
                .get("fields")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let mut rows = Vec::new();
            let mut changed = Map::new();
            let mut widen = false;
            let mut tighten = false;
            for (key, value) in fields {
                let old = before.get(key).unwrap_or(&Value::Null);
                if py_eq(old, value) {
                    continue;
                }
                changed.insert(key.clone(), value.clone());
                if value.is_array() {
                    let old_items = string_items(Some(old));
                    let new_items = string_items(Some(value));
                    let (add, remove) = list_diff(&old_items, &new_items);
                    if key == "allowedTools" {
                        widen = widen || !add.is_empty();
                        tighten = tighten || !remove.is_empty();
                    }
                    rows.push(json!({"label": key, "add": add, "remove": remove}));
                } else {
                    rows.push(json!({"label": key, "before": old, "after": value}));
                }
            }
            if changed.is_empty() {
                return Err(fail("no_change", "the template already has those values"));
            }
            out.insert(
                "title".to_owned(),
                Value::String(format!("Change template “{}”", template)),
            );
            out.insert("changes".to_owned(), Value::Array(rows));
            let members = ctx
                .get("members")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            out.insert(
                "scope".to_owned(),
                json!({"members": members, "count": members.len()}),
            );
            if widen {
                out.insert("risk".to_owned(), Value::String(RISK_WIDEN.to_owned()));
            } else if tighten {
                out.insert("risk".to_owned(), Value::String(RISK_TIGHTEN.to_owned()));
            }
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "PATCH",
                    &format!("/api/agents/detail/{}", url_quote_unreserved(template)),
                    Some(Value::Object(changed)),
                )]),
            );
        }
        KIND_TEMPLATE_MCP_SERVER => {
            build_template_mcp_server_preview(p, snap, ctx, &mut out)?;
        }
        KIND_MCP_INSTALL => {
            if snap.get("exists").is_some_and(py_truthy) {
                let sname = snap
                    .get("name")
                    .map(py_str)
                    .unwrap_or_else(|| "None".to_owned());
                return Err(fail(
                    "already_exists",
                    format!("an MCP server '{}' already exists", sname),
                ));
            }
            let detail = ctx.get("detail").and_then(Value::as_object);
            let title_name = snap
                .get("name")
                .filter(|v| py_truthy(v))
                .or_else(|| p.get("id"))
                .map(py_str)
                .unwrap_or_default();
            let provider = p.get("provider").and_then(Value::as_str).unwrap_or("");
            let id = p.get("id").and_then(Value::as_str).unwrap_or("");
            let mut rows =
                vec![json!({"label": "Source", "after": format!("{}: {}", provider, id)})];
            if let Some(cmd) = detail.and_then(|d| d.get("command"))
                && py_truthy(cmd)
            {
                rows.push(json!({"label": "Command", "after": short_val(cmd, 300)}));
            }
            if let Some(ver) = detail.and_then(|d| d.get("version"))
                && py_truthy(ver)
            {
                rows.push(json!({"label": "Version", "after": ver}));
            }
            if let Some(repo) = detail.and_then(|d| d.get("repo_url"))
                && py_truthy(repo)
            {
                rows.push(json!({"label": "Repository", "after": repo}));
            }
            out.insert(
                "title".to_owned(),
                Value::String(format!("Install MCP server “{}”", title_name)),
            );
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "POST",
                    "/api/mcp/discover/install",
                    Some(Value::Object(p.clone())),
                )]),
            );
        }
        KIND_MCP_ADD_CUSTOM => {
            if let Some(exists_map) = snap.get("exists").and_then(Value::as_object)
                && let Some((existing_name, _)) = exists_map.iter().find(|(_, v)| py_truthy(v))
            {
                return Err(fail(
                    "already_exists",
                    format!("an MCP server '{}' already exists", existing_name),
                ));
            }
            let empty_map = Map::new();
            let servers = p
                .get("servers")
                .and_then(Value::as_object)
                .unwrap_or(&empty_map);
            let names: Vec<String> = servers.keys().map(|n| format!("“{}”", n)).collect();
            out.insert(
                "title".to_owned(),
                Value::String(format!("Add custom MCP server {}", names.join(", "))),
            );
            let mut rows = Vec::new();
            for (name, spec) in servers {
                if let Some(sm) = spec.as_object() {
                    rows.extend(server_spec_rows(name, sm));
                }
            }
            let enable = p.get("enable").cloned().unwrap_or(Value::Bool(true));
            rows.push(json!({"label": "Enabled", "after": enable}));
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "POST",
                    "/api/mcp/custom",
                    Some(json!({"servers": Value::Object(servers.clone()), "enable": enable})),
                )]),
            );
        }
        KIND_MCP_SERVER => {
            build_mcp_server_preview(p, snap, &mut out)?;
        }
        KIND_HOOK_CREATE => {
            build_hook_preview(p, snap, &mut out)?;
        }
        KIND_PROJECT_MCP_SERVER => {
            build_project_mcp_preview(p, snap, &mut out)?;
        }
        KIND_CREWMATE_MEMORY => {
            let label = ctx
                .get("label")
                .filter(|v| py_truthy(v))
                .or_else(|| p.get("member"))
                .map(py_str)
                .unwrap_or_default();
            build_crewmate_memory_preview(p, snap, &mut out, &label)?;
        }
        KIND_MEMORY_SEND => {
            build_memory_send_preview(p, snap, &mut out, ctx)?;
        }
        KIND_MCP_TOGGLE => {
            if !snap.get("exists").is_some_and(py_truthy) {
                return Err(fail("not_found", "that MCP server is not configured"));
            }
            let enabled = p.get("enabled").and_then(Value::as_bool).unwrap_or(false);
            if py_eq(
                snap.get("enabled").unwrap_or(&Value::Null),
                &Value::Bool(enabled),
            ) {
                return Err(fail("no_change", "it is already in that state"));
            }
            let is_tool = p.contains_key("tool");
            let label = if is_tool {
                format!(
                    "{} / {}",
                    p.get("server").and_then(Value::as_str).unwrap_or(""),
                    p.get("tool").and_then(Value::as_str).unwrap_or("")
                )
            } else {
                p.get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            };
            let verb = if enabled { "Enable" } else { "Disable" };
            let target_word = if is_tool { "tool" } else { "server" };
            out.insert(
                "title".to_owned(),
                Value::String(format!("{} MCP {} {}", verb, target_word, label)),
            );
            out.insert(
                "changes".to_owned(),
                json!([{"label": label, "before": snap.get("enabled").cloned().unwrap_or(Value::Null), "after": enabled}]),
            );
            out.insert(
                "risk".to_owned(),
                Value::String(if enabled { RISK_NORMAL } else { RISK_TIGHTEN }.to_owned()),
            );
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![toggle_step(p, enabled)]),
            );
        }
        KIND_CONNECTION_CONNECT => {
            let slug = p.get("slug").and_then(Value::as_str).unwrap_or("");
            if !snap.get("known").is_some_and(py_truthy) {
                return Err(fail(
                    "not_found",
                    format!("no connection provider '{}'", slug),
                ));
            }
            if snap.get("granted").is_some_and(py_truthy) {
                return Err(fail(
                    "no_change",
                    format!("'{}' is already connected", slug),
                ));
            }
            out.insert(
                "title".to_owned(),
                Value::String(format!("Connect {}", slug)),
            );
            out.insert(
                "changes".to_owned(),
                json!([{"label": "Account", "before": "not connected", "after": "connected"}]),
            );
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![
                    step_simple("POST", "/api/connections/mint", Some(json!({"slug": slug}))),
                    step(
                        "GET",
                        &format!("/api/connections/mint?{}", url_encode_one("slug", slug)),
                        None,
                        None,
                        true,
                    ),
                ]),
            );
        }
        KIND_SECRET_SAVE => {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            let exists = snap.get("exists").is_some_and(py_truthy);
            out.insert(
                "title".to_owned(),
                Value::String(format!("Save secret {}", name)),
            );
            out.insert(
                "changes".to_owned(),
                json!([{
                    "label": name,
                    "before": if exists { "stored" } else { "not stored" },
                    "after": "stored (value you type)",
                }]),
            );
            let fills = vec![user_fill("value")];
            let mut body = Map::new();
            body.insert("name".to_owned(), Value::String(name.to_owned()));
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step(
                    "POST",
                    "/api/secrets",
                    Some(with_fills(body, &fills)),
                    Some(fills),
                    false,
                )]),
            );
            if exists {
                out.insert(
                    "undo_unavailable_reason".to_owned(),
                    Value::String("overwrites_existing".to_owned()),
                );
            }
        }
        KIND_TRUST_APP => {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            if snap.get("trusted").is_some_and(py_truthy) {
                return Err(fail("no_change", format!("'{}' is already trusted", name)));
            }
            out.insert(
                "title".to_owned(),
                Value::String(format!("Trust app {}", name)),
            );
            let mut rows =
                vec![json!({"label": name, "before": "not trusted", "after": "trusted"})];
            let body = if let Some(repo) = p.get("repository").and_then(Value::as_str)
                && !repo.is_empty()
            {
                rows.push(json!({"label": "Repository", "after": display_text(repo)}));
                Some(json!({"repository": repo}))
            } else {
                None
            };
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert("risk".to_owned(), Value::String(RISK_WIDEN.to_owned()));
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "POST",
                    &format!("/api/security/trusted-apps/{}", url_quote_unreserved(name)),
                    body,
                )]),
            );
        }
        KIND_FOLDER_STEERING => {
            let folder = p.get("folder").and_then(Value::as_str).unwrap_or("");
            if !snap.get("exists").is_some_and(py_truthy) {
                return Err(fail("not_found", format!("no folder with id '{}'", folder)));
            }
            let current = string_items(snap.get("steering_dirs"));
            let new_dirs = string_items(p.get("steering_dirs"));
            if new_dirs == current {
                return Err(fail(
                    "no_change",
                    "the folder already has that steering list",
                ));
            }
            let label = ctx
                .get("label")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| folder.to_owned());
            out.insert(
                "title".to_owned(),
                Value::String(format!("Change steering for folder “{}”", label)),
            );
            let (add, remove) = list_diff(&current, &new_dirs);
            let mut rows = vec![json!({"label": "Folder", "after": label})];
            if !add.is_empty() || !remove.is_empty() {
                rows.push(json!({"label": "Change", "add": add, "remove": remove}));
            }
            rows.push(json!({"label": "Current", "after": current}));
            rows.push(json!({"label": "New", "after": new_dirs}));
            out.insert("changes".to_owned(), Value::Array(rows));
            if !add.is_empty() {
                out.insert("risk".to_owned(), Value::String(RISK_WIDEN.to_owned()));
            } else if !remove.is_empty() {
                out.insert("risk".to_owned(), Value::String(RISK_TIGHTEN.to_owned()));
            }
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![folder_steering_step(folder, &new_dirs)]),
            );
        }
        KIND_WORKFLOW_SAVE => {
            let slug = workflow_save_slug(p);
            if snap.get("slug_taken").is_some_and(py_truthy) {
                return Err(fail(
                    "slug_taken",
                    format!("'/workflow {}' is already a saved workflow", slug),
                ));
            }
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            let desc = p.get("description").and_then(Value::as_str).unwrap_or("");
            let source = p.get("source").and_then(Value::as_str).unwrap_or("");
            out.insert(
                "title".to_owned(),
                Value::String(format!(
                    "Save workflow “{}” to the library",
                    short_val(&Value::String(name.to_owned()), 80)
                )),
            );
            let mut rows =
                vec![json!({"field": "name", "label": "Name", "after": display_text(name)})];
            if !desc.is_empty() {
                rows.push(json!({"field": "description", "label": "Description", "after": display_text(desc)}));
            }
            rows.push(json!({"field": "workflow_command", "label": "Command", "after": format!("/workflow {}", slug)}));
            rows.push(json!({"field": "workflow_source", "label": "Script", "after": display_text(source)}));
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "POST",
                    "/api/workflows/definitions",
                    Some(workflow_save_body(p)),
                )]),
            );
        }
        KIND_WORKFLOW_UPDATE => {
            let wf = p.get("workflow").and_then(Value::as_str).unwrap_or("");
            if !snap.get("exists").is_some_and(py_truthy) {
                return Err(fail("not_found", format!("no saved workflow '{}'", wf)));
            }
            if snap.get("builtin").is_some_and(py_truthy) {
                return Err(fail(
                    "builtin",
                    format!(
                        "'{}' is a built-in workflow; save a copy under a new name",
                        wf
                    ),
                ));
            }
            if snap.get("format").and_then(Value::as_str) != Some("python") {
                return Err(fail(
                    "not_python",
                    "only a Python workflow can be revised from a card",
                ));
            }
            let mut changed = Map::new();
            for key in ["name", "description"] {
                if let Some(v) = p.get(key)
                    && !py_eq(v, snap.get(key).unwrap_or(&Value::Null))
                {
                    changed.insert(key.to_owned(), v.clone());
                }
            }
            let diff = ctx
                .get("diff")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_default();
            let source_changed =
                ctx.get("source_changed").is_some_and(py_truthy) || !diff.is_empty();
            if !source_changed && changed.is_empty() {
                return Err(fail(
                    "no_change",
                    "the saved workflow already reads like that",
                ));
            }
            let label = snap
                .get("name")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| wf.to_owned());
            let revision = snap
                .get("revision")
                .and_then(|v| {
                    as_strict_int(v)
                        .or_else(|| v.as_f64().map(|f| f as i64))
                        .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
                })
                .unwrap_or(0);
            out.insert(
                "title".to_owned(),
                Value::String(format!(
                    "Save a new revision of workflow “{}”",
                    short_val(&Value::String(label), 80)
                )),
            );
            let cmd_slug = snap
                .get("slug")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| wf.to_owned());
            let mut rows = vec![
                json!({"field": "workflow_command", "label": "Command", "after": format!("/workflow {}", cmd_slug)}),
                json!({"label": "Revision", "before": revision, "after": revision + 1}),
            ];
            for (key, value) in &changed {
                let cap_label = if key == "name" { "Name" } else { "Description" };
                let before_s = snap
                    .get(key)
                    .filter(|v| py_truthy(v))
                    .map(py_str)
                    .unwrap_or_default();
                rows.push(json!({
                    "field": key,
                    "label": cap_label,
                    "before": display_text(&before_s),
                    "after": display_text(value.as_str().unwrap_or("")),
                }));
            }
            if !diff.is_empty() {
                rows.push(json!({"field": "workflow_diff", "label": "Changes to the script", "after": diff}));
            }
            let source = p.get("source").and_then(Value::as_str).unwrap_or("");
            if source_changed {
                let mut row = Map::new();
                row.insert(
                    "field".to_owned(),
                    Value::String("workflow_source".to_owned()),
                );
                row.insert("label".to_owned(), Value::String("Script".to_owned()));
                row.insert("after".to_owned(), Value::String(display_text(source)));
                if !diff.is_empty() {
                    row.insert("detail".to_owned(), Value::Bool(true));
                }
                rows.push(Value::Object(row));
            }
            out.insert("changes".to_owned(), Value::Array(rows));
            out.insert("risk".to_owned(), Value::String(RISK_CODE_EXEC.to_owned()));
            let mut body = Map::new();
            body.insert("source".to_owned(), Value::String(source.to_owned()));
            body.insert("expected_revision".to_owned(), Value::from(revision));
            for (k, v) in changed {
                body.insert(k, v);
            }
            let snap_id = snap.get("id").map(py_str).unwrap_or_default();
            let ref_str = snap
                .get("ref")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_else(|| snap_id.clone());
            if ref_str != snap_id {
                body.insert("expected_id".to_owned(), Value::String(snap_id));
            }
            out.insert(
                "apply".to_owned(),
                Value::Array(vec![step_simple(
                    "PATCH",
                    &format!(
                        "/api/workflows/definitions/{}",
                        url_quote_unreserved(&ref_str)
                    ),
                    Some(Value::Object(body)),
                )]),
            );
        }
        _ => {
            // KIND_DENIED_COMMAND
            let action = p.get("action").and_then(Value::as_str).unwrap_or("");
            if action == "add" {
                if snap.get("exists").is_some_and(py_truthy) {
                    return Err(fail(
                        "already_exists",
                        "that denied-command pattern already exists",
                    ));
                }
                let pat = p.get("pattern").and_then(Value::as_str).unwrap_or("");
                let note = p.get("note").and_then(Value::as_str).unwrap_or("");
                out.insert(
                    "title".to_owned(),
                    Value::String("Add denied-command rule".to_owned()),
                );
                out.insert(
                    "changes".to_owned(),
                    json!([{"label": "Pattern", "add": [pat]}]),
                );
                out.insert("risk".to_owned(), Value::String(RISK_TIGHTEN.to_owned()));
                out.insert(
                    "apply".to_owned(),
                    Value::Array(vec![step_simple(
                        "POST",
                        "/api/security/denied-commands/user",
                        Some(json!({"pattern": pat, "note": note})),
                    )]),
                );
            } else {
                if !snap.get("exists").is_some_and(py_truthy) {
                    return Err(fail(
                        "not_found",
                        "no user denied-command rule with that id",
                    ));
                }
                let enabled = p.get("enabled").and_then(Value::as_bool).unwrap_or(false);
                if py_eq(
                    snap.get("enabled").unwrap_or(&Value::Null),
                    &Value::Bool(enabled),
                ) {
                    return Err(fail("no_change", "the rule is already in that state"));
                }
                let verb = if enabled { "Enable" } else { "Disable" };
                let id = p.get("id").and_then(Value::as_str).unwrap_or("");
                let pat_val = snap
                    .get("pattern")
                    .filter(|v| py_truthy(v))
                    .cloned()
                    .unwrap_or_else(|| Value::String(id.to_owned()));
                out.insert(
                    "title".to_owned(),
                    Value::String(format!("{} denied-command rule", verb)),
                );
                out.insert(
                    "changes".to_owned(),
                    json!([{
                        "label": short_val(&pat_val, 120),
                        "before": snap.get("enabled").cloned().unwrap_or(Value::Null),
                        "after": enabled,
                    }]),
                );
                out.insert(
                    "risk".to_owned(),
                    Value::String(if enabled { RISK_TIGHTEN } else { RISK_WIDEN }.to_owned()),
                );
                out.insert(
                    "apply".to_owned(),
                    Value::Array(vec![step_simple(
                        "PATCH",
                        &format!(
                            "/api/security/denied-commands/user/{}",
                            url_quote_unreserved(id)
                        ),
                        Some(json!({"enabled": enabled})),
                    )]),
                );
            }
        }
    }

    if offers_no_undo(kind, &clean_val) {
        out.insert(
            "undo_unavailable_reason".to_owned(),
            Value::String(UNDO_NO_IDENTITY_CHECK.to_owned()),
        );
    }
    Ok(Value::Object(out))
}

// ── Post-apply evidence, polling, undo plans, summaries, manual-change descriptions, and conflict checks ──

/// Extract minimal identity fields from a 2xx step response; never returns secret values.
pub fn extract_evidence(kind: &str, op: &str, step_index: i64, data: Option<&Value>) -> Value {
    let Some(dm) = data.and_then(Value::as_object) else {
        return json!({});
    };
    let pick = |keys: &[&str]| -> Value {
        let mut out = Map::new();
        for &k in keys {
            if let Some(v) = dm.get(k)
                && (v.is_string() || v.is_boolean() || as_strict_int(v).is_some())
            {
                out.insert(k.to_owned(), v.clone());
            }
        }
        Value::Object(out)
    };
    if kind == KIND_SCHEDULE_CREATE
        || (kind == KIND_CREWMATE_CREATE
            && (step_index == LEGACY_CREWMATE_CREATE_SCHEDULE_STEP as i64
                || step_index == CREWMATE_CREATE_SCHEDULE_STEP as i64))
    {
        return pick(&["id"]);
    }
    if is_crewmate_creating_kind(kind) && step_index == 0 {
        return pick(&["member_id", "name"]);
    }
    if kind == KIND_CREWMATE_IMPORT && op == OP_APPLY {
        return pick(&["id", "revision", "instance_version"]);
    }
    if kind == KIND_CREWMATE_GOAL && op == OP_APPLY {
        return pick(&["goal_id"]);
    }
    if kind == KIND_CREWMATE_KEY_RESULTS && op == OP_APPLY {
        if let Some(Value::Array(krs)) = dm.get("key_results")
            && krs.iter().all(|k| {
                k.as_object()
                    .and_then(|m| m.get("id"))
                    .is_some_and(Value::is_string)
            })
        {
            let mut ids = Vec::with_capacity(krs.len());
            let mut links = Map::new();
            for k in krs {
                if let Some(km) = k.as_object()
                    && let Some(id_str) = km.get("id").and_then(Value::as_str)
                {
                    ids.push(Value::String(id_str.to_owned()));
                    let mut gids: Vec<String> = string_items(km.get("goal_ids"));
                    gids.sort();
                    links.insert(
                        id_str.to_owned(),
                        Value::Array(gids.into_iter().map(Value::String).collect()),
                    );
                }
            }
            return json!({"ids": ids, "links": Value::Object(links)});
        }
        return json!({});
    }
    if kind == KIND_CREWMATE_CAPABILITIES && step_index == 0 {
        return pick(&["preview_token"]);
    }
    if kind == KIND_CREWMATE_CAPABILITIES {
        return pick(&["revision", "gateway_restart_required"]);
    }
    if kind == KIND_TEMPLATE_MCP_SERVER {
        return pick(&["card_id"]);
    }
    if kind == KIND_MCP_SERVER {
        return pick(&["expected_launch"]);
    }
    if kind == KIND_CREWMATE_MEMORY {
        return pick(&["preview_id", "changed_count"]);
    }
    if kind == KIND_MEMORY_SEND && op == OP_APPLY {
        return pick(&["store", "job_id", "run", "epoch"]);
    }
    if kind == KIND_MCP_INSTALL {
        return pick(&["name"]);
    }
    if kind == KIND_MCP_ADD_CUSTOM {
        if let Some(Value::Array(added)) = dm.get("added") {
            let names: Vec<Value> = added.iter().filter(|v| v.is_string()).cloned().collect();
            return json!({"added": names});
        }
        return json!({});
    }
    if kind == KIND_CONNECTION_CONNECT {
        return pick(&["state"]);
    }
    if kind == KIND_SECRET_SAVE {
        return pick(&["name", "revision"]);
    }
    json!({})
}

/// Polling outcome for a `repeat` step: `Some("done")`, `Some("failed")`, or `None` (keep polling).
pub fn poll_outcome(kind: &str, evidence: &Value) -> Option<&'static str> {
    let em = evidence.as_object()?;
    if kind == KIND_CONNECTION_CONNECT {
        match em.get("state").and_then(Value::as_str) {
            Some("granted") => return Some("done"),
            Some("failed" | "expired" | "idle") => return Some("failed"),
            _ => {}
        }
    }
    None
}

fn apply_step_is_write(s: &Map<String, Value>) -> bool {
    let method = s
        .get("method")
        .map(py_str)
        .unwrap_or_default()
        .to_uppercase();
    if method == "GET" {
        return false;
    }
    let raw_path = s.get("path").map(py_str).unwrap_or_default();
    let path = raw_path.split('?').next().unwrap_or("");
    !path.ends_with("/capabilities/preview") && path != MEMORY_PREVIEW_ROUTE
}

/// Count how many of the first `succeeded` apply steps actually mutated state.
pub fn applied_write_count(apply_plan: &[Value], succeeded: i64) -> i64 {
    if !apply_plan.iter().all(Value::is_object) {
        return 0;
    }
    let limit = if succeeded <= 0 {
        0usize
    } else {
        (succeeded as usize).min(apply_plan.len())
    };
    apply_plan[..limit]
        .iter()
        .filter(|s| s.as_object().is_some_and(apply_step_is_write))
        .count() as i64
}

fn import_undo(p: &Map<String, Value>, evidence: &[Value], applied_steps: usize) -> Vec<Value> {
    let full_roles = import_step_roles(&Value::Object(p.clone()));
    let roles = &full_roles[..applied_steps.min(full_roles.len())];
    let mut plan = Vec::new();
    for (index, role) in roles.iter().enumerate() {
        let job_id = evidence
            .get(index)
            .and_then(Value::as_object)
            .and_then(|m| m.get("id"))
            .filter(|v| py_truthy(v));
        if role == IMPORT_STEP_CRON
            && let Some(jid) = job_id
        {
            plan.push(step_simple(
                "DELETE",
                &format!("/api/crons/{}", url_quote_unreserved(&py_str(jid))),
                None,
            ));
        }
    }
    let ev0 = evidence.first().and_then(Value::as_object);
    let name = ev0
        .and_then(|m| m.get("name"))
        .filter(|v| py_truthy(v))
        .or_else(|| p.get("name"))
        .map(py_str)
        .unwrap_or_default();
    let slug = ev0
        .and_then(|m| m.get("member_id"))
        .filter(|v| py_truthy(v))
        .map(py_str)
        .unwrap_or_default();
    if let Some(at) = roles.iter().position(|r| r == IMPORT_STEP_DASHBOARD)
        && let Some(adopted) = evidence
            .get(at)
            .and_then(Value::as_object)
            .and_then(|m| m.get("instance_version"))
            .and_then(as_strict_int)
    {
        let raw_tpl = p.get("dashboard_template").map(py_str).unwrap_or_default();
        let tid = raw_tpl.strip_prefix("builtin:").unwrap_or(&raw_tpl);
        plan.push(step_simple(
            "DELETE",
            &format!(
                "/api/members/{}/dashboard/template",
                url_quote_unreserved(&slug)
            ),
            Some(json!({"member": name, "template_id": tid, "instance_version": adopted})),
        ));
    }
    if roles.iter().any(|r| r == IMPORT_STEP_FILES) {
        plan.push(step_simple(
            "DELETE",
            &import_files_path(&url_quote_unreserved(&slug)),
            Some(json!({"member": name})),
        ));
    }
    if roles.iter().any(|r| r == IMPORT_STEP_RULES) {
        plan.push(step_simple(
            "PUT",
            &format!("/api/members/{}/rules", url_quote_unreserved(&slug)),
            Some(json!({"member": name, "rules": ""})),
        ));
    }
    plan.push(step_simple("DELETE", &agent_path(&name, ""), None));
    plan
}

/// Build the undo plan restoring state before the card was applied, or `(None, Some(reason))`.
pub fn build_undo(
    kind: &str,
    params: &Value,
    before: &Value,
    evidence: &Value,
    applied_steps: i64,
    _context: Option<&Value>,
) -> (Option<Vec<Value>>, Option<String>) {
    let (Some(before_m), Some(ev_arr)) = (before.as_object(), evidence.as_array()) else {
        return (None, Some("invalid_params".to_owned()));
    };
    let ev_clean: Vec<Value> = ev_arr
        .iter()
        .map(|e| if e.is_object() { e.clone() } else { json!({}) })
        .collect();
    let Ok(clean_val) = validate_params(kind, params) else {
        return (None, Some("invalid_params".to_owned()));
    };
    let Some(p) = clean_val.as_object() else {
        return (None, Some("invalid_params".to_owned()));
    };
    if kind == KIND_SETTING_CHANGE && p.contains_key("op") {
        let bk = before_m
            .get("key")
            .map(py_str)
            .unwrap_or_else(|| "None".to_owned());
        if dashboard_list_entry(&bk).is_none() {
            return (None, Some("invalid_params".to_owned()));
        }
    }

    if applied_steps <= 0 {
        return (None, Some("nothing_applied".to_owned()));
    }
    if offers_no_undo(kind, &clean_val) {
        return (None, Some(UNDO_NO_IDENTITY_CHECK.to_owned()));
    }
    let ev = |i: usize| -> &Map<String, Value> {
        static EMPTY: OnceLock<Map<String, Value>> = OnceLock::new();
        ev_clean
            .get(i)
            .and_then(Value::as_object)
            .unwrap_or_else(|| EMPTY.get_or_init(Map::new))
    };

    if kind == KIND_SETTING_CHANGE && p.contains_key("op") {
        let reverse = if p.get("op").and_then(Value::as_str) == Some(LIST_OP_ADD) {
            LIST_OP_REMOVE
        } else {
            LIST_OP_ADD
        };
        let item = p.get("item").and_then(Value::as_str).unwrap_or("");
        return match list_op_step(before_m, reverse, item) {
            Some(st) => (Some(vec![st]), None),
            None => (None, Some("invalid_params".to_owned())),
        };
    }
    if kind == KIND_SETTING_CHANGE {
        let old_val = before_m.get("value").cloned().unwrap_or(Value::Null);
        return (Some(vec![setting_write_step(p, before_m, old_val)]), None);
    }
    if kind == KIND_SCHEDULE_CREATE {
        let Some(job_id) = ev(0).get("id").filter(|v| py_truthy(v)) else {
            return (None, Some("identity_unknown".to_owned()));
        };
        return (
            Some(vec![step_simple(
                "DELETE",
                &format!("/api/crons/{}", url_quote_unreserved(&py_str(job_id))),
                None,
            )]),
            None,
        );
    }
    if kind == KIND_CREWMATE_IMPORT {
        return (
            Some(import_undo(p, &ev_clean, applied_steps as usize)),
            None,
        );
    }
    if kind == KIND_MEMORY_SEND {
        let start = ev(0);
        let job_id = start.get("job_id").and_then(Value::as_str);
        let run = start.get("run").and_then(as_strict_int);
        let store = start.get("store").and_then(Value::as_str);
        if let (Some(jid), Some(r), Some(st)) = (job_id, run, store) {
            let epoch = start
                .get("epoch")
                .filter(|v| py_truthy(v))
                .cloned()
                .unwrap_or_else(|| Value::String(String::new()));
            return (
                Some(vec![step_simple(
                    "POST",
                    MEMORY_SEND_UNDO_ROUTE,
                    Some(json!({"store": st, "job_id": jid, "run": r, "epoch": epoch})),
                )]),
                None,
            );
        }
        return (None, Some("identity_unknown".to_owned()));
    }
    if is_crewmate_creating_kind(kind) {
        let mut plan = Vec::new();
        let at = create_schedule_index(&ev_clean);
        if (applied_steps as usize) > at
            && let Some(job_id) = ev(at).get("id").filter(|v| py_truthy(v))
        {
            plan.push(step_simple(
                "DELETE",
                &format!("/api/crons/{}", url_quote_unreserved(&py_str(job_id))),
                None,
            ));
        }
        let name = ev(0)
            .get("name")
            .filter(|v| py_truthy(v))
            .or_else(|| p.get("name"))
            .map(py_str)
            .unwrap_or_default();
        plan.push(step_simple("DELETE", &agent_path(&name, ""), None));
        return (Some(plan), None);
    }
    if kind == KIND_CREWMATE_UPDATE {
        let empty = Map::new();
        let fields = before_m
            .get("fields")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let p_fields = p.get("fields").and_then(Value::as_object).unwrap_or(&empty);
        let mut old = Map::new();
        for k in p_fields.keys() {
            let v = match fields.get(k) {
                Some(val) if !val.is_null() => val.clone(),
                _ => Value::String(String::new()),
            };
            old.insert(k.clone(), v);
        }
        if let Some(am) = old.get("approval_mode")
            && !py_truthy(am)
        {
            old.insert(
                "approval_mode".to_owned(),
                Value::String(MEMBER_APPROVAL_MODE_UNSET_EFFECTIVE.to_owned()),
            );
        }
        let name = p.get("name").and_then(Value::as_str).unwrap_or("");
        let (path, body) = agent_record_write(name, crewmate_put_body(&old, p_fields));
        return (Some(vec![step_simple("PUT", &path, Some(body))]), None);
    }
    if kind == KIND_CREWMATE_GOAL {
        let Some(slug) = before_m.get("slug").filter(|v| py_truthy(v)).map(py_str) else {
            return (None, Some("identity_unknown".to_owned()));
        };
        let (gid, old_text) = if let Some(g) = p.get("goal_id").and_then(Value::as_str) {
            let found = before_m
                .get("goals")
                .and_then(Value::as_array)
                .and_then(|arr| {
                    arr.iter().find_map(|item| {
                        let im = item.as_object()?;
                        if im.get("id").and_then(Value::as_str) == Some(g) {
                            Some(
                                im.get("text")
                                    .filter(|v| py_truthy(v))
                                    .map(py_str)
                                    .unwrap_or_default(),
                            )
                        } else {
                            None
                        }
                    })
                })
                .unwrap_or_default();
            (g.to_owned(), found)
        } else {
            let Some(g) = ev(0).get("goal_id").and_then(Value::as_str) else {
                return (None, Some("identity_unknown".to_owned()));
            };
            (g.to_owned(), String::new())
        };
        let member = p.get("member").and_then(Value::as_str).unwrap_or("");
        let mut plan = Vec::new();
        if let Some((true, _, _)) = goal_heartbeat_offer(p, before_m)
            && applied_steps > 1
        {
            plan.push(step_simple(
                "PUT",
                &check_ins_path(&slug),
                Some(json!({
                    "member": member,
                    CADENCE_HEARTBEAT: false,
                    "expected": {CADENCE_HEARTBEAT: true},
                })),
            ));
        }
        plan.push(step_simple(
            "PUT",
            &goal_path(&slug),
            Some(json!({
                "member": member,
                "goal_id": gid,
                "long_term": scrub_goal_text(&old_text),
                "expected": p.get("long_term").cloned().unwrap_or(Value::Null),
            })),
        ));
        return (Some(plan), None);
    }
    if kind == KIND_CREWMATE_KEY_RESULTS {
        let Some(slug) = before_m.get("slug").filter(|v| py_truthy(v)).map(py_str) else {
            return (None, Some("identity_unknown".to_owned()));
        };
        let mut body = Map::new();
        body.insert(
            "member".to_owned(),
            p.get("member").cloned().unwrap_or(Value::Null),
        );
        body.insert(
            "items".to_owned(),
            Value::Array(scrub_kr_shape(before_m.get("key_results"))),
        );
        body.insert(
            "restore".to_owned(),
            Value::Array(scrub_kr_records(before_m.get(KR_RECORDS_KEY))),
        );
        body.insert(
            "expected".to_owned(),
            p.get("items").cloned().unwrap_or(Value::Null),
        );
        if let Some(ids) = ev(0).get("ids")
            && ids.is_array()
        {
            body.insert("expected_ids".to_owned(), ids.clone());
        }
        if let Some(links) = ev(0).get("links")
            && links.is_object()
        {
            body.insert("expected_links".to_owned(), links.clone());
        }
        return (
            Some(vec![step_simple(
                "PUT",
                &key_results_path(&slug),
                Some(Value::Object(body)),
            )]),
            None,
        );
    }
    if kind == KIND_CREWMATE_CHECK_INS {
        let Some(slug) = before_m.get("slug").filter(|v| py_truthy(v)).map(py_str) else {
            return (None, Some("identity_unknown".to_owned()));
        };
        let empty = Map::new();
        let then = before_m
            .get("schedules")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let mut back = Map::new();
        for &k in CHECK_IN_FIELDS {
            if let (Some(pv), Some(tv)) = (p.get(k), then.get(k))
                && !py_eq(pv, tv)
            {
                back.insert(k.to_owned(), tv.clone());
            }
        }
        if back.is_empty() {
            return (None, Some("identity_unknown".to_owned()));
        }
        let mut expected = Map::new();
        for k in back.keys() {
            if let Some(pv) = p.get(k) {
                expected.insert(k.clone(), pv.clone());
            }
        }
        let mut body = Map::new();
        body.insert(
            "member".to_owned(),
            p.get("member").cloned().unwrap_or(Value::Null),
        );
        for (k, v) in back {
            body.insert(k, v);
        }
        body.insert("expected".to_owned(), Value::Object(expected));
        return (
            Some(vec![step_simple(
                "PUT",
                &check_ins_path(&slug),
                Some(Value::Object(body)),
            )]),
            None,
        );
    }
    if kind == KIND_CREWMATE_CAPABILITIES {
        let rows_val = before_m
            .get("rows")
            .filter(|v| v.is_array())
            .cloned()
            .unwrap_or_else(|| Value::Array(Vec::new()));
        let severed = before_m.get("mode").and_then(Value::as_str) == Some("mate");
        let draft_val = p.get("draft").cloned().unwrap_or_else(|| json!({}));
        let ops = capability_inverse(&draft_val, &rows_val, severed);
        let revision = ev(1).get("revision").filter(|v| py_truthy(v));
        let Some(inv_ops) = ops else {
            let touched: HashSet<(String, String)> = draft_val
                .get("operations")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_object)
                        .map(|o| {
                            (
                                py_json_dumps(
                                    o.get("section").unwrap_or(&Value::Null),
                                    true,
                                    false,
                                    true,
                                ),
                                py_json_dumps(
                                    o.get("id").unwrap_or(&Value::Null),
                                    true,
                                    false,
                                    true,
                                ),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            let listed = severed
                && rows_val.as_array().is_some_and(|arr| {
                    arr.iter().filter_map(Value::as_object).any(|r| {
                        r.get("listed").is_some_and(py_truthy)
                            && touched.contains(&(
                                py_json_dumps(
                                    r.get("section").unwrap_or(&Value::Null),
                                    true,
                                    false,
                                    true,
                                ),
                                py_json_dumps(
                                    r.get("id").unwrap_or(&Value::Null),
                                    true,
                                    false,
                                    true,
                                ),
                            ))
                    })
                });
            let reason = if listed {
                "listed_skill_entry"
            } else {
                "redacted_server_definition"
            };
            return (None, Some(reason.to_owned()));
        };
        let Some(rev_val) = revision else {
            return (None, Some("revision_unknown".to_owned()));
        };
        let member = p.get("member").and_then(Value::as_str).unwrap_or("");
        let mut inv_draft = Map::new();
        inv_draft.insert("operations".to_owned(), Value::Array(inv_ops));
        return (Some(capability_plan(member, rev_val, &inv_draft)), None);
    }
    if kind == KIND_TEMPLATE_UPDATE {
        let empty = Map::new();
        let fields = before_m
            .get("fields")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let p_fields = p.get("fields").and_then(Value::as_object).unwrap_or(&empty);
        let mut old = Map::new();
        for k in p_fields.keys() {
            let v = match fields.get(k) {
                Some(val) if !val.is_null() => val.clone(),
                _ if k == "model" => Value::String(String::new()),
                _ => Value::Array(Vec::new()),
            };
            old.insert(k.clone(), v);
        }
        let template = p.get("template").and_then(Value::as_str).unwrap_or("");
        return (
            Some(vec![step_simple(
                "PATCH",
                &format!("/api/agents/detail/{}", url_quote_unreserved(template)),
                Some(Value::Object(old)),
            )]),
            None,
        );
    }
    if kind == KIND_TEMPLATE_MCP_SERVER {
        let Some(card_id) = ev(0)
            .get("card_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            return (None, Some("identity_unknown".to_owned()));
        };
        let template = p.get("template").and_then(Value::as_str).unwrap_or("");
        let server = p.get("server").and_then(Value::as_str).unwrap_or("");
        let path = format!(
            "{}?{}",
            template_additions_path(template, Some(server)),
            url_encode_one("card_id", card_id)
        );
        return (Some(vec![step_simple("DELETE", &path, None)]), None);
    }
    if kind == KIND_MCP_TOGGLE {
        let was_enabled = before_m.get("enabled").is_some_and(py_truthy);
        return (Some(vec![toggle_step(p, was_enabled)]), None);
    }
    if kind == KIND_FOLDER_STEERING {
        let folder = p.get("folder").and_then(Value::as_str).unwrap_or("");
        let prior_dirs = string_items(before_m.get("steering_dirs"));
        return (Some(vec![folder_steering_step(folder, &prior_dirs)]), None);
    }
    if kind == KIND_SECRET_SAVE {
        if before_m.get("exists").is_some_and(py_truthy) {
            return (None, Some("overwrites_existing".to_owned()));
        }
        let Some(revision) = ev(0)
            .get("revision")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            return (None, Some("identity_unknown".to_owned()));
        };
        let name = p.get("name").and_then(Value::as_str).unwrap_or("");
        let path = format!(
            "/api/secrets/{}?{}",
            url_quote_unreserved(name),
            url_encode_one("if_revision", revision)
        );
        return (Some(vec![step_simple("DELETE", &path, None)]), None);
    }
    // KIND_DENIED_COMMAND toggle
    let id = p.get("id").and_then(Value::as_str).unwrap_or("");
    let was_enabled = before_m.get("enabled").is_some_and(py_truthy);
    (
        Some(vec![step_simple(
            "PATCH",
            &format!(
                "/api/security/denied-commands/user/{}",
                url_quote_unreserved(id)
            ),
            Some(json!({"enabled": was_enabled})),
        )]),
        None,
    )
}

/// One-line summary for a collapsed change card and agent results block.
pub fn result_summary(
    kind: &str,
    params: &Value,
    status: &str,
    title: &str,
    failed_step: Option<i64>,
) -> String {
    let empty = Map::new();
    let p = params.as_object().unwrap_or(&empty);
    if kind == KIND_CREWMATE_DASHBOARD_PAGE && matches!(status, "applied" | "cancelled" | "expired")
    {
        let name = p
            .get("member")
            .map(py_str)
            .unwrap_or_else(|| "None".to_owned());
        return if status == "applied" {
            format!("Yes: “{}” is building its Dashboard page", name)
        } else {
            format!("Not now: “{}” keeps its current Dashboard page", name)
        };
    }
    if status == "applied" {
        return format!("Done: {}", title);
    }
    if status == "partial" {
        if is_crewmate_creating_kind(kind) {
            let name = p
                .get("name")
                .map(py_str)
                .unwrap_or_else(|| "None".to_owned());
            if kind == KIND_CREWMATE_IMPORT
                && let Some(fs) = failed_step
                && fs != 0
            {
                let roles = import_step_roles(&Value::Object(p.clone()));
                let role_str = if fs > 0 && (fs as usize) < roles.len() {
                    roles[fs as usize].as_str()
                } else {
                    ""
                };
                let part = match role_str {
                    IMPORT_STEP_GOAL => "its goal",
                    IMPORT_STEP_RULES => "its rules",
                    IMPORT_STEP_FILES => "its skills, scripts and picture",
                    IMPORT_STEP_DASHBOARD => "its dashboard",
                    IMPORT_STEP_CRON => "its schedules",
                    _ => "every part",
                };
                return format!(
                    "Created Bot “{}” without {} or anything after it. Undo removes the Bot and what was saved",
                    name, part
                );
            }
            if failed_step == Some(CREWMATE_CREATE_GOAL_STEP as i64) {
                let rest = if p.get("schedule").is_some_and(py_truthy) {
                    " or its schedule"
                } else {
                    ""
                };
                return format!("Created Bot “{}”, but its goal{} was not saved", name, rest);
            }
            if failed_step == Some(CREWMATE_CREATE_SCHEDULE_STEP as i64) {
                return format!("Created Bot “{}”, but its schedule was not saved", name);
            }
        }
        return format!("Partly applied: {}", title);
    }
    match status {
        "undone" => format!("Restored: {}", title),
        "failed" => format!("Failed: {}", title),
        "cancelled" => format!("Cancelled: {}", title),
        "expired" => format!("Expired: {}", title),
        _ => title.to_owned(),
    }
}

/// Concise memory event line for an owner manual mutation on a hooked route, or `None`.
pub fn describe_manual_change(
    method: &str,
    template: &str,
    match_info: &Value,
    body: &Value,
    before: Option<&Value>,
) -> Option<String> {
    let empty = Map::new();
    let b = body.as_object().unwrap_or(&empty);
    let mi_map: HashMap<String, String> = match_info
        .as_object()
        .map(|m| m.iter().map(|(k, v)| (k.clone(), py_str(v))).collect())
        .unwrap_or_default();
    let name = mi_map
        .get("name")
        .filter(|s| !s.is_empty())
        .or_else(|| mi_map.get("job_id").filter(|s| !s.is_empty()))
        .or_else(|| mi_map.get("id").filter(|s| !s.is_empty()))
        .map(String::as_str)
        .unwrap_or("");
    let s60 = |v: &Value| short_val(v, 60);
    let s_str = |st: &str| short_val(&Value::String(st.to_owned()), 60);
    let before_val = before.unwrap_or(&Value::Null);

    match (method, template) {
        ("PATCH", "/api/config/kirocrew") => {
            let path = b.get("path")?.as_str()?;
            let lowered = path.to_lowercase();
            let sensitive = re_segment_split().is_some_and(|re| {
                re.split(&lowered).any(|seg| {
                    matches!(
                        seg,
                        "token" | "secret" | "password" | "key" | "credential" | "credentials"
                    )
                })
            });
            if sensitive {
                return Some(format!("changed config {}", s_str(path)));
            }
            if b.get("unset") == Some(&Value::Bool(true)) {
                return Some(format!("reset config {} to its default", s_str(path)));
            }
            Some(format!(
                "changed config {} {}→{}",
                s_str(path),
                s60(before_val),
                s60(b.get("value").unwrap_or(&Value::Null))
            ))
        }
        ("PUT", "/api/members/{slug}/goals/key-results") => {
            let count = b.get("items").and_then(Value::as_array).map_or(0, Vec::len);
            Some(format!(
                "set {} key results for Bot {}",
                count,
                s60(b.get("member").unwrap_or(&Value::Null))
            ))
        }
        ("PUT", "/api/members/{slug}/goals/long-term") => Some(format!(
            "set the goal of Bot {} to {}",
            s60(b.get("member").unwrap_or(&Value::Null)),
            s60(b.get("long_term").unwrap_or(&Value::Null))
        )),
        ("PUT", "/api/members/{slug}/goals/schedules") => {
            let fields: Vec<String> = CHECK_IN_FIELDS
                .iter()
                .filter(|&&k| b.contains_key(k))
                .map(|&k| s_str(k))
                .collect();
            let joined = if fields.is_empty() {
                "none".to_owned()
            } else {
                fields.join(", ")
            };
            Some(format!(
                "set the check-ins of Bot {} ({})",
                s60(b.get("member").unwrap_or(&Value::Null)),
                joined
            ))
        }
        ("PUT", "/api/dashboard/config") => {
            let prior = before.and_then(Value::as_object).unwrap_or(&empty);
            let mut keys: Vec<&String> = b.keys().collect();
            keys.sort();
            let mut parts = Vec::new();
            for k in keys {
                let v = b.get(k).unwrap_or(&Value::Null);
                let is_list_op = DASHBOARD_LIST_ENTRIES
                    .iter()
                    .any(|&(_, add_k, rem_k)| k == add_k || k == rem_k);
                if DASHBOARD_KEYS.contains(&k.as_str()) {
                    parts.push(format!(
                        "{} {}→{}",
                        s_str(k),
                        s60(prior.get(k).unwrap_or(&Value::Null)),
                        s60(v)
                    ));
                } else if is_list_op {
                    parts.push(format!("{} {}", s_str(k), s60(v)));
                } else {
                    parts.push(s_str(k));
                }
            }
            if parts.is_empty() {
                None
            } else {
                Some(format!(
                    "changed dashboard setting {}",
                    parts[..parts.len().min(6)].join(", ")
                ))
            }
        }
        ("POST", "/api/crons") => {
            let when = b
                .get("cron")
                .filter(|v| py_truthy(v))
                .or_else(|| b.get("every").filter(|v| py_truthy(v)))
                .cloned()
                .unwrap_or_else(|| {
                    if b.get("at").is_some_and(py_truthy) {
                        Value::String("once".to_owned())
                    } else {
                        Value::String(String::new())
                    }
                });
            Some(format!(
                "created schedule “{}” ({})",
                s60(b.get("name").unwrap_or(&Value::Null)),
                s60(&when)
            ))
        }
        ("PATCH", "/api/crons/{job_id}") => {
            let mut keys: Vec<String> = b.keys().cloned().collect();
            keys.sort();
            Some(format!(
                "updated schedule {} ({})",
                s_str(name),
                keys[..keys.len().min(6)].join(", ")
            ))
        }
        ("DELETE", "/api/crons/{job_id}") => Some(format!("deleted schedule {}", s_str(name))),
        ("POST", "/api/agents") => Some(format!(
            "created Bot “{}”",
            s60(b.get("name").unwrap_or(&Value::Null))
        )),
        ("PUT", "/api/agents") => {
            let body_name = b
                .get("name")
                .filter(|v| py_truthy(v))
                .cloned()
                .unwrap_or_else(|| Value::String(name.to_owned()));
            let mut keys: Vec<String> =
                b.keys().filter(|k| k.as_str() != "name").cloned().collect();
            keys.sort();
            Some(format!(
                "updated Bot {} ({})",
                s60(&body_name),
                keys[..keys.len().min(6)].join(", ")
            ))
        }
        ("PUT", "/api/agents/{name}") => {
            let mut keys: Vec<String> = b.keys().cloned().collect();
            keys.sort();
            Some(format!(
                "updated Bot {} ({})",
                s_str(name),
                keys[..keys.len().min(6)].join(", ")
            ))
        }
        ("DELETE", "/api/agents/{name}") => {
            let shown = before
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or(name);
            Some(format!("deleted Bot “{}”", s_str(shown)))
        }
        ("PUT", "/api/agents/{name}/capabilities") => {
            let ops = b
                .get("operations")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let ids: Vec<String> = ops
                .iter()
                .filter_map(Value::as_object)
                .map(|o| {
                    format!(
                        "{} {}:{}",
                        o.get("action")
                            .map(py_str)
                            .unwrap_or_else(|| "None".to_owned()),
                        o.get("section")
                            .map(py_str)
                            .unwrap_or_else(|| "None".to_owned()),
                        o.get("id").map(py_str).unwrap_or_else(|| "None".to_owned())
                    )
                })
                .collect();
            let joined = ids[..ids.len().min(6)].join("; ");
            Some(format!(
                "changed capabilities of {}: {}",
                s_str(name),
                short_val(&Value::String(joined), 200)
            ))
        }
        ("PATCH", "/api/agents/detail/{name}") => {
            let mut keys: Vec<String> = b.keys().cloned().collect();
            keys.sort();
            Some(format!(
                "changed template {} ({})",
                s_str(name),
                keys[..keys.len().min(6)].join(", ")
            ))
        }
        ("POST", "/api/mcp/discover/install") => Some(format!(
            "installed MCP server {} from {}",
            s60(b.get("id").unwrap_or(&Value::Null)),
            s60(b.get("provider").unwrap_or(&Value::Null))
        )),
        ("POST", "/api/mcp/custom") => {
            let names: Vec<String> = b
                .get("servers")
                .and_then(Value::as_object)
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            Some(format!(
                "added custom MCP server(s) {}",
                s_str(&names.join(", "))
            ))
        }
        ("POST", "/api/mcp/project-file") => Some(format!(
            "added MCP server {} to {} in a chat folder",
            s60(b.get("name").unwrap_or(&Value::Null)),
            s60(b.get("file").unwrap_or(&Value::Null))
        )),
        ("POST", "/api/mcp/remove") => Some(format!(
            "removed MCP server {}",
            s60(b.get("name").unwrap_or(&Value::Null))
        )),
        ("POST", "/api/mcp/apply") => {
            let changes: Vec<&Map<String, Value>> = b
                .get("changes")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_object).collect())
                .unwrap_or_default();
            let names: Vec<String> = changes
                .iter()
                .take(6)
                .map(|c| s60(c.get("name").unwrap_or(&Value::Null)))
                .collect();
            let joined = names.join(", ");
            if !changes.is_empty()
                && changes
                    .iter()
                    .all(|c| c.get("uninstall") == Some(&Value::Bool(true)))
            {
                return Some(format!("ran MCP uninstall for {}", joined));
            }
            if joined.is_empty() {
                None
            } else {
                Some(format!("changed MCP server scopes {}", joined))
            }
        }
        ("POST", "/api/mcp/toggle") => {
            let enabled = b.get("enabled").map(py_truthy).unwrap_or(true);
            let verb = if enabled { "enabled" } else { "disabled" };
            Some(format!(
                "{} MCP server {}",
                verb,
                s60(b.get("name").unwrap_or(&Value::Null))
            ))
        }
        ("POST", "/api/mcp/toggle-tool") => {
            let enabled = b.get("enabled").map(py_truthy).unwrap_or(true);
            let verb = if enabled { "enabled" } else { "disabled" };
            Some(format!(
                "{} MCP tool {}/{}",
                verb,
                s60(b.get("server").unwrap_or(&Value::Null)),
                s60(b.get("tool").unwrap_or(&Value::Null))
            ))
        }
        ("POST", "/api/connections/mint") => {
            let target = b
                .get("slug")
                .filter(|v| py_truthy(v))
                .or_else(|| b.get("server"))
                .unwrap_or(&Value::Null);
            Some(format!("started connecting {}", s60(target)))
        }
        ("POST", "/api/connections/disconnect") => Some(format!(
            "disconnected {}",
            s60(b.get("slug").unwrap_or(&Value::Null))
        )),
        ("POST", "/api/secrets") => Some(format!(
            "saved secret {}",
            s60(b.get("name").unwrap_or(&Value::Null))
        )),
        ("DELETE", "/api/secrets/{name}") => Some(format!("deleted secret {}", s_str(name))),
        ("POST", "/api/security/trusted-apps/{name}") => {
            Some(format!("trusted app {}", s_str(name)))
        }
        ("DELETE", "/api/security/trusted-apps/{name}") => {
            Some(format!("revoked trust for app {}", s_str(name)))
        }
        ("POST", "/api/security/denied-commands/user") => Some(format!(
            "added denied-command rule {}",
            s60(b.get("pattern").unwrap_or(&Value::Null))
        )),
        ("PATCH", "/api/security/denied-commands/user/{id}") => {
            if b.contains_key("pattern") || b.contains_key("note") {
                return Some(format!("edited denied-command rule {}", s_str(name)));
            }
            let verb = if b.get("enabled").is_some_and(py_truthy) {
                "enabled"
            } else {
                "disabled"
            };
            Some(format!("{} denied-command rule {}", verb, s_str(name)))
        }
        ("DELETE", "/api/security/denied-commands/user/{id}") => {
            Some(format!("deleted denied-command rule {}", s_str(name)))
        }
        _ => None,
    }
}

// ── Stale-revision & post-apply verification readers ──

/// Normalize a snapshot into the comparable shape used by conflict checks.
pub fn comparable_state(kind: &str, state: &Value) -> Value {
    if kind == KIND_HOOK_CREATE {
        return Value::Null;
    }
    if kind == KIND_CREWMATE_GOAL
        && let Some(sm) = state.as_object()
    {
        let mut out = Map::new();
        for (k, v) in sm {
            if k != "heartbeat" {
                out.insert(k.clone(), v.clone());
            }
        }
        return Value::Object(out);
    }
    if kind == KIND_CREWMATE_CHECK_INS
        && let Some(sm) = state.as_object()
    {
        let mut out = Map::new();
        for (k, v) in sm {
            if k != HEARTBEAT_HOURS_KEY {
                out.insert(k.clone(), v.clone());
            }
        }
        return Value::Object(out);
    }
    if kind == KIND_CREWMATE_KEY_RESULTS
        && let Some(sm) = state.as_object()
    {
        let mut out = Map::new();
        for (k, v) in sm {
            if k != KR_RECORDS_KEY {
                out.insert(k.clone(), v.clone());
            }
        }
        if let Some(Value::Array(records)) = sm.get(KR_RECORDS_KEY) {
            let ids: Vec<Value> = records
                .iter()
                .filter_map(Value::as_object)
                .map(|r| r.get("id").cloned().unwrap_or(Value::Null))
                .collect();
            let links: Vec<Value> = records
                .iter()
                .filter_map(Value::as_object)
                .map(|r| {
                    let mut g = string_items(r.get("goal_ids"));
                    g.sort();
                    Value::Array(g.into_iter().map(Value::String).collect())
                })
                .collect();
            out.insert("ids".to_owned(), Value::Array(ids));
            out.insert("links".to_owned(), Value::Array(links));
        }
        return Value::Object(out);
    }
    if is_crewmate_creating_kind(kind)
        && let Some(sm) = state.as_object()
    {
        let mut out = Map::new();
        for (k, v) in sm {
            if k != "inherited_auto_approve" && k != "inherited_reach" {
                out.insert(k.clone(), v.clone());
            }
        }
        return Value::Object(out);
    }
    state.clone()
}

fn mcp_scopes_changed(now: &Map<String, Value>, was: &Map<String, Value>) -> bool {
    now.iter().any(|(label, digest)| {
        digest.as_str() == Some(MCP_SCOPE_UNREADABLE)
            || !was.get(label).is_some_and(|w| py_eq(w, digest))
    })
}

/// Whether the live snapshot differs from what the applied card wrote (making Undo stale).
pub fn undo_snapshot_changed(kind: &str, current: &Value, after: &Value) -> bool {
    if kind == KIND_MEMORY_SEND {
        return false;
    }
    if kind != KIND_MCP_INSTALL && kind != KIND_MCP_ADD_CUSTOM {
        return canonical_json(&comparable_state(kind, current))
            != canonical_json(&comparable_state(kind, after));
    }
    if (!current.is_null() && !current.is_object()) || (!after.is_null() && !after.is_object()) {
        return false;
    }
    let empty = Map::new();
    let cur = current.as_object().unwrap_or(&empty);
    let then = after.as_object().unwrap_or(&empty);
    if kind == KIND_MCP_INSTALL {
        let now_s = cur
            .get("scopes")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        let was_s = then
            .get("scopes")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        return mcp_scopes_changed(now_s, was_s);
    }
    let now_all = cur
        .get("scopes")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let then_all = then
        .get("scopes")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    now_all.iter().any(|(n, now_v)| {
        let now_s = now_v.as_object().unwrap_or(&empty);
        let was_s = then_all.get(n).and_then(Value::as_object).unwrap_or(&empty);
        mcp_scopes_changed(now_s, was_s)
    })
}

fn import_after_is_written(
    p: &Map<String, Value>,
    after: &Map<String, Value>,
    evidence: &[Value],
) -> bool {
    let roles = import_step_roles(&Value::Object(p.clone()));
    let empty = Map::new();
    let crons = after
        .get("crons")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    for (index, role) in roles.iter().take(evidence.len()).enumerate() {
        let ev = evidence
            .get(index)
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        if role == IMPORT_STEP_CRON {
            let job_id = ev
                .get("id")
                .map(py_str)
                .unwrap_or_else(|| "None".to_owned());
            let Some(written) = ev.get("revision").and_then(Value::as_str) else {
                return false;
            };
            if crons.get(&job_id).and_then(Value::as_str) != Some(written) {
                return false;
            }
        } else if role == IMPORT_STEP_RULES {
            let text = p
                .get("rules")
                .filter(|v| py_truthy(v))
                .map(py_str)
                .unwrap_or_default();
            let trimmed = py_strip(&text);
            let mut hasher = Sha256::new();
            hasher.update(trimmed.as_bytes());
            let want = hex::encode(hasher.finalize());
            if after.get("rules").and_then(Value::as_str) != Some(want.as_str()) {
                return false;
            }
        } else if role == IMPORT_STEP_DASHBOARD {
            let page = after.get("dashboard").filter(|v| !v.is_null());
            let written = ev.get("instance_version").filter(|v| !v.is_null());
            let Some(w_val) = written else {
                if page.is_some() {
                    return false;
                }
                continue;
            };
            let Some(w_int) = as_strict_int(w_val) else {
                return false;
            };
            let Some(pm) = page.and_then(Value::as_object) else {
                return false;
            };
            if pm.get("instance_version").and_then(as_strict_int) != Some(w_int) {
                return false;
            }
        }
    }
    true
}

/// Whether the post-apply readback `after` reflects the write performed by this card.
pub fn after_shows_the_write(
    kind: &str,
    params: &Value,
    after: &Value,
    evidence: Option<&Value>,
) -> bool {
    let Some(p) = params.as_object() else {
        return false;
    };
    let Some(after_m) = after.as_object() else {
        return false;
    };
    let ev: Vec<Value> = match evidence {
        Some(Value::Array(arr)) => arr
            .iter()
            .map(|e| if e.is_object() { e.clone() } else { json!({}) })
            .collect(),
        _ => Vec::new(),
    };
    let same = |a: &Value, b: &Value| canonical_json(a) == canonical_json(b);

    if kind == KIND_SETTING_CHANGE {
        let val = after_m.get("value").unwrap_or(&Value::Null);
        if let Some(pv) = p.get("value") {
            return same(val, pv);
        }
        let items = val.as_array().map(Vec::as_slice).unwrap_or(&[]);
        let target = p.get("item").unwrap_or(&Value::Null);
        let present = items.iter().any(|x| py_eq(x, target));
        return if p.get("op").and_then(Value::as_str) == Some(LIST_OP_ADD) {
            present
        } else {
            !present
        };
    }
    if matches!(
        kind,
        KIND_SCHEDULE_UPDATE | KIND_CREWMATE_UPDATE | KIND_TEMPLATE_UPDATE
    ) {
        let Some(fields) = after_m.get("fields").and_then(Value::as_object) else {
            return false;
        };
        let empty = Map::new();
        let p_fields = p.get("fields").and_then(Value::as_object).unwrap_or(&empty);
        return p_fields
            .iter()
            .all(|(k, v)| same(fields.get(k).unwrap_or(&Value::Null), v));
    }
    if is_crewmate_creating_kind(kind) {
        let created = ev
            .first()
            .and_then(Value::as_object)
            .and_then(|m| m.get("member_id"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        let Some(created_id) = created else {
            return false;
        };
        if !(after_m.get("exists").is_some_and(py_truthy)
            && after_m.get("member_id").and_then(Value::as_str) == Some(created_id))
        {
            return false;
        }
        return kind != KIND_CREWMATE_IMPORT || import_after_is_written(p, after_m, &ev);
    }
    if kind == KIND_CREWMATE_CHECK_INS {
        let Some(sched) = after_m.get("schedules").and_then(Value::as_object) else {
            return false;
        };
        return p
            .iter()
            .filter(|(k, _)| k.as_str() != "member")
            .all(|(k, v)| py_eq(sched.get(k).unwrap_or(&Value::Null), v));
    }
    if kind == KIND_CREWMATE_GOAL {
        let gid = p.get("goal_id").filter(|v| py_truthy(v)).or_else(|| {
            ev.first()
                .and_then(Value::as_object)
                .and_then(|m| m.get("goal_id"))
        });
        let got = after_m
            .get("goals")
            .and_then(Value::as_array)
            .and_then(|arr| {
                arr.iter().find_map(|g| {
                    let gm = g.as_object()?;
                    if py_eq(
                        gm.get("id").unwrap_or(&Value::Null),
                        gid.unwrap_or(&Value::Null),
                    ) {
                        gm.get("text").and_then(Value::as_str)
                    } else {
                        None
                    }
                })
            });
        let Some(got_str) = got else {
            return false;
        };
        if ev.len() > 1 {
            let hb_on = after_m
                .get("heartbeat")
                .and_then(Value::as_object)
                .and_then(|m| m.get("on"))
                == Some(&Value::Bool(true));
            if !hb_on {
                return false;
            }
        }
        let want = p.get("long_term");
        let want_s = want.map(py_str).unwrap_or_default();
        return want.and_then(Value::as_str) == Some(got_str)
            || scrub_goal_text(got_str) == scrub_goal_text(&want_s);
    }
    if kind == KIND_CREWMATE_KEY_RESULTS {
        let got_items = after_m.get("key_results");
        let want_items = p.get("items");
        if let (Some(Value::Array(records)), Some(Value::Array(wants))) =
            (after_m.get(KR_RECORDS_KEY), want_items)
        {
            for (rec_item, want_item) in records.iter().zip(wants.iter()) {
                if let Some(wm) = want_item.as_object()
                    && let Some(wg) = wm.get("goal_ids")
                {
                    let rg = rec_item.as_object().and_then(|rm| rm.get("goal_ids"));
                    if !rg.is_some_and(|v| py_eq(v, wg)) {
                        return false;
                    }
                }
            }
        }
        if key_result_shape(got_items) == key_result_shape(want_items) {
            return true;
        }
        return got_items.is_some_and(Value::is_array)
            && scrub_kr_shape(got_items) == scrub_kr_shape(want_items);
    }
    if kind == KIND_CREWMATE_CAPABILITIES {
        let written = ev
            .get(1)
            .and_then(Value::as_object)
            .and_then(|m| m.get("revision"))
            .filter(|v| py_truthy(v));
        return written.is_some_and(|w| py_eq(after_m.get("revision").unwrap_or(&Value::Null), w));
    }
    if kind == KIND_TEMPLATE_MCP_SERVER {
        let written = ev
            .first()
            .and_then(Value::as_object)
            .and_then(|m| m.get("card_id"))
            .filter(|v| py_truthy(v));
        let Some(w) = written else {
            return false;
        };
        let masked = mask_settings_transport(p.get("entry").unwrap_or(&Value::Null));
        return after_m.get("present") == Some(&Value::Bool(true))
            && py_eq(after_m.get("card_id").unwrap_or(&Value::Null), w)
            && same(after_m.get("entry").unwrap_or(&Value::Null), &masked);
    }
    if kind == KIND_MCP_TOGGLE {
        let want = p.get("enabled").is_some_and(py_truthy);
        return after_m.get("enabled") == Some(&Value::Bool(want));
    }
    if kind == KIND_TRUST_APP {
        return after_m.get("trusted") == Some(&Value::Bool(true));
    }
    if kind == KIND_DENIED_COMMAND && p.get("action").and_then(Value::as_str) == Some("toggle") {
        let want = p.get("enabled").is_some_and(py_truthy);
        return after_m.get("enabled") == Some(&Value::Bool(want));
    }
    if kind == KIND_FOLDER_STEERING {
        return same(
            after_m.get("steering_dirs").unwrap_or(&Value::Null),
            p.get("steering_dirs").unwrap_or(&Value::Null),
        );
    }
    true
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn list_kinds_excludes_internal_kinds() {
        let kinds = list_kinds();
        assert_eq!(kinds.len(), 20);
        let ids: HashSet<&str> = kinds
            .iter()
            .filter_map(|k| k.get("id").and_then(Value::as_str))
            .collect();
        assert!(ids.contains(KIND_SETTING_CHANGE));
        assert!(ids.contains(KIND_WORKFLOW_SAVE));
        assert!(!ids.contains(KIND_CREWMATE_IMPORT));
        assert!(!ids.contains(KIND_HOOK_CREATE));
        assert!(!ids.contains(KIND_MCP_SERVER));
        assert!(!ids.contains(KIND_CREWMATE_MEMORY));
    }

    #[test]
    fn setting_change_validation_preview_risk_and_undo() {
        let params = json!({"path": "agent.approval_mode", "value": "auto"});
        let snap = json!({"store": "kirocrew", "key": "agent.approval_mode", "label": "Approval mode", "value": "interactive"});
        let preview = build_preview(KIND_SETTING_CHANGE, &params, &snap, &json!({})).unwrap();
        assert_eq!(preview["risk"], RISK_WIDEN);
        assert_eq!(preview["title"], "Change Approval mode");
        assert_eq!(preview["apply"][0]["method"], "PATCH");
        assert_eq!(preview["apply"][0]["path"], "/api/config/kirocrew");

        let (undo, reason) = build_undo(KIND_SETTING_CHANGE, &params, &snap, &json!([{}]), 1, None);
        assert!(reason.is_none());
        let plan = undo.unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0]["body"]["value"], "interactive");

        // Tightening risk
        assert_eq!(
            setting_risk("agent.sandbox", &json!("off"), &json!("strict")),
            RISK_TIGHTEN
        );
        // Code-exec setting
        assert_eq!(
            setting_risk("agent.acp_backend", &json!("kas"), &json!("codex")),
            RISK_CODE_EXEC
        );
        // Keyed env map refusal
        let env_p = json!({"path": "agent.strands_env", "value": {"A": "1"}});
        let env_s = json!({"store": "kirocrew", "key": "agent.strands_env", "value": {}});
        let err = build_preview(KIND_SETTING_CHANGE, &env_p, &env_s, &json!({})).unwrap_err();
        assert_eq!(err.code, "setting_not_editable");
    }

    #[test]
    fn list_setting_add_remove_and_undo() {
        let p =
            json!({"setting_id": "chat.selectable-models", "op": "add", "item": "claude-haiku"});
        let snap = json!({"store": "dashboard", "key": "model_picker_hidden_models", "label": "Selectable Models", "value": ["gpt-4"]});
        let preview = build_preview(KIND_SETTING_CHANGE, &p, &snap, &json!({})).unwrap();
        assert_eq!(
            preview["title"],
            "Hide “claude-haiku” from the model picker"
        );
        assert_eq!(
            preview["apply"][0]["body"]["model_picker_hidden_models_add"],
            json!(["claude-haiku"])
        );
        let (undo, reason) = build_undo(KIND_SETTING_CHANGE, &p, &snap, &json!([{}]), 1, None);
        assert!(reason.is_none());
        assert_eq!(
            undo.unwrap()[0]["body"]["model_picker_hidden_models_remove"],
            json!(["claude-haiku"])
        );
    }

    #[test]
    fn check_editable_enforces_kind_allowlist() {
        assert!(
            check_editable(
                KIND_SETTING_CHANGE,
                &json!({"path": "agent.model", "value": "a"}),
                &json!({"path": "agent.model", "value": "b"}),
            )
            .is_ok()
        );
        let err = check_editable(
            KIND_SETTING_CHANGE,
            &json!({"path": "agent.model", "value": "a"}),
            &json!({"path": "agent.other", "value": "b"}),
        )
        .unwrap_err();
        assert_eq!(err.code, "field_not_editable");
    }

    #[test]
    fn agent_path_and_base64url_roundtrip() {
        assert_eq!(agent_path("OpsBot", "/goals"), "/api/agents/OpsBot/goals");
        let encoded = encode_agent_name("Nova Sky");
        assert_eq!(decode_agent_name(&encoded).as_deref(), Some("Nova Sky"));
        assert_eq!(
            agent_path("Nova Sky", "/capabilities"),
            format!("/api/agents/b64/{}/capabilities", encoded)
        );
        assert_eq!(decode_agent_name("bad=pad"), None);
        assert_eq!(decode_agent_name(""), None);
    }

    #[test]
    fn workflow_source_rejects_trojan_and_non_nfc_and_non_ascii_code() {
        let ok = validate_params(
            KIND_WORKFLOW_SAVE,
            &json!({"name": "Check", "source": "def run(ctx):\n    # café comment\n    return 1\n"}),
        );
        assert!(ok.is_ok());

        // Bidi override
        let bidi = validate_params(
            KIND_WORKFLOW_SAVE,
            &json!({"name": "Bad", "source": "def run(ctx):\n    # hi\u{202e}\n    return 1\n"}),
        )
        .unwrap_err();
        assert_eq!(bidi.code, "invalid_param");

        // Decomposed NFC
        let nfd = validate_params(
            KIND_WORKFLOW_SAVE,
            &json!({"name": "Bad", "source": "def run(ctx):\n    # cafe\u{0301}\n    return 1\n"}),
        )
        .unwrap_err();
        assert_eq!(nfd.code, "invalid_param");

        // Non-ASCII outside comment
        let non_ascii = validate_params(
            KIND_WORKFLOW_SAVE,
            &json!({"name": "Bad", "source": "def run(ctx):\n    return 'café'\n"}),
        )
        .unwrap_err();
        assert_eq!(non_ascii.code, "invalid_param");
    }

    #[test]
    fn mcp_server_chat_folder_detection_and_sharing() {
        assert!(detects_chat_folder(
            "fs",
            Some(&json!({"command": "npx", "args": ["-y", "srv", "."]}))
        ));
        assert!(!detects_chat_folder(
            "tz",
            Some(&json!({"command": "npx", "args": ["-y", "srv", "--tz=America/Chicago"]}))
        ));
        assert!(!detects_chat_folder(
            "glob",
            Some(&json!({"command": "npx", "args": ["-y", "srv", "--filter", "foo/*"]}))
        ));
        assert!(!detects_chat_folder(
            "sh-exec",
            Some(&json!({"command": "sh", "args": ["-c", "exec /usr/local/bin/mcp --port=8080"]}))
        ));
        assert!(!detects_chat_folder(
            "remote",
            Some(&json!({"url": "https://api.example.com/mcp"}))
        ));
        let snap_ok = serde_json::from_value::<Map<String, Value>>(
            json!({"share_exclusive": true, "cwd_use": null}),
        )
        .unwrap();
        let entry = json!({"command": "npx", "args": ["-y", "srv"]});
        assert!(safe_to_share(
            "srv",
            Some(&json!(false)),
            Some(&entry),
            &snap_ok
        ));
        assert_eq!(
            share_refusal("srv", Some(&json!(true)), Some(&entry), &snap_ok),
            Some(REFUSED_USES_FOLDER)
        );
    }

    #[test]
    fn hook_create_and_reason_validation() {
        assert!(hook_reason_line(&json!("I ran git fetch twice today.")).is_ok());
        assert!(hook_reason_line(&json!("Missing period")).is_err());
        assert!(hook_reason_line(&json!("One. Two.")).is_err());

        let p = json!({
            "name": "Deploy guard",
            "matcher": "execute_bash",
            "command": "echo check",
            "does": "Stops git push to main."
        });
        let preview = build_preview(
            KIND_HOOK_CREATE,
            &p,
            &json!({"bot_name": "OpsBot"}),
            &json!({}),
        )
        .unwrap();
        assert_eq!(preview["risk"], RISK_CODE_EXEC);
        assert_eq!(preview["undo_unavailable_reason"], UNDO_NO_IDENTITY_CHECK);
    }

    #[test]
    fn stale_revision_and_after_shows_the_write_checks() {
        let p = json!({"path": "agent.model", "value": "claude-sonnet"});
        assert!(after_shows_the_write(
            KIND_SETTING_CHANGE,
            &p,
            &json!({"value": "claude-sonnet"}),
            None
        ));
        assert!(!after_shows_the_write(
            KIND_SETTING_CHANGE,
            &p,
            &json!({"value": "auto"}),
            None
        ));
        assert!(!undo_snapshot_changed(
            KIND_MEMORY_SEND,
            &json!({"a": 1}),
            &json!({"a": 2})
        ));
        assert!(undo_snapshot_changed(
            KIND_MCP_INSTALL,
            &json!({"scopes": {"global": "h2"}}),
            &json!({"scopes": {"global": "h1"}})
        ));
        assert_eq!(
            memory_send_action_id("a1b2c3d4e5f6g7h8", Some(&[0, 2])).len(),
            45
        );
    }

    #[test]
    fn secret_save_overwrite_refuses_undo_and_new_builds_conditional_delete() {
        let p = json!({"name": "STRIPE_KEY"});
        let (u1, r1) = build_undo(
            KIND_SECRET_SAVE,
            &p,
            &json!({"exists": true}),
            &json!([{"name": "STRIPE_KEY", "revision": "rev-1"}]),
            1,
            None,
        );
        assert!(u1.is_none());
        assert_eq!(r1.as_deref(), Some("overwrites_existing"));
        assert_eq!(undo_label(KIND_SECRET_SAVE), "delete_secret");

        let (u2, r2) = build_undo(
            KIND_SECRET_SAVE,
            &p,
            &json!({"exists": false}),
            &json!([{"name": "STRIPE_KEY", "revision": "rev-1"}]),
            1,
            None,
        );
        assert!(r2.is_none());
        assert_eq!(
            u2.unwrap()[0]["path"],
            "/api/secrets/STRIPE_KEY?if_revision=rev-1"
        );
    }
}
