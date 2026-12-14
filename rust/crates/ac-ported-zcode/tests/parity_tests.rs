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

    let Some(anthropic) = templates.iter().find(|t| t.template_id == "anthropic") else {
        panic!("anthropic preset must exist");
    };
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

    let Some(sonnet) = anthropic
        .models
        .iter()
        .find(|m| m.model_id == "claude-sonnet-5-5")
    else {
        panic!("sonnet 5-5");
    };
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
    let Ok(patch) = evaluate_option_map(&resolved.max_output_tokens_map_cel, &vars) else {
        panic!("cel eval");
    };

    let mut body = json!({ "model": "claude-sonnet-5-5" });
    json_merge_patch(&mut body, &patch);
    assert_eq!(body["max_tokens"], json!(8192));

    // Also test reasoningLevel CEL evaluation
    if !resolved.reasoning_map_cel.is_empty() {
        let mut rvars = HashMap::new();
        rvars.insert("reasoningLevel".to_string(), Value::String("high".into()));
        let Ok(rpatch) = evaluate_option_map(&resolved.reasoning_map_cel, &rvars) else {
            panic!("reasoning cel");
        };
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

#[test]
fn wave_b_webfetch_guard_blocks_private_ssrf_and_normalizes_urls() {
    use ac_ported_zcode::gated::webfetch_guard::{
        assert_web_fetch_literal_egress, get_ip_address_version,
        get_public_egress_ip_block_reason, is_permitted_redirect, is_public_ip_address,
        is_web_fetch_ip_literal, normalize_ip_address_literal, normalize_web_fetch_url,
        redact_url_credentials, resolve_redirect_url,
    };

    assert_eq!(
        normalize_ip_address_literal("[::ffff:127.0.0.1]".into()),
        Ok("::ffff:127.0.0.1".into())
    );
    assert_eq!(get_ip_address_version("127.0.0.1".into()), Ok(json!(4)));
    assert_eq!(get_ip_address_version("2001:db8::1".into()), Ok(json!(6)));
    assert_eq!(get_ip_address_version("example.com".into()), Ok(json!(0)));

    assert_eq!(is_public_ip_address("8.8.8.8".into()), Ok(true));
    assert_eq!(is_public_ip_address("10.0.0.1".into()), Ok(false));
    assert_eq!(is_public_ip_address("169.254.169.254".into()), Ok(false));
    assert_eq!(is_public_ip_address("::ffff:192.168.1.1".into()), Ok(false));
    assert_eq!(is_web_fetch_ip_literal("[::1]".into()), Ok(true));
    assert!(matches!(
        get_public_egress_ip_block_reason("127.0.0.1".into()),
        Ok(Some(_))
    ));
    assert_eq!(
        get_public_egress_ip_block_reason("8.8.8.8".into()),
        Ok(None)
    );

    assert!(assert_web_fetch_literal_egress("https://8.8.8.8/dns".into()).is_ok());
    assert!(assert_web_fetch_literal_egress("http://127.0.0.1:8080/admin".into()).is_err());
    assert!(assert_web_fetch_literal_egress("http://169.254.169.254/latest/meta-data".into()).is_err());

    assert_eq!(
        normalize_web_fetch_url("http://example.com/docs".into()),
        Ok("https://example.com/docs".into())
    );
    assert!(normalize_web_fetch_url("file:///etc/passwd".into()).is_err());
    assert_eq!(
        redact_url_credentials("https://alice:secret@example.com/path".into()),
        Ok("https://example.com/path".into())
    );
    assert_eq!(
        resolve_redirect_url("/v2/api".into(), "https://example.com/v1/api".into()),
        Ok("https://example.com/v2/api".into())
    );
    assert_eq!(
        is_permitted_redirect(
            "https://example.com/a".into(),
            "https://www.example.com/b".into()
        ),
        Ok(true)
    );
    assert_eq!(
        is_permitted_redirect(
            "https://example.com/a".into(),
            "https://evil.test/b".into()
        ),
        Ok(false)
    );
}

#[test]
fn wave_b_plan_mode_policy_automation_cron_and_tool_search_parity() {
    use ac_ported_zcode::gated::automation_cron::{
        assert_valid_automation_schedule_rule, build_interval_schedule_rule,
        build_relative_delay_schedule, compute_next_run_at, compute_schedule_rule_next_run_at,
        is_one_shot_automation, is_valid_cron_expr, schedule_rule_definition,
    };
    use ac_ported_zcode::gated::plan_mode_policy::{
        resolve_plan_mode_transition_permission, ENTER_PLAN_MODE_TOOL_NAME,
        EXIT_PLAN_MODE_TOOL_NAME,
    };
    use ac_ported_zcode::gated::tool_search::{
        is_mcp_tool_name, matches_model_visible_mcp_server_name, search_tools, to_mcp_tool_name,
        to_model_visible_mcp_name_part, MCP_TOOL_NAME_PREFIX,
    };

    // Plan mode transition permission
    assert_eq!(
        resolve_plan_mode_transition_permission(json!({
            "toolName": ENTER_PLAN_MODE_TOOL_NAME,
            "mode": "build"
        })),
        Ok(Some(json!({
            "behavior": "allow",
            "reason": "EnterPlanMode switches to plan mode without a permission prompt",
            "ruleId": "tool.plan.enter"
        })))
    );
    assert_eq!(
        resolve_plan_mode_transition_permission(json!({
            "toolName": EXIT_PLAN_MODE_TOOL_NAME,
            "mode": "build"
        })),
        Ok(Some(json!({
            "behavior": "deny",
            "reason": "ExitPlanMode can only be used while plan mode is active",
            "ruleId": "mode.plan.exitOnly"
        })))
    );
    assert_eq!(
        resolve_plan_mode_transition_permission(json!({
            "toolName": EXIT_PLAN_MODE_TOOL_NAME,
            "mode": "plan"
        })),
        Ok(None)
    );
    assert_eq!(
        resolve_plan_mode_transition_permission(json!({
            "toolName": "Read",
            "mode": "default"
        })),
        Ok(None)
    );

    // Automation cron validation, next run calculation, and interval rules
    assert_eq!(is_valid_cron_expr("*/15 * * * *".into()), Ok(true));
    assert_eq!(is_valid_cron_expr("not-a-cron".into()), Ok(false));
    let rule = json!({ "unit": "weekly", "interval": 1, "hour": 9, "minute": 0, "weekdays": [1, 3, 5], "anchorAt": 0 });
    assert_eq!(assert_valid_automation_schedule_rule(rule.clone()), Ok(true));
    let Ok(def) = schedule_rule_definition(rule.clone()) else {
        panic!("schedule rule def");
    };
    assert!(def.contains("weekly"));
    assert_eq!(
        is_one_shot_automation(json!({ "recurring": false })),
        Ok(true)
    );
    assert_eq!(
        compute_next_run_at("0 * * * *".into(), 1_700_000_000_000.0),
        Ok(Some(1_700_002_800_000.0))
    );
    let Ok(next_rule) = compute_schedule_rule_next_run_at(rule, 1_700_000_000_000.0) else {
        panic!("next rule run");
    };
    assert!(next_rule.is_some());
    assert!(build_relative_delay_schedule(10.0, 1_700_000_000_000.0).is_ok());
    assert!(build_interval_schedule_rule(
        "hourly".into(),
        2.0,
        "0 */2 * * *".into(),
        1_700_000_000_000.0
    )
    .is_ok());

    // MCP name normalization & BM25/keyword tool search ranking
    assert_eq!(MCP_TOOL_NAME_PREFIX, "mcp__");
    assert_eq!(is_mcp_tool_name("mcp__github__search".into()), Ok(true));
    assert_eq!(is_mcp_tool_name("Read".into()), Ok(false));
    assert_eq!(
        to_model_visible_mcp_name_part("my-server.v1".into()),
        Ok("my-server_v1".into())
    );
    assert_eq!(
        to_mcp_tool_name(json!({ "serverName": "github", "toolName": "list_issues" })),
        Ok("mcp__github__list_issues".into())
    );
    assert_eq!(
        matches_model_visible_mcp_server_name("github".into(), "github".into()),
        Ok(true)
    );
    let catalog = vec![
        json!({ "name": "mcp__github__list_issues", "description": "List GitHub repository issues", "deferred": true }),
        json!({ "name": "mcp__slack__post_message", "description": "Post a message to Slack", "deferred": true }),
    ];
    let Ok(found) = search_tools("github issues".into(), catalog, json!(5)) else {
        panic!("tool search");
    };
    assert_eq!(found, vec!["mcp__github__list_issues".to_string()]);
}
