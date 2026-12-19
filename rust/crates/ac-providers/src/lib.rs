pub mod anthropic;
pub mod gemini;
pub mod openai;
pub mod prefix_binding;

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use ac_ported_economizer::pricing::TokenUsageBreakdown;
use ac_ported_zcode::{
    cel::{evaluate_option_map, json_merge_patch},
    gated::merge_patch::apply_ordered_json_merge_patches,
    resolver::ResolvedModelConfig,
    ZCodeApiType,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

pub use prefix_binding::compute_prefix_digest;

/// Applies ZCode Restricted CEL `maxOutputTokens` and `reasoningLevel` option maps onto a
/// provider request payload using the gated ordered RFC 7396 merge-patch engine (falling back
/// to sequential merge patch only if a custom rule writes overlapping JSON paths).
pub(crate) fn apply_model_option_maps(
    mut body: Value,
    resolved: &ResolvedModelConfig,
    max_tokens: u64,
    reasoning_effort: Option<&str>,
) -> Value {
    let mut named_patches: Vec<Value> = Vec::new();
    let mut raw_patches: Vec<Value> = Vec::new();

    if !resolved.max_output_tokens_map_cel.is_empty() {
        let mut vars = HashMap::new();
        vars.insert("maxOutputTokens".to_string(), json!(max_tokens));
        if let Ok(patch) = evaluate_option_map(&resolved.max_output_tokens_map_cel, &vars) {
            if patch.as_object().is_some_and(|m| !m.is_empty()) {
                named_patches.push(json!({ "option": "maxOutputTokens", "patch": patch }));
                raw_patches.push(patch);
            }
        }
    }

    if let Some(effort) = reasoning_effort {
        if !resolved.reasoning_map_cel.is_empty() {
            let mut vars = HashMap::new();
            vars.insert(
                "reasoningLevel".to_string(),
                Value::String(effort.to_string()),
            );
            if let Ok(patch) = evaluate_option_map(&resolved.reasoning_map_cel, &vars) {
                if patch.as_object().is_some_and(|m| !m.is_empty()) {
                    named_patches.push(json!({ "option": "reasoningLevel", "patch": patch }));
                    raw_patches.push(patch);
                }
            }
        }
    }

    if named_patches.is_empty() {
        return body;
    }

    match apply_ordered_json_merge_patches(body.clone(), Value::Array(named_patches)) {
        Ok(merged) => merged,
        Err(_) => {
            for patch in &raw_patches {
                json_merge_patch(&mut body, patch);
            }
            body
        }
    }
}

pub const DEFAULT_MAX_RETRIES: u32 = 5;
pub const INITIAL_RETRY_DELAY_MS: u64 = 500;
pub const MAX_RETRY_DELAY_MS: u64 = 10_000;

#[derive(Debug, Error, Clone)]
pub enum ProviderError {
    #[error("authentication failed: {0}")]
    Auth(String),
    #[error("rate limited: {message}")]
    RateLimit {
        message: String,
        retry_after_ms: Option<u64>,
    },
    #[error("context window exceeded: {0}")]
    ContextWindowExceeded(String),
    #[error("server error (HTTP {status}): {message}")]
    Server { status: u16, message: String },
    #[error("transport error: {0}")]
    Transport(String),
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("model produced invalid tool JSON arguments: {0}")]
    InvalidToolArguments(String),
    #[error("model returned empty response")]
    EmptyResponse,
    #[error("request cancelled")]
    Cancelled,
    #[error("missing credential for ref: {0}")]
    MissingCredential(String),
}

impl ProviderError {
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimit { .. }
                | Self::Server { .. }
                | Self::Transport(_)
                | Self::InvalidToolArguments(_)
                | Self::EmptyResponse
        )
    }

    pub fn retry_after_ms(&self) -> Option<u64> {
        match self {
            Self::RateLimit { retry_after_ms, .. } => *retry_after_ms,
            _ => None,
        }
    }
}

/// Pluggable authentication strategy supporting BYOK API keys, custom headers, and
/// future GraphRAG-AI OAuth PKCE extraction (`ac-ported-graphrag`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AuthStrategy {
    ApiKey { credential_ref: String },
    OAuthPkce { credential_ref: String, refresh_ref: Option<String> },
    CustomHeader { header_name: String, credential_ref: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CanonicalRole {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CanonicalContentBlock {
    Text(String),
    Reasoning {
        text: String,
        signature: Option<String>,
    },
    ImageBase64 {
        media_type: String,
        data_b64: String,
    },
    ToolCall {
        id: String,
        name: String,
        arguments: String,
    },
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalMessage {
    pub role: CanonicalRole,
    pub blocks: Vec<CanonicalContentBlock>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSchema {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

#[derive(Debug, Clone)]
pub struct ProviderRequest {
    pub preset_id: Option<String>,
    pub api_type: ZCodeApiType,
    pub base_url: String,
    pub model: String,
    pub auth: AuthStrategy,
    pub session_id: Option<String>,
    pub system_prompt: String,
    pub messages: Vec<CanonicalMessage>,
    pub tools: Vec<ToolSchema>,
    pub temperature: Option<f32>,
    pub max_output_tokens: Option<u64>,
    pub reasoning_effort: Option<String>,
    pub prompt_cache_enabled: bool,
    pub extra_headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishReason {
    Stop,
    ToolUse,
    MaxTokens,
    ContentRefused,
}

#[derive(Debug, Clone)]
pub enum ProviderStreamItem {
    TextDelta(String),
    ReasoningDelta(String),
    ReasoningSignature { index: usize, signature: String },
    ToolCallDelta {
        index: usize,
        id: Option<String>,
        name: Option<String>,
        arguments_fragment: String,
    },
    Usage(TokenUsageBreakdown),
    Done { finish_reason: FinishReason },
}

/// Zeroized in-memory secret vault fed strictly from Android Keystore / runtime memory.
#[derive(Clone, Default)]
pub struct SecretStore {
    inner: Arc<RwLock<BTreeMap<String, Zeroizing<String>>>>,
}

impl SecretStore {
    pub fn put(&self, key_ref: &str, secret: String) {
        if let Ok(mut map) = self.inner.write() {
            map.insert(key_ref.to_string(), Zeroizing::new(secret));
        }
    }

    pub fn delete(&self, key_ref: &str) {
        if let Ok(mut map) = self.inner.write() {
            map.remove(key_ref);
        }
    }

    pub fn get(&self, key_ref: &str) -> Option<Zeroizing<String>> {
        self.inner.read().ok()?.get(key_ref).cloned()
    }

    pub fn contains(&self, key_ref: &str) -> bool {
        self.inner
            .read()
            .map(|m| m.contains_key(key_ref))
            .unwrap_or(false)
    }
}

/// Dynamic OAuth credential material resolved right before dispatching a provider request.
/// Enables automatic token refresh, short-lived Copilot bearer minting, RFC 9449 DPoP proofs,
/// and per-account transport headers (`chatgpt-account-id`, `X-Msh-*`, `x-ac-gcp-project-id`).
#[derive(Debug, Clone)]
pub struct ResolvedOAuthCredential {
    pub bearer_token: Zeroizing<String>,
    pub extra_headers: BTreeMap<String, String>,
    pub base_url_override: Option<String>,
}

pub trait CredentialResolver: Send + Sync {
    fn resolve_oauth_credential<'a>(
        &'a self,
        credential_ref: &'a str,
        target_url: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<Option<ResolvedOAuthCredential>, ProviderError>,
                > + Send
                + 'a,
        >,
    >;
}

#[derive(Clone)]
pub struct ProviderRouter {
    client: Arc<RwLock<reqwest::Client>>,
    secrets: SecretStore,
    credential_resolver: Arc<RwLock<Option<Arc<dyn CredentialResolver>>>>,
    max_retries: u32,
}

impl ProviderRouter {
    pub fn new(secrets: SecretStore) -> Result<Self, ProviderError> {
        let client = Self::build_http_client(&[])?;
        Ok(Self {
            client: Arc::new(RwLock::new(client)),
            secrets,
            credential_resolver: Arc::new(RwLock::new(None)),
            max_retries: DEFAULT_MAX_RETRIES,
        })
    }

    pub fn set_credential_resolver(&self, resolver: Arc<dyn CredentialResolver>) {
        if let Ok(mut guard) = self.credential_resolver.write() {
            *guard = Some(resolver);
        }
    }

    pub fn secrets(&self) -> &SecretStore {
        &self.secrets
    }

    /// Rebuilds the shared TLS client merging Mozilla `webpki-roots` with Android `AndroidCAStore`
    /// DER certificates pushed at `:core` startup (ADR-07: Android 14+ APEX + corporate proxy safe).
    pub fn update_platform_ca_certs_der(&self, certs_der: &[Vec<u8>]) -> Result<usize, ProviderError> {
        let client = Self::build_http_client(certs_der)?;
        if let Ok(mut guard) = self.client.write() {
            *guard = client;
        }
        Ok(certs_der.len())
    }

    fn build_http_client(extra_der_certs: &[Vec<u8>]) -> Result<reqwest::Client, ProviderError> {
        // Android 16 KB NDK cross-compilation deliberately uses `ring` (zero CMake/Go/NASM toolchain deps).
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut builder = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(20))
            .read_timeout(Duration::from_secs(300))
            .pool_idle_timeout(Duration::from_secs(90))
            .use_rustls_tls();

        for der in extra_der_certs {
            if let Ok(cert) = reqwest::Certificate::from_der(der) {
                builder = builder.add_root_certificate(cert);
            }
        }

        builder
            .build()
            .map_err(|e| ProviderError::Transport(format!("build reqwest client: {e}")))
    }

    fn resolve_secret(&self, auth: &AuthStrategy) -> Result<Zeroizing<String>, ProviderError> {
        let cred_ref = match auth {
            AuthStrategy::ApiKey { credential_ref }
            | AuthStrategy::OAuthPkce { credential_ref, .. }
            | AuthStrategy::CustomHeader { credential_ref, .. } => credential_ref,
        };
        self.secrets
            .get(cred_ref)
            .ok_or_else(|| ProviderError::MissingCredential(cred_ref.clone()))
    }

    /// Streams completion items over an async channel with exponential backoff + `Retry-After`
    /// retries on transient/retryable errors before output is committed.
    pub fn spawn_stream(
        &self,
        mut req: ProviderRequest,
        cancel: CancellationToken,
    ) -> mpsc::Receiver<Result<ProviderStreamItem, ProviderError>> {
        let (tx, rx) = mpsc::channel(128);
        let router = self.clone();

        tokio::spawn(async move {
            let mut resolved_oauth = None;
            if let AuthStrategy::OAuthPkce {
                ref credential_ref, ..
            } = req.auth
            {
                let resolver = router
                    .credential_resolver
                    .read()
                    .ok()
                    .and_then(|guard| guard.clone());
                if let Some(resolver) = resolver {
                    match resolver
                        .resolve_oauth_credential(credential_ref, &req.base_url)
                        .await
                    {
                        Ok(opt) => resolved_oauth = opt,
                        Err(e) => {
                            let _ = tx.send(Err(e)).await;
                            return;
                        }
                    }
                }
            }

            let api_key = if let Some(resolved) = resolved_oauth {
                if let Some(url_override) = resolved.base_url_override {
                    if !url_override.trim().is_empty() {
                        req.base_url = url_override;
                    }
                }
                for (k, v) in resolved.extra_headers {
                    req.extra_headers.insert(k, v);
                }
                resolved.bearer_token
            } else {
                match router.resolve_secret(&req.auth) {
                    Ok(k) => k,
                    Err(e) => {
                        let _ = tx.send(Err(e)).await;
                        return;
                    }
                }
            };

            let maybe_client = router.client.read().ok().map(|c| c.clone());
            let client = match maybe_client {
                Some(c) => c,
                None => {
                    let _ = tx
                        .send(Err(ProviderError::Transport("client lock poisoned".into())))
                        .await;
                    return;
                }
            };

            let mut attempt = 0u32;
            loop {
                attempt += 1;
                let res = match req.api_type {
                    ZCodeApiType::AnthropicMessages => {
                        anthropic::stream_anthropic(&client, &req, &api_key, tx.clone(), cancel.clone())
                            .await
                    }
                    ZCodeApiType::OpenAiChatCompletions => {
                        openai::stream_openai_chat(&client, &req, &api_key, tx.clone(), cancel.clone())
                            .await
                    }
                    ZCodeApiType::OpenAiResponses => {
                        openai::stream_openai_responses(
                            &client,
                            &req,
                            &api_key,
                            tx.clone(),
                            cancel.clone(),
                        )
                        .await
                    }
                    ZCodeApiType::GoogleGenerativeAi | ZCodeApiType::GoogleInteractions => {
                        gemini::stream_gemini(&client, &req, &api_key, tx.clone(), cancel.clone())
                            .await
                    }
                };

                match res {
                    Ok(()) => return,
                    Err(err) if err.is_retryable() && attempt <= router.max_retries => {
                        let exp_ms = INITIAL_RETRY_DELAY_MS
                            .saturating_mul(1u64 << (attempt - 1).min(6))
                            .min(MAX_RETRY_DELAY_MS);
                        let delay_ms = err
                            .retry_after_ms()
                            .filter(|&ra| ra <= MAX_RETRY_DELAY_MS)
                            .unwrap_or(exp_ms);
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                let _ = tx.send(Err(ProviderError::Cancelled)).await;
                                return;
                            }
                            _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                        }
                    }
                    Err(err) => {
                        let _ = tx.send(Err(err)).await;
                        return;
                    }
                }
            }
        });

        rx
    }

    /// Runs a minimal real connectivity probe (matching ZCode `providerSettingsConnectivity.ts`).
    pub async fn test_connectivity(
        &self,
        preset_id: Option<String>,
        api_type: ZCodeApiType,
        base_url: String,
        model: String,
        auth: AuthStrategy,
        extra_headers: BTreeMap<String, String>,
    ) -> Result<(u64, String), ProviderError> {
        let started = Instant::now();
        let req = ProviderRequest {
            preset_id,
            api_type,
            base_url,
            model: model.clone(),
            auth,
            session_id: Some("connectivity-probe".into()),
            system_prompt: "Reply with OK.".into(),
            messages: vec![CanonicalMessage {
                role: CanonicalRole::User,
                blocks: vec![CanonicalContentBlock::Text("Reply with the single word OK.".into())],
            }],
            tools: Vec::new(),
            temperature: Some(0.0),
            max_output_tokens: Some(32),
            reasoning_effort: Some("disabled".into()),
            prompt_cache_enabled: false,
            extra_headers,
        };

        let mut rx = self.spawn_stream(req, CancellationToken::new());
        let mut reply = String::new();
        while let Some(item) = rx.recv().await {
            match item? {
                ProviderStreamItem::TextDelta(t) => reply.push_str(&t),
                ProviderStreamItem::Done { .. } => break,
                _ => {}
            }
        }
        Ok((started.elapsed().as_millis() as u64, reply))
    }
}
