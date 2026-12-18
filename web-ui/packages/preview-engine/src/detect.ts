/**
 * Entry point, framework, SSR rejection, and Tailwind detection for Tier 0 Instant Preview
 * (Design Doc §0.4, §1.1, §1.4, §1.7 — P1-08).
 */

import { normalizeVfsPath, type VirtualFS } from "./vfs.js";

export type PreviewFramework = "react" | "preact" | "vue" | "svelte" | "static" | "ssr" | "unknown";
export type TailwindMode = "none" | "v4" | "v3";

export interface PreviewProjectDetection {
  readonly supported: boolean;
  readonly framework: PreviewFramework;
  readonly entryPath: string | null;
  readonly indexHtmlPath: string | null;
  readonly tailwind: TailwindMode;
  readonly dependencies: Record<string, string>;
  readonly warnings: string[];
  readonly unsupportedReason?: string;
  readonly suggestedTiers: readonly string[];
}

const SSR_FRAMEWORKS = ["next", "nuxt", "@sveltejs/kit", "@remix-run/react", "@remix-run/node", "astro"];
const DEFAULT_ENTRY_CANDIDATES = [
  "src/main.tsx",
  "src/main.ts",
  "src/main.jsx",
  "src/main.js",
  "src/index.tsx",
  "src/index.ts",
  "src/index.jsx",
  "src/index.js",
];

function parsePackageJson(vfs: VirtualFS): {
  deps: Record<string, string>;
  devDeps: Record<string, string>;
} {
  const raw = vfs.readText("package.json");
  if (!raw) return { deps: {}, devDeps: {} };
  try {
    const parsed = JSON.parse(raw) as {
      dependencies?: Record<string, string>;
      devDependencies?: Record<string, string>;
    };
    return {
      deps: parsed.dependencies ?? {},
      devDeps: parsed.devDependencies ?? {},
    };
  } catch {
    return { deps: {}, devDeps: {} };
  }
}

function extractEntryFromIndexHtml(html: string): string | null {
  const re = /<script\b[^>]*type=["']module["'][^>]*src=["']([^"']+)["'][^>]*>/i;
  const altRe = /<script\b[^>]*src=["']([^"']+)["'][^>]*type=["']module["'][^>]*>/i;
  const m = re.exec(html) ?? altRe.exec(html);
  const src = m?.[1]?.trim();
  if (!src || /^https?:\/\//i.test(src)) return null;
  return normalizeVfsPath(src);
}

function detectTailwind(
  vfs: VirtualFS,
  allDeps: Record<string, string>,
): { mode: TailwindMode; warnings: string[] } {
  const warnings: string[] = [];
  let mode: TailwindMode = "none";

  for (const path of vfs.paths()) {
    if (path.endsWith(".scss") || path.endsWith(".sass")) {
      warnings.push(
        `Sass stylesheet '${path}' detected: Tier 0 Instant Preview does not run Sass preprocessor; switch to Local Pack (T1) or Linux (T2) for full Sass builds.`,
      );
    }
    if (path.endsWith(".css")) {
      const content = vfs.readText(path) ?? "";
      if (/@import\s+["']tailwindcss["']/.test(content)) {
        mode = "v4";
      } else if (/@tailwind\s+(base|components|utilities)/.test(content)) {
        if (mode === "none") mode = "v3";
      }
    }
  }

  if (mode === "none" && allDeps["tailwindcss"]) {
    const ver = allDeps["tailwindcss"];
    mode = /^[\^~]?4\b/.test(ver) ? "v4" : "v3";
  }

  for (const cfg of ["postcss.config.js", "postcss.config.cjs", "postcss.config.mjs"]) {
    const raw = vfs.readText(cfg);
    if (raw && !/tailwindcss/.test(raw)) {
      warnings.push(
        `Custom PostCSS config '${cfg}' detected: non-Tailwind PostCSS plugins require Local Pack (T1) or Linux (T2).`,
      );
    }
  }

  return { mode, warnings };
}

export function detectPreviewProject(vfs: VirtualFS): PreviewProjectDetection {
  const { deps, devDeps } = parsePackageJson(vfs);
  const allDeps: Record<string, string> = { ...devDeps, ...deps };
  const warnings: string[] = [];

  // 1. Check SSR meta-frameworks (not supported by Tier 0 importmap SPA engine).
  for (const ssrPkg of SSR_FRAMEWORKS) {
    if (ssrPkg in allDeps) {
      return {
        supported: false,
        framework: "ssr",
        entryPath: null,
        indexHtmlPath: vfs.has("index.html") ? "index.html" : null,
        tailwind: "none",
        dependencies: deps,
        warnings,
        unsupportedReason: `Detected SSR framework '${ssrPkg}'. Tier 0 Instant Preview only runs client-side SPAs; use Local Pack (T1), Linux (T2), or Remote SSH (T3).`,
        suggestedTiers: ["local_pack", "avf_linux", "proot_linux", "remote_ssh"],
      };
    }
  }

  const indexHtmlPath = vfs.has("index.html") ? "index.html" : null;
  let entryPath: string | null = null;
  if (indexHtmlPath) {
    const html = vfs.readText(indexHtmlPath) ?? "";
    const fromHtml = extractEntryFromIndexHtml(html);
    if (fromHtml && vfs.has(fromHtml)) {
      entryPath = fromHtml;
    }
  }
  if (!entryPath) {
    for (const candidate of DEFAULT_ENTRY_CANDIDATES) {
      if (vfs.has(candidate)) {
        entryPath = candidate;
        break;
      }
    }
  }

  let framework: PreviewFramework = "unknown";
  if ("react" in allDeps || "react-dom" in allDeps) {
    framework = "react";
  } else if ("preact" in allDeps) {
    framework = "preact";
  } else if ("vue" in allDeps) {
    framework = "vue";
  } else if ("svelte" in allDeps) {
    framework = "svelte";
  } else if (indexHtmlPath) {
    framework = "static";
  }

  const tw = detectTailwind(vfs, allDeps);
  warnings.push(...tw.warnings);

  if (framework === "svelte") {
    return {
      supported: false,
      framework: "svelte",
      entryPath,
      indexHtmlPath,
      tailwind: tw.mode,
      dependencies: deps,
      warnings,
      unsupportedReason: "Svelte compilation is scheduled for a later release; run via Local Pack (T1) or Linux (T2).",
      suggestedTiers: ["local_pack", "proot_linux", "avf_linux", "remote_ssh"],
    };
  }

  const supported =
    framework === "static" ||
    ((framework === "react" || framework === "preact" || framework === "vue") && entryPath !== null);

  return {
    supported,
    framework,
    entryPath,
    indexHtmlPath,
    tailwind: tw.mode,
    dependencies: deps,
    warnings,
    ...(supported
      ? {}
      : {
          unsupportedReason: "No supported SPA entry point (index.html or src/main.*) found for Tier 0 Instant Preview.",
        }),
    suggestedTiers: supported ? ["instant"] : ["local_pack", "proot_linux", "avf_linux", "remote_ssh"],
  };
}
