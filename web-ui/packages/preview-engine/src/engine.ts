/**
 * InstantWebPreviewEngine — Tier 0 build coordinator (Design Doc §1.2–1.8 — P1-08).
 *
 * Pipeline: detect -> snapshot/diff -> importmap -> esbuild-wasm bundle -> rewrite index.html.
 */

import { detectPreviewProject, type PreviewProjectDetection } from "./detect.js";
import { buildImportMap, type ImportMapSpec, type PreviewLock } from "./importmap.js";
import { registerVfsAsset, type EmittedAsset } from "./plugins/asset-plugin.js";
import type { VueSfcCompiler } from "./plugins/vue-plugin.js";
import { compileTailwindV3Runtime } from "./tailwind-v3.js";
import {
  EsbuildWasmTransformer,
  type TransformDiagnostic,
  type Transformer,
} from "./transformer.js";
import type { VirtualFS } from "./vfs.js";
import { compileVueSfc } from "./workers/sfc.worker.js";

export interface PreviewBuildRequest {
  readonly vfs: VirtualFS;
  readonly lock: PreviewLock;
  readonly env?: Record<string, string>;
  readonly previewPort: number;
  readonly previewToken: string;
  readonly dev?: boolean;
  /** Inline preview shim source injected before `/bundle/bundle.js` (nonce-stamped by PreviewHost). */
  readonly shimScript?: string;
  /** Optional bundled Tailwind v4 browser compiler URL or inline script tag path. */
  readonly tailwindAssetUrl?: string;
}

export interface PreviewBuildOutput {
  readonly ok: boolean;
  readonly detection: PreviewProjectDetection;
  readonly importMap: ImportMapSpec;
  readonly indexHtml: string;
  readonly bundleJs: string;
  readonly sourcemapJson: string | null;
  readonly combinedCss: string;
  readonly assets: ReadonlyMap<string, EmittedAsset>;
  readonly cssOnly: boolean;
  readonly errors: readonly TransformDiagnostic[];
  readonly warnings: readonly string[];
  readonly durationMs: number;
}

export interface InstantWebPreviewEngineOptions {
  readonly transformer?: Transformer;
  readonly vueSfcCompiler?: VueSfcCompiler;
}

function stripOriginalEntryScript(html: string, entryPath: string | null): string {
  if (!entryPath) return html;
  const escaped = entryPath.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const re = new RegExp(
    `<script\\b[^>]*src=["']/?(?:\\./)?${escaped}["'][^>]*>\\s*</script>`,
    "gi",
  );
  return html.replace(re, "");
}

function injectIntoHead(html: string, snippet: string): string {
  if (/<head\b[^>]*>/i.test(html)) {
    return html.replace(/<head\b[^>]*>/i, (m) => `${m}\n${snippet}`);
  }
  return `<!doctype html><html><head>\n${snippet}\n</head><body>${html}</body></html>`;
}

function injectBeforeBodyEnd(html: string, snippet: string): string {
  if (/<\/body>/i.test(html)) {
    return html.replace(/<\/body>/i, `${snippet}\n</body>`);
  }
  return `${html}\n${snippet}`;
}

function defaultShimSnippet(previewPort: number, previewToken: string): string {
  return `(function(){
  var ws = new WebSocket("ws://127.0.0.1:${previewPort}/__ac/events?token=" + encodeURIComponent(${JSON.stringify(previewToken)}));
  function send(p){ try { if (ws.readyState === 1) ws.send(JSON.stringify(p)); } catch(_) {} }
  window.addEventListener("error", function(e){
    send({ type: "error", message: String(e.message || "Error"), file: e.filename || "", line: e.lineno || 0, col: e.colno || 0, stack: e.error && e.error.stack ? String(e.error.stack) : "" });
  });
  window.addEventListener("unhandledrejection", function(e){
    var r = e.reason;
    send({ type: "unhandledrejection", message: r && r.message ? String(r.message) : String(r), stack: r && r.stack ? String(r.stack) : "" });
  });
  ws.addEventListener("message", function(ev){
    try {
      var m = JSON.parse(ev.data);
      if (m.type === "reload") location.reload();
      if (m.type === "css-update") {
        var el = document.querySelector('style[data-ac-css="' + m.id + '"]');
        if (!el) { el = document.createElement("style"); el.setAttribute("data-ac-css", m.id); document.head.appendChild(el); }
        el.textContent = m.css;
      }
    } catch(_) {}
  });
})();`;
}

export class InstantWebPreviewEngine {
  private readonly transformer: Transformer;
  private readonly vueSfcCompiler: VueSfcCompiler | undefined;
  private lastVfs: VirtualFS | null = null;
  private lastBuild: PreviewBuildOutput | null = null;

  constructor(options: InstantWebPreviewEngineOptions = {}) {
    this.transformer = options.transformer ?? new EsbuildWasmTransformer();
    this.vueSfcCompiler = options.vueSfcCompiler ?? compileVueSfc;
  }

  async build(req: PreviewBuildRequest): Promise<PreviewBuildOutput> {
    const started = performance.now();
    const detection = detectPreviewProject(req.vfs);
    const importMap = buildImportMap(req.lock, {
      dev: req.dev ?? true,
      vueRuntimeOnly: detection.framework === "vue",
    });

    if (!detection.supported) {
      return {
        ok: false,
        detection,
        importMap,
        indexHtml: "",
        bundleJs: "",
        sourcemapJson: null,
        combinedCss: "",
        assets: new Map(),
        cssOnly: false,
        errors: [
          {
            text:
              detection.unsupportedReason ??
              "Unsupported project kind for Tier 0 Instant Preview",
          },
        ],
        warnings: [...detection.warnings],
        durationMs: Math.round(performance.now() - started),
      };
    }

    // Fast path for static HTML/CSS/JS sites without npm bundling.
    if (detection.framework === "static" && !detection.entryPath) {
      const assets = new Map<string, EmittedAsset>();
      for (const p of req.vfs.paths()) {
        if (p !== "index.html") {
          registerVfsAsset(req.vfs, p, assets);
        }
      }
      const rawHtml = req.vfs.readText("index.html") ?? "<!doctype html><html><body></body></html>";
      const shimCode = req.shimScript ?? defaultShimSnippet(req.previewPort, req.previewToken);
      const html = injectIntoHead(
        rawHtml,
        `<script data-ac-shim="1">${shimCode}</script>`,
      );
      const out: PreviewBuildOutput = {
        ok: true,
        detection,
        importMap,
        indexHtml: html,
        bundleJs: "",
        sourcemapJson: null,
        combinedCss: "",
        assets,
        cssOnly: false,
        errors: [],
        warnings: [...detection.warnings],
        durationMs: Math.round(performance.now() - started),
      };
      this.lastVfs = req.vfs;
      this.lastBuild = out;
      return out;
    }

    const diff = this.lastVfs ? this.lastVfs.diff(req.vfs) : null;
    const jsxImportSource = detection.framework === "preact" ? "preact" : undefined;

    const transformed = await this.transformer.bundle({
      entryPath: detection.entryPath!,
      vfs: req.vfs,
      ...(req.env ? { env: req.env } : {}),
      ...(jsxImportSource ? { jsxImportSource } : {}),
      ...(this.vueSfcCompiler ? { vueSfcCompiler: this.vueSfcCompiler } : {}),
    });

    const cssChunks = Array.from(transformed.cssFiles.values());
    let twV3StyleTag = "";
    if (detection.tailwind === "v3") {
      const compiledV3 = compileTailwindV3Runtime(req.vfs);
      cssChunks.unshift(compiledV3.css);
      twV3StyleTag = `<style data-ac-css="tailwind-v3">${compiledV3.css}</style>`;
    }
    const combinedCss = cssChunks.join("\n");
    const warnings = [
      ...detection.warnings,
      ...transformed.warnings.map((w) => w.text),
    ];

    if (!transformed.ok) {
      return {
        ok: false,
        detection,
        importMap,
        indexHtml: this.lastBuild?.indexHtml ?? "",
        bundleJs: "",
        sourcemapJson: null,
        combinedCss,
        assets: transformed.assets,
        cssOnly: false,
        errors: transformed.errors,
        warnings,
        durationMs: Math.round(performance.now() - started),
      };
    }

    const baseHtml =
      req.vfs.readText(detection.indexHtmlPath ?? "index.html") ??
      `<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Preview</title></head><body><div id="root"></div><div id="app"></div></body></html>`;

    const stripped = stripOriginalEntryScript(baseHtml, detection.entryPath);
    const importMapTag = `<script type="importmap">${JSON.stringify(importMap, null, 2)}</script>`;
    const shimCode = req.shimScript ?? defaultShimSnippet(req.previewPort, req.previewToken);
    const shimTag = `<script data-ac-shim="1">${shimCode}</script>`;
    const twV4CssBlocks =
      detection.tailwind === "v4"
        ? Array.from(transformed.cssFiles.values())
            .filter((css) => /@import\s+["']tailwindcss["']|@theme\b/.test(css))
            .map((css) => `<style type="text/tailwindcss">${css}</style>`)
            .join("\n")
        : "";
    const twTag =
      detection.tailwind === "v4"
        ? [
            `<script src="${req.tailwindAssetUrl ?? "./preview-engine/tailwindcss-browser.js"}"></script>`,
            twV4CssBlocks,
          ]
            .filter(Boolean)
            .join("\n")
        : twV3StyleTag;
    const headAdditions = [importMapTag, shimTag, twTag].filter(Boolean).join("\n");
    const withHead = injectIntoHead(stripped, headAdditions);
    const finalHtml = injectBeforeBodyEnd(
      withHead,
      `<script type="module" src="/bundle/bundle.js"></script>`,
    );

    const out: PreviewBuildOutput = {
      ok: true,
      detection,
      importMap,
      indexHtml: finalHtml,
      bundleJs: transformed.bundleJs,
      sourcemapJson: transformed.sourcemapJson,
      combinedCss,
      assets: transformed.assets,
      cssOnly: Boolean(diff?.cssOnly && this.lastBuild?.ok),
      errors: [],
      warnings,
      durationMs: Math.round(performance.now() - started),
    };

    this.lastVfs = req.vfs;
    this.lastBuild = out;
    return out;
  }

  async dispose(): Promise<void> {
    await this.transformer.dispose();
    this.lastVfs = null;
    this.lastBuild = null;
  }
}
