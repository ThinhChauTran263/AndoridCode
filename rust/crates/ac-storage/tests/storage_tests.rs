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
