//! Exact Anthropic Messages (`/v1/messages`) SSE streaming client with ZCode & DeepSeek compat:
//! - Dual auth headers (`x-api-key` + `Authorization: Bearer`)
//! - Prompt caching (`cache_control: {"type": "ephemeral"}`)
//! - Thinking blocks + `signature_delta` synthesis
//! - Pre-dispatch JSON tool-argument validation (`INVALID_TOOL_ARGUMENTS`)
//! - ZCode Restricted CEL `model-option-map` merge patch

use std::collections::BTreeMap;

use ac_ported_economizer::pricing::{
    normalize_provider_usage, ProviderPricingKind, TokenUsageBreakdown,
};
use ac_ported_zcode::{
    build_endpoint_url, build_request_headers, resolver::resolve_model_config, ZCodeApiType,
};
use eventsource_stream::Eventsource;
use futures::StreamExt;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    CanonicalContentBlock, CanonicalRole, FinishReason, ProviderError,
    ProviderRequest, ProviderStreamItem,
};

#[derive(Default)]
struct InFlightBlock {
    kind: String,
    id: String,
    name: String,
    args_buf: String,
    initial_input: Option<Value>,
    signature_buf: String,
    had_signature_delta: bool,
}

fn push_or_coalesce_anthropic_message(
    messages_out: &mut Vec<Value>,
    role: &str,
    mut blocks: Vec<Value>,
) {
    if blocks.is_empty() {
        return;
    }
    if let Some(last) = messages_out.last_mut() {
        if last.get("role").and_then(Value::as_str) == Some(role) {
            if let Some(arr) = last.get_mut("content").and_then(Value::as_array_mut) {
                arr.append(&mut blocks);
                if role == "user" {
                    arr.sort_by_key(|b| if b["type"] == "tool_result" { 0u8 } else { 1u8 });
                }
                return;
            }
        }
    }
    if role == "user" {
        blocks.sort_by_key(|b| if b["type"] == "tool_result" { 0u8 } else { 1u8 });
    }
    messages_out.push(json!({ "role": role, "content": blocks }));
}

/// Official Anthropic endpoints support `cache_control: {"type": "ephemeral"}` on `system`
/// blocks and `tools`. Many third-party or loopback Anthropic-compatible proxies mishandle
/// `cache_control` inside `system` arrays (dropping declared `tools` or rejecting the request),
/// so we only attach ephemeral cache markers when talking directly to Anthropic's API host.
pub fn supports_anthropic_prompt_cache(base_url: &str) -> bool {
    let trimmed = base_url.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(&trimmed);
    let authority = without_scheme.split('/').next().unwrap_or("");
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority)
        .split(':')
        .next()
        .unwrap_or("");
    host == "api.anthropic.com" || host.ends_with(".anthropic.com")
}

pub fn build_anthropic_payload(req: &ProviderRequest) -> Value {
    let resolved = resolve_model_config(
        req.preset_id.as_deref(),
        ZCodeApiType::AnthropicMessages,
        &req.base_url,
        &req.model,
        None,
    );

    let mut messages_out = Vec::new();
    for msg in &req.messages {
        match msg.role {
            CanonicalRole::User => {
                let mut blocks = Vec::new();
                for b in &msg.blocks {
                    match b {
                        CanonicalContentBlock::Text(t) => {
                            if !t.is_empty() {
                                blocks.push(json!({ "type": "text", "text": t }));
                            }
                        }
                        CanonicalContentBlock::ImageBase64 { media_type, data_b64 } => {
                            blocks.push(json!({
                                "type": "image",
                                "source": {
                                    "type": "base64",
                                    "media_type": media_type,
                                    "data": data_b64
                                }
                            }));
                        }
                        CanonicalContentBlock::ToolResult {
                            tool_use_id,
                            content,
                            is_error,
                        } => {
                            blocks.push(json!({
                                "type": "tool_result",
                                "tool_use_id": tool_use_id,
                                "content": content,
                                "is_error": is_error
                            }));
                        }
                        _ => {}
                    }
                }
                if !blocks.is_empty() {
                    // Place tool_result blocks FIRST per Anthropic/DeepSeek wire contract
                    // and coalesce consecutive user messages to uphold strict role alternation.
                    push_or_coalesce_anthropic_message(&mut messages_out, "user", blocks);
                }
            }
            CanonicalRole::Assistant => {
                let mut blocks = Vec::new();
                for b in &msg.blocks {
                    match b {
                        CanonicalContentBlock::Reasoning {
                            text,
                            signature: Some(sig),
                        } if !sig.is_empty() => {
                            blocks.push(json!({
                                "type": "thinking",
                                "thinking": text,
                                "signature": sig
                            }));
                        }
                        CanonicalContentBlock::Text(t) => {
                            if !t.is_empty() {
                                blocks.push(json!({ "type": "text", "text": t }));
                            }
                        }
                        CanonicalContentBlock::ToolCall { id, name, arguments } => {
                            let input: Value =
                                serde_json::from_str(arguments).unwrap_or_else(|_| json!({}));
                            blocks.push(json!({
                                "type": "tool_use",
                                "id": id,
                                "name": name,
                                "input": if input.is_object() { input } else { json!({}) }
                            }));
                        }
                        _ => {}
                    }
                }
                if !blocks.is_empty() {
                    push_or_coalesce_anthropic_message(&mut messages_out, "assistant", blocks);
                }
            }
            CanonicalRole::System => {}
        }
    }

    let max_tokens = req
        .max_output_tokens
        .unwrap_or(8192)
        .min(resolved.max_output_tokens.max(1024));

    let mut body = json!({
        "model": req.model,
        "max_tokens": max_tokens,
        "stream": true,
        "messages": messages_out,
    });

    let use_prompt_cache =
        req.prompt_cache_enabled && supports_anthropic_prompt_cache(&req.base_url);

    if !req.system_prompt.trim().is_empty() {
        if use_prompt_cache {
            body["system"] = json!([{
                "type": "text",
                "text": req.system_prompt,
                "cache_control": { "type": "ephemeral" }
            }]);
        } else {
            body["system"] = Value::String(req.system_prompt.clone());
        }
    }

    if !req.tools.is_empty() {
        let mut tool_defs: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "input_schema": t.input_schema
                })
            })
            .collect();
        if use_prompt_cache {
            if let Some(last) = tool_defs.last_mut() {
                last["cache_control"] = json!({ "type": "ephemeral" });
            }
        }
        body["tools"] = Value::Array(tool_defs);
    }

    if let Some(temp) = req.temperature {
        body["temperature"] = json!(temp);
    }

    // Apply ZCode Restricted CEL maxOutputTokens & reasoningLevel option maps
    crate::apply_model_option_maps(body, &resolved, max_tokens, req.reasoning_effort.as_deref())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnthropicRawUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cache_write_1h_tokens: u64,
}

impl AnthropicRawUsage {
    pub fn merge_from_json(&mut self, u: &Value) {
        if let Some(inp) = u.get("input_tokens").and_then(Value::as_u64) {
            if inp > 0 || self.input_tokens == 0 {
                self.input_tokens = inp;
            }
        }
        if let Some(cr) = u.get("cache_read_input_tokens").and_then(Value::as_u64) {
            if cr > 0 || self.cache_read_tokens == 0 {
                self.cache_read_tokens = cr;
            }
        }
        if let Some(cw) = u.get("cache_creation_input_tokens").and_then(Value::as_u64) {
            if cw > 0 || self.cache_write_tokens == 0 {
                self.cache_write_tokens = cw;
            }
        }
        if let Some(cc) = u.get("cache_creation") {
            let cw_1h = cc
                .get("ephemeral_1h_input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let cw_5m = cc
                .get("ephemeral_5m_input_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            if cw_1h > 0 {
                self.cache_write_1h_tokens = cw_1h;
            }
            let combined = cw_1h.saturating_add(cw_5m);
            if combined > self.cache_write_tokens {
                self.cache_write_tokens = combined;
            }
        }
        if let Some(out) = u.get("output_tokens").and_then(Value::as_u64) {
            self.output_tokens = out;
        }
    }

    pub fn into_normalized(self) -> TokenUsageBreakdown {
        normalize_provider_usage(
            ProviderPricingKind::Anthropic,
            self.input_tokens,
            self.cache_read_tokens,
            self.cache_write_tokens,
            self.cache_write_1h_tokens,
            self.output_tokens,
        )
    }
}

pub fn parse_anthropic_usage(u: &Value) -> TokenUsageBreakdown {
    let mut raw = AnthropicRawUsage::default();
    raw.merge_from_json(u);
    raw.into_normalized()
}

pub async fn stream_anthropic(
    client: &reqwest::Client,
    req: &ProviderRequest,
    api_key: &str,
    tx: mpsc::Sender<Result<ProviderStreamItem, ProviderError>>,
    cancel: CancellationToken,
) -> Result<(), ProviderError> {
    let (base_no_query, query_suffix) = match req.base_url.split_once('?') {
        Some((b, q)) => (b, Some(q)),
        None => (req.base_url.as_str(), None),
    };
    let mut url = build_endpoint_url(ZCodeApiType::AnthropicMessages, base_no_query, &req.model);
    if let Some(q) = query_suffix.filter(|s| !s.is_empty()) {
        if url.contains('?') {
            url.push('&');
        } else {
            url.push('?');
        }
        url.push_str(q);
    }
    let request_id = Uuid::now_v7().to_string();
    let mut headers = build_request_headers(
        ZCodeApiType::AnthropicMessages,
        base_no_query,
        api_key,
        req.session_id.as_deref(),
        &request_id,
        &req.extra_headers,
    );
    if matches!(req.auth, crate::AuthStrategy::OAuthPkce { .. }) {
        headers.retain(|k, _| !k.eq_ignore_ascii_case("x-api-key"));
    }
    let body = build_anthropic_payload(req);

    let mut builder = client.post(&url);
    for (k, v) in &headers {
        builder = builder.header(k, v);
    }

    let response = tokio::select! {
        _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
        res = builder.json(&body).send() => res.map_err(|e| ProviderError::Transport(e.to_string()))?,
    };

    let status = response.status();
    if !status.is_success() {
        let retry_after_ms = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .map(|secs| secs * 1000);
        let text = response.text().await.unwrap_or_default();
        return Err(classify_http_error(status.as_u16(), &text, retry_after_ms));
    }

    let mut sse = response.bytes_stream().eventsource();
    let mut blocks: BTreeMap<usize, InFlightBlock> = BTreeMap::new();
    let mut usage = AnthropicRawUsage::default();
    let mut finish_reason = FinishReason::Stop;
    let mut emitted_any_content = false;

    loop {
        let next_ev = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            item = sse.next() => item,
        };
        let Some(ev_res) = next_ev else {
            break;
        };
        let ev = match ev_res {
            Ok(e) => e,
            Err(e) => return Err(ProviderError::Transport(format!("SSE parse error: {e}"))),
        };
        if ev.data.trim().is_empty() || ev.data.trim() == "[DONE]" {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(&ev.data) else {
            continue;
        };
        let ev_type = val
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or(ev.event.as_str());

        match ev_type {
            "message_start" => {
                if let Some(u) = val.pointer("/message/usage") {
                    usage.merge_from_json(u);
                }
            }
            "content_block_start" => {
                let idx = val.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let cb = &val["content_block"];
                let btype = cb.get("type").and_then(Value::as_str).unwrap_or("");
                if btype == "tool_result" {
                    // ZCode compat: suppress non-standard assistant-side bare tool_result blocks
                    continue;
                }
                let mut blk = InFlightBlock {
                    kind: btype.to_string(),
                    ..Default::default()
                };
                if btype == "tool_use" {
                    blk.id = cb.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    blk.name = cb
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    if let Some(inp) = cb.get("input") {
                        if inp.as_object().is_some_and(|m| !m.is_empty()) {
                            blk.initial_input = Some(inp.clone());
                        }
                    }
                    emitted_any_content = true;
                    let _ = tx
                        .send(Ok(ProviderStreamItem::ToolCallDelta {
                            index: idx,
                            id: Some(blk.id.clone()),
                            name: Some(blk.name.clone()),
                            arguments_fragment: String::new(),
                        }))
                        .await;
                } else if btype == "thinking" {
                    if let Some(sig) = cb.get("signature").and_then(Value::as_str) {
                        blk.signature_buf.push_str(sig);
                    }
                }
                blocks.insert(idx, blk);
            }
            "content_block_delta" => {
                let idx = val.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let delta = &val["delta"];
                let dtype = delta.get("type").and_then(Value::as_str).unwrap_or("");
                match dtype {
                    "text_delta" => {
                        if let Some(t) = delta.get("text").and_then(Value::as_str) {
                            if !t.is_empty() {
                                emitted_any_content = true;
                                let _ = tx.send(Ok(ProviderStreamItem::TextDelta(t.to_string()))).await;
                            }
                        }
                    }
                    "thinking_delta" => {
                        if let Some(t) = delta.get("thinking").and_then(Value::as_str) {
                            if !t.is_empty() {
                                emitted_any_content = true;
                                let _ = tx
                                    .send(Ok(ProviderStreamItem::ReasoningDelta(t.to_string())))
                                    .await;
                            }
                        }
                    }
                    "signature_delta" => {
                        if let Some(sig) = delta.get("signature").and_then(Value::as_str) {
                            if let Some(blk) = blocks.get_mut(&idx) {
                                blk.had_signature_delta = true;
                                blk.signature_buf.push_str(sig);
                            }
                        }
                    }
                    "input_json_delta" => {
                        if let Some(frag) = delta.get("partial_json").and_then(Value::as_str) {
                            if let Some(blk) = blocks.get_mut(&idx) {
                                blk.args_buf.push_str(frag);
                            }
                            let _ = tx
                                .send(Ok(ProviderStreamItem::ToolCallDelta {
                                    index: idx,
                                    id: None,
                                    name: None,
                                    arguments_fragment: frag.to_string(),
                                }))
                                .await;
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let idx = val.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(blk) = blocks.get_mut(&idx) {
                    if blk.kind == "thinking" && !blk.signature_buf.is_empty() {
                        let _ = tx
                            .send(Ok(ProviderStreamItem::ReasoningSignature {
                                index: idx,
                                signature: blk.signature_buf.clone(),
                            }))
                            .await;
                    } else if blk.kind == "tool_use" && blk.args_buf.trim().is_empty() {
                        if let Some(inp) = blk.initial_input.take() {
                            let serialized = inp.to_string();
                            blk.args_buf.push_str(&serialized);
                            let _ = tx
                                .send(Ok(ProviderStreamItem::ToolCallDelta {
                                    index: idx,
                                    id: None,
                                    name: None,
                                    arguments_fragment: serialized,
                                }))
                                .await;
                        }
                    }
                }
            }
            "message_delta" => {
                if let Some(sr) = val.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    finish_reason = match sr {
                        "end_turn" | "stop_sequence" => FinishReason::Stop,
                        "max_tokens" => FinishReason::MaxTokens,
                        "tool_use" => FinishReason::ToolUse,
                        "refusal" => FinishReason::ContentRefused,
                        _ => FinishReason::Stop,
                    };
                }
                if let Some(u) = val.get("usage") {
                    usage.merge_from_json(u);
                }
            }
            "message_stop" => {
                break;
            }
            "error" => {
                let msg = val
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("Anthropic stream error");
                return Err(classify_http_error(400, msg, None));
            }
            _ => {}
        }
    }

    // Pre-dispatch tool argument JSON validation (from deepseek-harness translate.ts)
    if finish_reason != FinishReason::MaxTokens {
        for blk in blocks.values() {
            if blk.kind == "tool_use" && !blk.args_buf.trim().is_empty() {
                let parsed: Result<Value, _> = serde_json::from_str(&blk.args_buf);
                if !matches!(parsed, Ok(Value::Object(_))) {
                    return Err(ProviderError::InvalidToolArguments(format!(
                        "tool '{}' produced invalid JSON object arguments",
                        blk.name
                    )));
                }
            }
        }
    }

    if !emitted_any_content && finish_reason == FinishReason::Stop {
        return Err(ProviderError::EmptyResponse);
    }

    let norm = usage.into_normalized();
    let _ = tx.send(Ok(ProviderStreamItem::Usage(norm))).await;
    let _ = tx.send(Ok(ProviderStreamItem::Done { finish_reason })).await;
    Ok(())
}

pub fn classify_http_error(status: u16, body: &str, retry_after_ms: Option<u64>) -> ProviderError {
    let lower = body.to_ascii_lowercase();
    if lower.contains("context length")
        || lower.contains("context_window")
        || lower.contains("prompt is too long")
        || lower.contains("maximum context")
    {
        return ProviderError::ContextWindowExceeded(body.to_string());
    }
    match status {
        401 | 403 => ProviderError::Auth(format!("HTTP {status}: {body}")),
        429 => ProviderError::RateLimit {
            message: body.to_string(),
            retry_after_ms,
        },
        408 | 500..=599 => ProviderError::Server {
            status,
            message: body.to_string(),
        },
        _ => ProviderError::InvalidRequest(format!("HTTP {status}: {body}")),
    }
}
