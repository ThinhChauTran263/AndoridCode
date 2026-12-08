use std::collections::BTreeMap;

use ac_ported_zcode::ZCodeApiType;
use ac_providers::anthropic::build_anthropic_payload;
use ac_providers::{
    compute_prefix_digest, AuthStrategy, CanonicalContentBlock, CanonicalMessage, CanonicalRole,
    ProviderRequest, ProviderRouter, ProviderStreamItem, SecretStore, ToolSchema,
};
use serde_json::json;
use tokio_util::sync::CancellationToken;

#[test]
fn anthropic_payload_orders_tool_results_first_and_enables_ephemeral_cache() {
    let req = ProviderRequest {
        preset_id: Some("anthropic".into()),
        api_type: ZCodeApiType::AnthropicMessages,
        base_url: "http://127.0.0.1:5581/v1".into(),
        model: "claude-sonnet-5-5".into(),
        auth: AuthStrategy::ApiKey {
            credential_ref: "ref".into(),
        },
        session_id: Some("s1".into()),
        system_prompt: "You are AndroidCode.".into(),
        messages: vec![CanonicalMessage {
            role: CanonicalRole::User,
            blocks: vec![
                CanonicalContentBlock::Text("Follow-up".into()),
                CanonicalContentBlock::ToolResult {
                    tool_use_id: "toolu_1".into(),
                    content: "ok".into(),
                    is_error: false,
                },
            ],
        }],
        tools: vec![ToolSchema {
            name: "read_file".into(),
            description: "Read a file".into(),
            input_schema: json!({"type":"object"}),
        }],
        temperature: None,
        max_output_tokens: Some(4096),
        reasoning_effort: None,
        prompt_cache_enabled: true,
        extra_headers: BTreeMap::new(),
    };

    let body = build_anthropic_payload(&req);
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["tools"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(body["messages"][0]["content"][0]["type"], "tool_result");
    assert_eq!(body["messages"][0]["content"][1]["type"], "text");
}

#[test]
fn prefix_binding_digest_changes_when_history_mutates() {
    let d1 = compute_prefix_digest("sys", &["read_file"], &["m1".into()]);
    let d2 = compute_prefix_digest("sys", &["read_file"], &["m1".into(), "m2".into()]);
    assert_ne!(d1, d2);
}

/// Live integration test reading ONLY untracked `.env.test` (never hardcoded!).
/// Verifies BOTH `claude-sonnet-5-5` and `claude-haiku-5-5` against local Anthropic proxy.
#[tokio::test]
async fn live_local_anthropic_proxy_streams_sonnet_and_haiku_when_env_test_present() {
    let env_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join(".env.test");
    if !env_path.exists() {
        return;
    }

    let raw = std::fs::read_to_string(&env_path).expect("read .env.test");
    let mut cfg = BTreeMap::new();
    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            cfg.insert(k.trim().to_string(), v.trim().to_string());
        }
    }

    let Some(base_url) = cfg.get("ANDROIDCODE_TEST_BASE_URL").cloned() else {
        return;
    };
    let Some(api_key) = cfg.get("ANDROIDCODE_TEST_API_KEY").cloned() else {
        return;
    };
    let models_str = cfg
        .get("ANDROIDCODE_TEST_MODELS")
        .cloned()
        .unwrap_or_else(|| "claude-sonnet-5-5,claude-haiku-5-5".into());

    let secrets = SecretStore::default();
    secrets.put("local_test_anthropic", api_key);
    let router = ProviderRouter::new(secrets).expect("router");

    for model in models_str.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (latency_ms, reply) = router
            .test_connectivity(
                Some("anthropic".into()),
                ZCodeApiType::AnthropicMessages,
                base_url.clone(),
                model.to_string(),
                AuthStrategy::ApiKey {
                    credential_ref: "local_test_anthropic".into(),
                },
                BTreeMap::new(),
            )
            .await
            .unwrap_or_else(|e| panic!("live proxy test failed for model {model}: {e}"));

        assert!(
            !reply.trim().is_empty(),
            "model {model} returned empty text (latency {latency_ms}ms)"
        );

        // Also verify real tool-calling SSE streaming works on the proxy!
        let tool_req = ProviderRequest {
            preset_id: Some("anthropic".into()),
            api_type: ZCodeApiType::AnthropicMessages,
            base_url: base_url.clone(),
            model: model.to_string(),
            auth: AuthStrategy::ApiKey {
                credential_ref: "local_test_anthropic".into(),
            },
            session_id: Some("live-tool-test".into()),
            system_prompt: "You must call the read_file tool for path README.md.".into(),
            messages: vec![CanonicalMessage {
                role: CanonicalRole::User,
                blocks: vec![CanonicalContentBlock::Text("Read README.md now.".into())],
            }],
            tools: vec![ToolSchema {
                name: "read_file".into(),
                description: "Read a file by relative path".into(),
                input_schema: json!({
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }),
            }],
            temperature: Some(0.0),
            max_output_tokens: Some(256),
            reasoning_effort: Some("disabled".into()),
            prompt_cache_enabled: false,
            extra_headers: BTreeMap::new(),
        };

        let mut rx = router.spawn_stream(tool_req, CancellationToken::new());
        let mut saw_done = false;
        while let Some(ev) = rx.recv().await {
            if let ProviderStreamItem::Done { .. } = ev.expect("stream item") {
                saw_done = true;
                break;
            }
        }
        assert!(saw_done, "model {model} stream did not complete cleanly");
    }
}
