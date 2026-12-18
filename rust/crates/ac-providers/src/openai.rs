//! OpenAI Chat Completions (`/chat/completions`) and Responses (`/responses`) SSE streaming clients
//! conforming to ZCode's `model-execution.ts` (including `store: false` and `include_usage: true`).

use ac_ported_economizer::pricing::{normalize_provider_usage, ProviderPricingKind};
use ac_ported_zcode::{
    build_endpoint_url, build_request_headers, resolver::resolve_model_config, ZCodeApiType,
};
use eventsource_stream::Eventsource;
use futures::StreamExt;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::anthropic::classify_http_error;
use crate::{
    CanonicalContentBlock, CanonicalMessage, CanonicalRole, FinishReason, ProviderError,
    ProviderRequest, ProviderStreamItem,
};

pub fn build_openai_chat_payload(req: &ProviderRequest) -> Value {
    let resolved = resolve_model_config(
        req.preset_id.as_deref(),
        ZCodeApiType::OpenAiChatCompletions,
        &req.base_url,
        &req.model,
        None,
    );

    let mut messages = Vec::new();
    if !req.system_prompt.trim().is_empty() {
        messages.push(json!({ "role": "system", "content": req.system_prompt }));
    }
    for msg in &req.messages {
        append_openai_chat_message(&mut messages, msg);
    }

    let max_tokens = req
        .max_output_tokens
        .unwrap_or(8192)
        .min(resolved.max_output_tokens.max(1024));

    let mut body = json!({
        "model": req.model,
        "messages": messages,
        "stream": true,
        "stream_options": { "include_usage": true },
        "max_completion_tokens": max_tokens,
    });

    if let Some(temp) = req.temperature {
        body["temperature"] = json!(temp);
    }

    if !req.tools.is_empty() {
        let tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "function": {
                        "name": t.name,
                        "description": t.description,
                        "parameters": t.input_schema
                    }
                })
            })
            .collect();
        body["tools"] = Value::Array(tools);
    }

    let mut body =
        crate::apply_model_option_maps(body, &resolved, max_tokens, req.reasoning_effort.as_deref());

    if let Some(effort) = req.reasoning_effort.as_deref() {
        if effort != "disabled"
            && effort != "none"
            && effort != "off"
            && body.get("reasoning_effort").is_none()
            && body.get("reasoning").is_none()
        {
            body["reasoning_effort"] = Value::String(effort.to_string());
        }
    }

    body
}

pub async fn stream_openai_chat(
    client: &reqwest::Client,
    req: &ProviderRequest,
    api_key: &str,
    tx: mpsc::Sender<Result<ProviderStreamItem, ProviderError>>,
    cancel: CancellationToken,
) -> Result<(), ProviderError> {
    let url = build_endpoint_url(ZCodeApiType::OpenAiChatCompletions, &req.base_url, &req.model);
    let request_id = Uuid::now_v7().to_string();
    let headers = build_request_headers(
        ZCodeApiType::OpenAiChatCompletions,
        &req.base_url,
        api_key,
        req.session_id.as_deref(),
        &request_id,
        &req.extra_headers,
    );

    let body = build_openai_chat_payload(req);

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
        let text = response.text().await.unwrap_or_default();
        return Err(classify_http_error(status.as_u16(), &text, None));
    }

    let mut sse = response.bytes_stream().eventsource();
    let mut finish_reason = FinishReason::Stop;

    loop {
        let next_ev = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            item = sse.next() => item,
        };
        let Some(ev_res) = next_ev else {
            break;
        };
        let ev = ev_res.map_err(|e| ProviderError::Transport(e.to_string()))?;
        let raw = ev.data.trim();
        if raw.is_empty() || raw == "[DONE]" {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(raw) else {
            continue;
        };

        if let Some(u) = val.get("usage") {
            let prompt_toks = u.get("prompt_tokens").and_then(Value::as_u64).unwrap_or(0);
            let completion_toks = u
                .get("completion_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let cached = u
                .pointer("/prompt_tokens_details/cached_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let norm = normalize_provider_usage(
                ProviderPricingKind::OpenAi,
                prompt_toks,
                cached,
                0,
                0,
                completion_toks,
            );
            let _ = tx.send(Ok(ProviderStreamItem::Usage(norm))).await;
        }

        if let Some(choice) = val.pointer("/choices/0") {
            let delta = &choice["delta"];
            if let Some(r) = delta.get("reasoning_content").and_then(Value::as_str) {
                if !r.is_empty() {
                    let _ = tx
                        .send(Ok(ProviderStreamItem::ReasoningDelta(r.to_string())))
                        .await;
                }
            }
            if let Some(c) = delta.get("content").and_then(Value::as_str) {
                if !c.is_empty() {
                    let _ = tx.send(Ok(ProviderStreamItem::TextDelta(c.to_string()))).await;
                }
            }
            if let Some(tcs) = delta.get("tool_calls").and_then(Value::as_array) {
                for tc in tcs {
                    let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let id = tc.get("id").and_then(Value::as_str).map(ToString::to_string);
                    let name = tc
                        .pointer("/function/name")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    let frag = tc
                        .pointer("/function/arguments")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let _ = tx
                        .send(Ok(ProviderStreamItem::ToolCallDelta {
                            index: idx,
                            id,
                            name,
                            arguments_fragment: frag,
                        }))
                        .await;
                }
            }
            if let Some(fr) = choice.get("finish_reason").and_then(Value::as_str) {
                finish_reason = match fr {
                    "length" => FinishReason::MaxTokens,
                    "tool_calls" => FinishReason::ToolUse,
                    "content_filter" => FinishReason::ContentRefused,
                    _ => FinishReason::Stop,
                };
            }
        }
    }

    let _ = tx.send(Ok(ProviderStreamItem::Done { finish_reason })).await;
    Ok(())
}

pub fn build_openai_responses_payload(req: &ProviderRequest) -> Value {
    let resolved = resolve_model_config(
        req.preset_id.as_deref(),
        ZCodeApiType::OpenAiResponses,
        &req.base_url,
        &req.model,
        None,
    );

    let mut input = Vec::new();
    for msg in &req.messages {
        let role = match msg.role {
            CanonicalRole::User => "user",
            CanonicalRole::Assistant => "assistant",
            CanonicalRole::System => "developer",
        };
        let mut text_joined = String::new();
        let mut images: Vec<(&str, &str)> = Vec::new();
        for b in &msg.blocks {
            match b {
                CanonicalContentBlock::Text(t) => text_joined.push_str(t),
                CanonicalContentBlock::ImageBase64 {
                    media_type,
                    data_b64,
                } => images.push((media_type.as_str(), data_b64.as_str())),
                CanonicalContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } => {
                    input.push(json!({
                        "type": "function_call_output",
                        "call_id": tool_use_id,
                        "output": content
                    }));
                }
                CanonicalContentBlock::ToolCall { id, name, arguments } => {
                    input.push(json!({
                        "type": "function_call",
                        "call_id": id,
                        "name": name,
                        "arguments": arguments
                    }));
                }
                _ => {}
            }
        }
        if !images.is_empty() {
            let mut parts = Vec::new();
            if !text_joined.is_empty() {
                parts.push(json!({ "type": "input_text", "text": text_joined }));
            }
            for (mt, b64) in images {
                parts.push(json!({
                    "type": "input_image",
                    "image_url": format!("data:{mt};base64,{b64}")
                }));
            }
            input.push(json!({ "role": role, "content": parts }));
        } else if !text_joined.is_empty() {
            input.push(json!({ "role": role, "content": text_joined }));
        }
    }

    let max_tokens = req
        .max_output_tokens
        .unwrap_or(8192)
        .min(resolved.max_output_tokens.max(1024));

    // ZCode stateless contract: always send store: false
    let mut body = json!({
        "model": req.model,
        "instructions": req.system_prompt,
        "input": input,
        "stream": true,
        "store": false,
        "max_output_tokens": max_tokens,
    });

    if let Some(temp) = req.temperature {
        body["temperature"] = json!(temp);
    }

    if !req.tools.is_empty() {
        let tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "name": t.name,
                    "description": t.description,
                    "parameters": t.input_schema
                })
            })
            .collect();
        body["tools"] = Value::Array(tools);
    }

    let mut body =
        crate::apply_model_option_maps(body, &resolved, max_tokens, req.reasoning_effort.as_deref());

    if let Some(effort) = req.reasoning_effort.as_deref() {
        if effort != "disabled" && effort != "none" && effort != "off" {
            if body.get("reasoning").is_none() {
                body["reasoning"] = json!({ "effort": effort });
            }
            if body.get("include").is_none() {
                body["include"] = json!(["reasoning.encrypted_content"]);
            }
        }
    }

    body
}

pub async fn stream_openai_responses(
    client: &reqwest::Client,
    req: &ProviderRequest,
    api_key: &str,
    tx: mpsc::Sender<Result<ProviderStreamItem, ProviderError>>,
    cancel: CancellationToken,
) -> Result<(), ProviderError> {
    let url = build_endpoint_url(ZCodeApiType::OpenAiResponses, &req.base_url, &req.model);
    let request_id = Uuid::now_v7().to_string();
    let headers = build_request_headers(
        ZCodeApiType::OpenAiResponses,
        &req.base_url,
        api_key,
        req.session_id.as_deref(),
        &request_id,
        &req.extra_headers,
    );

    let body = build_openai_responses_payload(req);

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
        let text = response.text().await.unwrap_or_default();
        return Err(classify_http_error(status.as_u16(), &text, None));
    }

    let mut sse = response.bytes_stream().eventsource();
    let mut finish_reason = FinishReason::Stop;

    loop {
        let next_ev = tokio::select! {
            _ = cancel.cancelled() => return Err(ProviderError::Cancelled),
            item = sse.next() => item,
        };
        let Some(ev_res) = next_ev else {
            break;
        };
        let ev = ev_res.map_err(|e| ProviderError::Transport(e.to_string()))?;
        let Ok(val) = serde_json::from_str::<Value>(ev.data.trim()) else {
            continue;
        };
        let ty = val.get("type").and_then(Value::as_str).unwrap_or("");
        match ty {
            "response.output_text.delta" => {
                if let Some(d) = val.get("delta").and_then(Value::as_str) {
                    let _ = tx.send(Ok(ProviderStreamItem::TextDelta(d.to_string()))).await;
                }
            }
            "response.reasoning_summary_text.delta" => {
                if let Some(d) = val.get("delta").and_then(Value::as_str) {
                    let _ = tx
                        .send(Ok(ProviderStreamItem::ReasoningDelta(d.to_string())))
                        .await;
                }
            }
            "response.output_item.added" => {
                if val.pointer("/item/type").and_then(Value::as_str) == Some("function_call") {
                    let idx = val
                        .get("output_index")
                        .and_then(Value::as_u64)
                        .unwrap_or(0) as usize;
                    let id = val
                        .pointer("/item/call_id")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    let name = val
                        .pointer("/item/name")
                        .and_then(Value::as_str)
                        .map(ToString::to_string);
                    finish_reason = FinishReason::ToolUse;
                    let _ = tx
                        .send(Ok(ProviderStreamItem::ToolCallDelta {
                            index: idx,
                            id,
                            name,
                            arguments_fragment: String::new(),
                        }))
                        .await;
                }
            }
            "response.function_call_arguments.delta" => {
                let idx = val
                    .get("output_index")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize;
                let frag = val
                    .get("delta")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let _ = tx
                    .send(Ok(ProviderStreamItem::ToolCallDelta {
                        index: idx,
                        id: None,
                        name: None,
                        arguments_fragment: frag,
                    }))
                    .await;
            }
            "response.completed" => {
                if let Some(u) = val.pointer("/response/usage") {
                    let inp = u.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                    let out = u.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
                    let cached = u
                        .pointer("/input_tokens_details/cached_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let norm = normalize_provider_usage(
                        ProviderPricingKind::OpenAi,
                        inp,
                        cached,
                        0,
                        0,
                        out,
                    );
                    let _ = tx.send(Ok(ProviderStreamItem::Usage(norm))).await;
                }
            }
            _ => {}
        }
    }

    let _ = tx.send(Ok(ProviderStreamItem::Done { finish_reason })).await;
    Ok(())
}

fn append_openai_chat_message(out: &mut Vec<Value>, msg: &CanonicalMessage) {
    match msg.role {
        CanonicalRole::User => {
            let mut text = String::new();
            let mut images: Vec<(&str, &str)> = Vec::new();
            for b in &msg.blocks {
                match b {
                    CanonicalContentBlock::ToolResult {
                        tool_use_id,
                        content,
                        ..
                    } => {
                        out.push(json!({
                            "role": "tool",
                            "tool_call_id": tool_use_id,
                            "content": content
                        }));
                    }
                    CanonicalContentBlock::Text(t) => text.push_str(t),
                    CanonicalContentBlock::ImageBase64 {
                        media_type,
                        data_b64,
                    } => images.push((media_type.as_str(), data_b64.as_str())),
                    _ => {}
                }
            }
            if !images.is_empty() {
                let mut parts = Vec::new();
                if !text.is_empty() {
                    parts.push(json!({ "type": "text", "text": text }));
                }
                for (mt, b64) in images {
                    parts.push(json!({
                        "type": "image_url",
                        "image_url": { "url": format!("data:{mt};base64,{b64}") }
                    }));
                }
                out.push(json!({ "role": "user", "content": parts }));
            } else if !text.is_empty() {
                out.push(json!({ "role": "user", "content": text }));
            }
        }
        CanonicalRole::Assistant => {
            let mut text = String::new();
            let mut tool_calls = Vec::new();
            for b in &msg.blocks {
                match b {
                    CanonicalContentBlock::Text(t) => text.push_str(t),
                    CanonicalContentBlock::ToolCall { id, name, arguments } => {
                        tool_calls.push(json!({
                            "id": id,
                            "type": "function",
                            "function": { "name": name, "arguments": arguments }
                        }));
                    }
                    _ => {}
                }
            }
            let mut obj = json!({ "role": "assistant" });
            if !text.is_empty() {
                obj["content"] = Value::String(text);
            }
            if !tool_calls.is_empty() {
                obj["tool_calls"] = Value::Array(tool_calls);
            }
            out.push(obj);
        }
        CanonicalRole::System => {}
    }
}
