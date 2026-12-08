//! 1:1 port of ZCode API wire normalization, auth headers, and provider-specific attribution.

use std::collections::BTreeMap;

use crate::resolver::ZCodeApiType;

pub const ANTHROPIC_API_VERSION: &str = "2023-06-01";
pub const OPENROUTER_TITLE: &str = "AndroidCode";
pub const OPENROUTER_CATEGORIES: &str = "programming-app";

/// Normalizes an Anthropic Messages base URL identically to ZCode `model-execution.ts:537-561`:
/// trims trailing slashes, appends `/v1` if pathname does not end with `/v1`, then appends `/messages`.
pub fn normalize_anthropic_messages_endpoint(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.to_ascii_lowercase().ends_with("/v1/messages") {
        return trimmed.to_string();
    }
    if trimmed.to_ascii_lowercase().ends_with("/v1") {
        format!("{trimmed}/messages")
    } else {
        format!("{trimmed}/v1/messages")
    }
}

/// Builds the full POST endpoint URL for any of the 5 ZCode API formats.
pub fn build_endpoint_url(api_type: ZCodeApiType, base_url: &str, model_id: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    match api_type {
        ZCodeApiType::AnthropicMessages => normalize_anthropic_messages_endpoint(trimmed),
        ZCodeApiType::OpenAiChatCompletions => {
            if trimmed.ends_with("/chat/completions") {
                trimmed.to_string()
            } else {
                format!("{trimmed}/chat/completions")
            }
        }
        ZCodeApiType::OpenAiResponses => {
            if trimmed.ends_with("/responses") {
                trimmed.to_string()
            } else {
                format!("{trimmed}/responses")
            }
        }
        ZCodeApiType::GoogleInteractions => {
            if trimmed.ends_with("/interactions") {
                trimmed.to_string()
            } else {
                format!("{trimmed}/interactions")
            }
        }
        ZCodeApiType::GoogleGenerativeAi => {
            format!("{trimmed}/models/{model_id}:streamGenerateContent?alt=sse")
        }
    }
}

/// Constructs exact per-provider request headers matching ZCode `model-execution.ts` +
/// `openrouter-attribution.ts` + `opencode-session.ts`.
pub fn build_request_headers(
    api_type: ZCodeApiType,
    base_url: &str,
    api_key: &str,
    session_id: Option<&str>,
    request_id: &str,
    custom_headers: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert("content-type".to_string(), "application/json".to_string());
    headers.insert("x-request-id".to_string(), request_id.to_string());
    if let Some(sid) = session_id {
        headers.insert("x-session-id".to_string(), sid.to_string());
    }

    let has_custom_auth = custom_headers
        .keys()
        .any(|k| k.eq_ignore_ascii_case("authorization"));

    match api_type {
        ZCodeApiType::AnthropicMessages => {
            headers.insert(
                "anthropic-version".to_string(),
                ANTHROPIC_API_VERSION.to_string(),
            );
            if !api_key.is_empty() {
                // ZCode sends BOTH x-api-key and Authorization: Bearer unless custom Authorization set
                headers.insert("x-api-key".to_string(), api_key.to_string());
                if !has_custom_auth {
                    headers.insert("authorization".to_string(), format!("Bearer {api_key}"));
                }
            }
        }
        ZCodeApiType::OpenAiChatCompletions | ZCodeApiType::OpenAiResponses => {
            if !api_key.is_empty() && !has_custom_auth {
                headers.insert("authorization".to_string(), format!("Bearer {api_key}"));
            }
        }
        ZCodeApiType::GoogleInteractions | ZCodeApiType::GoogleGenerativeAi => {
            if !api_key.is_empty() {
                headers.insert("x-goog-api-key".to_string(), api_key.to_string());
            }
        }
    }

    let lower_url = base_url.to_ascii_lowercase();
    if lower_url.contains("openrouter.ai") {
        headers.insert("x-openrouter-title".to_string(), OPENROUTER_TITLE.to_string());
        headers.insert(
            "x-openrouter-categories".to_string(),
            OPENROUTER_CATEGORIES.to_string(),
        );
    }
    if lower_url.contains("opencode.ai")
        && (lower_url.contains("/zen/go/v1") || lower_url.contains("/inference/go/"))
    {
        if let Some(sid) = session_id {
            headers.insert("x-opencode-session".to_string(), sid.to_string());
        }
    }

    // Apply user custom headers last with case-insensitive deduplication
    for (k, v) in custom_headers {
        let lk = k.to_ascii_lowercase();
        headers.insert(lk, v.clone());
    }

    headers
}
