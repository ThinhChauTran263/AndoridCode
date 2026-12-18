/**
 * Plugin 1: VirtualFS resolver & loader for esbuild-wasm (Design Doc §1.3 — P1-08).
 */

import type * as esbuild from "esbuild-wasm";
import { normalizeVfsPath, type VirtualFS } from "../vfs.js";

const RESOLVE_EXTENSIONS = [".tsx", ".ts", ".jsx", ".js", ".mjs", ".mts", ".json", ".css", ".vue"];

function dirnamePosix(path: string): string {
  const idx = path.lastIndexOf("/");
  return idx <= 0 ? "" : path.slice(0, idx);
}

function joinPosix(base: string, rel: string): string {
  if (!base) return normalizeVfsPath(rel);
  return normalizeVfsPath(`${base}/${rel}`);
}

export function resolveInVfs(vfs: VirtualFS, specifier: string, importer?: string): string | null {
  let candidate: string;
  if (specifier.startsWith("@/")) {
    candidate = normalizeVfsPath(`src/${specifier.slice(2)}`);
  } else if (specifier.startsWith("/")) {
    candidate = normalizeVfsPath(specifier);
  } else if (specifier.startsWith(".")) {
    const dir = importer ? dirnamePosix(normalizeVfsPath(importer)) : "";
    candidate = joinPosix(dir, specifier);
  } else {
    candidate = normalizeVfsPath(specifier);
  }

  if (vfs.has(candidate)) return candidate;
  for (const ext of RESOLVE_EXTENSIONS) {
    if (vfs.has(`${candidate}${ext}`)) return `${candidate}${ext}`;
  }
  for (const ext of RESOLVE_EXTENSIONS) {
    if (vfs.has(`${candidate}/index${ext}`)) return `${candidate}/index${ext}`;
  }
  return null;
}

function loaderForPath(path: string): esbuild.Loader {
  if (path.endsWith(".tsx")) return "tsx";
  if (path.endsWith(".ts") || path.endsWith(".mts")) return "ts";
  if (path.endsWith(".jsx")) return "jsx";
  if (path.endsWith(".json")) return "json";
  return "js";
}

export function createVfsPlugin(getVfs: () => VirtualFS): esbuild.Plugin {
  return {
    name: "ac-vfs-plugin",
    setup(build) {
      // Handle `?raw` imports from VFS.
      build.onResolve({ filter: /\?raw$/ }, (args) => {
        const bare = args.path.replace(/\?raw$/, "");
        const resolved = resolveInVfs(getVfs(), bare, args.importer);
        if (!resolved) return null;
        return { path: resolved, namespace: "ac-raw" };
      });

      build.onLoad({ filter: /.*/, namespace: "ac-raw" }, (args) => {
        const text = getVfs().readText(args.path) ?? "";
        return {
          contents: `export default ${JSON.stringify(text)};`,
          loader: "js",
        };
      });

      // Handle relative, root-relative, and `@/` workspace imports.
      build.onResolve({ filter: /^(?:\.|\/|@\/)/ }, (args) => {
        if (args.path.includes("?url") || args.path.endsWith(".css") || args.path.endsWith(".vue")) {
          return null;
        }
        const resolved = resolveInVfs(getVfs(), args.path, args.importer);
        if (!resolved) return null;
        if (resolved.endsWith(".css") || resolved.endsWith(".vue")) {
          return null;
        }
        return { path: resolved, namespace: "ac-vfs" };
      });

      // Resolve entry point inside VFS.
      build.onResolve({ filter: /.*/ }, (args) => {
        if (args.kind !== "entry-point") return null;
        const resolved = resolveInVfs(getVfs(), args.path);
        if (!resolved) return null;
        return { path: resolved, namespace: "ac-vfs" };
      });

      build.onLoad({ filter: /.*/, namespace: "ac-vfs" }, (args) => {
        const text = getVfs().readText(args.path);
        if (text === undefined) {
          return { errors: [{ text: `VirtualFS file not found: ${args.path}` }] };
        }
        return {
          contents: text,
          loader: loaderForPath(args.path),
          resolveDir: dirnamePosix(args.path),
        };
      });
    },
  };
}
