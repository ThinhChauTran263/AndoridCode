/**
 * Connects `@androidcode/preview-engine` (`InstantWebPreviewEngine`) to the live
 * `androidcode-extensions` RPC channel (`PreviewHost` + `EsmMirror`) and registers
 * `window.__AC_RUN_LIVE_PREVIEW__` for File Viewer & Chat "Run Live Preview" buttons (P1-12).
 */

import {
  DEFAULT_SHARED_SINGLETONS,
  EsbuildWasmTransformer,
  InstantWebPreviewEngine,
  VirtualFS,
  detectPreviewProject,
  type PreviewLock,
} from "@androidcode/preview-engine";
import type { IChannel } from "@zcode/rpc";

export interface InstantPreviewLaunchResult {
  readonly ok: boolean;
  readonly url?: string;
  readonly durationMs?: number;
  readonly unsupported?: boolean;
  readonly framework?: string;
  readonly reason?: string;
  readonly suggestedTiers?: readonly string[];
  readonly warnings?: readonly string[];
  readonly error?: string;
}

declare global {
  interface Window {
    __AC_RUN_LIVE_PREVIEW__?: (
      workspacePath?: string,
      options?: { networkBlocked?: boolean },
    ) => Promise<InstantPreviewLaunchResult>;
  }
}

function uint8ToBase64(bytes: Uint8Array): string {
  let bin = "";
  for (let i = 0; i < bytes.length; i++) {
    bin += String.fromCharCode(bytes[i] ?? 0);
  }
  return btoa(bin);
}

function parseExactVersionFallback(rawRange: string): string {
  const cleaned = rawRange.trim().replace(/^[\^~>=<=\s]+/, "");
  return /^\d+\.\d+\.\d+/.test(cleaned) ? cleaned : "latest";
}

function buildLockFromVfs(vfs: VirtualFS, dependencies: Record<string, string>): PreviewLock {
  const lockRaw = vfs.readText(".androidcode/preview-lock.json");
  if (lockRaw) {
    try {
      const parsed = JSON.parse(lockRaw) as PreviewLock;
      if (parsed && parsed.v === 1 && parsed.packages) {
        return parsed;
      }
    } catch {
      // Fall back to deriving lock from package.json dependencies.
    }
  }
  const packages: Record<string, { version: string }> = {};
  for (const [pkg, range] of Object.entries(dependencies)) {
    packages[pkg] = { version: parseExactVersionFallback(range) };
  }
  return {
    v: 1,
    cdn: "esm.sh",
    target: "es2022",
    shared: [...DEFAULT_SHARED_SINGLETONS],
    packages,
  };
}

export function installInstantPreviewBridge(extensionsChannel: IChannel): () => void {
  const transformer = new EsbuildWasmTransformer();
  const engine = new InstantWebPreviewEngine({ transformer });
  let initialized = false;
  let cachedTailwindBrowserBase64: string | null = null;

  async function loadTailwindBrowserBase64(): Promise<string | null> {
    if (cachedTailwindBrowserBase64 !== null) {
      return cachedTailwindBrowserBase64;
    }
    const res = await fetch("./preview-engine/tailwindcss-browser.js");
    if (!res.ok) {
      return null;
    }
    const bytes = new Uint8Array(await res.arrayBuffer());
    cachedTailwindBrowserBase64 = uint8ToBase64(bytes);
    return cachedTailwindBrowserBase64;
  }

  const runner = async (
    workspacePath?: string,
    options?: { networkBlocked?: boolean },
  ): Promise<InstantPreviewLaunchResult> => {
    try {
      const status = (await extensionsChannel.call("runtime.status", {
        workspacePath,
        startPreview: true,
      })) as {
        previewHost?: { origin: string; port: number; token: string } | null;
      };
      const snap = (await extensionsChannel.call("runtime.snapshotWorkspace", {
        workspacePath,
      })) as { files?: Record<string, string> };

      const vfs = VirtualFS.fromRecord(snap.files ?? {});
      const detection = detectPreviewProject(vfs);
      if (!detection.supported) {
        return {
          ok: false,
          unsupported: true,
          framework: detection.framework,
          reason: detection.unsupportedReason,
          suggestedTiers: detection.suggestedTiers,
          warnings: detection.warnings,
        };
      }

      if (!initialized) {
        await transformer.init({ wasmURL: "./preview-engine/esbuild.wasm" });
        initialized = true;
      }

      const previewHost = status.previewHost;
      if (!previewHost || !previewHost.port) {
        return { ok: false, error: "PreviewHost failed to start on loopback port." };
      }

      const tailwindAssetUrl =
        detection.tailwind === "v4"
          ? "/__ac/asset/tailwindcss-browser.js"
          : undefined;
      const tailwindBase64 =
        detection.tailwind === "v4" ? await loadTailwindBrowserBase64() : null;

      const lock = buildLockFromVfs(vfs, detection.dependencies);
      const built = await engine.build({
        vfs,
        lock,
        previewPort: previewHost.port,
        previewToken: previewHost.token,
        ...(tailwindAssetUrl ? { tailwindAssetUrl } : {}),
      });

      if (!built.ok) {
        return {
          ok: false,
          error: built.errors.map((e) => e.text).join("\n") || "Tier 0 preview build failed.",
          warnings: built.warnings,
        };
      }

      const assetsPayload = Array.from(built.assets.values()).map((a) => ({
        hash: a.hash,
        contentType: a.contentType,
        base64: uint8ToBase64(a.bytes),
      }));
      if (tailwindBase64) {
        assetsPayload.push({
          hash: "tailwindcss-browser.js",
          contentType: "application/javascript; charset=utf-8",
          base64: tailwindBase64,
        });
      }

      const published = (await extensionsChannel.call("runtime.publishPreview", {
        workspacePath,
        indexHtml: built.indexHtml,
        bundleJs: built.bundleJs,
        sourcemapJson: built.sourcemapJson,
        extraCss: built.combinedCss,
        assets: assetsPayload,
        cssOnly: built.cssOnly,
        networkBlocked: options?.networkBlocked ?? false,
      })) as { ok?: boolean; url?: string };

      if (!published.ok || !published.url) {
        return { ok: false, error: "Failed to publish preview bundle to PreviewHost." };
      }

      return {
        ok: true,
        url: published.url,
        durationMs: built.durationMs,
        warnings: built.warnings,
      };
    } catch (err) {
      return {
        ok: false,
        error: err instanceof Error ? err.message : String(err),
      };
    }
  };

  window.__AC_RUN_LIVE_PREVIEW__ = runner;
  return () => {
    if (window.__AC_RUN_LIVE_PREVIEW__ === runner) {
      delete window.__AC_RUN_LIVE_PREVIEW__;
    }
    void engine.dispose();
  };
}
