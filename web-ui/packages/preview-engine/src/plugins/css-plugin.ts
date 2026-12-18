/**
 * Plugin 4: CSS & CSS Modules plugin (Design Doc §1.3, §1.7 — P1-08 & P1-09).
 *
 * - Regular `.css`: rewrites `url(...)` references to `/__ac/asset/<hash>` and returns a tiny
 *   JS module that injects/updates a `<style data-ac-css="<path>">` tag (and records combined CSS
 *   for CSS-only hot swap!).
 * - `*.module.css`: deterministic scoped class map + `<style>` injection so CSS Modules work
 *   identically in `esbuild-wasm` single-file ESM bundles without an extra CSS output file.
 */

import type * as esbuild from "esbuild-wasm";
import { hashBytesHex, type VirtualFS } from "../vfs.js";
import { registerVfsAsset, type EmittedAsset } from "./asset-plugin.js";
import { resolveInVfs } from "./vfs-plugin.js";

const enc = new TextEncoder();

export function rewriteCssUrls(
  css: string,
  cssPath: string,
  vfs: VirtualFS,
  assets: Map<string, EmittedAsset>,
): string {
  return css.replace(/url\(\s*(["']?)([^)"']+)\1\s*\)/g, (full, quote: string, rawUrl: string) => {
    const trimmed = rawUrl.trim();
    if (
      !trimmed ||
      trimmed.startsWith("data:") ||
      trimmed.startsWith("http://") ||
      trimmed.startsWith("https://") ||
      trimmed.startsWith("#") ||
      trimmed.startsWith("/__ac/asset/")
    ) {
      return full;
    }
    const resolved = resolveInVfs(vfs, trimmed, cssPath);
    if (!resolved) return full;
    const assetUrl = registerVfsAsset(vfs, resolved, assets);
    return assetUrl ? `url(${quote || '"'}${assetUrl}${quote || '"'})` : full;
  });
}

export function scopeCssModule(
  css: string,
  modulePath: string,
): { scopedCss: string; classMap: Record<string, string> } {
  const scopeHash = hashBytesHex(enc.encode(modulePath)).slice(0, 6);
  const classMap: Record<string, string> = {};
  const scopedCss = css.replace(/\.([A-Za-z_][A-Za-z0-9_-]*)/g, (_m, cls: string) => {
    const scoped = `${cls}_${scopeHash}`;
    classMap[cls] = scoped;
    return `.${scoped}`;
  });
  return { scopedCss, classMap };
}

function buildStyleInjectorJs(
  styleId: string,
  cssText: string,
  defaultExport?: Record<string, string>,
): string {
  const exportLine = defaultExport ? `\nexport default ${JSON.stringify(defaultExport)};` : "";
  return `
(function() {
  if (typeof document === "undefined") return;
  var id = ${JSON.stringify(styleId)};
  var css = ${JSON.stringify(cssText)};
  var el = document.querySelector('style[data-ac-css="' + id + '"]');
  if (!el) {
    el = document.createElement("style");
    el.setAttribute("data-ac-css", id);
    document.head.appendChild(el);
  }
  el.textContent = css;
})();${exportLine}
`;
}

export function createCssPlugin(
  getVfs: () => VirtualFS,
  assets: Map<string, EmittedAsset>,
  collectedCss: Map<string, string>,
): esbuild.Plugin {
  return {
    name: "ac-css-plugin",
    setup(build) {
      build.onResolve({ filter: /\.css$/ }, (args) => {
        if (args.path.includes("?raw") || args.path.includes("?url")) return null;
        const resolved = resolveInVfs(getVfs(), args.path, args.importer);
        if (!resolved) return null;
        return { path: resolved, namespace: "ac-css" };
      });

      build.onLoad({ filter: /.*/, namespace: "ac-css" }, (args) => {
        const vfs = getVfs();
        const rawCss = vfs.readText(args.path);
        if (rawCss === undefined) {
          return { errors: [{ text: `CSS file not found in VirtualFS: ${args.path}` }] };
        }

        const rewritten = rewriteCssUrls(rawCss, args.path, vfs, assets);
        if (args.path.endsWith(".module.css")) {
          const { scopedCss, classMap } = scopeCssModule(rewritten, args.path);
          collectedCss.set(args.path, scopedCss);
          return {
            contents: buildStyleInjectorJs(args.path, scopedCss, classMap),
            loader: "js",
          };
        }

        collectedCss.set(args.path, rewritten);
        // Tailwind v4 stylesheets (`@import "tailwindcss"` / `@theme`) are emitted by
        // `InstantWebPreviewEngine` inside `<style type="text/tailwindcss">` for
        // `@tailwindcss/browser`. Injecting them into a regular `<style>` would cause
        // the browser to request `/tailwindcss` (HTTP 404).
        if (/@import\s+["']tailwindcss["']|@theme\b/.test(rewritten)) {
          return {
            contents: "export {};\n",
            loader: "js",
          };
        }
        return {
          contents: buildStyleInjectorJs(args.path, rewritten),
          loader: "js",
        };
      });
    },
  };
}
