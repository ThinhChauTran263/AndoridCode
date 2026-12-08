use std::collections::{BTreeMap, HashMap};

use ac_ported_zcode::{
    build_endpoint_url, build_request_headers, evaluate_option_map, json_merge_patch,
    normalize_anthropic_messages_endpoint, resolve_all_templates, resolve_model_config,
    ZCodeApiType,
};
use serde_json::{json, Value};

#[test]
fn embeds_all_37_byok_zcode_provider_templates_without_proprietary_accounts() {
    let templates = resolve_all_templates();
    assert_eq!(templates.len(), 37);

    for t in &templates {
        assert!(!t.template_id.starts_with("account:"));
    }

    let anthropic = templates
        .iter()
        .find(|t| t.template_id == "anthropic")
        .expect("anthropic preset must exist");
    assert_eq!(anthropic.api_type, ZCodeApiType::AnthropicMessages);
    assert_eq!(anthropic.base_url, "https://api.anthropic.com/v1");

    let model_ids: Vec<&str> = anthropic.models.iter().map(|m| m.model_id.as_str()).collect();
    assert!(model_ids.contains(&"claude-sonnet-5-5"));
    assert!(model_ids.contains(&"claude-haiku-5-5"));
    assert!(model_ids.contains(&"claude-opus-5-5"));

    let enabled_ids: Vec<&str> = anthropic
        .models
        .iter()
        .filter(|m| m.enabled)
        .map(|m| m.model_id.as_str())
        .collect();
    assert_eq!(enabled_ids, vec!["claude-sonnet-5-5", "claude-haiku-5-5"]);

    let sonnet = anthropic
        .models
        .iter()
        .find(|m| m.model_id == "claude-sonnet-5-5")
        .expect("sonnet 5-5");
    assert_eq!(sonnet.context_window, 1_000_000);
    assert!(sonnet.supports_image);
    assert!(sonnet.supports_tool_call);

    // Verify major presets from user screenshots exist
    for expected in [
        "zai-api",
        "bigmodel-api",
        "moonshot-kimi",
        "minimax",
        "deepseek",
        "qwen-alibaba-model-studio-cn",
        "xiaomi-mimo",
        "tencent-tokenhub-cn",
        "volcengine-ark",
        "stepfun",
        "openai",
        "xai",
        "google",
        "openrouter",
        "opencode-go-messages",
    ] {
        assert!(
            templates.iter().any(|t| t.template_id == expected),
            "missing preset {expected}"
        );
    }
}

#[test]
fn wire_normalization_and_headers_match_zcode_exact_spec() {
    assert_eq!(
        normalize_anthropic_messages_endpoint("http://127.0.0.1:5581/v1"),
        "http://127.0.0.1:5581/v1/messages"
    );
    assert_eq!(
        normalize_anthropic_messages_endpoint("http://127.0.0.1:5581/"),
        "http://127.0.0.1:5581/v1/messages"
    );
    assert_eq!(
        build_endpoint_url(
            ZCodeApiType::OpenAiResponses,
            "https://api.openai.com/v1/",
            "gpt-5.4"
        ),
        "https://api.openai.com/v1/responses"
    );

    let hdrs = build_request_headers(
        ZCodeApiType::AnthropicMessages,
        "http://127.0.0.1:5581/v1",
        "test-dummy-token",
        Some("sess-42"),
        "req-1",
        &BTreeMap::new(),
    );
    assert_eq!(hdrs.get("x-api-key").map(String::as_str), Some("test-dummy-token"));
    assert_eq!(
        hdrs.get("authorization").map(String::as_str),
        Some("Bearer test-dummy-token")
    );
    assert_eq!(hdrs.get("anthropic-version").map(String::as_str), Some("2023-06-01"));

    let oc_hdrs = build_request_headers(
        ZCodeApiType::AnthropicMessages,
        "https://opencode.ai/zen/go/v1",
        "dummy",
        Some("sess-99"),
        "req-2",
        &BTreeMap::new(),
    );
    assert_eq!(oc_hdrs.get("x-opencode-session").map(String::as_str), Some("sess-99"));
}

#[test]
fn restricted_cel_option_maps_evaluate_zcode_anthropic_rules_cleanly() {
    let resolved = resolve_model_config(
        Some("anthropic"),
        ZCodeApiType::AnthropicMessages,
        "http://127.0.0.1:5581/v1",
        "claude-sonnet-5-5",
        None,
    );
    assert!(!resolved.max_output_tokens_map_cel.is_empty());

    let mut vars = HashMap::new();
    vars.insert("maxOutputTokens".to_string(), json!(8192));
    let patch = evaluate_option_map(&resolved.max_output_tokens_map_cel, &vars).expect("cel eval");

    let mut body = json!({ "model": "claude-sonnet-5-5" });
    json_merge_patch(&mut body, &patch);
    assert_eq!(body["max_tokens"], json!(8192));

    // Also test reasoningLevel CEL evaluation
    if !resolved.reasoning_map_cel.is_empty() {
        let mut rvars = HashMap::new();
        rvars.insert("reasoningLevel".to_string(), Value::String("high".into()));
        let rpatch = evaluate_option_map(&resolved.reasoning_map_cel, &rvars).expect("reasoning cel");
        assert!(rpatch.is_object());
    }
}

#[test]
fn workspace_hook_declaration_digest_matches_exact_upstream_sha256_vector() {
    use ac_ported_zcode::gated::hook_config::{
        create_workspace_hook_declaration_digest, identify_workspace_hook_script_path,
        HookOnError, WorkspaceHookDefinition, WorkspaceHookScriptEntry, WorkspaceHookScriptState,
        DEFAULT_WORKSPACE_HOOK_MAX_OUTPUT_BYTES, DEFAULT_WORKSPACE_HOOK_TIMEOUT_MS,
    };

    let hook = WorkspaceHookDefinition::Command {
        command: "python3 hooks/check.py".into(),
        enabled: Some(true),
        is_async: None,
        shell: None,
        timeout: Some(10.0),
        timeout_ms: None,
        status_message: None,
        on_error: Some(HookOnError::Deny),
    };
    assert_eq!(
        identify_workspace_hook_script_path(&hook, false).as_deref(),
        Some("hooks/check.py")
    );
    let script_entry = WorkspaceHookScriptEntry {
        path: "hooks/check.py".into(),
        state: WorkspaceHookScriptState::File {
            sha256: "aaaa".into(),
        },
    };
    let digest = create_workspace_hook_declaration_digest(
        ".zcode/config.json",
        0,
        "PreToolUse",
        Some("Bash"),
        0,
        0,
        &hook,
        DEFAULT_WORKSPACE_HOOK_TIMEOUT_MS,
        DEFAULT_WORKSPACE_HOOK_MAX_OUTPUT_BYTES,
        Some(&script_entry),
    );
    assert_eq!(
        digest,
        "ba183af2e746141cb46ddaeec8ed3a2563ce9b72e4639117e324d251d6f5e1f3"
    );
}

#[test]
fn compact_policy_skill_scan_and_session_rewind_parity() {
    use ac_ported_zcode::gated::compact_policy::{
        get_auto_compact_output_reserve_tokens, get_auto_compact_threshold, should_auto_compact,
        AutoCompactPolicyConfig, AutoCompactReason, CompactContent, CompactModelMessage,
    };
    use ac_ported_zcode::gated::session_rewind::{
        evaluate_rewind_target, select_active_conversation_branch, ActiveConversationBranchOptions,
        RewindItem, RewindScope, RewindStrategy, RewindTargetStatus,
    };
    use ac_ported_zcode::gated::skill_scan_policy::{
        should_walk_skill_directory_entry, MAX_SKILL_SCAN_DEPTH, SKILL_FILE_NAME,
    };

    // 1M window scales output reserve to min(max_output=64k, max(21k, 80k)) = 64k
    let cfg_1m = AutoCompactPolicyConfig {
        enabled: Some(true),
        context_window: Some(1_000_000),
        max_output_tokens: Some(64_000),
        buffer_tokens: None,
        max_consecutive_failures: None,
    };
    assert_eq!(get_auto_compact_output_reserve_tokens(&cfg_1m), 64_000);
    assert_eq!(get_auto_compact_threshold(&cfg_1m), 1_000_000 - 64_000 - 13_000);

    // 3-failure circuit breaker prevents infinite retry loops
    let msgs = vec![
        CompactModelMessage {
            role: "user".into(),
            content: CompactContent::Text("hello".into()),
            tool_calls: vec![],
            tool_call_id: None,
            tool_name: None,
            is_error: false,
        },
        CompactModelMessage {
            role: "assistant".into(),
            content: CompactContent::Text("world".into()),
            tool_calls: vec![],
            tool_call_id: None,
            tool_name: None,
            is_error: false,
        },
    ];
    let cb = should_auto_compact(&msgs, &cfg_1m, 3, Some(999_000), None);
    assert!(!cb.should_compact);
    assert_eq!(cb.reason, AutoCompactReason::CircuitBreaker);

    // Skill scan policy allows `.system` and normal dirs, rejects `.git` and `node_modules`
    assert_eq!(SKILL_FILE_NAME, "SKILL.md");
    assert_eq!(MAX_SKILL_SCAN_DEPTH, 8);
    assert!(should_walk_skill_directory_entry(".system"));
    assert!(should_walk_skill_directory_entry("rust-patterns"));
    assert!(!should_walk_skill_directory_entry(".git"));
    assert!(!should_walk_skill_directory_entry("node_modules"));

    // Compact-aware session rewind & active branch selection
    let transcript = vec!["m1", "m2", "m3", "m4", "m5"];
    let branch = select_active_conversation_branch(
        &transcript,
        |s| s,
        &ActiveConversationBranchOptions {
            rewind_target_message_id: Some("m3".into()),
            branch_cut_after_message_id: Some("m4".into()),
            ..Default::default()
        },
    );
    assert_eq!(branch, vec!["m1", "m2", "m5"]);

    let items = vec![
        RewindItem {
            id: "m1".into(),
            compact_boundary_id: None,
        },
        RewindItem {
            id: "m2".into(),
            compact_boundary_id: Some("cb-1".into()),
        },
        RewindItem {
            id: "m3".into(),
            compact_boundary_id: None,
        },
    ];
    let covered = evaluate_rewind_target(&items, "m1", RewindScope::Workspace, true);
    assert_eq!(covered.target_status, RewindTargetStatus::CoveredByCompact);
    assert_eq!(covered.strategy, RewindStrategy::FileOnly);
    assert_eq!(covered.allowed_scopes, vec![RewindScope::Workspace]);
}
