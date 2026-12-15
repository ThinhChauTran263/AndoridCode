use rusqlite::Connection;

pub const SCHEMA_VERSION: i32 = 3;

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

const MIGRATION_V2_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS session_todos (
    session_id TEXT NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE,
    todo_id TEXT NOT NULL,
    content TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending','in_progress','completed','cancelled')),
    priority TEXT NOT NULL DEFAULT 'medium' CHECK (priority IN ('low','medium','high')),
    position INTEGER NOT NULL DEFAULT 0,
    updated_at_ms INTEGER NOT NULL,
    PRIMARY KEY (session_id, todo_id)
);
CREATE INDEX IF NOT EXISTS idx_session_todos_session ON session_todos(session_id, position ASC);

CREATE TABLE IF NOT EXISTS saved_permission_rules (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    permission TEXT NOT NULL,
    pattern TEXT NOT NULL,
    effect TEXT NOT NULL CHECK (effect IN ('allow','ask','deny')),
    source TEXT NOT NULL DEFAULT 'user',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_saved_perm_workspace ON saved_permission_rules(workspace_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS economizer_ledger (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'session',
    model_id TEXT NOT NULL,
    effective_tokens REAL NOT NULL DEFAULT 0.0,
    raw_input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    saved_tokens INTEGER NOT NULL DEFAULT 0,
    requests INTEGER NOT NULL DEFAULT 0,
    turns INTEGER NOT NULL DEFAULT 0,
    nudges INTEGER NOT NULL DEFAULT 0,
    injected_chars INTEGER NOT NULL DEFAULT 0,
    priced_by TEXT NOT NULL DEFAULT 'model',
    imported INTEGER NOT NULL DEFAULT 0 CHECK (imported IN (0,1)),
    payload_json TEXT NOT NULL DEFAULT '{}',
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_econ_ledger_workspace ON economizer_ledger(workspace_id, created_at_ms DESC);
CREATE INDEX IF NOT EXISTS idx_econ_ledger_session ON economizer_ledger(session_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS usage_events (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    provider_profile_id TEXT NOT NULL DEFAULT '',
    model_id TEXT NOT NULL,
    fresh_input_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    cache_write_1h_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    effective_tokens REAL NOT NULL DEFAULT 0.0,
    saved_tokens INTEGER NOT NULL DEFAULT 0,
    estimated_cost_usd REAL NOT NULL DEFAULT 0.0,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_usage_events_time ON usage_events(workspace_id, created_at_ms DESC);
CREATE INDEX IF NOT EXISTS idx_usage_events_session ON usage_events(session_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS task_groups (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    goal TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','paused','completed','cancelled')),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_task_groups_workspace ON task_groups(workspace_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS task_group_members (
    group_id TEXT NOT NULL REFERENCES task_groups(id) ON DELETE CASCADE,
    session_id TEXT NOT NULL REFERENCES agent_sessions(id) ON DELETE CASCADE,
    role TEXT NOT NULL DEFAULT 'worker',
    status TEXT NOT NULL DEFAULT 'idle',
    added_at_ms INTEGER NOT NULL,
    PRIMARY KEY (group_id, session_id)
);
CREATE INDEX IF NOT EXISTS idx_task_group_members_session ON task_group_members(session_id);

CREATE TABLE IF NOT EXISTS worktrees (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    session_id TEXT NULL REFERENCES agent_sessions(id) ON DELETE SET NULL,
    branch_name TEXT NOT NULL,
    worktree_path TEXT NOT NULL UNIQUE,
    base_ref TEXT NOT NULL DEFAULT 'HEAD',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','merged','removed','dirty')),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_worktrees_workspace ON worktrees(workspace_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS automations (
    id TEXT PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    cron_expr TEXT NOT NULL,
    prompt TEXT NOT NULL,
    provider_profile_id TEXT NOT NULL DEFAULT '',
    model_id TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    last_run_at_ms INTEGER NULL,
    next_run_at_ms INTEGER NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_automations_workspace ON automations(workspace_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS automation_runs (
    id TEXT PRIMARY KEY,
    automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
    session_id TEXT NULL,
    status TEXT NOT NULL CHECK (status IN ('running','succeeded','failed','cancelled')),
    summary TEXT NOT NULL DEFAULT '',
    error_message TEXT NULL,
    started_at_ms INTEGER NOT NULL,
    finished_at_ms INTEGER NULL
);
CREATE INDEX IF NOT EXISTS idx_automation_runs_auto ON automation_runs(automation_id, started_at_ms DESC);

CREATE VIRTUAL TABLE IF NOT EXISTS session_events_fts USING fts5(
    session_id UNINDEXED,
    turn_id UNINDEXED,
    event_kind UNINDEXED,
    content,
    tokenize = 'unicode61'
);
"#;

const MIGRATION_V3_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS connector_configs (
    connector_id TEXT PRIMARY KEY,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0,1)),
    auth_status TEXT NOT NULL DEFAULT 'disconnected' CHECK (auth_status IN ('disconnected','connected','needs_auth','error')),
    account_label TEXT NOT NULL DEFAULT '',
    endpoint_url TEXT NOT NULL DEFAULT '',
    client_id TEXT NOT NULL DEFAULT '',
    policy_json TEXT NOT NULL DEFAULT '{}',
    scopes_json TEXT NOT NULL DEFAULT '[]',
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS tool_audit_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts_ms INTEGER NOT NULL,
    session_id TEXT NOT NULL DEFAULT '',
    connector_id TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    risk TEXT NOT NULL CHECK (risk IN ('read','write','external','money')),
    tainted INTEGER NOT NULL DEFAULT 0 CHECK (tainted IN (0,1)),
    args_redacted TEXT NOT NULL DEFAULT '{}',
    args_sha256 TEXT NOT NULL,
    decision TEXT NOT NULL CHECK (decision IN ('auto','user_allowed','user_denied','policy_denied','needs_permission')),
    result TEXT NOT NULL CHECK (result IN ('ok','error','needs_permission','denied')),
    duration_ms INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_tool_audit_ts ON tool_audit_log(ts_ms DESC);
CREATE INDEX IF NOT EXISTS idx_tool_audit_connector ON tool_audit_log(connector_id, ts_ms DESC);
"#;

fn table_has_column(
    conn: &Connection,
    table_name: &str,
    column_name: &str,
) -> Result<bool, rusqlite::Error> {
    let pragma = format!("PRAGMA table_info({table_name})");
    let mut stmt = conn.prepare(&pragma)?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name.eq_ignore_ascii_case(column_name) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn ensure_column(
    conn: &Connection,
    table_name: &str,
    column_name: &str,
    column_def: &str,
) -> Result<(), rusqlite::Error> {
    if !table_has_column(conn, table_name, column_name)? {
        let sql = format!("ALTER TABLE {table_name} ADD COLUMN {column_name} {column_def}");
        conn.execute(&sql, [])?;
    }
    Ok(())
}

pub fn apply_migrations(conn: &Connection) -> Result<(), rusqlite::Error> {
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(MIGRATION_V1)?;

    // Idempotent V2 column additions on agent_sessions
    ensure_column(conn, "agent_sessions", "pinned", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "agent_sessions", "archived_at_ms", "INTEGER")?;
    ensure_column(conn, "agent_sessions", "parent_session_id", "TEXT")?;
    ensure_column(conn, "agent_sessions", "fork_turn_id", "TEXT")?;
    ensure_column(
        conn,
        "agent_sessions",
        "memory_mode",
        "TEXT NOT NULL DEFAULT 'persistent'",
    )?;

    // Idempotent V2 tables + FTS5 index
    conn.execute_batch(MIGRATION_V2_TABLES)?;

    // Idempotent V3 tables: App Connectors config + Tool Audit Log
    conn.execute_batch(MIGRATION_V3_TABLES)?;

    conn.execute(
        "INSERT OR REPLACE INTO schema_meta (key, value) VALUES ('schema_version', ?1)",
        [SCHEMA_VERSION.to_string()],
    )?;
    Ok(())
}
