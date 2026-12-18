/**
 * Vite plugin emitting the pinned Tier 0B runtime assets into `dist/wasm-runtime/` so Gradle
 * `syncWebUiAssets` packages them into `assets/ui/wasm-runtime/` (zero network download, I-1).
 * The build fails if any file's SHA-256 differs from `WASM_ASSET_MANIFEST` (I-7).
 */

import { existsSync, readFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import type { Plugin } from "vite";
import { WASM_ASSETS_OUTPUT_DIR, WASM_ASSET_MANIFEST, type WasmAssetEntry, verifySha256 } from "../src/assets.ts";

const require = createRequire(import.meta.url);

/** Package root, found by walking up from the main entry (some packages hide `./package.json`). */
function packageDir(pkg: string): string {
  let dir = dirname(require.resolve(pkg));
  for (;;) {
    const manifest = join(dir, "package.json");
    if (existsSync(manifest) && (JSON.parse(readFileSync(manifest, "utf8")) as { name?: string }).name === pkg) {
      return dir;
    }
    const parent = dirname(dir);
    if (parent === dir) throw new Error(`[wasm-runtime-assets] cannot locate package root of ${pkg}`);
    dir = parent;
  }
}

export function resolveWasmAssetSource(entry: WasmAssetEntry): string {
  return join(packageDir(entry.pkg), entry.path);
}

export async function readVerifiedWasmAsset(entry: WasmAssetEntry): Promise<Uint8Array> {
  const bytes = new Uint8Array(await readFile(resolveWasmAssetSource(entry)));
  if (bytes.byteLength !== entry.size || !(await verifySha256(bytes, entry.sha256))) {
    throw new Error(`[wasm-runtime-assets] ${entry.pkg}/${entry.path} does not match its pinned SHA-256`);
  }
  return bytes;
}

export function wasmRuntimeAssetsPlugin(): Plugin {
  return {
    name: "androidcode-wasm-runtime-assets",
    async generateBundle() {
      for (const entry of WASM_ASSET_MANIFEST) {
        this.emitFile({
          type: "asset",
          fileName: `${WASM_ASSETS_OUTPUT_DIR}/${entry.out}`,
          source: await readVerifiedWasmAsset(entry),
        });
      }
    },
    configureServer(server) {
      const byPath = new Map(WASM_ASSET_MANIFEST.map((e) => [`/${WASM_ASSETS_OUTPUT_DIR}/${e.out}`, e]));
      server.middlewares.use((req, res, next) => {
        const entry = byPath.get(req.url?.split("?", 1)[0] ?? "");
        if (!entry) {
          next();
          return;
        }
        readVerifiedWasmAsset(entry)
          .then((bytes) => {
            res.statusCode = 200;
            res.setHeader("Content-Type", entry.contentType);
            res.end(bytes);
          })
          .catch((err: unknown) => next(err));
      });
    },
  };
}
