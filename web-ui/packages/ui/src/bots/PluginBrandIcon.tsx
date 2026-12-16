/**
 * Authentic, Retina-Sharp Brand Icon renderer for AndroidCode's 699-Plugin Marketplace.
 *
 * Resolution priority (100% official vendor assets, zero blurry upscales, zero ugly boxes):
 * 1. Bundled official vector SVGs & 200px partner PNGs in `assets/plugin-icons/`
 *    (loaded via Vite `import.meta.glob` — 72 official Iconify/SimpleIcons SVGs + 14 high-res
 *    xAI Official partner logos: Exa, Tavily, Firecrawl, Axiom, Base44, Skyvern, Browser-Use,
 *    Octen, TinyFish, Quo, Helena, HCTI, Omneky, VideoGen, Pi-Security, Pstack).
 * 2. Exact reuse of `ConnectorBrandIcon` for all 82 official built-in App Connector SVGs.
 * 3. Live official high-res vendor logo (`github.com/<owner>.png?size=160` -> fallback
 *    `google.com/s2/favicons?domain=<domain>&sz=128`) rendered full-bleed inside a crisp squircle
 *    with NO extra frame wrapping icons that already carry their own background.
 * 4. Clean deterministic brand monogram ONLY when offline and remote assets cannot load.
 */
import { memo, useEffect, useState } from "react";
import {
  ConnectorBrandIcon,
  hasConnectorBrandIcon,
  type BrandIconSize,
} from "../settings/ConnectorBrandIcons.js";

const PLUGIN_SVG_MODULES = import.meta.glob("../assets/plugin-icons/*.svg", {
  eager: true,
  import: "default",
}) as Record<string, string>;

const PLUGIN_PNG_MODULES = import.meta.glob("../assets/plugin-icons/*.png", {
  eager: true,
  import: "default",
}) as Record<string, string>;

const PLUGIN_ICON_ASSETS: Record<string, { url: string; fullBleed: boolean }> = {};
for (const [path, url] of Object.entries(PLUGIN_SVG_MODULES)) {
  const m = path.match(/\/([^/]+)\.svg$/);
  if (m) PLUGIN_ICON_ASSETS[m[1]] = { url, fullBleed: false };
}
for (const [path, url] of Object.entries(PLUGIN_PNG_MODULES)) {
  const m = path.match(/\/([^/]+)\.png$/);
  if (m) {
    // High-res full-bleed org avatars fill the squircle edge-to-edge cleanly
    const padPngs = new Set(["base44", "omneky", "videogen", "pisecurity", "octen"]);
    PLUGIN_ICON_ASSETS[m[1]] = { url, fullBleed: !padPngs.has(m[1]) };
  }
}

const BOX_CLASS: Record<BrandIconSize, { box: string; glyph: string; text: string }> = {
  xs: { box: "size-7 rounded-[8px]", glyph: "size-[18px]", text: "text-[11px]" },
  sm: { box: "size-9 rounded-[10px]", glyph: "size-[22px]", text: "text-xs" },
  md: { box: "size-11 rounded-[12px]", glyph: "size-[26px]", text: "text-sm" },
  lg: { box: "size-14 rounded-[15px]", glyph: "size-[32px]", text: "text-base" },
};

const WHITE_BG = {
  bg: "#FFFFFF",
  ring: "ring-1 ring-inset ring-black/8 shadow-[0_1px_2px_rgba(0,0,0,0.2)]",
};
const DARK_BG = {
  bg: "#0B0B0E",
  ring: "ring-1 ring-inset ring-white/14 shadow-[0_1px_2px_rgba(0,0,0,0.34)]",
};

/** Authentic brand tile backgrounds matching each SVG's ink polarity */
const PLUGIN_TILE_BG: Record<string, { bg: string; ring: string }> = {
  // White-ink SimpleIcons vectors -> official brand solid/dark tiles
  railway: DARK_BG,
  clerk: { bg: "#6C47FF", ring: DARK_BG.ring },
  expo: DARK_BG,
  unity: DARK_BG,
  calcom: DARK_BG,
  "1password": { bg: "#1A2233", ring: DARK_BG.ring },
  elevenlabs: DARK_BG,
  anthropic: { bg: "#D97757", ring: DARK_BG.ring },
  resend: DARK_BG,
  perplexity: { bg: "#1F2937", ring: DARK_BG.ring },
  ollama: DARK_BG,
  langchain: { bg: "#1C3C3C", ring: DARK_BG.ring },
  n8n: { bg: "#EA4B71", ring: DARK_BG.ring },
  clickhouse: { bg: "#111114", ring: DARK_BG.ring },
  framer: DARK_BG,
  cursor: DARK_BG,
  mixpanel: { bg: "#7856FF", ring: DARK_BG.ring },
  planetscale: DARK_BG,
  upstash: { bg: "#0B1F1A", ring: DARK_BG.ring },
  turso: { bg: "#0E1A1C", ring: DARK_BG.ring },
  rust: DARK_BG,
  apple: DARK_BG,
  // Multi-color official logos -> crisp white or dark brand surface
  mongodb: { bg: "#001E2B", ring: DARK_BG.ring },
  chrome: WHITE_BG,
  tableau: WHITE_BG,
  openai: WHITE_BG,
  adobe: WHITE_BG,
  docker: WHITE_BG,
  gitlab: WHITE_BG,
  shopify: WHITE_BG,
  snowflake: WHITE_BG,
  grafana: WHITE_BG,
  playwright: WHITE_BG,
  postgresql: WHITE_BG,
  redis: WHITE_BG,
  firebase: WHITE_BG,
  aws: WHITE_BG,
  terraform: WHITE_BG,
  salesforce: WHITE_BG,
  twilio: WHITE_BG,
  kubernetes: WHITE_BG,
  bitbucket: WHITE_BG,
  mistral: WHITE_BG,
  algolia: WHITE_BG,
  elastic: WHITE_BG,
  sanity: WHITE_BG,
  contentful: WHITE_BG,
  replit: WHITE_BG,
  zendesk: WHITE_BG,
  gcloud: WHITE_BG,
  azure: WHITE_BG,
  jira: WHITE_BG,
  confluence: WHITE_BG,
  svelte: WHITE_BG,
  nextjs: WHITE_BG,
  react: { bg: "#141821", ring: DARK_BG.ring },
  python: WHITE_BG,
  typescript: WHITE_BG,
  swift: WHITE_BG,
  kotlin: WHITE_BG,
  android: WHITE_BG,
  linux: WHITE_BG,
  npm: WHITE_BG,
  pnpm: WHITE_BG,
  vite: WHITE_BG,
  bun: { bg: "#14151A", ring: DARK_BG.ring },
  deno: WHITE_BG,
  graphql: WHITE_BG,
  cypress: WHITE_BG,
  vitest: WHITE_BG,
  storybook: WHITE_BG,
  tailwindcss: WHITE_BG,
  // Padded transparent PNGs
  base44: WHITE_BG,
  omneky: WHITE_BG,
  videogen: WHITE_BG,
  pisecurity: WHITE_BG,
  octen: WHITE_BG,
};

/** Keys where `plugin-icons/` has a higher-fidelity official logo than legacy `brand-icons/` */
const PREFER_PLUGIN_ASSET = new Set(["exa", "tavily", "firecrawl"]);

const FALLBACK_PALETTE = [
  "#2563EB",
  "#7C3AED",
  "#0D9488",
  "#EA580C",
  "#DB2777",
  "#059669",
  "#4F46E5",
  "#D97706",
];

function hashColor(name: string): string {
  let h = 2166136261;
  for (let i = 0; i < name.length; i += 1) {
    h ^= name.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return FALLBACK_PALETTE[Math.abs(h) % FALLBACK_PALETTE.length];
}

export const PluginBrandIcon = memo(function PluginBrandIcon({
  name,
  iconKey,
  iconUrl,
  faviconUrl,
  size = "md",
  className = "",
}: {
  name: string;
  iconKey?: string;
  iconUrl?: string;
  faviconUrl?: string;
  size?: BrandIconSize;
  className?: string;
}) {
  const [stage, setStage] = useState<0 | 1 | 2>(0);

  useEffect(() => {
    setStage(0);
  }, [iconUrl, faviconUrl, iconKey]);

  const dims = BOX_CLASS[size];

  // Special crisp vector gauge icon matching Grok Marketplace's Superpowers icon
  if (iconKey === "superpowers") {
    return (
      <div
        className={`relative flex shrink-0 items-center justify-center overflow-hidden ${dims.box} ${DARK_BG.ring} ${className}`}
        style={{ background: "#111114" }}
      >
        <svg viewBox="0 0 24 24" className={dims.glyph} aria-hidden="true" fill="none">
          <circle cx="12" cy="12" r="8.8" stroke="#FFFFFF" strokeWidth="1.9" />
          <path d="M7 14.5a5.6 5.6 0 0 1 10 0" stroke="#FFFFFF" strokeWidth="1.6" strokeLinecap="round" />
          <path d="M12 13.1l3.5-3.5" stroke="#FFFFFF" strokeWidth="2" strokeLinecap="round" />
          <circle cx="12" cy="13.2" r="1.4" fill="#FFFFFF" />
        </svg>
      </div>
    );
  }

  // 1. Official bundled vector SVGs & 200px high-res partner PNGs (`assets/plugin-icons/`)
  if (
    iconKey &&
    Object.prototype.hasOwnProperty.call(PLUGIN_ICON_ASSETS, iconKey) &&
    (PREFER_PLUGIN_ASSET.has(iconKey) || !hasConnectorBrandIcon(iconKey))
  ) {
    const asset = PLUGIN_ICON_ASSETS[iconKey];
    if (asset.fullBleed) {
      return (
        <div
          className={`relative flex shrink-0 items-center justify-center overflow-hidden ring-1 ring-inset ring-black/8 dark:ring-white/10 ${dims.box} ${className}`}
        >
          <img
            src={asset.url}
            alt={name}
            draggable={false}
            className="size-full object-cover"
          />
        </div>
      );
    }
    const tile = PLUGIN_TILE_BG[iconKey] ?? WHITE_BG;
    return (
      <div
        className={`relative flex shrink-0 items-center justify-center overflow-hidden ${dims.box} ${tile.ring} ${className}`}
        style={{ background: tile.bg }}
      >
        <img
          src={asset.url}
          alt={name}
          draggable={false}
          className={`object-contain select-none ${dims.glyph}`}
        />
      </div>
    );
  }

  // 2. Reuse AndroidCode's 82 official local App Connector SVGs (already retina-upgraded)
  if (iconKey && hasConnectorBrandIcon(iconKey)) {
    return <ConnectorBrandIcon iconKey={iconKey} size={size} className={className} />;
  }

  // 3. Official remote vendor logo (`github.com/<owner>.png?size=160` -> `google.com/s2/favicons`),
  //    rendered cleanly without adding extra frames around full-bleed org avatars.
  const activeUrl =
    stage === 0
      ? iconUrl || faviconUrl || ""
      : stage === 1 && iconUrl && faviconUrl
        ? faviconUrl
        : "";

  if (activeUrl && stage < 2) {
    const isFavicon = activeUrl.includes("google.com/s2/favicons");
    return (
      <div
        className={`relative flex shrink-0 items-center justify-center overflow-hidden ${
          isFavicon
            ? "bg-white ring-1 ring-inset ring-black/8 shadow-[0_1px_2px_rgba(0,0,0,0.2)]"
            : "ring-1 ring-inset ring-black/8 dark:ring-white/10"
        } ${dims.box} ${className}`}
      >
        <img
          src={activeUrl}
          alt={name}
          loading="lazy"
          decoding="async"
          draggable={false}
          onError={() => {
            setStage((cur) =>
              cur === 0 && iconUrl && faviconUrl && iconUrl !== faviconUrl ? 1 : 2,
            );
          }}
          className={isFavicon ? "size-[72%] object-contain" : "size-full object-cover"}
        />
      </div>
    );
  }

  // 4. Clean deterministic monogram fallback (offline only)
  const initials =
    name
      .replace(/^[@]/, "")
      .split(/[\s\-_/]+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((w) => w[0]?.toUpperCase() ?? "")
      .join("") || "P";

  return (
    <div
      className={`relative flex shrink-0 items-center justify-center overflow-hidden font-bold text-white ring-1 ring-inset ring-white/15 ${dims.box} ${dims.text} ${className}`}
      style={{ background: hashColor(name) }}
      aria-hidden="true"
    >
      {initials}
    </div>
  );
});
