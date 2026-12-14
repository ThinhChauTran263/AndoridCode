use ac_storage::{
    ApprovalRecord, CheckpointRecord, MemoryRecord, ProviderProfileRecord, RuntimePackRecord,
    SessionRecord, Storage, StorageError, WorkspaceRecord,
};
use tempfile::tempdir;

#[test]
fn persists_events_and_replays_losslessly_after_reopen() {
    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("androidcode.db");

    let storage = Storage::open(&db_path).expect("open db");
    let now = Storage::now_ms();

    let ws = WorkspaceRecord {
        id: Storage::new_id(),
        name: "Demo App".into(),
        root_path: "/data/user/0/dev.androidcode.app/files/home/projects/demo".into(),
        backend_kind: "local_pack".into(),
        created_at_ms: now,
        last_opened_at_ms: now,
    };
    storage.create_workspace(&ws).expect("create workspace");

    let profile = ProviderProfileRecord {
        id: Storage::new_id(),
        preset_id: "anthropic".into(),
        display_name: "Anthropic Local".into(),
        provider_kind: "anthropic".into(),
        api_format: "anthropic_messages".into(),
        base_url: "http://127.0.0.1:5581/v1".into(),
        auth_mode: "api_key".into(),
        credential_ref: "cred_anthropic_local".into(),
        default_model: "claude-sonnet-5-5".into(),
        models_json: "[]".into(),
        extra_headers_json: "{}".into(),
        extra_config_json: "{}".into(),
        enabled: true,
        is_default: true,
        updated_at_ms: now,
    };
    storage
        .upsert_provider_profile(&profile)
        .expect("upsert profile");

    let session = SessionRecord {
        id: Storage::new_id(),
        workspace_id: ws.id.clone(),
        provider_profile_id: profile.id.clone(),
        model_id: "claude-sonnet-5-5".into(),
        title: "Build Vite App".into(),
        state: "streaming".into(),
        last_seq_id: 0,
        input_tokens_total: 0,
        output_tokens_total: 0,
        cached_tokens_total: 0,
        saved_tokens_total: 0,
        context_window_limit: 1_000_000,
        session_auto_approve_shell: false,
        updated_at_ms: now,
    };
    storage.create_session(&session).expect("create session");

    let seq1 = storage
        .append_event(&session.id, "turn-1", "user_prompt", b"hello")
        .expect("append 1");
    let seq2 = storage
        .append_event(&session.id, "turn-1", "assistant_delta", b"world")
        .expect("append 2");
    assert!(seq2 > seq1);

    drop(storage);

    // Reopen database simulating :core restart
    let reopened = Storage::open(&db_path).expect("reopen db");
    let interrupted = reopened
        .mark_inflight_sessions_interrupted()
        .expect("mark interrupted");
    assert_eq!(interrupted, 1);

    let got_session = reopened
        .get_session(&session.id)
        .expect("get session")
        .expect("exists");
    assert_eq!(got_session.state, "interrupted");
    assert_eq!(got_session.last_seq_id, seq2);

    let replayed = reopened
        .replay_events(&session.id, seq1)
        .expect("replay after seq1");
    assert_eq!(replayed.len(), 1);
    assert_eq!(replayed[0].seq_id, seq2);
    assert_eq!(replayed[0].payload_proto, b"world");
}

#[test]
fn rejects_marking_unverified_pack_as_installed() {
    let storage = Storage::open_in_memory().expect("mem db");
    let bad_pack = RuntimePackRecord {
        pack_name: "node".into(),
        version: "1.0.0".into(),
        abi: "arm64-v8a".into(),
        sha256: "a".repeat(64),
        signature_verified: false,
        install_state: "installed".into(),
        installed_bytes: 1024,
        updated_at_ms: Storage::now_ms(),
    };
    let err = storage
        .upsert_runtime_pack(&bad_pack)
        .expect_err("must forbid unverified installed pack");
    assert!(matches!(err, StorageError::InvalidArgument(_)));
}

#[test]
fn stores_approvals_checkpoints_and_lessons_memory() {
    let storage = Storage::open_in_memory().expect("mem db");
    let now = Storage::now_ms();
    let ws = WorkspaceRecord {
        id: Storage::new_id(),
        name: "WS".into(),
        root_path: "/tmp/ws".into(),
        backend_kind: "local_pack".into(),
        created_at_ms: now,
        last_opened_at_ms: now,
    };
    storage.create_workspace(&ws).expect("ws");

    let profile = ProviderProfileRecord {
        id: Storage::new_id(),
        preset_id: "zcode".into(),
        display_name: "Z".into(),
        provider_kind: "zcode".into(),
        api_format: "anthropic_messages".into(),
        base_url: "https://example.com/v1".into(),
        auth_mode: "api_key".into(),
        credential_ref: "ref".into(),
        default_model: "claude-sonnet-5-5".into(),
        models_json: "[]".into(),
        extra_headers_json: "{}".into(),
        extra_config_json: "{}".into(),
        enabled: true,
        is_default: true,
        updated_at_ms: now,
    };
    storage.upsert_provider_profile(&profile).expect("profile");

    let sess = SessionRecord {
        id: Storage::new_id(),
        workspace_id: ws.id.clone(),
        provider_profile_id: profile.id.clone(),
        model_id: "claude-sonnet-5-5".into(),
        title: "T".into(),
        state: "idle".into(),
        last_seq_id: 0,
        input_tokens_total: 0,
        output_tokens_total: 0,
        cached_tokens_total: 0,
        saved_tokens_total: 0,
        context_window_limit: 200_000,
        session_auto_approve_shell: false,
        updated_at_ms: now,
    };
    storage.create_session(&sess).expect("sess");

    let appr = ApprovalRecord {
        id: Storage::new_id(),
        session_id: sess.id.clone(),
        turn_id: "t1".into(),
        tool_name: "shell_exec".into(),
        summary: "npm install".into(),
        cwd: ws.root_path.clone(),
        risk_level: "medium".into(),
        decision: "pending".into(),
        created_at_ms: now,
        resolved_at_ms: None,
    };
    storage.insert_approval(&appr).expect("insert approval");
    assert!(storage
        .resolve_approval(&appr.id, "allow_once")
        .expect("resolve"));

    let cp = CheckpointRecord {
        id: Storage::new_id(),
        session_id: sess.id.clone(),
        turn_id: "t1".into(),
        tree_oid: "abc123".into(),
        files_changed_count: 2,
        lines_added: 10,
        lines_removed: 3,
        diff_summary_json: "[]".into(),
        status: "active".into(),
        created_at_ms: now,
    };
    storage.insert_checkpoint(&cp).expect("cp");
    assert!(storage
        .update_checkpoint_status(&cp.id, "rolled_back")
        .expect("rollback status"));

    storage
        .upsert_memory(&MemoryRecord {
            id: Storage::new_id(),
            workspace_id: ws.id.clone(),
            category: "lesson".into(),
            title: "Use ESBUILD_BINARY_PATH on android-arm64".into(),
            content: "Export ESBUILD_BINARY_PATH to avoid native binary failure".into(),
            updated_at_ms: now,
        })
        .expect("memory");
    let found = storage.query_memory(&ws.id, "esbuild", 10).expect("query");
    assert_eq!(found.len(), 1);
}

#[test]
fn v2_migration_is_idempotent_and_all_new_repositories_and_fts5_work() {
    use ac_storage::{
        AutomationRecord, AutomationRunRecord, EconomizerLedgerRecord, SavedPermissionRuleRecord,
        SessionTodoRecord, StorageRepo, TaskGroupMemberRecord, TaskGroupRecord, UsageEventRecord,
        WorktreeRecord,
    };

    let dir = tempdir().expect("tempdir");
    let db_path = dir.path().join("v2.db");
    let storage: StorageRepo = Storage::open(&db_path).expect("open 1");
    drop(storage);
    // Re-open to verify migration idempotency on already-migrated DB
    let storage: StorageRepo = Storage::open(&db_path).expect("open 2");

    let now = Storage::now_ms();
    let ws = WorkspaceRecord {
        id: Storage::new_id(),
        name: "WaveA".into(),
        root_path: "/tmp/wavea".into(),
        backend_kind: "local_pack".into(),
        created_at_ms: now,
        last_opened_at_ms: now,
    };
    storage.create_workspace(&ws).expect("ws");

    let profile = ProviderProfileRecord {
        id: Storage::new_id(),
        preset_id: "anthropic".into(),
        display_name: "Anthropic".into(),
        provider_kind: "anthropic".into(),
        api_format: "anthropic_messages".into(),
        base_url: "https://api.anthropic.com".into(),
        auth_mode: "api_key".into(),
        credential_ref: "cred".into(),
        default_model: "claude-sonnet-5-5".into(),
        models_json: "[]".into(),
        extra_headers_json: "{}".into(),
        extra_config_json: "{}".into(),
        enabled: true,
        is_default: true,
        updated_at_ms: now,
    };
    storage.upsert_provider_profile(&profile).expect("profile");

    let sess = SessionRecord {
        id: Storage::new_id(),
        workspace_id: ws.id.clone(),
        provider_profile_id: profile.id.clone(),
        model_id: "claude-sonnet-5-5".into(),
        title: "Initial Title".into(),
        state: "idle".into(),
        last_seq_id: 0,
        input_tokens_total: 0,
        output_tokens_total: 0,
        cached_tokens_total: 0,
        saved_tokens_total: 0,
        context_window_limit: 200_000,
        session_auto_approve_shell: false,
        updated_at_ms: now,
    };
    storage.create_session(&sess).expect("sess");

    // Metadata updates: rename, pin, archive, memory_mode
    assert!(storage.rename_session(&sess.id, "Refactored Auth").expect("rename"));
    assert!(storage.pin_session(&sess.id, true).expect("pin"));
    assert!(storage.archive_session(&sess.id, true).expect("archive"));
    assert!(storage
        .set_session_memory_mode(&sess.id, "incognito")
        .expect("memory mode"));
    let meta = storage
        .get_session_metadata(&sess.id)
        .expect("meta")
        .expect("meta exists");
    assert_eq!(meta.title, "Refactored Auth");
    assert!(meta.pinned);
    assert!(meta.archived_at_ms.is_some());
    assert_eq!(meta.memory_mode, "incognito");

    // Todos
    storage
        .replace_session_todos(
            &sess.id,
            &[
                SessionTodoRecord {
                    session_id: sess.id.clone(),
                    todo_id: "t1".into(),
                    content: "Implement FTS5 search".into(),
                    status: "completed".into(),
                    priority: "high".into(),
                    position: 0,
                    updated_at_ms: now,
                },
                SessionTodoRecord {
                    session_id: sess.id.clone(),
                    todo_id: "t2".into(),
                    content: "Wire loopguard".into(),
                    status: "in_progress".into(),
                    priority: "medium".into(),
                    position: 1,
                    updated_at_ms: now,
                },
            ],
        )
        .expect("replace todos");
    let todos = storage.list_session_todos(&sess.id).expect("list todos");
    assert_eq!(todos.len(), 2);
    assert_eq!(todos[0].todo_id, "t1");

    // Events + FTS5 search + fork_session
    storage
        .append_event(&sess.id, "turn-1", "user_prompt", b"Fix oauth2 token refresh bug")
        .expect("ev1");
    storage
        .append_event(&sess.id, "turn-2", "assistant_text", b"Updated refresh_token handler")
        .expect("ev2");
    let hits = storage.search_sessions("oauth2 refresh", 10).expect("fts search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session_id, sess.id);

    let forked = storage
        .fork_session(&sess.id, Some("turn-1"), Some("Forked Auth"))
        .expect("fork");
    let forked_meta = storage
        .get_session_metadata(&forked.id)
        .expect("fork meta")
        .expect("exists");
    assert_eq!(forked_meta.parent_session_id.as_deref(), Some(sess.id.as_str()));
    assert_eq!(forked_meta.fork_turn_id.as_deref(), Some("turn-1"));
    let forked_events = storage.replay_events(&forked.id, 0).expect("forked events");
    assert_eq!(forked_events.len(), 1);
    assert_eq!(forked_events[0].turn_id, "turn-1");
    let forked_todos = storage.list_session_todos(&forked.id).expect("forked todos");
    assert_eq!(forked_todos.len(), 2);

    // Saved permission rules
    let rule = SavedPermissionRuleRecord {
        id: Storage::new_id(),
        workspace_id: ws.id.clone(),
        permission: "shell_exec".into(),
        pattern: "cargo test*".into(),
        effect: "allow".into(),
        source: "user".into(),
        created_at_ms: now,
        updated_at_ms: now,
    };
    storage.upsert_saved_permission_rule(&rule).expect("upsert rule");
    assert_eq!(
        storage.list_saved_permission_rules(&ws.id).expect("list rules").len(),
        1
    );
    assert!(storage.delete_saved_permission_rule(&rule.id).expect("delete rule"));

    // Economizer ledger
    storage
        .insert_economizer_ledger(&EconomizerLedgerRecord {
            id: Storage::new_id(),
            session_id: sess.id.clone(),
            workspace_id: ws.id.clone(),
            kind: "session".into(),
            model_id: "claude-sonnet-5-5".into(),
            effective_tokens: 4200.5,
            raw_input_tokens: 1000,
            output_tokens: 500,
            cache_read_tokens: 8000,
            cache_write_tokens: 500,
            saved_tokens: 7600,
            requests: 4,
            turns: 2,
            nudges: 1,
            injected_chars: 180,
            priced_by: "model".into(),
            imported: false,
            payload_json: "{}".into(),
            created_at_ms: now,
        })
        .expect("insert ledger");
    let ledger_summary = storage
        .summarize_economizer_ledger(Some(&ws.id))
        .expect("summarize");
    assert_eq!(ledger_summary.sessions, 1);
    assert_eq!(ledger_summary.nudges, 1);
    assert!((ledger_summary.effective_tokens - 4200.5).abs() < 1e-6);

    // Usage events
    storage
        .insert_usage_event(&UsageEventRecord {
            id: Storage::new_id(),
            session_id: sess.id.clone(),
            workspace_id: ws.id.clone(),
            provider_profile_id: profile.id.clone(),
            model_id: "claude-sonnet-5-5".into(),
            fresh_input_tokens: 300,
            cache_read_tokens: 4000,
            cache_write_tokens: 200,
            cache_write_1h_tokens: 50,
            output_tokens: 120,
            effective_tokens: 1387.5,
            saved_tokens: 3800,
            estimated_cost_usd: 0.012,
            created_at_ms: now,
        })
        .expect("insert usage");
    let usage_rows = storage
        .query_usage_events(Some(&ws.id), Some(now - 1000), Some(now + 1000), 50)
        .expect("query usage");
    assert_eq!(usage_rows.len(), 1);
    assert_eq!(usage_rows[0].cache_write_1h_tokens, 50);

    // Task groups CRUD
    let group = TaskGroupRecord {
        id: Storage::new_id(),
        workspace_id: ws.id.clone(),
        name: "Wave A Core".into(),
        goal: "Ship Rust core upgrades".into(),
        status: "active".into(),
        created_at_ms: now,
        updated_at_ms: now,
    };
    storage.upsert_task_group(&group).expect("group");
    storage
        .upsert_task_group_member(&TaskGroupMemberRecord {
            group_id: group.id.clone(),
            session_id: sess.id.clone(),
            role: "conductor".into(),
            status: "running".into(),
            added_at_ms: now,
        })
        .expect("member");
    assert_eq!(storage.list_task_groups(&ws.id).expect("groups").len(), 1);
    assert_eq!(
        storage.list_task_group_members(&group.id).expect("members").len(),
        1
    );
    assert!(storage.remove_task_group_member(&group.id, &sess.id).expect("rm member"));
    assert!(storage.delete_task_group(&group.id).expect("del group"));

    // Worktrees CRUD
    let wt = WorktreeRecord {
        id: Storage::new_id(),
        workspace_id: ws.id.clone(),
        session_id: Some(sess.id.clone()),
        branch_name: "feat/wave-a".into(),
        worktree_path: "/tmp/wavea-wt1".into(),
        base_ref: "main".into(),
        status: "active".into(),
        created_at_ms: now,
        updated_at_ms: now,
    };
    storage.upsert_worktree(&wt).expect("wt");
    assert_eq!(storage.list_worktrees(&ws.id).expect("list wt").len(), 1);
    assert!(storage.delete_worktree(&wt.id).expect("del wt"));

    // Automations CRUD
    let auto = AutomationRecord {
        id: Storage::new_id(),
        workspace_id: ws.id.clone(),
        name: "Nightly CI".into(),
        cron_expr: "0 2 * * *".into(),
        prompt: "Run cargo test and summarize failures".into(),
        provider_profile_id: profile.id.clone(),
        model_id: "claude-sonnet-5-5".into(),
        enabled: true,
        last_run_at_ms: None,
        next_run_at_ms: Some(now + 3_600_000),
        created_at_ms: now,
        updated_at_ms: now,
    };
    storage.upsert_automation(&auto).expect("auto");
    let run = AutomationRunRecord {
        id: Storage::new_id(),
        automation_id: auto.id.clone(),
        session_id: Some(sess.id.clone()),
        status: "running".into(),
        summary: String::new(),
        error_message: None,
        started_at_ms: now,
        finished_at_ms: None,
    };
    storage.insert_automation_run(&run).expect("run");
    assert!(storage
        .update_automation_run(&run.id, "succeeded", "All green", None, Some(now + 500))
        .expect("upd run"));
    let runs = storage.list_automation_runs(&auto.id, 10).expect("list runs");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "succeeded");
    assert!(storage.delete_automation(&auto.id).expect("del auto"));

    // Delete forked session cleans up FTS
    assert!(storage.delete_session(&forked.id).expect("del forked"));
    assert!(storage.get_session(&forked.id).expect("gone").is_none());
}
