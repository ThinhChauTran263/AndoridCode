use rusqlite::Connection;

pub const SCHEMA_VERSION: i32 = 7;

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

const MIGRATION_V4_BOTS_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS bots (
    id TEXT PRIMARY KEY,
    bot_key TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    avatar_shape TEXT NOT NULL DEFAULT 'circle',
    avatar_color TEXT NOT NULL DEFAULT '#8B5CF6',
    avatar_pose TEXT NOT NULL DEFAULT 'pose-1',
    soul_markdown TEXT NOT NULL DEFAULT '',
    use_soul_reply_style INTEGER NOT NULL DEFAULT 0 CHECK (use_soul_reply_style IN (0,1)),
    permanent_rules TEXT NOT NULL DEFAULT '',
    system_instructions TEXT NOT NULL DEFAULT '',
    briefing_markdown TEXT NOT NULL DEFAULT '',
    model_override TEXT NOT NULL DEFAULT '',
    connector_ids_json TEXT NOT NULL DEFAULT '[]',
    plugin_ids_json TEXT NOT NULL DEFAULT '[]',
    heartbeat_enabled INTEGER NOT NULL DEFAULT 0 CHECK (heartbeat_enabled IN (0,1)),
    heartbeat_interval_mins INTEGER NOT NULL DEFAULT 60,
    active_from_hour INTEGER NOT NULL DEFAULT 0,
    active_to_hour INTEGER NOT NULL DEFAULT 24,
    daily_checkin_enabled INTEGER NOT NULL DEFAULT 0 CHECK (daily_checkin_enabled IN (0,1)),
    weekly_report_enabled INTEGER NOT NULL DEFAULT 0 CHECK (weekly_report_enabled IN (0,1)),
    monthly_review_enabled INTEGER NOT NULL DEFAULT 0 CHECK (monthly_review_enabled IN (0,1)),
    worker_cap INTEGER NOT NULL DEFAULT 0,
    paused_at_ms INTEGER NULL,
    primary_session_id TEXT NULL,
    template_source TEXT NOT NULL DEFAULT '',
    last_message_preview TEXT NOT NULL DEFAULT '',
    last_message_at_ms INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bots_last_msg ON bots(last_message_at_ms DESC, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_messages (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK (role IN ('user','assistant','system','schedule')),
    content TEXT NOT NULL,
    model_used TEXT NOT NULL DEFAULT '',
    tool_chips_json TEXT NOT NULL DEFAULT '[]',
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_messages_bot_ts ON bot_messages(bot_id, created_at_ms ASC);

CREATE TABLE IF NOT EXISTS bot_memories (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    kind TEXT NOT NULL DEFAULT 'fact' CHECK (kind IN ('fact','episode','directive')),
    mem_key TEXT NOT NULL DEFAULT '',
    topic TEXT NOT NULL DEFAULT 'General',
    content TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0,1)),
    strength REAL NOT NULL DEFAULT 1.0,
    source_bot_id TEXT NULL,
    send_job_id TEXT NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_memories_bot ON bot_memories(bot_id, pinned DESC, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_goals (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    metric_label TEXT NOT NULL DEFAULT '',
    current_value TEXT NOT NULL DEFAULT '',
    target_value TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active','completed','paused')),
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_goals_bot ON bot_goals(bot_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_schedules (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    cron_expr TEXT NOT NULL,
    prompt TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    continue_on_failure INTEGER NOT NULL DEFAULT 1 CHECK (continue_on_failure IN (0,1)),
    last_status TEXT NOT NULL DEFAULT 'idle',
    last_result TEXT NOT NULL DEFAULT '',
    last_run_at_ms INTEGER NULL,
    next_run_at_ms INTEGER NULL,
    run_count INTEGER NOT NULL DEFAULT 0,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_schedules_bot ON bot_schedules(bot_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_library_items (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('file','report','note','artifact')),
    title TEXT NOT NULL,
    path_or_ref TEXT NOT NULL DEFAULT '',
    mime_type TEXT NOT NULL DEFAULT 'text/markdown',
    summary TEXT NOT NULL DEFAULT '',
    content TEXT NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_library_bot ON bot_library_items(bot_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_usage_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('chat','schedule','heartbeat','wake')),
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    ts_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_usage_bot ON bot_usage_events(bot_id, ts_ms DESC);

CREATE TABLE IF NOT EXISTS installed_marketplace_plugins (
    plugin_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '',
    sha TEXT NOT NULL DEFAULT '',
    source_url TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    skills_json TEXT NOT NULL DEFAULT '[]',
    mcp_servers_json TEXT NOT NULL DEFAULT '[]',
    connector_id TEXT NOT NULL DEFAULT '',
    installed_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS bot_kv_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
"#;

const MIGRATION_V5_BOTS_EXT_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS bot_change_cards (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL,
    risk TEXT NOT NULL DEFAULT 'normal',
    title TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '',
    payload_json TEXT NOT NULL DEFAULT '{}',
    undo_snapshot_json TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','dismissed','undone')),
    created_at_ms INTEGER NOT NULL,
    resolved_at_ms INTEGER NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_change_cards_bot ON bot_change_cards(bot_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_held_offers (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL DEFAULT '',
    connector_id TEXT NOT NULL DEFAULT '',
    tool_name TEXT NOT NULL,
    args_json TEXT NOT NULL DEFAULT '{}',
    risk TEXT NOT NULL DEFAULT 'write',
    reason TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','rejected','executed')),
    result_summary TEXT NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL,
    resolved_at_ms INTEGER NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_held_offers_bot ON bot_held_offers(bot_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_teams (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    color TEXT NOT NULL DEFAULT '#8B5CF6',
    emoji TEXT NOT NULL DEFAULT '⚡',
    member_bot_ids_json TEXT NOT NULL DEFAULT '[]',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS bot_dashboards (
    bot_id TEXT PRIMARY KEY REFERENCES bots(id) ON DELETE CASCADE,
    title TEXT NOT NULL DEFAULT 'Dashboard',
    html_content TEXT NOT NULL DEFAULT '',
    template_id TEXT NOT NULL DEFAULT 'live_kpi',
    stale_reason TEXT NOT NULL DEFAULT '',
    updated_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS bot_worker_sessions (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'chat' CHECK (kind IN ('chat','schedule','worker','webhook','autonudge','channel')),
    status TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running','completed','failed','cancelled')),
    prompt TEXT NOT NULL DEFAULT '',
    summary TEXT NOT NULL DEFAULT '',
    tokens_used INTEGER NOT NULL DEFAULT 0,
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_worker_sessions_bot ON bot_worker_sessions(bot_id, started_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_hooks (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    event TEXT NOT NULL CHECK (event IN ('on_user_message','on_bot_reply','on_tool_call','on_schedule_run','on_goal_change')),
    action_kind TEXT NOT NULL CHECK (action_kind IN ('inject_context','notify_user','shell_vetted','webhook')),
    action_config_json TEXT NOT NULL DEFAULT '{}',
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    run_count INTEGER NOT NULL DEFAULT 0,
    last_status TEXT NOT NULL DEFAULT 'idle',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_hooks_bot ON bot_hooks(bot_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_linked_channels (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    connector_id TEXT NOT NULL,
    channel_label TEXT NOT NULL DEFAULT '',
    routing_mode TEXT NOT NULL DEFAULT 'all_mentions' CHECK (routing_mode IN ('all_mentions','keyword_filter','auto_reply','summarize_only')),
    filter_pattern TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    last_message_at_ms INTEGER NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_linked_channels_bot ON bot_linked_channels(bot_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_autonudge_logs (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    decision TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    prompt_sent TEXT NOT NULL DEFAULT '',
    ts_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_autonudge_bot ON bot_autonudge_logs(bot_id, ts_ms DESC);

CREATE TABLE IF NOT EXISTS bot_cron_lessons (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    schedule_id TEXT NOT NULL DEFAULT '',
    lesson_text TEXT NOT NULL,
    outcome TEXT NOT NULL DEFAULT 'info',
    auto_pinned INTEGER NOT NULL DEFAULT 0 CHECK (auto_pinned IN (0,1)),
    superseded_by TEXT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_cron_lessons_bot ON bot_cron_lessons(bot_id, created_at_ms DESC);
"#;

const MIGRATION_V6_BOTS_SURPASS_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS user_shared_memories (
    id TEXT PRIMARY KEY,
    category TEXT NOT NULL DEFAULT 'Profile',
    mem_key TEXT NOT NULL DEFAULT '',
    content TEXT NOT NULL,
    locked INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0,1)),
    origin TEXT NOT NULL DEFAULT 'user_explicit',
    source_import TEXT NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_user_shared_mem_updated ON user_shared_memories(locked DESC, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS forgotten_memory_hashes (
    mem_key TEXT PRIMARY KEY,
    forgotten_at_ms INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS bot_message_feedback (
    message_id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    rating TEXT NOT NULL CHECK (rating IN ('up','down')),
    correction_note TEXT NOT NULL DEFAULT '',
    learned_memory_id TEXT NULL,
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_msg_feedback_bot ON bot_message_feedback(bot_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_group_threads (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    member_bot_ids_json TEXT NOT NULL DEFAULT '[]',
    coordinator_bot_id TEXT NULL,
    allow_bot_to_bot INTEGER NOT NULL DEFAULT 1 CHECK (allow_bot_to_bot IN (0,1)),
    max_bot_hops INTEGER NOT NULL DEFAULT 20,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_group_threads_updated ON bot_group_threads(updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_group_messages (
    id TEXT PRIMARY KEY,
    group_id TEXT NOT NULL REFERENCES bot_group_threads(id) ON DELETE CASCADE,
    sender_kind TEXT NOT NULL CHECK (sender_kind IN ('user','bot','system')),
    sender_id TEXT NOT NULL DEFAULT '',
    sender_name TEXT NOT NULL DEFAULT '',
    content TEXT NOT NULL,
    reply_to_id TEXT NULL,
    mentions_json TEXT NOT NULL DEFAULT '[]',
    trusted INTEGER NOT NULL DEFAULT 1 CHECK (trusted IN (0,1)),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_group_messages_group ON bot_group_messages(group_id, created_at_ms ASC);

CREATE TABLE IF NOT EXISTS bot_peer_messages (
    id TEXT PRIMARY KEY,
    from_bot_id TEXT NOT NULL,
    to_bot_id TEXT NOT NULL,
    body TEXT NOT NULL,
    wake_target INTEGER NOT NULL DEFAULT 0 CHECK (wake_target IN (0,1)),
    hop_count INTEGER NOT NULL DEFAULT 1,
    status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued','delivered','replied','blocked')),
    reply_body TEXT NOT NULL DEFAULT '',
    created_at_ms INTEGER NOT NULL,
    delivered_at_ms INTEGER NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_peer_messages_to ON bot_peer_messages(to_bot_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_custom_rules (
    id TEXT PRIMARY KEY,
    bot_id TEXT NULL REFERENCES bots(id) ON DELETE CASCADE,
    effect TEXT NOT NULL CHECK (effect IN ('ask_first','allow_auto','deny')),
    natural_rule TEXT NOT NULL,
    tool_pattern TEXT NOT NULL DEFAULT '',
    domain_pattern TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),
    created_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_custom_rules_bot ON bot_custom_rules(bot_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_outbound_drafts (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    message_id TEXT NOT NULL DEFAULT '',
    channel TEXT NOT NULL DEFAULT 'email',
    connector_id TEXT NOT NULL DEFAULT '',
    tool_name TEXT NOT NULL DEFAULT '',
    recipient TEXT NOT NULL DEFAULT '',
    subject TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL DEFAULT '',
    extra_json TEXT NOT NULL DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','sent','discarded')),
    created_at_ms INTEGER NOT NULL,
    sent_at_ms INTEGER NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_outbound_drafts_bot ON bot_outbound_drafts(bot_id, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_vault_items (
    id TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'api_key' CHECK (kind IN ('api_key','login','card','contact','env_secret','oauth_hint','note')),
    hint TEXT NOT NULL DEFAULT '',
    allowed_origin TEXT NOT NULL DEFAULT '',
    placement_type TEXT NOT NULL DEFAULT 'bearer',
    placement_header TEXT NOT NULL DEFAULT '',
    keystore_ref TEXT NOT NULL DEFAULT '',
    bot_scope_id TEXT NULL,
    needs_biometric INTEGER NOT NULL DEFAULT 0 CHECK (needs_biometric IN (0,1)),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_vault_items_scope ON bot_vault_items(bot_scope_id, updated_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_page_comments (
    id TEXT PRIMARY KEY,
    bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    page_id TEXT NOT NULL DEFAULT 'dashboard',
    element_selector TEXT NOT NULL DEFAULT '',
    element_text TEXT NOT NULL DEFAULT '',
    comment_text TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','resolved')),
    created_at_ms INTEGER NOT NULL,
    resolved_at_ms INTEGER NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_page_comments_bot ON bot_page_comments(bot_id, status, created_at_ms DESC);

CREATE TABLE IF NOT EXISTS bot_skills (
    id TEXT PRIMARY KEY,
    bot_id TEXT NULL REFERENCES bots(id) ON DELETE CASCADE,
    slug TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    markdown TEXT NOT NULL DEFAULT '',
    shared INTEGER NOT NULL DEFAULT 1 CHECK (shared IN (0,1)),
    source TEXT NOT NULL DEFAULT 'manual' CHECK (source IN ('manual','taught','plugin')),
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_bot_skills_scope ON bot_skills(bot_id, shared, updated_at_ms DESC);

CREATE VIRTUAL TABLE IF NOT EXISTS bot_messages_fts USING fts5(
    msg_id UNINDEXED,
    bot_id UNINDEXED,
    content,
    tokenize = 'unicode61'
);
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

    // Idempotent V4 tables: KiroCrew 0.16.0 Bots ecosystem + Grok Marketplace plugins
    conn.execute_batch(MIGRATION_V4_BOTS_TABLES)?;

    // Idempotent V5 columns on V4 Bots tables
    ensure_column(conn, "bots", "avatar_image_url", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "bots", "is_starred", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "bots", "starters_json", "TEXT NOT NULL DEFAULT '[]'")?;
    ensure_column(conn, "bots", "thread_epoch", "INTEGER NOT NULL DEFAULT 1")?;
    ensure_column(conn, "bots", "last_read_at_ms", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "bots", "held_limits_json", "TEXT NOT NULL DEFAULT '{}'")?;
    ensure_column(conn, "bots", "autonudge_json", "TEXT NOT NULL DEFAULT '{}'")?;
    ensure_column(conn, "bots", "webhook_token", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "bots", "webhook_enabled", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "bot_messages", "thread_epoch", "INTEGER NOT NULL DEFAULT 1")?;
    ensure_column(conn, "bot_messages", "reasoning_text", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "bot_messages", "tool_calls_json", "TEXT NOT NULL DEFAULT '[]'")?;
    ensure_column(conn, "bot_memories", "origin", "TEXT NOT NULL DEFAULT 'user_explicit'")?;
    ensure_column(conn, "bot_memories", "last_accessed_ms", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "bot_schedules", "auto_pause_after_failures", "INTEGER NOT NULL DEFAULT 3")?;
    ensure_column(conn, "bot_schedules", "consecutive_failures", "INTEGER NOT NULL DEFAULT 0")?;

    // Idempotent V5 tables: Wave C-2 full KiroCrew 0.16.0 Bots parity (13 items)
    conn.execute_batch(MIGRATION_V5_BOTS_EXT_TABLES)?;

    // Idempotent V6 columns: Wave C-3 Surpass-GrokBot Ecosystem
    ensure_column(conn, "bots", "is_primary", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "bots", "allow_peer_messaging", "INTEGER NOT NULL DEFAULT 1")?;
    ensure_column(conn, "bots", "approval_mode", "TEXT NOT NULL DEFAULT 'auto_review'")?;
    ensure_column(conn, "bots", "run_everything_until_ms", "INTEGER NULL")?;
    ensure_column(conn, "bots", "drafts_enabled", "INTEGER NOT NULL DEFAULT 1")?;
    ensure_column(conn, "bots", "budget_daily_usd", "REAL NOT NULL DEFAULT 0.0")?;
    ensure_column(conn, "bots", "bubble_theme_color", "INTEGER NOT NULL DEFAULT 1")?;
    ensure_column(conn, "bots", "voice_locale", "TEXT NOT NULL DEFAULT 'vi-VN'")?;
    ensure_column(conn, "bots", "voice_rate", "REAL NOT NULL DEFAULT 1.0")?;
    ensure_column(conn, "bots", "hidden", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "bots", "section_name", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "bots", "read_shared_memory", "INTEGER NOT NULL DEFAULT 1")?;
    ensure_column(conn, "bots", "workspace_path", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "bots", "workspace_name", "TEXT NOT NULL DEFAULT ''")?;

    ensure_column(conn, "bot_messages", "parent_msg_id", "TEXT NULL")?;
    ensure_column(conn, "bot_messages", "quote_text", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(conn, "bot_messages", "reactions_json", "TEXT NOT NULL DEFAULT '[]'")?;
    ensure_column(conn, "bot_messages", "attachments_json", "TEXT NOT NULL DEFAULT '[]'")?;
    ensure_column(conn, "bot_messages", "rich_cards_json", "TEXT NOT NULL DEFAULT '[]'")?;
    ensure_column(conn, "bot_messages", "trusted", "INTEGER NOT NULL DEFAULT 1")?;

    ensure_column(conn, "bot_memories", "locked", "INTEGER NOT NULL DEFAULT 0")?;

    ensure_column(conn, "bot_schedules", "trigger_kind", "TEXT NOT NULL DEFAULT 'cron'")?;
    ensure_column(conn, "bot_schedules", "trigger_spec_json", "TEXT NOT NULL DEFAULT '{}'")?;
    ensure_column(conn, "bot_schedules", "auto_delete_on_condition", "INTEGER NOT NULL DEFAULT 0")?;
    ensure_column(conn, "bot_schedules", "run_history_json", "TEXT NOT NULL DEFAULT '[]'")?;
    ensure_column(conn, "bot_schedules", "last_fingerprint", "TEXT NOT NULL DEFAULT ''")?;

    ensure_column(conn, "bot_library_items", "pinned", "INTEGER NOT NULL DEFAULT 0")?;

    // Idempotent V6 tables + FTS5 index
    conn.execute_batch(MIGRATION_V6_BOTS_SURPASS_TABLES)?;
    migrate_bot_vault_items_kinds(conn)?;
    ensure_column(
        conn,
        "bot_group_messages",
        "attachments_json",
        "TEXT NOT NULL DEFAULT '[]'",
    )?;
    ensure_column(
        conn,
        "bot_group_messages",
        "reactions_json",
        "TEXT NOT NULL DEFAULT '[]'",
    )?;

    // Idempotent V7 tables: Model OAuth Connections, Quota Tracker Cache, Hidden Rows & Prefs
    // Secrets (access/refresh tokens, cookies, DPoP keys) live exclusively in Android Keystore.
    conn.execute_batch(MIGRATION_V7_MODEL_OAUTH_TABLES)?;

    conn.execute(
        "INSERT OR REPLACE INTO schema_meta (key, value) VALUES ('schema_version', ?1)",
        [SCHEMA_VERSION.to_string()],
    )?;
    Ok(())
}

const MIGRATION_V7_MODEL_OAUTH_TABLES: &str = r#"
CREATE TABLE IF NOT EXISTS model_oauth_connections (
    id TEXT PRIMARY KEY,
    provider_id TEXT NOT NULL,
    auth_type TEXT NOT NULL DEFAULT 'oauth' CHECK (auth_type IN ('oauth','apikey','cookie')),
    display_name TEXT NOT NULL DEFAULT '',
    email TEXT NOT NULL DEFAULT '',
    account_id TEXT NOT NULL DEFAULT '',
    plan TEXT NOT NULL DEFAULT '',
    credential_ref TEXT NOT NULL DEFAULT '',
    metadata_json TEXT NOT NULL DEFAULT '{}',
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0,1)),
    priority INTEGER NOT NULL DEFAULT 1,
    test_status TEXT NOT NULL DEFAULT 'untested',
    last_error TEXT NOT NULL DEFAULT '',
    last_error_code TEXT NOT NULL DEFAULT '',
    last_error_type TEXT NOT NULL DEFAULT '',
    last_error_at_ms INTEGER NULL,
    expires_at_ms INTEGER NULL,
    last_tested_at_ms INTEGER NULL,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_model_oauth_conn_provider
    ON model_oauth_connections(provider_id, priority ASC, created_at_ms ASC);

CREATE TABLE IF NOT EXISTS model_oauth_quota_cache (
    connection_id TEXT PRIMARY KEY REFERENCES model_oauth_connections(id) ON DELETE CASCADE,
    provider_id TEXT NOT NULL,
    plan TEXT NOT NULL DEFAULT '',
    payload_json TEXT NOT NULL DEFAULT '[]',
    message TEXT NOT NULL DEFAULT '',
    fetched_at_ms INTEGER NOT NULL,
    next_allowed_at_ms INTEGER NOT NULL DEFAULT 0,
    error_message TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS model_oauth_hidden_quotas (
    connection_id TEXT NOT NULL REFERENCES model_oauth_connections(id) ON DELETE CASCADE,
    quota_key TEXT NOT NULL,
    PRIMARY KEY (connection_id, quota_key)
);

CREATE TABLE IF NOT EXISTS model_oauth_prefs (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#;

/// Idempotent upgrade for existing databases whose `bot_vault_items` table was created
/// with the legacy `CHECK (kind IN ('api_key','login','oauth_hint','contact','note'))`
/// or `label TEXT NOT NULL UNIQUE` constraint. Expands kinds to include `card` and
/// `env_secret` and allows multiple logins for the same website with different usernames.
fn migrate_bot_vault_items_kinds(conn: &Connection) -> rusqlite::Result<()> {
    let table_sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'bot_vault_items'",
            [],
            |row| row.get(0),
        )
        .ok();
    let Some(sql) = table_sql else {
        return Ok(());
    };
    let needs_upgrade = !sql.contains("'env_secret'")
        || !sql.contains("'card'")
        || sql.contains("label TEXT NOT NULL UNIQUE");
    if !needs_upgrade {
        return Ok(());
    }
    conn.execute_batch(
        "BEGIN IMMEDIATE;
         CREATE TABLE IF NOT EXISTS bot_vault_items_v18 (
             id TEXT PRIMARY KEY,
             label TEXT NOT NULL,
             kind TEXT NOT NULL DEFAULT 'api_key' CHECK (kind IN ('api_key','login','card','contact','env_secret','oauth_hint','note')),
             hint TEXT NOT NULL DEFAULT '',
             allowed_origin TEXT NOT NULL DEFAULT '',
             placement_type TEXT NOT NULL DEFAULT 'bearer',
             placement_header TEXT NOT NULL DEFAULT '',
             keystore_ref TEXT NOT NULL DEFAULT '',
             bot_scope_id TEXT NULL,
             needs_biometric INTEGER NOT NULL DEFAULT 0 CHECK (needs_biometric IN (0,1)),
             created_at_ms INTEGER NOT NULL,
             updated_at_ms INTEGER NOT NULL
         );
         INSERT OR REPLACE INTO bot_vault_items_v18
             (id, label, kind, hint, allowed_origin, placement_type, placement_header, keystore_ref, bot_scope_id, needs_biometric, created_at_ms, updated_at_ms)
         SELECT id, label, kind, hint, allowed_origin, placement_type, placement_header, keystore_ref, bot_scope_id, needs_biometric, created_at_ms, updated_at_ms
         FROM bot_vault_items;
         DROP TABLE bot_vault_items;
         ALTER TABLE bot_vault_items_v18 RENAME TO bot_vault_items;
         CREATE INDEX IF NOT EXISTS idx_bot_vault_items_scope ON bot_vault_items(bot_scope_id, updated_at_ms DESC);
         COMMIT;",
    )?;
    Ok(())
}
