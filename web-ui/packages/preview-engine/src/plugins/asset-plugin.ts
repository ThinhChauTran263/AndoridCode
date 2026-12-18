/**
 * Plugin 3: Static asset plugin — emits images, fonts, SVGs, and `?url` files to `/__ac/asset/<hash>`
 * (Design Doc §1.3 — P1-08).
 */

import type * as esbuild from "esbuild-wasm";
import { resolveInVfs } from "./vfs-plugin.js";
import type { VirtualFS } from "../vfs.js";

export interface EmittedAsset {
  readonly hash: string;
  readonly contentType: string;
  readonly bytes: Uint8Array;
  readonly sourcePath: string;
}

const ASSET_EXT_MIME: Record<string, string> = {
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".gif": "image/gif",
  ".ico": "image/x-icon",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
  ".otf": "font/otf",
  ".mp3": "audio/mpeg",
  ".mp4": "video/mp4",
  ".webm": "video/webm",
  ".wasm": "application/wasm",
  ".txt": "text/plain; charset=utf-8",
};

export function mimeForAssetPath(path: string): string {
  const lower = path.toLowerCase();
  for (const [ext, mime] of Object.entries(ASSET_EXT_MIME)) {
    if (lower.endsWith(ext)) return mime;
  }
  return "application/octet-stream";
}

export function isBinaryAssetPath(path: string): boolean {
  const lower = path.toLowerCase();
  return (
    lower.endsWith(".svg") ||
    lower.endsWith(".png") ||
    lower.endsWith(".jpg") ||
    lower.endsWith(".jpeg") ||
    lower.endsWith(".webp") ||
    lower.endsWith(".gif") ||
    lower.endsWith(".ico") ||
    lower.endsWith(".woff") ||
    lower.endsWith(".woff2") ||
    lower.endsWith(".ttf") ||
    lower.endsWith(".otf") ||
    lower.endsWith(".mp3") ||
    lower.endsWith(".mp4") ||
    lower.endsWith(".webm")
  );
}

export function registerVfsAsset(
  vfs: VirtualFS,
  resolvedPath: string,
  assets: Map<string, EmittedAsset>,
): string | null {
  const entry = vfs.get(resolvedPath);
  if (!entry) return null;
  const key = entry.hash;
  if (!assets.has(key)) {
    assets.set(key, {
      hash: key,
      contentType: mimeForAssetPath(resolvedPath),
      bytes: entry.bytes,
      sourcePath: resolvedPath,
    });
  }
  return `/__ac/asset/${key}`;
}

export function createAssetPlugin(
  getVfs: () => VirtualFS,
  assets: Map<string, EmittedAsset>,
): esbuild.Plugin {
  return {
    name: "ac-asset-plugin",
    setup(build) {
      // Explicit `?url` suffix for any file.
      build.onResolve({ filter: /\?url$/ }, (args) => {
        const bare = args.path.replace(/\?url$/, "");
        const resolved = resolveInVfs(getVfs(), bare, args.importer);
        if (!resolved) return null;
        return { path: resolved, namespace: "ac-asset" };
      });

      // Implicit binary/image/font imports.
      build.onResolve(
        { filter: /\.(?:svg|png|jpe?g|webp|gif|ico|woff2?|ttf|otf|mp3|mp4|webm)$/i },
        (args) => {
          const resolved = resolveInVfs(getVfs(), args.path, args.importer);
          if (!resolved) return null;
          return { path: resolved, namespace: "ac-asset" };
        },
      );

      build.onLoad({ filter: /.*/, namespace: "ac-asset" }, (args) => {
        const url = registerVfsAsset(getVfs(), args.path, assets);
        if (!url) {
          return { errors: [{ text: `Asset not found in VirtualFS: ${args.path}` }] };
        }
        return {
          contents: `export default ${JSON.stringify(url)};`,
          loader: "js",
        };
      });
    },
  };
}
