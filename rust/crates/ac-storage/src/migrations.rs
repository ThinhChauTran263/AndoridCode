use rusqlite::Connection;

pub const SCHEMA_VERSION: i32 = 1;

const MIGRATION_V1: &str = r#"
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS schema_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS workspaces (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
    root_path TEXT NOT NULL UNIQUE,
    backend_kind TEXT NOT NULL CHECK (backend_kind IN ('local_pack','external_termux','avf_linux','remote_ssh')),
    created_at_ms INTEGER NOT NULL,
    last_opened_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_workspaces_last_opened ON workspaces(last_opened_at_ms DESC);

CREATE TABLE IF NOT EXISTS provider_profiles (
    id TEXT PRIMARY KEY,
    preset_id TEXT NOT NULL,
    display_name TEXT NOT NULL CHECK (length(display_name) BETWEEN 1 AND 80),
    provider_kind TEXT NOT NULL CHECK (provider_kind IN ('zcode','openai','anthropic','gemini','custom_openai','graphrag')),
    api_format TEXT NOT NULL CHECK (api_format IN ('anthropic_messages','openai_chat','openai_responses','gemini_generate')),
    base_url TEXT NOT NULL,
    auth_mode TEXT NOT NULL CHECK (auth_mode IN ('api_key','oauth_pkce','custom_header')),
    credential_ref TEXT NOT NULL,
    default_model TEXT NOT NULL CHECK (length(default_model) BETWEEN 1 AND 128),
    models_json TEXT NOT NULL DEFAULT '[]',
    extra_headers_json TEXT NOT NULL DEFAULT '{}',
    extra_config_json TEXT NOT NULL DEFAULT '{}',
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    is_default INTEGER NOT NULL DEFAULT 0 CHECK (is_default IN (0,1)),
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS agent_sessions (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    provider_profile_id TEXT NOT NULL REFERENCES provider_profiles(id),
    model_id TEXT NOT NULL,
    title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
    state TEXT NOT NULL CHECK (state IN ('idle','streaming','waiting_approval','executing_tool','interrupted','cancelled','error')),
    last_seq_id INTEGER NOT NULL DEFAULT 0,
    input_tokens_total INTEGER NOT NULL DEFAULT 0,
    output_tokens_total INTEGER NOT NULL DEFAULT 0,
    cached_tokens_total INTEGER NOT NULL DEFAULT 0,
    saved_tokens_total INTEGER NOT NULL DEFAULT 0,
    context_window_limit INTEGER NOT NULL DEFAULT 200000,
    session_auto_approve_shell INTEGER NOT NULL DEFAULT 0 CHECK (session_auto_approve_shell IN (0,1)),
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sessions_workspace ON agent_sessions(workspace_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS session_events (
    seq_id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE,
    turn_id TEXT NOT NULL,
    event_kind TEXT NOT NULL,
    payload_proto BLOB NOT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_session_events_replay ON session_events(session_id, seq_id);

CREATE TABLE IF NOT EXISTS approval_requests (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE,
    turn_id TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    summary TEXT NOT NULL,
    cwd TEXT NOT NULL,
    risk_level TEXT NOT NULL CHECK (risk_level IN ('low','medium','high')),
    decision TEXT NOT NULL CHECK (decision IN ('pending','allow_once','allow_session','deny','expired')),
    created_at_ms INTEGER NOT NULL,
    resolved_at_ms INTEGER NULL
);
CREATE INDEX IF NOT EXISTS idx_approvals_session ON approval_requests(session_id, decision);

CREATE TABLE IF NOT EXISTS turn_checkpoints (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE,
    turn_id TEXT NOT NULL UNIQUE,
    tree_oid TEXT NOT NULL,
    files_changed_count INTEGER NOT NULL DEFAULT 0,
    lines_added INTEGER NOT NULL DEFAULT 0,
    lines_removed INTEGER NOT NULL DEFAULT 0,
    diff_summary_json TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('active','rolled_back','pruned')),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_checkpoints_session ON turn_checkpoints(session_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS runtime_packs (
    pack_name TEXT PRIMARY KEY CHECK (pack_name IN ('base','node','python','lsp-web','lsp-py','go','rust','jdk17-gradle')),
    version TEXT NOT NULL,
    abi TEXT NOT NULL CHECK (abi IN ('arm64-v8a','x86_64')),
    sha256 TEXT NOT NULL CHECK (length(sha256) = 64),
    signature_verified INTEGER NOT NULL CHECK (signature_verified IN (0,1)),
    install_state TEXT NOT NULL CHECK (install_state IN ('not_installed','downloading','verifying','staging','installed','failed')),
    installed_bytes INTEGER NOT NULL DEFAULT 0,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS terminal_tabs (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    cwd TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('running','exited','killed_sigkill')),
    detected_ports_json TEXT NOT NULL DEFAULT '[]',
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS memory_entries (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    category TEXT NOT NULL CHECK (category IN ('lesson','fact','preference','pitfall')),
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_memory_workspace ON memory_entries(workspace_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS mcp_servers (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    name TEXT NOT NULL,
    transport TEXT NOT NULL CHECK (transport IN ('stdio','streamable_http')),
    command_or_url TEXT NOT NULL,
    args_json TEXT NOT NULL DEFAULT '[]',
    env_json TEXT NOT NULL DEFAULT '{}',
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    updated_at_ms INTEGER NOT NULL
);
"#;

pub fn apply_migrations(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(MIGRATION_V1)?;
    conn.execute(
        "INSERT OR REPLACE INTO schema_meta (key, value) VALUES ('schema_version', ?1)",
        [SCHEMA_VERSION.to_string()],
    )?;
    Ok(())
}
