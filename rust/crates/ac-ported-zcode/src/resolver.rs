//! 1:1 port of ZCode 5-layer provider catalog and model config sparse-overlay resolver.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const BUILTIN_CATALOG_JSON: &str = include_str!("../data/zcode-builtin-byok.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZCodeApiType {
    #[serde(rename = "anthropic-messages")]
    AnthropicMessages,
    #[serde(rename = "openai-chat-completions")]
    OpenAiChatCompletions,
    #[serde(rename = "openai-responses")]
    OpenAiResponses,
    #[serde(rename = "google-interactions")]
    GoogleInteractions,
    #[serde(rename = "google-generative-ai")]
    GoogleGenerativeAi,
}

impl ZCodeApiType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AnthropicMessages => "anthropic-messages",
            Self::OpenAiChatCompletions => "openai-chat-completions",
            Self::OpenAiResponses => "openai-responses",
            Self::GoogleInteractions => "google-interactions",
            Self::GoogleGenerativeAi => "google-generative-ai",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRule {
    pub template_id: String,
    #[serde(default)]
    pub template_name_map: HashMap<String, String>,
    pub config: TemplateRuleConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRuleConfig {
    #[serde(default)]
    pub access: Value,
    pub api: TemplateApiConfig,
    #[serde(default)]
    pub builtin_model_ids: Vec<String>,
    #[serde(default)]
    pub logo: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateApiConfig {
    #[serde(rename = "type")]
    pub api_type: ZCodeApiType,
    pub base_url: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRule {
    pub model_match: String,
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelApiRule {
    pub model_match: String,
    pub api_type_match: String,
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSiteRule {
    pub model_match: String,
    pub base_url_match: String,
    #[serde(default)]
    pub api_type_match: Option<String>,
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateModelRule {
    pub template_id: String,
    pub model_id: String,
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZCodeCatalogRoot {
    pub schema_version: u32,
    pub revision: u32,
    pub config: ZCodeCatalogConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZCodeCatalogConfig {
    pub provider_config_rules: ProviderConfigRules,
    pub model_config_rules: ModelConfigRules,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfigRules {
    pub template_rules: Vec<TemplateRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelConfigRules {
    pub model_rules: Vec<ModelRule>,
    pub model_api_rules: Vec<ModelApiRule>,
    pub provider_site_rules: Vec<ProviderSiteRule>,
    pub template_model_rules: Vec<TemplateModelRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedModelConfig {
    pub model_id: String,
    pub enabled: bool,
    pub context_window: u64,
    pub max_output_tokens: u64,
    pub supports_image: bool,
    pub supports_video: bool,
    pub supports_audio: bool,
    pub supports_pdf: bool,
    pub supports_tool_call: bool,
    pub supports_json_schema_output: bool,
    pub supports_native_web_search: bool,
    pub supports_mid_conversation_system: bool,
    pub requires_mfjs_tool_schema: bool,
    pub reasoning_levels: Vec<String>,
    pub reasoning_map_cel: String,
    pub max_output_tokens_map_cel: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedProviderTemplate {
    pub template_id: String,
    pub display_name: String,
    pub group: String,
    pub api_type: ZCodeApiType,
    pub base_url: String,
    pub api_key_management_url: String,
    pub logo_key: String,
    pub models: Vec<ResolvedModelConfig>,
}

struct CompiledCatalog {
    root: ZCodeCatalogRoot,
    model_rule_res: Vec<Option<Regex>>,
    model_api_rule_res: Vec<Option<Regex>>,
    provider_site_model_res: Vec<Option<Regex>>,
    provider_site_url_res: Vec<Option<Regex>>,
    template_model_index: HashMap<(String, String), Vec<usize>>,
}

fn compile_ci_full_match(pattern: &str) -> Option<Regex> {
    let wrapped = format!("^(?:{pattern})$");
    RegexBuilder::new(&wrapped)
        .case_insensitive(true)
        .build()
        .ok()
}

fn compiled_catalog() -> &'static CompiledCatalog {
    static COMPILED: OnceLock<CompiledCatalog> = OnceLock::new();
    COMPILED.get_or_init(|| {
        let root: ZCodeCatalogRoot = serde_json::from_str(BUILTIN_CATALOG_JSON)
            .unwrap_or_else(|e| panic!("embedded zcode-builtin-byok.json invalid: {e}"));
        let rules = &root.config.model_config_rules;
        let model_rule_res = rules
            .model_rules
            .iter()
            .map(|r| compile_ci_full_match(&r.model_match))
            .collect();
        let model_api_rule_res = rules
            .model_api_rules
            .iter()
            .map(|r| compile_ci_full_match(&r.model_match))
            .collect();
        let provider_site_model_res = rules
            .provider_site_rules
            .iter()
            .map(|r| compile_ci_full_match(&r.model_match))
            .collect();
        let provider_site_url_res = rules
            .provider_site_rules
            .iter()
            .map(|r| compile_ci_full_match(&r.base_url_match))
            .collect();
        let mut template_model_index: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for (idx, r) in rules.template_model_rules.iter().enumerate() {
            template_model_index
                .entry((r.template_id.clone(), r.model_id.clone()))
                .or_default()
                .push(idx);
        }
        CompiledCatalog {
            root,
            model_rule_res,
            model_api_rule_res,
            provider_site_model_res,
            provider_site_url_res,
            template_model_index,
        }
    })
}

/// Loads and caches the exact embedded ZCode BYOK catalog (37 templates, 5-layer rules).
pub fn builtin_catalog() -> &'static ZCodeCatalogRoot {
    &compiled_catalog().root
}

fn normalize_url_for_match(url: &str) -> String {
    url.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// Recursive sparse overlay matching `packages/provider/src/config-overlay.ts`:
/// object overlays deeply; primitive or array replaces; null/absent inherits.
pub fn deep_overlay(base: &mut Value, overlay: &Value) {
    if let (Value::Object(b), Value::Object(o)) = (base, overlay) {
        for (k, v) in o {
            if v.is_null() {
                continue;
            }
            if let Some(existing) = b.get_mut(k) {
                if existing.is_object() && v.is_object() {
                    deep_overlay(existing, v);
                } else {
                    *existing = v.clone();
                }
            } else {
                b.insert(k.clone(), v.clone());
            }
        }
    }
}

/// Evaluates ZCode's exact 5-layer resolution stack for `(template_id, api_type, base_url, model_id)`
/// plus an optional sparse personal overlay.
pub fn resolve_model_config(
    template_id: Option<&str>,
    api_type: ZCodeApiType,
    base_url: &str,
    model_id: &str,
    personal_overlay: Option<&Value>,
) -> ResolvedModelConfig {
    let compiled = compiled_catalog();
    let rules = &compiled.root.config.model_config_rules;
    let mut acc = Value::Object(serde_json::Map::new());

    // Layer 1: modelRules (precompiled regex full-match, case-insensitive)
    for (r, re) in rules.model_rules.iter().zip(compiled.model_rule_res.iter()) {
        if re.as_ref().is_some_and(|rx| rx.is_match(model_id)) {
            deep_overlay(&mut acc, &r.config);
        }
    }

    // Layer 2: modelApiRules
    let api_str = api_type.as_str();
    for (r, re) in rules
        .model_api_rules
        .iter()
        .zip(compiled.model_api_rule_res.iter())
    {
        if r.api_type_match == api_str && re.as_ref().is_some_and(|rx| rx.is_match(model_id)) {
            deep_overlay(&mut acc, &r.config);
        }
    }

    // Layer 3: providerSiteRules
    let norm_url = normalize_url_for_match(base_url);
    for (idx, r) in rules.provider_site_rules.iter().enumerate() {
        let api_ok = r
            .api_type_match
            .as_deref()
            .map(|a| a == api_str)
            .unwrap_or(true);
        if api_ok
            && compiled.provider_site_model_res[idx]
                .as_ref()
                .is_some_and(|rx| rx.is_match(model_id))
            && compiled.provider_site_url_res[idx]
                .as_ref()
                .is_some_and(|rx| rx.is_match(&norm_url))
        {
            deep_overlay(&mut acc, &r.config);
        }
    }

    // Layer 4: templateModelRules (exact indexed templateId + modelId)
    if let Some(tid) = template_id
        && let Some(indices) = compiled
            .template_model_index
            .get(&(tid.to_string(), model_id.to_string()))
    {
        for &idx in indices {
            deep_overlay(&mut acc, &rules.template_model_rules[idx].config);
        }
    }

    // Layer 5: personal sparse overlay
    if let Some(ov) = personal_overlay {
        deep_overlay(&mut acc, ov);
    }

    let props = acc.get("properties");
    let input_fmt = props.and_then(|p| p.get("inputFormat"));
    let opt_specs = acc.get("optionSpecs");
    let reasoning_spec = opt_specs.and_then(|o| o.get("reasoningLevel"));
    let max_out_spec = opt_specs.and_then(|o| o.get("maxOutputTokens"));

    let reasoning_levels = reasoning_spec
        .and_then(|r| r.get("values"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();

    ResolvedModelConfig {
        model_id: model_id.to_string(),
        enabled: acc.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        context_window: props
            .and_then(|p| p.get("contextWindow"))
            .and_then(Value::as_u64)
            .unwrap_or(1_000_000),
        max_output_tokens: max_out_spec
            .and_then(|m| m.get("max"))
            .and_then(Value::as_u64)
            .unwrap_or(128_000),
        supports_image: input_fmt
            .and_then(|f| f.get("supportsImage"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        supports_video: input_fmt
            .and_then(|f| f.get("supportsVideo"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        supports_audio: input_fmt
            .and_then(|f| f.get("supportsAudio"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        supports_pdf: input_fmt
            .and_then(|f| f.get("supportsPdf"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        supports_tool_call: props
            .and_then(|p| p.get("supportsToolCall"))
            .and_then(Value::as_bool)
            .unwrap_or(true),
        supports_json_schema_output: props
            .and_then(|p| p.get("supportsJsonSchemaOutput"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        supports_native_web_search: props
            .and_then(|p| p.get("supportsNativeWebSearch"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        supports_mid_conversation_system: props
            .and_then(|p| p.get("supportsMidConversationSystem"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        requires_mfjs_tool_schema: props
            .and_then(|p| p.get("requiresMfjsToolSchema"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        reasoning_levels,
        reasoning_map_cel: reasoning_spec
            .and_then(|r| r.get("map"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        max_output_tokens_map_cel: max_out_spec
            .and_then(|m| m.get("map"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

/// Returns all 37 ZCode BYOK provider templates with fully resolved model capabilities.
pub fn resolve_all_templates() -> Vec<ResolvedProviderTemplate> {
    let catalog = builtin_catalog();
    catalog
        .config
        .provider_config_rules
        .template_rules
        .iter()
        .map(|t| {
            let display_name = t
                .template_name_map
                .get("en-US")
                .or_else(|| t.template_name_map.values().next())
                .cloned()
                .unwrap_or_else(|| t.template_id.clone());

            let group = match t.template_id.as_str() {
                "zai-api" | "zai-standard-api" | "bigmodel-api" | "bigmodel-standard-api" => {
                    "Zhipu".to_string()
                }
                "anthropic" | "openai" | "google" | "xai" | "openrouter" => "Global".to_string(),
                id if id.starts_with("opencode-") => "OpenCode".to_string(),
                _ => "Other".to_string(),
            };

            let api_key_management_url = t
                .config
                .access
                .get("apiKeyManagementUrl")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            let logo_key = t
                .config
                .logo
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or("custom")
                .to_string();

            let models = t
                .config
                .builtin_model_ids
                .iter()
                .map(|mid| {
                    let mut resolved = resolve_model_config(
                        Some(&t.template_id),
                        t.config.api.api_type,
                        &t.config.api.base_url,
                        mid,
                        None,
                    );
                    if t.template_id == "anthropic" {
                        resolved.enabled = matches!(
                            resolved.model_id.as_str(),
                            "claude-sonnet-5-5" | "claude-haiku-5-5"
                        );
                    }
                    resolved
                })
                .collect();

            ResolvedProviderTemplate {
                template_id: t.template_id.clone(),
                display_name,
                group,
                api_type: t.config.api.api_type,
                base_url: t.config.api.base_url.clone(),
                api_key_management_url,
                logo_key,
                models,
            }
        })
        .collect()
}
