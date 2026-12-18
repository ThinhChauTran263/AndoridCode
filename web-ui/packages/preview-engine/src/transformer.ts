/**
 * Pluggable `Transformer` interface + `EsbuildWasmTransformer` (Design Doc §1.3, §1.4 — P1-08).
 *
 * Uses `esbuild-wasm` v1 (`context()` + `rebuild()` for incremental rebuilds, `write: false`,
 * `outfile: "/bundle.js"`, `sourcemap: "external"`, `jsx: "automatic"`, `target: "es2020"`).
 * In browsers/Android WebView, loads `esbuild.wasm` from local bundled assets using
 * `WebAssembly.compileStreaming` with automatic `WebAssembly.compile(await res.arrayBuffer())`
 * fallback for WebViews lacking `application/wasm` streaming support.
 */

import * as esbuild from "esbuild-wasm";
import { createAssetPlugin, type EmittedAsset } from "./plugins/asset-plugin.js";
import { createBareExternalPlugin } from "./plugins/bare-external.js";
import { createCssPlugin } from "./plugins/css-plugin.js";
import { createEnvPlugin } from "./plugins/env-plugin.js";
import { createVfsPlugin } from "./plugins/vfs-plugin.js";
import { createVuePlugin, type VueSfcCompiler } from "./plugins/vue-plugin.js";
import type { VirtualFS } from "./vfs.js";

export interface TransformRequest {
  readonly entryPath: string;
  readonly vfs: VirtualFS;
  readonly env?: Record<string, string>;
  readonly jsxImportSource?: string;
  readonly vueSfcCompiler?: VueSfcCompiler;
}

export interface TransformDiagnostic {
  readonly text: string;
  readonly file?: string;
  readonly line?: number;
  readonly column?: number;
}

export interface TransformResult {
  readonly ok: boolean;
  readonly bundleJs: string;
  readonly sourcemapJson: string | null;
  readonly cssFiles: ReadonlyMap<string, string>;
  readonly assets: ReadonlyMap<string, EmittedAsset>;
  readonly externalSpecs: readonly string[];
  readonly errors: readonly TransformDiagnostic[];
  readonly warnings: readonly TransformDiagnostic[];
  readonly durationMs: number;
}

export interface Transformer {
  readonly name: string;
  init(options?: { wasmURL?: string; wasmModule?: WebAssembly.Module }): Promise<void>;
  bundle(req: TransformRequest): Promise<TransformResult>;
  dispose(): Promise<void>;
}

let esbuildInitPromise: Promise<void> | null = null;

/**
 * Compiles `esbuild.wasm` in browser/WebView contexts, preferring `compileStreaming`
 * and transparently falling back to `ArrayBuffer` compilation if MIME or streaming fails.
 */
export async function loadWasmModuleWithFallback(wasmURL: string): Promise<WebAssembly.Module> {
  const res = await fetch(wasmURL);
  if (!res.ok) {
    throw new Error(`Failed to fetch esbuild.wasm from ${wasmURL} (HTTP ${res.status})`);
  }
  if (typeof WebAssembly.compileStreaming === "function") {
    try {
      return await WebAssembly.compileStreaming(res.clone());
    } catch {
      // Fallback for WebViews that omit `application/wasm` streaming support.
    }
  }
  const bytes = await res.arrayBuffer();
  return WebAssembly.compile(bytes);
}

async function ensureEsbuildInitialized(options?: {
  wasmURL?: string;
  wasmModule?: WebAssembly.Module;
}): Promise<void> {
  if (esbuildInitPromise) return esbuildInitPromise;
  esbuildInitPromise = (async () => {
    const isBrowserLike =
      typeof window !== "undefined" || typeof self !== "undefined";
    if (!isBrowserLike && !options?.wasmModule && !options?.wasmURL) {
      // Node.js runtime (`esbuild-wasm` auto-starts its bundled service binary/wasm).
      return;
    }
    if (options?.wasmModule) {
      await esbuild.initialize({ wasmModule: options.wasmModule, worker: false });
      return;
    }
    const wasmURL = options?.wasmURL ?? "./preview-engine/esbuild.wasm";
    const wasmModule = await loadWasmModuleWithFallback(wasmURL);
    await esbuild.initialize({ wasmModule, worker: false });
  })();
  try {
    await esbuildInitPromise;
  } catch (err) {
    esbuildInitPromise = null;
    throw err;
  }
}

function mapEsbuildMessages(messages: readonly esbuild.Message[]): TransformDiagnostic[] {
  return messages.map((m) => ({
    text: m.text,
    ...(m.location
      ? {
          file: m.location.file,
          line: m.location.line,
          column: m.location.column,
        }
      : {}),
  }));
}

export class EsbuildWasmTransformer implements Transformer {
  readonly name = "esbuild-wasm";

  private ctx: esbuild.BuildContext | null = null;
  private ctxKey: string | null = null;
  private currentVfs: VirtualFS | null = null;
  private currentAssets = new Map<string, EmittedAsset>();
  private currentCss = new Map<string, string>();
  private currentExternals = new Set<string>();
  private currentVueCompiler: VueSfcCompiler | undefined;

  async init(options?: { wasmURL?: string; wasmModule?: WebAssembly.Module }): Promise<void> {
    await ensureEsbuildInitialized(options);
  }

  async bundle(req: TransformRequest): Promise<TransformResult> {
    const started = performance.now();
    await this.init();

    this.currentVfs = req.vfs;
    this.currentAssets = new Map();
    this.currentCss = new Map();
    this.currentExternals = new Set();
    this.currentVueCompiler = req.vueSfcCompiler;

    const envKey = JSON.stringify(req.env ?? {});
    const key = `${req.entryPath}|${req.jsxImportSource ?? "react"}|${envKey}`;

    if (!this.ctx || this.ctxKey !== key) {
      if (this.ctx) {
        await this.ctx.dispose();
        this.ctx = null;
      }

      const getVfs = (): VirtualFS => {
        if (!this.currentVfs) {
          throw new Error("EsbuildWasmTransformer has no active VirtualFS");
        }
        return this.currentVfs;
      };

      // Plugins delegate dynamically to `this.current*` so `ctx.rebuild()` stays incremental.
      const vfsPlugin = createVfsPlugin(getVfs);
      const bareExternal = createBareExternalPlugin((spec) => {
        this.currentExternals.add(spec);
      });
      const dynamicAssetsPlugin: esbuild.Plugin = {
        name: "ac-asset-plugin-proxy",
        setup: (b) => createAssetPlugin(getVfs, this.currentAssets).setup(b),
      };
      const dynamicCssPlugin: esbuild.Plugin = {
        name: "ac-css-plugin-proxy",
        setup: (b) =>
          createCssPlugin(getVfs, this.currentAssets, this.currentCss).setup(b),
      };
      const dynamicVuePlugin: esbuild.Plugin = {
        name: "ac-vue-plugin-proxy",
        setup: (b) =>
          createVuePlugin(
            getVfs,
            (filename, source) => {
              if (!this.currentVueCompiler) {
                throw new Error(`Vue SFC compiler not configured for '${filename}'`);
              }
              return this.currentVueCompiler(filename, source);
            },
            this.currentCss,
          ).setup(b),
      };
      const envPlugin = createEnvPlugin(req.env ?? {});

      this.ctx = await esbuild.context({
        entryPoints: [req.entryPath],
        bundle: true,
        write: false,
        outfile: "/bundle.js",
        format: "esm",
        splitting: false,
        sourcemap: "external",
        jsx: "automatic",
        ...(req.jsxImportSource ? { jsxImportSource: req.jsxImportSource } : {}),
        target: "es2020",
        plugins: [
          envPlugin,
          dynamicVuePlugin,
          dynamicCssPlugin,
          dynamicAssetsPlugin,
          vfsPlugin,
          bareExternal,
        ],
      });
      this.ctxKey = key;
    }

    try {
      const output = await this.ctx.rebuild();
      const jsFile = output.outputFiles?.find((f) => f.path.endsWith("bundle.js"));
      const mapFile = output.outputFiles?.find((f) => f.path.endsWith("bundle.js.map"));
      return {
        ok: true,
        bundleJs: jsFile?.text ?? "",
        sourcemapJson: mapFile?.text ?? null,
        cssFiles: new Map(this.currentCss),
        assets: new Map(this.currentAssets),
        externalSpecs: Array.from(this.currentExternals).sort(),
        errors: [],
        warnings: mapEsbuildMessages(output.warnings),
        durationMs: Math.round(performance.now() - started),
      };
    } catch (err) {
      const buildErr = err as Partial<esbuild.BuildFailure>;
      const errors = Array.isArray(buildErr.errors)
        ? mapEsbuildMessages(buildErr.errors)
        : [{ text: err instanceof Error ? err.message : String(err) }];
      const warnings = Array.isArray(buildErr.warnings)
        ? mapEsbuildMessages(buildErr.warnings)
        : [];
      return {
        ok: false,
        bundleJs: "",
        sourcemapJson: null,
        cssFiles: new Map(this.currentCss),
        assets: new Map(this.currentAssets),
        externalSpecs: Array.from(this.currentExternals).sort(),
        errors,
        warnings,
        durationMs: Math.round(performance.now() - started),
      };
    }
  }

  async dispose(): Promise<void> {
    if (this.ctx) {
      await this.ctx.dispose();
      this.ctx = null;
      this.ctxKey = null;
    }
  }
}
