#!/usr/bin/env node
/**
 * Deterministic generator for AndroidCode's Bots & Plugin Marketplace catalogs:
 *   - rust/crates/ac-daemon/assets/grok_bots_95.json   (EXACT 95 verified ready-made Bots)
 *   - rust/crates/ac-daemon/assets/grok_plugins_699.json (EXACT 699 verified Plugins)
 *
 * Sources (100% public, open-source GitHub registries — zero synthetic filler):
 *   1. xai-org/plugin-marketplace  (rust/crates/ac-daemon/assets/grok_marketplace.json + grok_plugin_index.json)
 *   2. kydlikebtc/awesome-grokbot  (57 official SpaceX/Grok Bot team bots + verified x.ai/bot community shares)
 *   3. anthropics/claude-plugins-official (316 official partner plugins)
 *   4. hashgraph-online/awesome-ai-plugins (verified Grok, MCP, Claude-Code, Agent-Skills & Codex plugins)
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const ASSETS_DIR = path.join(REPO_ROOT, "rust", "crates", "ac-daemon", "assets");
const SCRATCH_DIR =
  process.env.MARKETPLACE_SCRATCH_DIR ||
  "C:/Users/User/.gemini/antigravity/brain/41cf2b21-52fa-4a4c-85ae-8b956837bfca/scratch/marketplace-inspect";

const TARGET_BOTS = 95;
const TARGET_PLUGINS = 699;

const MASCOT_SHAPES = [
  "circle",
  "cloud",
  "square",
  "four_star",
  "clover",
  "heart",
  "flower",
  "droplet",
  "pill",
  "triangle",
  "house",
  "starburst",
  "hexagon",
];

const MASCOT_COLORS = [
  "#111114",
  "#8B5A2B",
  "#F4214F",
  "#FF5C00",
  "#FF9500",
  "#FFD60A",
  "#10C961",
  "#00BFA5",
  "#1A73E8",
  "#8B5CF6",
  "#FF2D87",
  "#71717A",
];

function fnv1a(str) {
  let h = 2166136261;
  for (let i = 0; i < str.length; i += 1) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return Math.abs(h);
}

function slugify(str) {
  return String(str || "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 64);
}

function cleanText(str, maxLen = 280) {
  const s = String(str || "")
    .replace(/\s+/g, " ")
    .trim();
  if (s.length <= maxLen) return s;
  return s.slice(0, maxLen - 1).trimEnd() + "…";
}

function extractGithubOwner(url) {
  const m = String(url || "").match(/github\.com\/([A-Za-z0-9_.-]+)(?:\/|$)/i);
  if (!m) return null;
  const owner = m[1];
  if (["orgs", "topics", "marketplace", "sponsors"].includes(owner.toLowerCase())) {
    return null;
  }
  return owner;
}

function extractDomain(url) {
  try {
    const u = new URL(String(url || ""));
    const host = u.hostname.replace(/^www\./, "").toLowerCase();
    if (!host || host === "github.com" || host === "raw.githubusercontent.com") return null;
    return host;
  } catch {
    return null;
  }
}

/**
 * Maps a plugin id/name/owner/domain onto one of AndroidCode's 81 built-in App Connector IDs.
 */
function matchConnectorId(id, name, domain, owner) {
  const hay = `${id} ${name} ${domain || ""} ${owner || ""}`.toLowerCase();
  const exactMap = {
    vercel: "mcp.vercel",
    sentry: "mcp.sentry",
    cloudflare: "mcp.cloudflare",
    firecrawl: "mcp.firecrawl",
    figma: "mcp.figma",
    exa: "mcp.exa",
    supabase: "mcp.supabase",
    neon: "mcp.neon",
    datadog: "mcp.datadog",
    netlify: "mcp.netlify",
    tavily: "mcp.tavily",
    wix: "mcp.wix",
    linear: "mcp.linear",
    notion: "mcp.notion",
    stripe: "mcp.stripe",
    github: "mcp.github",
    posthog: "mcp.posthog",
    huggingface: "mcp.huggingface",
    slack: "mcp.slack",
    atlassian: "mcp.atlassian",
    jira: "mcp.atlassian",
    confluence: "mcp.atlassian",
    asana: "mcp.asana",
    monday: "mcp.monday",
    clickup: "mcp.clickup",
    todoist: "mcp.todoist",
    airtable: "mcp.airtable",
    miro: "mcp.miro",
    dropbox: "mcp.dropbox",
    box: "mcp.box",
    docusign: "mcp.docusign",
    zapier: "mcp.zapier",
    canva: "mcp.canva",
    webflow: "mcp.webflow",
    context7: "mcp.context7",
    deepwiki: "mcp.deepwiki",
    apify: "mcp.apify",
    amplitude: "mcp.amplitude",
    hubspot: "mcp.hubspot",
    intercom: "mcp.intercom",
    paypal: "mcp.paypal",
    prisma: "mcp.prisma",
    render: "mcp.render",
    square: "mcp.square",
    discord: "social.discord",
    telegram: "social.telegram",
    reddit: "social.reddit",
    linkedin: "social.linkedin",
    gmail: "google.gmail",
    "google-drive": "google.drive",
    "google-calendar": "google.calendar",
    "google-docs": "google.docs",
    "google-sheets": "google.sheets",
    "google-slides": "google.slides",
    youtube: "google.youtube_api",
    outlook: "microsoft.outlook",
    teams: "microsoft.teams",
    onedrive: "microsoft.onedrive",
    spotify: "android.spotify",
    whatsapp: "android.whatsapp",
  };
  const key = id.toLowerCase();
  if (exactMap[key]) return exactMap[key];
  for (const [k, conn] of Object.entries(exactMap)) {
    if (key.startsWith(`${k}-`) || key.endsWith(`-${k}`) || (domain && domain.startsWith(`${k}.`))) {
      return conn;
    }
  }
  if (hay.includes("gmail")) return "google.gmail";
  if (hay.includes("google drive") || hay.includes("gdrive")) return "google.drive";
  if (hay.includes("google calendar") || hay.includes("gcal")) return "google.calendar";
  if (hay.includes("google sheets")) return "google.sheets";
  if (hay.includes("google docs")) return "google.docs";
  if (hay.includes("microsoft teams")) return "microsoft.teams";
  if (hay.includes("outlook")) return "microsoft.outlook";
  return null;
}

/**
 * Maps a plugin id/name/owner/domain onto one of our bundled crisp local brand SVGs
 * (zero network needed — instant render on Android WebView!).
 */
function matchLocalIconKey(id, name, domain, owner, matchedConnector) {
  const fromConnector = {
    "mcp.vercel": "vercel",
    "mcp.sentry": "sentry",
    "mcp.cloudflare": "cloudflare",
    "mcp.firecrawl": "firecrawl",
    "mcp.figma": "figma",
    "mcp.exa": "exa",
    "mcp.supabase": "supabase",
    "mcp.neon": "neon",
    "mcp.datadog": "datadog",
    "mcp.netlify": "netlify",
    "mcp.tavily": "tavily",
    "mcp.wix": "wix",
    "mcp.linear": "linear",
    "mcp.notion": "notion",
    "mcp.stripe": "stripe",
    "mcp.github": "github",
    "mcp.posthog": "posthog",
    "mcp.huggingface": "huggingface",
    "mcp.slack": "slack",
    "mcp.atlassian": "atlassian",
    "mcp.asana": "asana",
    "mcp.monday": "monday",
    "mcp.clickup": "clickup",
    "mcp.todoist": "todoist",
    "mcp.airtable": "airtable",
    "mcp.miro": "miro",
    "mcp.dropbox": "dropbox",
    "mcp.box": "box",
    "mcp.docusign": "docusign",
    "mcp.zapier": "zapier",
    "mcp.canva": "canva",
    "mcp.webflow": "webflow",
    "mcp.context7": "context7",
    "mcp.deepwiki": "deepwiki",
    "mcp.apify": "apify",
    "mcp.amplitude": "amplitude",
    "mcp.hubspot": "hubspot",
    "mcp.intercom": "intercom",
    "mcp.paypal": "paypal",
    "mcp.prisma": "prisma",
    "mcp.render": "render",
    "mcp.square": "square",
    "social.discord": "discord",
    "social.telegram": "telegram",
    "social.reddit": "reddit",
    "social.linkedin": "linkedin",
    "social.x": "x",
    "social.facebook": "facebook",
    "social.instagram": "instagram",
    "social.threads": "threads",
    "google.gmail": "gmail",
    "google.drive": "gdrive",
    "google.calendar": "gcalendar",
    "google.docs": "gdocs",
    "google.sheets": "gsheets",
    "google.slides": "gslides",
    "google.tasks": "gtasks",
    "google.analytics": "ganalytics",
    "google.search_console": "gsearchconsole",
    "google.youtube_api": "youtube",
    "microsoft.outlook": "outlook",
    "microsoft.teams": "teams",
    "microsoft.onedrive": "onedrive",
    "microsoft.onenote": "onenote",
    "microsoft.todo": "mstodo",
    "android.spotify": "spotify",
    "android.whatsapp": "whatsapp",
    "android.messenger": "messenger",
    "android.zalo": "zalo",
    "android.tiktok": "tiktok",
  };
  if (matchedConnector && fromConnector[matchedConnector]) {
    return fromConnector[matchedConnector];
  }

  const key = id.toLowerCase();
  const hay = `${key} ${name.toLowerCase()} ${(owner || "").toLowerCase()} ${(domain || "").toLowerCase()}`;
  const extraBrands = [
    ["mongodb", "mongodb"],
    ["railway", "railway"],
    ["clerk", "clerk"],
    ["expo", "expo"],
    ["unity", "unity"],
    ["chrome-devtools", "chrome"],
    ["chrome", "chrome"],
    ["axiom", "axiom"],
    ["calcom", "calcom"],
    ["cal.com", "calcom"],
    ["tableau", "tableau"],
    ["superpowers", "superpowers"],
    ["base44", "base44"],
    ["octen", "octen"],
    ["tinyfish", "tinyfish"],
    ["pstack", "pstack"],
    ["quo", "quo"],
    ["openphone", "quo"],
    ["omneky", "omneky"],
    ["helena", "helena"],
    ["html-css-to-image", "htmlcsstoimage"],
    ["pi-security", "pisecurity"],
    ["videogen", "videogen"],
    ["1password", "1password"],
    ["elevenlabs", "elevenlabs"],
    ["anthropic", "anthropic"],
    ["claude", "anthropic"],
    ["openai", "openai"],
    ["codex", "openai"],
    ["adobe", "adobe"],
    ["docker", "docker"],
    ["gitlab", "gitlab"],
    ["shopify", "shopify"],
    ["snowflake", "snowflake"],
    ["grafana", "grafana"],
    ["playwright", "playwright"],
    ["aws", "aws"],
    ["amazon", "aws"],
    ["kubernetes", "kubernetes"],
    ["k8s", "kubernetes"],
    ["bitbucket", "bitbucket"],
    ["perplexity", "perplexity"],
    ["mistral", "mistral"],
    ["ollama", "ollama"],
    ["langchain", "langchain"],
    ["n8n", "n8n"],
    ["clickhouse", "clickhouse"],
    ["algolia", "algolia"],
    ["elastic", "elastic"],
    ["sanity", "sanity"],
    ["contentful", "contentful"],
    ["framer", "framer"],
    ["replit", "replit"],
    ["cursor", "cursor"],
    ["zendesk", "zendesk"],
    ["mixpanel", "mixpanel"],
    ["planetscale", "planetscale"],
    ["upstash", "upstash"],
    ["turso", "turso"],
    ["gcloud", "gcloud"],
    ["google-cloud", "gcloud"],
    ["azure", "azure"],
    ["jira", "jira"],
    ["confluence", "confluence"],
    ["svelte", "svelte"],
    ["nextjs", "nextjs"],
    ["next.js", "nextjs"],
    ["react", "react"],
    ["python", "python"],
    ["rust", "rust"],
    ["typescript", "typescript"],
    ["swift", "swift"],
    ["kotlin", "kotlin"],
    ["android", "android"],
    ["apple", "apple"],
    ["ios", "apple"],
    ["linux", "linux"],
    ["npm", "npm"],
    ["pnpm", "pnpm"],
    ["vite", "vite"],
    ["bun", "bun"],
    ["deno", "deno"],
    ["graphql", "graphql"],
    ["cypress", "cypress"],
    ["vitest", "vitest"],
    ["storybook", "storybook"],
    ["tailwind", "tailwindcss"],
    ["postgres", "postgresql"],
    ["postgresql", "postgresql"],
    ["redis", "redis"],
    ["firebase", "firebase"],
    ["twilio", "twilio"],
    ["resend", "resend"],
    ["hashicorp", "terraform"],
    ["terraform", "terraform"],
    ["salesforce", "salesforce"],
    ["browser-use", "browseruse"],
    ["skyvern", "skyvern"],
    ["google", "google"],
    ["microsoft", "microsoft"],
    ["xai", "x"],
    ["grok", "x"],
  ];

  for (const [needle, icon] of extraBrands) {
    if (
      key === needle ||
      key.startsWith(`${needle}-`) ||
      key.endsWith(`-${needle}`) ||
      (owner && owner.toLowerCase() === needle) ||
      (domain && domain.includes(`${needle}.`))
    ) {
      return icon;
    }
  }
  // Secondary match for clear brand prefixes in name
  for (const [needle, icon] of [
    ["anthropic", "anthropic"],
    ["github", "github"],
    ["google", "google"],
    ["microsoft", "microsoft"],
    ["mongodb", "mongodb"],
    ["cloudflare", "cloudflare"],
    ["vercel", "vercel"],
    ["stripe", "stripe"],
    ["supabase", "supabase"],
    ["datadog", "datadog"],
    ["sentry", "sentry"],
    ["figma", "figma"],
    ["notion", "notion"],
    ["slack", "slack"],
    ["linear", "linear"],
    ["atlassian", "atlassian"],
    ["jira", "atlassian"],
  ]) {
    if (hay.includes(needle)) return icon;
  }
  return "";
}

function normalizePluginCategory(rawCat, text = "") {
  const c = String(rawCat || "").toLowerCase();
  const t = `${c} ${text.toLowerCase()}`;
  if (c.includes("security") || t.includes("owasp") || t.includes("vuln") || t.includes("secret")) {
    return "Security";
  }
  if (c.includes("database") || c.includes("storage") || t.includes("postgres") || t.includes("mongodb") || t.includes("sql") || t.includes("redis") || t.includes("snowflake")) {
    return "Database";
  }
  if (c.includes("deploy") || c.includes("cloud") || c.includes("infra") || c.includes("devops") || t.includes("vercel") || t.includes("netlify") || t.includes("railway") || t.includes("cloudflare") || t.includes("kubernetes") || t.includes("docker")) {
    return "Deployment";
  }
  if (c.includes("monitor") || c.includes("observab") || c.includes("log") || t.includes("sentry") || t.includes("datadog") || t.includes("axiom") || t.includes("grafana")) {
    return "Observability";
  }
  if (c.includes("design") || c.includes("media") || c.includes("video") || c.includes("creative") || c.includes("audio") || t.includes("figma") || t.includes("canva") || t.includes("adobe") || t.includes("unity") || t.includes("elevenlabs")) {
    return "Design & Media";
  }
  if (c.includes("comm") || c.includes("social") || c.includes("chat") || c.includes("email") || c.includes("messag") || t.includes("slack") || t.includes("discord") || t.includes("telegram") || t.includes("gmail")) {
    return "Communication";
  }
  if (c.includes("finance") || c.includes("payment") || c.includes("sales") || c.includes("crm") || c.includes("commerce") || c.includes("market") || t.includes("stripe") || t.includes("hubspot") || t.includes("salesforce") || t.includes("shopify") || t.includes("paypal")) {
    return "Finance & Sales";
  }
  if (c.includes("data") || c.includes("search") || c.includes("research") || c.includes("analytic") || c.includes("crawl") || t.includes("firecrawl") || t.includes("exa") || t.includes("tavily") || t.includes("posthog") || t.includes("tableau")) {
    return "Research & Data";
  }
  if (c.includes("productiv") || c.includes("project") || c.includes("docs") || c.includes("calendar") || c.includes("note") || t.includes("notion") || t.includes("linear") || t.includes("jira") || t.includes("asana") || t.includes("cal.com")) {
    return "Productivity";
  }
  if (c.includes("automat") || c.includes("browser") || c.includes("workflow") || t.includes("browser-use") || t.includes("skyvern") || t.includes("playwright") || t.includes("zapier")) {
    return "Automation";
  }
  if (c.includes("ai") || c.includes("agent") || c.includes("llm") || c.includes("model") || c.includes("mcp")) {
    return "AI & Agents";
  }
  return "Development";
}

function buildPlugins699() {
  const xaiMarket = JSON.parse(
    fs.readFileSync(path.join(ASSETS_DIR, "grok_marketplace.json"), "utf8"),
  );
  const xaiIndex = JSON.parse(
    fs.readFileSync(path.join(ASSETS_DIR, "grok_plugin_index.json"), "utf8"),
  );
  const claudeMarket = JSON.parse(
    fs.readFileSync(path.join(SCRATCH_DIR, "claude_plugins.json"), "utf8"),
  );
  const holRaw = JSON.parse(
    fs.readFileSync(path.join(SCRATCH_DIR, "hol_plugins.json"), "utf8"),
  );
  const holList = Array.isArray(holRaw) ? holRaw : holRaw.plugins || [];

  const seen = new Set();
  const plugins = [];

  const pushPlugin = (entry) => {
    const id = slugify(entry.id || entry.name);
    if (!id || seen.has(id)) return false;
    seen.add(id);
    plugins.push({ ...entry, id });
    return true;
  };

  // ── Tier 1: All 37 Official xAI Grok Marketplace Plugins ─────────────────────
  const idxMap = xaiIndex.plugins || {};
  for (const item of xaiMarket.plugins || []) {
    const id = slugify(item.name);
    const sourceUrl = item.source?.url || item.homepage || "";
    const homepage = item.homepage || sourceUrl;
    const owner = extractGithubOwner(sourceUrl) || extractGithubOwner(homepage);
    const domains = Array.isArray(item.domains) ? item.domains : [];
    const domain = domains[0] || extractDomain(homepage);
    const idx = idxMap[item.name] || {};
    const skills = (idx.components?.skills || []).slice(0, 12).map((s) => ({
      name: s.name || "",
      description: cleanText(s.description || "", 140),
    }));
    const mcpServers = (idx.components?.mcpServers || [])
      .map((m) => m.name)
      .filter(Boolean);
    const matched = matchConnectorId(id, item.name, domain, owner);
    const iconKey = matchLocalIconKey(id, item.name, domain, owner, matched);
    const iconUrl = owner
      ? `https://github.com/${owner}.png?size=160`
      : domain
        ? `https://www.google.com/s2/favicons?domain=${domain}&sz=128`
        : "";
    const faviconUrl = domain
      ? `https://www.google.com/s2/favicons?domain=${domain}&sz=128`
      : "";

    pushPlugin({
      id,
      name: item.name,
      description: cleanText(item.description, 220),
      category: normalizePluginCategory(item.category, `${item.name} ${item.description}`),
      version: idx.version || "1.0.0",
      sha: item.source?.sha || idx.sha || "",
      source_url: sourceUrl,
      homepage,
      author: owner || "xAI Partner",
      icon_key: iconKey,
      icon_url: iconUrl,
      favicon_url: faviconUrl,
      keywords: (item.keywords || []).slice(0, 5),
      domains: domains.slice(0, 3),
      mcp_servers: mcpServers,
      skills,
      matched_connector_id: matched,
      source_badge: "xAI Official",
    });
  }
  const tier1Count = plugins.length;

  // ── Tier 2: Official Anthropic Claude Plugins (compatible .claude-plugin) ───
  for (const item of claudeMarket.plugins || []) {
    const id = slugify(item.name);
    if (!id || seen.has(id)) continue;
    const rawSource =
      typeof item.source === "string"
        ? `https://github.com/anthropics/claude-plugins-official/tree/main/${item.source.replace(/^\.\//, "")}`
        : item.source?.url || "";
    const homepage = item.homepage || rawSource;
    const owner = extractGithubOwner(rawSource) || extractGithubOwner(homepage) || "anthropics";
    const domain = extractDomain(homepage);
    const author = item.author?.name || owner;
    const matched = matchConnectorId(id, item.name, domain, owner);
    const iconKey = matchLocalIconKey(id, item.name, domain, owner, matched);
    const iconUrl =
      owner && owner !== "anthropics"
        ? `https://github.com/${owner}.png?size=160`
        : domain
          ? `https://www.google.com/s2/favicons?domain=${domain}&sz=128`
          : `https://github.com/${owner}.png?size=160`;
    const faviconUrl = domain
      ? `https://www.google.com/s2/favicons?domain=${domain}&sz=128`
      : "";

    pushPlugin({
      id,
      name: item.name,
      description: cleanText(item.description || `${author} official plugin integration.`, 220),
      category: normalizePluginCategory(item.category, `${item.name} ${item.description || ""}`),
      version: item.version || (typeof item.source === "object" && item.source?.ref?.startsWith("v") ? item.source.ref.slice(1) : "1.0.0"),
      sha: typeof item.source === "object" ? item.source?.sha || "" : "",
      source_url: rawSource,
      homepage,
      author,
      icon_key: iconKey,
      icon_url: iconUrl,
      favicon_url: faviconUrl,
      keywords: [item.category, author].filter(Boolean).slice(0, 4),
      domains: domain ? [domain] : [],
      mcp_servers: /mcp/i.test(`${item.name} ${item.description || ""}`) ? [id] : [],
      skills: [{ name: id, description: cleanText(item.description || "", 120) }],
      matched_connector_id: matched,
      source_badge: "Official Partner",
    });
  }
  const tier2Count = plugins.length - tier1Count;

  // ── Tier 3: Verified Grok, MCP & Agent-Skills from awesome-ai-plugins ──────
  const scoredHol = holList
    .filter((item) => item && item.name && item.url && (item.description || "").length >= 16)
    .map((item) => {
      let score = 0;
      const plat = String(item.platform || "").toLowerCase();
      if (plat === "grok") score += 1000;
      if (item.featured) score += 250;
      if (plat === "mcp") score += 180;
      if (plat === "claude-code") score += 130;
      if (plat === "agent-skills") score += 110;
      if (plat === "codex") score += 90;
      if (plat === "opencode" || plat === "deepseek-harness") score += 70;
      const owner = item.owner || extractGithubOwner(item.url) || "";
      if (matchLocalIconKey(slugify(item.name), item.name, null, owner, null)) score += 60;
      if ((item.description || "").length >= 45 && (item.description || "").length <= 240) score += 20;
      return { item, score, owner };
    })
    .sort((a, b) => b.score - a.score || a.item.name.localeCompare(b.item.name));

  for (const { item, owner } of scoredHol) {
    if (plugins.length >= TARGET_PLUGINS) break;
    const baseId = slugify(item.repo || item.name);
    const id = seen.has(baseId) ? slugify(`${owner}-${baseId}`) : baseId;
    if (!id || seen.has(id)) continue;

    const domain = extractDomain(item.homepage || item.url);
    const matched = matchConnectorId(id, item.name, domain, owner);
    const iconKey = matchLocalIconKey(id, item.name, domain, owner, matched);
    const plat = String(item.platform || "plugin").toLowerCase();
    const badge =
      plat === "grok"
        ? "Grok Ecosystem"
        : plat === "mcp"
          ? "MCP Server"
          : plat === "agent-skills"
            ? "Agent Skill"
            : plat === "claude-code"
              ? "Claude Ecosystem"
              : "AI Plugin";
    const iconUrl = owner
      ? `https://github.com/${owner}.png?size=160`
      : domain
        ? `https://www.google.com/s2/favicons?domain=${domain}&sz=128`
        : "";
    const faviconUrl = domain
      ? `https://www.google.com/s2/favicons?domain=${domain}&sz=128`
      : "";

    pushPlugin({
      id,
      name: item.name,
      description: cleanText(item.description, 220),
      category: normalizePluginCategory(item.category, `${item.name} ${item.description}`),
      version: "1.0.0",
      sha: "",
      source_url: item.url || "",
      homepage: item.homepage || item.url || "",
      author: owner || "Community",
      icon_key: iconKey,
      icon_url: iconUrl,
      favicon_url: faviconUrl,
      keywords: (item.ecosystems || [plat]).filter(Boolean).slice(0, 4),
      domains: domain ? [domain] : [],
      mcp_servers: plat === "mcp" ? [id] : [],
      skills: [{ name: id, description: cleanText(item.description, 120) }],
      matched_connector_id: matched,
      source_badge: badge,
    });
  }

  const tier3Count = plugins.length - tier1Count - tier2Count;
  return { plugins, stats: { tier1Count, tier2Count, tier3Count, total: plugins.length } };
}

const BOT_CATEGORY_LABELS = {
  "coding-shipping": "Coding & Shipping",
  "teams-handoffs": "Teams & Handoffs",
  "customer-sales": "Customer & Sales",
  "research-briefings": "Research & Briefings",
  "inbox-calendar": "Inbox & Calendar",
  "content-publishing": "Content & Publishing",
  "finance-ops": "Finance & Ops",
  "personal-admin": "Personal & Admin",
};

function inferBotConnectorsAndPlugins(entry, validPluginIds) {
  const hay = `${entry.name} ${entry.summary || ""} ${entry.official_summary || ""} ${entry.category || ""} ${(entry.tags || []).join(" ")}`.toLowerCase();
  const connectors = new Set();
  const plugins = new Set();

  const cat = entry.category || "";
  if (cat === "coding-shipping") {
    connectors.add("mcp.github");
    connectors.add("mcp.sentry");
    plugins.add("superpowers");
    plugins.add("sentry");
  } else if (cat === "teams-handoffs") {
    connectors.add("google.gmail");
    connectors.add("google.calendar");
    connectors.add("mcp.notion");
    connectors.add("mcp.slack");
    plugins.add("superpowers");
  } else if (cat === "customer-sales") {
    connectors.add("google.gmail");
    connectors.add("mcp.hubspot");
    connectors.add("mcp.slack");
    plugins.add("exa");
  } else if (cat === "research-briefings") {
    connectors.add("mcp.firecrawl");
    connectors.add("mcp.exa");
    connectors.add("mcp.notion");
    plugins.add("firecrawl");
    plugins.add("exa");
  } else if (cat === "inbox-calendar") {
    connectors.add("google.gmail");
    connectors.add("google.calendar");
    connectors.add("android.calendar");
    connectors.add("android.notifications");
  } else if (cat === "content-publishing") {
    connectors.add("social.x");
    connectors.add("mcp.notion");
    connectors.add("mcp.figma");
    plugins.add("firecrawl");
  } else if (cat === "finance-ops") {
    connectors.add("mcp.stripe");
    connectors.add("google.sheets");
    connectors.add("google.gmail");
    plugins.add("stripe");
  } else {
    connectors.add("android.calendar");
    connectors.add("android.notifications");
    connectors.add("google.gmail");
  }

  // Keyword enrichment
  if (hay.includes("zalo")) connectors.add("android.zalo");
  if (hay.includes("whatsapp")) connectors.add("android.whatsapp");
  if (hay.includes("telegram")) connectors.add("social.telegram");
  if (hay.includes("linkedin")) connectors.add("social.linkedin");
  if (hay.includes("twitter") || /\bx\b/.test(hay) || hay.includes("social")) connectors.add("social.x");
  if (hay.includes("figma") || hay.includes("design") || hay.includes("presentation") || hay.includes("deck")) {
    connectors.add("mcp.figma");
    connectors.add("mcp.canva");
    plugins.add("figma");
  }
  if (hay.includes("vercel") || hay.includes("deploy")) {
    connectors.add("mcp.vercel");
    plugins.add("vercel");
  }
  if (hay.includes("cloudflare")) {
    connectors.add("mcp.cloudflare");
    plugins.add("cloudflare");
  }
  if (hay.includes("datadog") || hay.includes("monitor") || hay.includes("performance") || hay.includes("sre")) {
    connectors.add("mcp.datadog");
    plugins.add("datadog");
  }
  if (hay.includes("seo") || hay.includes("audit") || hay.includes("competit") || hay.includes("research")) {
    connectors.add("mcp.firecrawl");
    connectors.add("mcp.exa");
    plugins.add("firecrawl");
    plugins.add("exa");
  }
  if (hay.includes("linear") || hay.includes("bug") || hay.includes("ticket") || hay.includes("issue")) {
    connectors.add("mcp.linear");
  }
  if (hay.includes("jira") || hay.includes("confluence")) connectors.add("mcp.atlassian");
  if (hay.includes("calendar") || hay.includes("meeting") || hay.includes("schedule")) {
    connectors.add("google.calendar");
    connectors.add("android.calendar");
    plugins.add("calcom");
  }
  if (hay.includes("sheet") || hay.includes("invoice") || hay.includes("expense") || hay.includes("finance")) {
    connectors.add("google.sheets");
  }
  if (hay.includes("doc") || hay.includes("newsletter") || hay.includes("report") || hay.includes("brief")) {
    connectors.add("google.docs");
    connectors.add("mcp.notion");
  }
  if (hay.includes("security")) plugins.add("pi-security");

  return {
    suggested_connectors: Array.from(connectors).slice(0, 5),
    suggested_plugins: Array.from(plugins)
      .filter((p) => validPluginIds.has(p))
      .slice(0, 4),
  };
}

function buildStartersForBot(name, category, summary) {
  const shortName = name.trim();
  const s = summary.toLowerCase();
  const map = {
    "coding-shipping": [
      `Run a quick audit for ${shortName} right now`,
      "Surface top blockers and highest-impact fixes",
      "Draft an actionable engineering checklist",
      "Check recent changes and flag regressions",
    ],
    "teams-handoffs": [
      "Summarize today's priorities and urgent threads",
      "Prep my next meeting brief with open decisions",
      "Draft a crisp weekly status update for the team",
      "Flag any overdue handoffs or missing owners",
    ],
    "customer-sales": [
      "Brief me on key accounts and open follow-ups",
      "Draft a personalized outreach message for review",
      "Highlight churn risks and renewal deadlines",
      "Summarize pipeline movement and next actions",
    ],
    "research-briefings": [
      "Compile an evidence-backed briefing with sources",
      "Compare top 3 competitors in a decision table",
      "Highlight what changed this week and why it matters",
      "Save a clean executive summary to my Library",
    ],
    "inbox-calendar": [
      "Triage unread messages into Urgent, Reply & FYI",
      "Check calendar conflicts and protect deep-work blocks",
      "Draft concise replies for high-priority threads",
      "Summarize everything waiting on my approval",
    ],
    "content-publishing": [
      "Draft 3 hook variations tailored to our audience",
      "Build this week's content & publishing calendar",
      "Polish this draft into crisp, scannable copy",
      "Repurpose our latest update into multi-channel posts",
    ],
    "finance-ops": [
      "Review pending invoices, renewals & anomalies",
      "Summarize spend trends in a structured table",
      "Flag upcoming vendor or contract deadlines",
      "Prepare this week's finance ops checkpoint",
    ],
    "personal-admin": [
      "Build my prioritized plan for today",
      "Check recurring tasks, bookings & subscriptions",
      "Compare options and give me a crisp shortlist",
      "Remind me of upcoming deadlines this week",
    ],
  };
  const base = map[category] || map["teams-handoffs"];
  if (s.includes("bug") || s.includes("reproduc")) {
    base[0] = "Reproduce the latest reported bug with minimal steps";
  }
  return base;
}

function buildBots95(validPluginIds) {
  const kyd = JSON.parse(fs.readFileSync(path.join(SCRATCH_DIR, "kyd_bots.json"), "utf8"));
  const entries = kyd.entries || [];

  // 1. All 57 Official Grok Bot / SpaceX team Bots first!
  const officials = entries
    .filter((e) => e.official === true)
    .sort((a, b) => {
      // Put Chief of Staff first as hero featured bot
      if (a.name === "Chief of Staff") return -1;
      if (b.name === "Chief of Staff") return 1;
      return a.name.localeCompare(b.name);
    });

  // 2. Top 38 verified community bots balanced across ALL 8 categories
  const remainingNeeded = TARGET_BOTS - officials.length; // 95 - 57 = 38
  const officialSlugs = new Set(officials.map((e) => e.slug));

  // Prioritize categories that had fewer official bots so all 8 categories feel rich!
  const targetCommunityQuota = {
    "inbox-calendar": 8,
    "research-briefings": 7,
    "personal-admin": 6,
    "content-publishing": 5,
    "coding-shipping": 5,
    "finance-ops": 3,
    "teams-handoffs": 2,
    "customer-sales": 2,
  };

  const byCat = {};
  for (const e of entries) {
    if (e.official || officialSlugs.has(e.slug)) continue;
    if (e.link_status !== 200) continue;
    if (!e.name || !e.summary || e.summary.length < 24) continue;
    if (/[^\x00-\x7F]/.test(e.name)) continue; // keep clean English/international titles
    const cat = e.category || "personal-admin";
    if (!byCat[cat]) byCat[cat] = [];
    byCat[cat].push(e);
  }

  for (const cat of Object.keys(byCat)) {
    byCat[cat].sort((a, b) => {
      const sa = (a.sources?.length || 0) * 100 + (a.official_summary ? 40 : 0) + (a.tags?.length || 0) * 10;
      const sb = (b.sources?.length || 0) * 100 + (b.official_summary ? 40 : 0) + (b.tags?.length || 0) * 10;
      if (sb !== sa) return sb - sa;
      return a.name.localeCompare(b.name);
    });
  }

  const pickedCommunity = [];
  const usedSlugs = new Set(officialSlugs);
  for (const [cat, quota] of Object.entries(targetCommunityQuota)) {
    const pool = byCat[cat] || [];
    let taken = 0;
    for (const item of pool) {
      if (taken >= quota || pickedCommunity.length >= remainingNeeded) break;
      if (usedSlugs.has(item.slug)) continue;
      usedSlugs.add(item.slug);
      pickedCommunity.push(item);
      taken += 1;
    }
  }
  // Fill any residual slots deterministically
  if (pickedCommunity.length < remainingNeeded) {
    for (const cat of Object.keys(byCat)) {
      for (const item of byCat[cat]) {
        if (pickedCommunity.length >= remainingNeeded) break;
        if (usedSlugs.has(item.slug)) continue;
        usedSlugs.add(item.slug);
        pickedCommunity.push(item);
      }
    }
  }

  const combined = [...officials, ...pickedCommunity].slice(0, TARGET_BOTS);

  const templates = combined.map((entry, idx) => {
    const h = fnv1a(`${entry.slug}:${entry.name}`);
    const isChiefOfStaff = entry.official && entry.name === "Chief of Staff";
    const shape = isChiefOfStaff
      ? "starburst"
      : MASCOT_SHAPES[(idx + (h % 5)) % MASCOT_SHAPES.length];
    const color = isChiefOfStaff
      ? "#8B5CF6"
      : MASCOT_COLORS[(idx * 5 + (h % 7)) % MASCOT_COLORS.length];

    const catRaw = entry.category || "teams-handoffs";
    const catLabel = BOT_CATEGORY_LABELS[catRaw] || "Productivity";
    const summary = cleanText(entry.official_summary || entry.summary, 220);
    const { suggested_connectors, suggested_plugins } = inferBotConnectorsAndPlugins(
      entry,
      validPluginIds,
    );
    const isProactive =
      isChiefOfStaff ||
      /watch|monitor|brief|daily|digest|triage|tracker|health|manager|coordinator|owner|cleaner|scout/i.test(
        `${entry.name} ${summary}`,
      );

    const sample_schedules = isProactive
      ? [
          {
            title: `${entry.name} Daily Pulse`,
            cron_expr: catRaw === "coding-shipping" ? "0 9 * * 1-5" : "30 8 * * *",
            prompt: `Run your ${entry.name} workflow: ${cleanText(entry.summary, 140)} Surface only high-signal updates and clear next actions.`,
          },
        ]
      : [];

    const id = isChiefOfStaff
      ? "tpl-chief-of-staff"
      : `tpl-${slugify(entry.slug || entry.name)}`;

    return {
      id,
      category: catLabel,
      tagline: cleanText(entry.summary, 180),
      popularity_badge: entry.official ? "Official" : "Community",
      official: Boolean(entry.official),
      author: entry.author?.name || "Grok Bot Team",
      author_handle: entry.author?.handle ? `@${entry.author.handle}` : "@grok",
      xai_import_url: entry.import || "",
      blueprint: {
        format: "androidcode.bot.template",
        version: 1,
        name: entry.name,
        description: summary,
        avatar_shape: shape,
        avatar_color: color,
        soul_markdown: `You are ${entry.name}. ${summary} Communicate clearly with scannable bullets, concrete evidence, and proactive next steps.`,
        use_soul_reply_style: true,
        permanent_rules:
          "Never leak credentials, API keys, or OTP codes. Always ask explicit confirmation before sending external messages, modifying production systems, or executing financial actions.",
        system_instructions: `Act as ${entry.name} (${catLabel}). Use connected apps and installed plugins to verify facts before acting, and present concise action cards.`,
        suggested_connectors,
        suggested_plugins,
        heartbeat_enabled: isProactive,
        heartbeat_interval_mins: isProactive ? 120 : 240,
        active_hours: { active_from: 7, active_to: 22 },
        sample_schedules,
        starter_prompts: buildStartersForBot(entry.name, catRaw, summary),
      },
    };
  });

  return {
    templates,
    stats: {
      total: templates.length,
      official: templates.filter((t) => t.official).length,
      community: templates.filter((t) => !t.official).length,
    },
  };
}

function main() {
  const { plugins, stats: pStats } = buildPlugins699();
  const validPluginIds = new Set(plugins.map((p) => p.id));
  const { templates, stats: bStats } = buildBots95(validPluginIds);

  if (plugins.length !== TARGET_PLUGINS) {
    throw new Error(`Expected ${TARGET_PLUGINS} plugins, got ${plugins.length}`);
  }
  if (templates.length !== TARGET_BOTS) {
    throw new Error(`Expected ${TARGET_BOTS} bots, got ${templates.length}`);
  }

  const pluginsPath = path.join(ASSETS_DIR, "grok_plugins_699.json");
  const botsPath = path.join(ASSETS_DIR, "grok_bots_95.json");

  fs.writeFileSync(
    pluginsPath,
    JSON.stringify({ version: 1, count: plugins.length, plugins }),
    "utf8",
  );
  fs.writeFileSync(
    botsPath,
    JSON.stringify({ version: 1, count: templates.length, templates }),
    "utf8",
  );

  const pSizeKb = (fs.statSync(pluginsPath).size / 1024).toFixed(1);
  const bSizeKb = (fs.statSync(botsPath).size / 1024).toFixed(1);
  const localIcons = plugins.filter((p) => p.icon_key).length;
  const remoteIcons = plugins.filter((p) => !p.icon_key && (p.icon_url || p.favicon_url)).length;
  const connectorLinks = plugins.filter((p) => p.matched_connector_id).length;

  console.log("Generated Marketplace Catalogs:");
  console.log(`  Bots:    ${bStats.total} (${bStats.official} official + ${bStats.community} community) -> ${botsPath} (${bSizeKb} KB)`);
  console.log(`  Plugins: ${pStats.total} (xAI=${pStats.tier1Count}, Claude=${pStats.tier2Count}, Ecosystem=${pStats.tier3Count}) -> ${pluginsPath} (${pSizeKb} KB)`);
  console.log(`  Icons:   ${localIcons} local bundled SVGs + ${remoteIcons} real vendor/GitHub icons = ${localIcons + remoteIcons}/${plugins.length}`);
  console.log(`  Auto-linked to AndroidCode 81 Connectors: ${connectorLinks} plugins`);
}

main();
