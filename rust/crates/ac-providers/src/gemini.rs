//! Google Gemini SSE (`streamGenerateContent?alt=sse`) client.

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
    CanonicalContentBlock, CanonicalRole, FinishReason, ProviderError, ProviderRequest,
    ProviderStreamItem,
};

pub fn build_gemini_payload(req: &ProviderRequest) -> Value {
    let api_type = match req.api_type {
        ZCodeApiType::GoogleInteractions => ZCodeApiType::GoogleInteractions,
        _ => ZCodeApiType::GoogleGenerativeAi,
    };
    let resolved = resolve_model_config(
        req.preset_id.as_deref(),
        api_type,
        &req.base_url,
        &req.model,
        None,
    );

    let mut contents = Vec::new();
    for msg in &req.messages {
        let role = match msg.role {
            CanonicalRole::User => "user",
            CanonicalRole::Assistant => "model",
            CanonicalRole::System => continue,
        };
        let mut parts = Vec::new();
        for b in &msg.blocks {
            match b {
                CanonicalContentBlock::Text(t) => parts.push(json!({ "text": t })),
                CanonicalContentBlock::ImageBase64 {
                    media_type,
                    data_b64,
                } => parts.push(json!({
                    "inlineData": {
                        "mimeType": media_type,
                        "data": data_b64
                    }
                })),
                CanonicalContentBlock::ToolCall { name, arguments, .. } => {
                    let args: Value =
                        serde_json::from_str(arguments).unwrap_or_else(|_| json!({}));
                    parts.push(json!({ "functionCall": { "name": name, "args": args } }));
                }
                CanonicalContentBlock::ToolResult {
                    tool_use_id,
                    content,
                    ..
                } => {
                    parts.push(json!({
                        "functionResponse": {
                            "name": tool_use_id,
                            "response": { "output": content }
                        }
                    }));
                }
                _ => {}
            }
        }
        if !parts.is_empty() {
            contents.push(json!({ "role": role, "parts": parts }));
        }
    }

    let max_tokens = req
        .max_output_tokens
        .unwrap_or(8192)
        .min(resolved.max_output_tokens.max(1024));

    let mut gen_cfg = json!({
        "maxOutputTokens": max_tokens
    });
    if let Some(temp) = req.temperature {
        gen_cfg["temperature"] = json!(temp);
    }

    let mut body = json!({
        "contents": contents,
        "generationConfig": gen_cfg
    });
    if !req.system_prompt.trim().is_empty() {
        body["systemInstruction"] = json!({ "parts": [{ "text": req.system_prompt }] });
    }
    if !req.tools.is_empty() {
        let decls: Vec<Value> = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "parameters": t.input_schema
                })
            })
            .collect();
        body["tools"] = json!([{ "functionDeclarations": decls }]);
    }

    let mut body =
        crate::apply_model_option_maps(body, &resolved, max_tokens, req.reasoning_effort.as_deref());

    if let Some(effort) = req.reasoning_effort.as_deref() {
        if body.pointer("/generationConfig/thinkingConfig").is_none()
            && body.pointer("/generation_config/thinking_level").is_none()
        {
            if matches!(effort, "disabled" | "none" | "off") {
                body["generationConfig"]["thinkingConfig"] = json!({ "thinkingBudget": 0 });
            } else {
                let level = if effort == "enabled" { "high" } else { effort };
                body["generationConfig"]["thinkingConfig"] = json!({
                    "thinkingLevel": level,
                    "includeThoughts": true
                });
            }
        }
    }

    body
}

pub async fn stream_gemini(
    client: &reqwest::Client,
    req: &ProviderRequest,
    api_key: &str,
    tx: mpsc::Sender<Result<ProviderStreamItem, ProviderError>>,
    cancel: CancellationToken,
) -> Result<(), ProviderError> {
    let url = build_endpoint_url(ZCodeApiType::GoogleGenerativeAi, &req.base_url, &req.model);
    let request_id = Uuid::now_v7().to_string();
    let headers = build_request_headers(
        ZCodeApiType::GoogleGenerativeAi,
        &req.base_url,
        api_key,
        req.session_id.as_deref(),
        &request_id,
        &req.extra_headers,
    );

    let body = build_gemini_payload(req);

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
    let mut call_counter = 0usize;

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

        if let Some(parts) = val.pointer("/candidates/0/content/parts").and_then(Value::as_array) {
            for part in parts {
                if let Some(t) = part.get("text").and_then(Value::as_str) {
                    if part.get("thought").and_then(Value::as_bool) == Some(true) {
                        let _ = tx
                            .send(Ok(ProviderStreamItem::ReasoningDelta(t.to_string())))
                            .await;
                    } else if !t.is_empty() {
                        let _ = tx.send(Ok(ProviderStreamItem::TextDelta(t.to_string()))).await;
                    }
                }
                if let Some(fc) = part.get("functionCall") {
                    let name = fc.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    let args = fc
                        .get("args")
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "{}".to_string());
                    let idx = call_counter;
                    call_counter += 1;
                    finish_reason = FinishReason::ToolUse;
                    let _ = tx
                        .send(Ok(ProviderStreamItem::ToolCallDelta {
                            index: idx,
                            id: Some(format!("gemini_call_{idx}")),
                            name: Some(name),
                            arguments_fragment: args,
                        }))
                        .await;
                }
            }
        }

        if let Some(u) = val.get("usageMetadata") {
            let inp = u
                .get("promptTokenCount")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let out = u
                .get("candidatesTokenCount")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let cached = u
                .get("cachedContentTokenCount")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let norm =
                normalize_provider_usage(ProviderPricingKind::Gemini, inp, cached, 0, 0, out);
            let _ = tx.send(Ok(ProviderStreamItem::Usage(norm))).await;
        }
    }

    let _ = tx.send(Ok(ProviderStreamItem::Done { finish_reason })).await;
    Ok(())
}
