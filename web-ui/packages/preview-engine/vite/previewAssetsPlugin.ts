/**
 * Vite plugin bundling `esbuild.wasm` and `@tailwindcss/browser` into `preview-engine/`
 * inside `web-ui/dist/` so Gradle `syncWebUiAssets` packages them directly into the APK
 * (`android/app/src/main/assets/ui/preview-engine/` — Play-compliant, zero network download).
 */

import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import type { Plugin } from "vite";

const require = createRequire(import.meta.url);
export const PREVIEW_ASSETS_OUTPUT_DIR = "preview-engine";

export interface PreviewStaticAsset {
  readonly fileName: string;
  readonly sourcePath: string;
  readonly contentType: string;
}

export function resolvePreviewStaticAssets(): PreviewStaticAsset[] {
  const esbuildPkgDir = dirname(require.resolve("esbuild-wasm/package.json"));
  const tailwindPkgDir = dirname(require.resolve("@tailwindcss/browser/package.json"));
  return [
    {
      fileName: `${PREVIEW_ASSETS_OUTPUT_DIR}/esbuild.wasm`,
      sourcePath: join(esbuildPkgDir, "esbuild.wasm"),
      contentType: "application/wasm",
    },
    {
      fileName: `${PREVIEW_ASSETS_OUTPUT_DIR}/tailwindcss-browser.js`,
      sourcePath: join(tailwindPkgDir, "dist", "index.global.js"),
      contentType: "application/javascript; charset=utf-8",
    },
  ];
}

export function previewAssetsPlugin(): Plugin {
  return {
    name: "androidcode:preview-engine-assets",
    async buildStart() {
      for (const asset of resolvePreviewStaticAssets()) {
        const source = await readFile(asset.sourcePath);
        this.emitFile({
          type: "asset",
          fileName: asset.fileName,
          source,
        });
      }
    },
    configureServer(server) {
      const assetMap = new Map(
        resolvePreviewStaticAssets().map((a) => [`/${a.fileName}`, a]),
      );
      server.middlewares.use((req, res, next) => {
        const path = req.url?.split("?", 1)[0] ?? "";
        const matched = assetMap.get(path);
        if (!matched) {
          next();
          return;
        }
        readFile(matched.sourcePath)
          .then((buf) => {
            res.statusCode = 200;
            res.setHeader("Content-Type", matched.contentType);
            res.end(buf);
          })
          .catch((err: unknown) => next(err));
      });
    },
  };
}
