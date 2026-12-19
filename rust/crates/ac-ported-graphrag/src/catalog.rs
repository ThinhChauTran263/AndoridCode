//! Static 32-provider OAuth & Quota catalog embedded from `data/catalog.json`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const CATALOG_JSON: &str = include_str!("../data/catalog.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthModelSpec {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthProviderSpec {
    pub order: usize,
    pub id: String,
    pub alias: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub name: String,
    pub color: String,
    pub text_icon: String,
    pub icon_file: Option<String>,
    pub category: String,
    pub priority: i32,
    pub flow_type: String,
    pub fixed_port: Option<u16>,
    pub callback_path: String,
    #[serde(default)]
    pub auth_modes: Vec<String>,
    #[serde(default)]
    pub has_free: bool,
    #[serde(default)]
    pub usage_supported: bool,
    pub execution_mode: String,
    pub api_format: String,
    pub base_url: String,
    pub url_suffix: Option<String>,
    pub validate_url: Option<String>,
    pub models_url: Option<String>,
    #[serde(default)]
    pub transport_headers: BTreeMap<String, String>,
    #[serde(default)]
    pub usage_config: Value,
    #[serde(default)]
    pub oauth: Value,
    #[serde(default)]
    pub models: Vec<OAuthModelSpec>,
    pub default_model: String,
}

impl OAuthProviderSpec {
    pub fn oauth_str(&self, key: &str) -> Option<&str> {
        self.oauth
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
    }

    pub fn oauth_scopes_joined(&self) -> String {
        if let Some(arr) = self.oauth.get("scopes").and_then(Value::as_array) {
            let parts: Vec<&str> = arr.iter().filter_map(Value::as_str).collect();
            if !parts.is_empty() {
                return parts.join(" ");
            }
        }
        self.oauth
            .get("scopes")
            .and_then(Value::as_str)
            .or_else(|| self.oauth.get("scope").and_then(Value::as_str))
            .unwrap_or("")
            .to_string()
    }

    pub fn usage_str(&self, key: &str) -> Option<&str> {
        self.usage_config
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
    }

    pub fn model_ids(&self) -> Vec<String> {
        self.models.iter().map(|m| m.id.clone()).collect()
    }

    pub fn supports_direct_chat_execution(&self) -> bool {
        !self.execution_mode.starts_with("proprietary_") && self.execution_mode != "qoder_pending"
    }
}

static CATALOG: OnceLock<Vec<OAuthProviderSpec>> = OnceLock::new();

pub fn all_providers() -> &'static [OAuthProviderSpec] {
    CATALOG.get_or_init(|| {
        serde_json::from_str::<Vec<OAuthProviderSpec>>(CATALOG_JSON).unwrap_or_default()
    })
}

pub fn normalize_provider_id(raw: &str) -> &str {
    match raw.trim() {
        "kimi-coding" => "kimi",
        "windsurf" => "devin",
        "aq" => "aws-quick",
        "gcli" | "gb" => "grok-cli",
        "cgpt-dyn" => "chatgpt-dynamic",
        "gai-ultra" => "google-ai-plan",
        "cu" => "cursor",
        "cc" => "claude",
        "ag" => "antigravity",
        "cx" => "codex",
        "gh" => "github",
        "qd" => "qoder",
        "qdcn" => "qoder-cn",
        "cbcn" => "codebuddy-cn",
        "cbai" => "codebuddy-intl",
        "wb" => "workbuddy",
        "mm" => "minimax-code",
        "mmg" => "minimax-code-global",
        "tr" => "trae",
        "zd" => "zed",
        "cl" => "cline",
        "kc" => "kilocode",
        other => other,
    }
}

pub fn find_provider(id_or_alias: &str) -> Option<&'static OAuthProviderSpec> {
    let norm = normalize_provider_id(id_or_alias);
    all_providers().iter().find(|p| {
        p.id.eq_ignore_ascii_case(norm)
            || p.alias.eq_ignore_ascii_case(norm)
            || p.aliases.iter().any(|a| a.eq_ignore_ascii_case(norm))
    })
}
