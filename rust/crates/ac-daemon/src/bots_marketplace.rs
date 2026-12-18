//! Live xAI Grok Marketplace (`xai-org/plugin-marketplace`) catalog sync +
//! expanded 699-plugin ecosystem catalog + 95 ready-made Grok Bot Templates.
//!
//! Fetches official `.grok-plugin/marketplace.json` and `.grok-plugin/plugin-index.json`
//! directly from `https://raw.githubusercontent.com/xai-org/plugin-marketplace/main/...`
//! with a 15-minute in-memory cache, and merges live xAI Official entries on top of the
//! embedded 699-plugin verified catalog (`grok_plugins_699.json`) + 95 verified Bot
//! templates (`grok_bots_95.json`) so Marketplace works seamlessly online AND offline.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use ac_ported_kirocrew::bot_proactive::BotTemplateBlueprint;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::RwLock;
use tracing::warn;

const GROK_MARKETPLACE_URL: &str =
    "https://raw.githubusercontent.com/xai-org/plugin-marketplace/main/.grok-plugin/marketplace.json";
const GROK_PLUGIN_INDEX_URL: &str =
    "https://raw.githubusercontent.com/xai-org/plugin-marketplace/main/.grok-plugin/plugin-index.json";

const EMBEDDED_PLUGIN_INDEX_JSON: &str = include_str!("../assets/grok_plugin_index.json");
const EMBEDDED_PLUGINS_699_JSON: &str = include_str!("../assets/grok_plugins_699.json");
const EMBEDDED_BOTS_95_JSON: &str = include_str!("../assets/grok_bots_95.json");

const CACHE_TTL: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceSkillSummary {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplacePluginEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub version: String,
    #[serde(default)]
    pub sha: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub icon_key: String,
    #[serde(default)]
    pub icon_url: String,
    #[serde(default)]
    pub favicon_url: String,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub domains: Vec<String>,
    #[serde(default)]
    pub mcp_servers: Vec<String>,
    #[serde(default)]
    pub skills: Vec<MarketplaceSkillSummary>,
    /// Matching built-in App Connector id from AndroidCode's 81-app catalog (if any).
    #[serde(default)]
    pub matched_connector_id: Option<String>,
    #[serde(default)]
    pub source_badge: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CuratedBotTemplate {
    pub id: String,
    pub category: String,
    pub tagline: String,
    pub popularity_badge: String,
    #[serde(default)]
    pub official: bool,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub author_handle: String,
    #[serde(default)]
    pub xai_import_url: String,
    pub blueprint: BotTemplateBlueprint,
}

#[derive(Debug, Deserialize)]
struct EmbeddedPluginsCatalog {
    plugins: Vec<MarketplacePluginEntry>,
}

#[derive(Debug, Deserialize)]
struct EmbeddedBotsCatalog {
    templates: Vec<CuratedBotTemplate>,
}

#[derive(Debug, Clone)]
struct CachedMarketplace {
    fetched_at: Instant,
    live: bool,
    plugins: Vec<MarketplacePluginEntry>,
}

pub struct GrokMarketplaceClient {
    cache: RwLock<Option<CachedMarketplace>>,
}

impl Default for GrokMarketplaceClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GrokMarketplaceClient {
    pub fn new() -> Self {
        Self {
            cache: RwLock::new(None),
        }
    }

    /// Returns the full 699+ verified Plugin Marketplace catalog, refreshing official
    /// `xai-org/plugin-marketplace` entries over HTTPS when stale and merging them cleanly
    /// onto the embedded 699-plugin snapshot so it works reliably both online and offline.
    pub async fn list_plugins(&self, force_refresh: bool) -> (Vec<MarketplacePluginEntry>, bool) {
        if !force_refresh {
            let guard = self.cache.read().await;
            if let Some(c) = guard.as_ref() {
                if c.fetched_at.elapsed() < CACHE_TTL {
                    return (c.plugins.clone(), c.live);
                }
            }
        }

        let base = embedded_plugins_699();
        if let Some(live_xai) = Self::fetch_live().await {
            let merged = merge_live_xai_into_catalog(live_xai, base);
            let mut guard = self.cache.write().await;
            *guard = Some(CachedMarketplace {
                fetched_at: Instant::now(),
                live: true,
                plugins: merged.clone(),
            });
            return (merged, true);
        }

        let fallback = base.to_vec();
        let mut guard = self.cache.write().await;
        *guard = Some(CachedMarketplace {
            fetched_at: Instant::now(),
            live: false,
            plugins: fallback.clone(),
        });
        (fallback, false)
    }

    async fn fetch_live() -> Option<Vec<MarketplacePluginEntry>> {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .use_rustls_tls()
            .user_agent("AndroidCode-Bots/1.0")
            .build()
            .ok()?;

        let (m_res, idx_res) = tokio::join!(
            client.get(GROK_MARKETPLACE_URL).send(),
            client.get(GROK_PLUGIN_INDEX_URL).send()
        );

        let m_text = match m_res {
            Ok(resp) if resp.status().is_success() => resp.text().await.ok()?,
            Ok(resp) => {
                warn!(status = %resp.status(), "xai-org/plugin-marketplace marketplace.json non-200");
                return None;
            }
            Err(e) => {
                warn!(error = %e, "xai-org/plugin-marketplace fetch failed; using embedded 699-plugin snapshot");
                return None;
            }
        };

        let idx_text = match idx_res {
            Ok(resp) if resp.status().is_success() => {
                resp.text().await.unwrap_or_else(|_| EMBEDDED_PLUGIN_INDEX_JSON.to_string())
            }
            _ => EMBEDDED_PLUGIN_INDEX_JSON.to_string(),
        };

        let parsed = parse_grok_marketplace_pair(&m_text, &idx_text, "xAI Official · Live");
        if parsed.is_empty() {
            None
        } else {
            Some(parsed)
        }
    }
}

fn embedded_plugins_699() -> &'static [MarketplacePluginEntry] {
    static PLUGINS: OnceLock<Vec<MarketplacePluginEntry>> = OnceLock::new();
    PLUGINS
        .get_or_init(|| {
            serde_json::from_str::<EmbeddedPluginsCatalog>(EMBEDDED_PLUGINS_699_JSON)
                .map(|c| c.plugins)
                .unwrap_or_default()
        })
        .as_slice()
}

/// Merges freshly fetched live `xai-org/plugin-marketplace` entries onto the embedded 699
/// catalog, preserving curated brand `icon_key` / `icon_url` / `favicon_url` metadata while
/// letting upstream live versions, skills, and newly added official xAI plugins shine through.
fn merge_live_xai_into_catalog(
    live_xai: Vec<MarketplacePluginEntry>,
    base: &[MarketplacePluginEntry],
) -> Vec<MarketplacePluginEntry> {
    let base_by_id: HashMap<&str, &MarketplacePluginEntry> =
        base.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut out = Vec::with_capacity(base.len().max(live_xai.len()));
    let mut seen = HashSet::with_capacity(base.len() + live_xai.len());

    for mut live in live_xai {
        if let Some(prev) = base_by_id.get(live.id.as_str()) {
            if live.icon_key.is_empty() {
                live.icon_key = prev.icon_key.clone();
            }
            if live.icon_url.is_empty() {
                live.icon_url = prev.icon_url.clone();
            }
            if live.favicon_url.is_empty() {
                live.favicon_url = prev.favicon_url.clone();
            }
            if live.author.is_empty() {
                live.author = prev.author.clone();
            }
            if live.matched_connector_id.is_none() {
                live.matched_connector_id = prev.matched_connector_id.clone();
            }
            if !prev.category.is_empty() {
                live.category = prev.category.clone();
            }
        }
        if seen.insert(live.id.clone()) {
            out.push(live);
        }
    }

    for entry in base {
        if seen.insert(entry.id.clone()) {
            out.push(entry.clone());
        }
    }
    out
}

/// Maps official Grok Marketplace plugin ids onto AndroidCode's 81-app built-in connectors.
pub fn match_plugin_to_connector(plugin_id: &str) -> Option<&'static str> {
    match plugin_id.to_ascii_lowercase().as_str() {
        "vercel" => Some("mcp.vercel"),
        "sentry" => Some("mcp.sentry"),
        "cloudflare" => Some("mcp.cloudflare"),
        "firecrawl" => Some("mcp.firecrawl"),
        "figma" => Some("mcp.figma"),
        "exa" => Some("mcp.exa"),
        "supabase" => Some("mcp.supabase"),
        "neon" => Some("mcp.neon"),
        "datadog" => Some("mcp.datadog"),
        "netlify" => Some("mcp.netlify"),
        "tavily" => Some("mcp.tavily"),
        "wix" => Some("mcp.wix"),
        "linear" => Some("mcp.linear"),
        "notion" => Some("mcp.notion"),
        "stripe" => Some("mcp.stripe"),
        "github" => Some("mcp.github"),
        "posthog" => Some("mcp.posthog"),
        "huggingface" => Some("mcp.huggingface"),
        "slack" => Some("mcp.slack"),
        "atlassian" | "jira" | "confluence" => Some("mcp.atlassian"),
        "asana" => Some("mcp.asana"),
        "monday" => Some("mcp.monday"),
        "clickup" => Some("mcp.clickup"),
        "todoist" => Some("mcp.todoist"),
        "airtable" => Some("mcp.airtable"),
        "miro" => Some("mcp.miro"),
        "dropbox" => Some("mcp.dropbox"),
        "box" => Some("mcp.box"),
        "docusign" => Some("mcp.docusign"),
        "zapier" => Some("mcp.zapier"),
        "canva" => Some("mcp.canva"),
        "webflow" => Some("mcp.webflow"),
        "context7" => Some("mcp.context7"),
        "deepwiki" => Some("mcp.deepwiki"),
        "apify" => Some("mcp.apify"),
        "amplitude" => Some("mcp.amplitude"),
        "hubspot" => Some("mcp.hubspot"),
        "intercom" => Some("mcp.intercom"),
        "paypal" => Some("mcp.paypal"),
        "prisma" => Some("mcp.prisma"),
        "render" => Some("mcp.render"),
        "square" => Some("mcp.square"),
        "discord" => Some("social.discord"),
        "telegram" => Some("social.telegram"),
        "reddit" => Some("social.reddit"),
        "linkedin" => Some("social.linkedin"),
        "gmail" => Some("google.gmail"),
        "google-drive" => Some("google.drive"),
        "google-calendar" => Some("google.calendar"),
        "google-docs" => Some("google.docs"),
        "google-sheets" => Some("google.sheets"),
        "outlook" => Some("microsoft.outlook"),
        "teams" => Some("microsoft.teams"),
        _ => None,
    }
}

fn extract_github_owner(url: &str) -> Option<String> {
    let idx = url.find("github.com/")?;
    let rest = &url[idx + "github.com/".len()..];
    let owner = rest.split('/').next()?.trim();
    if owner.is_empty() {
        None
    } else {
        Some(owner.to_string())
    }
}

pub fn parse_grok_marketplace_pair(
    marketplace_json: &str,
    index_json: &str,
    source_badge: &str,
) -> Vec<MarketplacePluginEntry> {
    let m_val: Value = serde_json::from_str(marketplace_json).unwrap_or(Value::Null);
    let idx_val: Value = serde_json::from_str(index_json).unwrap_or(Value::Null);

    let index_plugins = idx_val
        .get("plugins")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let mut out = Vec::new();
    let Some(plugins_arr) = m_val.get("plugins").and_then(Value::as_array) else {
        return out;
    };

    for item in plugins_arr {
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            continue;
        };
        let description = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let category = item
            .get("category")
            .and_then(Value::as_str)
            .unwrap_or("Development")
            .to_string();
        let source_obj = item.get("source").and_then(Value::as_object);
        let source_url = source_obj
            .and_then(|s| s.get("url").and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        let mut sha = source_obj
            .and_then(|s| s.get("sha").and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        let homepage = item
            .get("homepage")
            .and_then(Value::as_str)
            .unwrap_or(&source_url)
            .to_string();
        let keywords: Vec<String> = item
            .get("keywords")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let domains: Vec<String> = item
            .get("domains")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();

        let owner = extract_github_owner(&source_url).or_else(|| extract_github_owner(&homepage));
        let first_domain = domains.first().cloned().unwrap_or_default();
        let icon_url = if let Some(ref o) = owner {
            format!("https://github.com/{o}.png?size=160")
        } else if !first_domain.is_empty() {
            format!("https://www.google.com/s2/favicons?domain={first_domain}&sz=128")
        } else {
            String::new()
        };
        let favicon_url = if !first_domain.is_empty() {
            format!("https://www.google.com/s2/favicons?domain={first_domain}&sz=128")
        } else {
            String::new()
        };

        let mut version = "1.0.0".to_string();
        let mut mcp_servers = Vec::new();
        let mut skills = Vec::new();

        if let Some(idx_entry) = index_plugins.get(name) {
            if let Some(v) = idx_entry.get("version").and_then(Value::as_str) {
                version = v.to_string();
            }
            if sha.is_empty() {
                if let Some(s) = idx_entry.get("sha").and_then(Value::as_str) {
                    sha = s.to_string();
                }
            }
            if let Some(comps) = idx_entry.get("components").and_then(Value::as_object) {
                if let Some(mcps) = comps.get("mcpServers").and_then(Value::as_array) {
                    for m in mcps {
                        if let Some(mn) = m.get("name").and_then(Value::as_str) {
                            mcp_servers.push(mn.to_string());
                        }
                    }
                }
                if let Some(sks) = comps.get("skills").and_then(Value::as_array) {
                    for s in sks {
                        if let Some(sn) = s.get("name").and_then(Value::as_str) {
                            let sd = s
                                .get("description")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            skills.push(MarketplaceSkillSummary {
                                name: sn.to_string(),
                                description: sd,
                            });
                        }
                    }
                }
            }
        }

        out.push(MarketplacePluginEntry {
            id: name.to_string(),
            name: name.to_string(),
            description,
            category,
            version,
            sha,
            source_url,
            homepage,
            author: owner.unwrap_or_else(|| "xAI Partner".to_string()),
            icon_key: String::new(),
            icon_url,
            favicon_url,
            keywords,
            domains,
            mcp_servers,
            skills,
            matched_connector_id: match_plugin_to_connector(name).map(str::to_string),
            source_badge: source_badge.to_string(),
        });
    }

    out
}

/// Curated catalog of all 95 verified ready-made Grok Bot Templates
/// (57 Official SpaceX / Grok Bot team Bots + 38 curated multi-source community Bots)
/// wired to AndroidCode's 81 App Connectors + 699 Marketplace Plugins.
pub fn curated_bot_templates() -> Vec<CuratedBotTemplate> {
    static TEMPLATES: OnceLock<Vec<CuratedBotTemplate>> = OnceLock::new();
    TEMPLATES
        .get_or_init(|| {
            serde_json::from_str::<EmbeddedBotsCatalog>(EMBEDDED_BOTS_95_JSON)
                .map(|c| c.templates)
                .unwrap_or_default()
        })
        .clone()
}

/// Helper to build a fast lookup map from plugin id -> MarketplacePluginEntry.
pub fn plugin_map(plugins: &[MarketplacePluginEntry]) -> HashMap<String, MarketplacePluginEntry> {
    plugins.iter().map(|p| (p.id.clone(), p.clone())).collect()
}
