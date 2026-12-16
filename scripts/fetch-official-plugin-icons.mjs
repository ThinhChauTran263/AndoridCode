#!/usr/bin/env node
/**
 * Fetches remaining REAL official vector SVG brand icons cleanly with gentle concurrency
 * (`api.iconify.design` + `cdn.simpleicons.org` fallback), skipping already-saved files.
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const PLUGIN_ICONS_DIR = path.join(REPO_ROOT, "web-ui", "packages", "ui", "src", "assets", "plugin-icons");
const BRAND_ICONS_DIR = path.join(REPO_ROOT, "web-ui", "packages", "ui", "src", "assets", "brand-icons");

fs.mkdirSync(PLUGIN_ICONS_DIR, { recursive: true });

const TARGETS = [
  // Upgrades in brand-icons/ (always overwrite with real official crisp SVGs!)
  { out: path.join(BRAND_ICONS_DIR, "sentry.svg"), force: true, urls: ["https://cdn.simpleicons.org/sentry/FFFFFF", "https://api.iconify.design/simple-icons/sentry.svg?color=%23FFFFFF"] },
  { out: path.join(BRAND_ICONS_DIR, "datadog.svg"), force: true, urls: ["https://cdn.simpleicons.org/datadog/FFFFFF", "https://api.iconify.design/simple-icons/datadog.svg?color=%23FFFFFF"] },
  { out: path.join(BRAND_ICONS_DIR, "cloudflare.svg"), force: true, urls: ["https://api.iconify.design/logos/cloudflare-icon.svg", "https://cdn.simpleicons.org/cloudflare/F38020"] },
  // Remaining plugin-icons/
  { key: "railway", urls: ["https://cdn.simpleicons.org/railway/FFFFFF"] },
  { key: "clerk", urls: ["https://cdn.simpleicons.org/clerk/FFFFFF"] },
  { key: "expo", urls: ["https://cdn.simpleicons.org/expo/FFFFFF"] },
  { key: "unity", urls: ["https://cdn.simpleicons.org/unity/FFFFFF"] },
  { key: "calcom", urls: ["https://cdn.simpleicons.org/caldotcom/FFFFFF"] },
  { key: "1password", urls: ["https://cdn.simpleicons.org/1password/FFFFFF"] },
  { key: "elevenlabs", urls: ["https://cdn.simpleicons.org/elevenlabs/FFFFFF"] },
  { key: "anthropic", urls: ["https://cdn.simpleicons.org/anthropic/FFFFFF"] },
  { key: "openai", urls: ["https://cdn.simpleicons.org/openai/FFFFFF", "https://api.iconify.design/simple-icons/openai.svg?color=%23FFFFFF"] },
  { key: "adobe", urls: ["https://cdn.simpleicons.org/adobe/FFFFFF", "https://api.iconify.design/simple-icons/adobe.svg?color=%23FFFFFF"] },
  { key: "resend", urls: ["https://cdn.simpleicons.org/resend/FFFFFF"] },
  { key: "perplexity", urls: ["https://cdn.simpleicons.org/perplexity/FFFFFF"] },
  { key: "ollama", urls: ["https://cdn.simpleicons.org/ollama/FFFFFF"] },
  { key: "langchain", urls: ["https://cdn.simpleicons.org/langchain/FFFFFF"] },
  { key: "n8n", urls: ["https://cdn.simpleicons.org/n8n/FFFFFF"] },
  { key: "clickhouse", urls: ["https://cdn.simpleicons.org/clickhouse/FFCC01"] },
  { key: "framer", urls: ["https://cdn.simpleicons.org/framer/FFFFFF"] },
  { key: "cursor", urls: ["https://cdn.simpleicons.org/cursor/FFFFFF"] },
  { key: "mixpanel", urls: ["https://cdn.simpleicons.org/mixpanel/FFFFFF"] },
  { key: "planetscale", urls: ["https://cdn.simpleicons.org/planetscale/FFFFFF"] },
  { key: "upstash", urls: ["https://cdn.simpleicons.org/upstash/00E9A3"] },
  { key: "turso", urls: ["https://cdn.simpleicons.org/turso/4FF8D2"] },
  { key: "rust", urls: ["https://cdn.simpleicons.org/rust/FFFFFF"] },
  { key: "apple", urls: ["https://cdn.simpleicons.org/apple/FFFFFF"] },
  { key: "axiom", urls: ["https://cdn.simpleicons.org/axiom/FFFFFF", "https://api.iconify.design/simple-icons/axiom.svg?color=%23FFFFFF"] },
  { key: "convex", urls: ["https://api.iconify.design/simple-icons/convex.svg?color=%23FFFFFF"] },
];

function sanitizeSvg(svgText) {
  let s = svgText.trim();
  if (!s.startsWith("<svg")) return null;
  s = s.replace(/\swidth="[^"]*em"/gi, "").replace(/\sheight="[^"]*em"/gi, "");
  if (!/\swidth="/i.test(s) && /\sviewBox="/i.test(s)) {
    s = s.replace("<svg", '<svg width="64" height="64"');
  }
  return s;
}

async function fetchUrl(url) {
  try {
    const r = await fetch(url, {
      headers: { "User-Agent": "AndroidCode-IconFetcher/1.0" },
      signal: AbortSignal.timeout(10000),
    });
    if (!r.ok) return null;
    const t = await r.text();
    if (t.trim() === "404" || !t.includes("<svg")) return null;
    return sanitizeSvg(t);
  } catch {
    return null;
  }
}

async function main() {
  let ok = 0;
  let skipped = 0;
  const failed = [];
  for (let i = 0; i < TARGETS.length; i += 4) {
    const batch = TARGETS.slice(i, i + 4);
    await Promise.all(
      batch.map(async (t) => {
        const dest = t.out || path.join(PLUGIN_ICONS_DIR, `${t.key}.svg`);
        if (!t.force && fs.existsSync(dest) && fs.statSync(dest).size > 80) {
          skipped += 1;
          return;
        }
        for (const u of t.urls) {
          const svg = await fetchUrl(u);
          if (svg) {
            fs.writeFileSync(dest, svg, "utf8");
            ok += 1;
            return;
          }
        }
        failed.push(t.key || path.basename(dest));
      }),
    );
  }
  const allSaved = fs.readdirSync(PLUGIN_ICONS_DIR).filter((f) => f.endsWith(".svg"));
  console.log(`Done: fetched=${ok}, skipped=${skipped}, total plugin-icons=${allSaved.length}`);
  if (failed.length) console.log("Still missing:", failed.join(", "));
}

main();
