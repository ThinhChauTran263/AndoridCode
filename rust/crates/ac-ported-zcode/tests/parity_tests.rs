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
