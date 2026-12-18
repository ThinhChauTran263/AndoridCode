import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { pdfJsCMapsPlugin } from "../../packages/ui/vite/pdfJsCMapsPlugin.js";
import { previewAssetsPlugin } from "../../packages/preview-engine/vite/previewAssetsPlugin.js";
import { wasmRuntimeAssetsPlugin } from "../../packages/wasm-runtime/vite/wasmAssetsPlugin.ts";

const HERE = fileURLToPath(new URL(".", import.meta.url));
const WORKSPACE_ROOT = resolve(HERE, "../..");

export default defineConfig(({ mode }) => ({
  // Relative base ensures the static bundle loads cleanly from Android
  // WebViewAssetLoader (https://appassets.androidplatform.net/...) or any subpath.
  base: "./",
  plugins: [pdfJsCMapsPlugin(), previewAssetsPlugin(), wasmRuntimeAssetsPlugin(), react(), tailwindcss()],
  resolve: {
    alias: [
      { find: "@", replacement: resolve(WORKSPACE_ROOT, "packages/ui/src") },
      {
        find: "d3-path",
        replacement: resolve(WORKSPACE_ROOT, "node_modules/d3-path/dist/d3-path.mjs"),
      },
      // Legacy pdf.js build includes core-js polyfills inside both main thread and Web Worker,
      // preventing crashes on older Android System WebViews missing URL.parse / Promise.withResolvers.
      { find: /^pdfjs-dist$/, replacement: "pdfjs-dist/legacy/build/pdf.mjs" },
      {
        find: /^pdfjs-dist\/build\/pdf\.worker\.min\.mjs(?=$|\?)/,
        replacement: "pdfjs-dist/legacy/build/pdf.worker.min.mjs",
      },
    ],
  },
  optimizeDeps: {
    include: ["react", "react-dom", "react/jsx-runtime", "react/jsx-dev-runtime"],
    exclude: ["pdfjs-dist"],
  },
  worker: {
    // The Tier 0B worker dynamically imports Pyodide/PGlite/sql.js, which needs code splitting (ES module worker).
    format: "es",
    rollupOptions: {
      // @pierre/diffs worker registers its message handler as a top-level side effect.
      treeshake: false,
    },
  },
  define: {
    __ZCODE_VERSION__: JSON.stringify("4.2.0-androidcode"),
    __ZCODE_MIN_COMPATIBLE_VERSION__: JSON.stringify("4.2.0"),
    __ZCODE_COMMIT__: JSON.stringify("androidcode-offline"),
    __ZCODE_ENV__: JSON.stringify("production"),
    "import.meta.env.VITE_ZCODE_BASE_URL": JSON.stringify("http://127.0.0.1"),
    "import.meta.env.VITE_ZCODE_ENDPOINT_ORIGIN": JSON.stringify("http://127.0.0.1"),
    "import.meta.env.VITE_ZAI_OAUTH_CLIENT_ID": JSON.stringify(""),
    "import.meta.env.VITE_ZAI_OAUTH_ORIGIN": JSON.stringify("http://127.0.0.1"),
    "import.meta.env.VITE_BIGMODEL_OAUTH_ORIGIN": JSON.stringify("http://127.0.0.1"),
  },
  build: {
    outDir: resolve(WORKSPACE_ROOT, "dist"),
    emptyOutDir: true,
    target: "es2022",
    sourcemap: mode === "development",
    chunkSizeWarningLimit: 2500,
  },
}));
