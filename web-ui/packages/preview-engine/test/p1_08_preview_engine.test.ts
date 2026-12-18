import { describe, expect, it } from "vitest";
import {
  DEFAULT_CDN_PROVIDERS,
  EsbuildWasmTransformer,
  InstantWebPreviewEngine,
  VirtualFS,
  buildImportMap,
  detectPreviewProject,
  selectCdnWithFallback,
  type PreviewLock,
} from "../src/index.js";

describe("P1-08 preview-engine: detect, VFS, importmap, esbuild-wasm & 6 plugins", () => {
  it("detects React SPA entry, static site, and rejects Next.js SSR with suggestion", () => {
    const reactVfs = VirtualFS.fromRecord({
      "package.json": JSON.stringify({
        dependencies: { react: "^19.0.0", "react-dom": "^19.0.0", "lucide-react": "^0.468.0" },
      }),
      "index.html": `<!doctype html><html><body><div id="root"></div><script type="module" src="/src/main.tsx"></script></body></html>`,
      "src/main.tsx": `export const ok = true;`,
    });
    const det = detectPreviewProject(reactVfs);
    expect(det.supported).toBe(true);
    expect(det.framework).toBe("react");
    expect(det.entryPath).toBe("src/main.tsx");

    const nextVfs = VirtualFS.fromRecord({
      "package.json": JSON.stringify({
        dependencies: { next: "15.1.0", react: "19.0.0" },
      }),
      "app/page.tsx": `export default function Page() { return null; }`,
    });
    const nextDet = detectPreviewProject(nextVfs);
    expect(nextDet.supported).toBe(false);
    expect(nextDet.framework).toBe("ssr");
    expect(nextDet.unsupportedReason).toMatch(/next/i);
    expect(nextDet.suggestedTiers.length).toBeGreaterThan(0);
  });

  it("tracks VirtualFS hash diffs, skips ignored dirs, and detects css-only edits", () => {
    const vfs1 = VirtualFS.fromRecord({
      "src/App.tsx": "export const x = 1;",
      "src/App.css": "body { color: red; }",
      "node_modules/foo/index.js": "ignored",
      ".git/HEAD": "ref: refs/heads/main",
    });
    expect(vfs1.has("node_modules/foo/index.js")).toBe(false);
    expect(vfs1.has(".git/HEAD")).toBe(false);
    expect(vfs1.has("src/App.tsx")).toBe(true);

    const vfs2 = VirtualFS.fromRecord({
      "src/App.tsx": "export const x = 1;",
      "src/App.css": "body { color: blue; }",
    });
    const diff = vfs1.diff(vfs2);
    expect(diff.changed).toEqual(["src/App.css"]);
    expect(diff.cssOnly).toBe(true);
  });

  it("generates pinned importmap with shared React singleton (?external) and >=2 CDN fallback", async () => {
    expect(DEFAULT_CDN_PROVIDERS.length).toBeGreaterThanOrEqual(2);

    const lock: PreviewLock = {
      v: 1,
      cdn: "esm.sh",
      target: "es2022",
      shared: ["react", "react-dom", "vue"],
      packages: {
        react: { version: "19.0.0" },
        "react-dom": { version: "19.0.0" },
        "lucide-react": { version: "0.468.0" },
        dayjs: { version: "1.11.13" },
      },
    };

    const map = buildImportMap(lock, { dev: true });
    // Shared singletons map to one exact URL each without duplicating react.
    expect(map.imports["react"]).toBe("/npm/react@19.0.0?dev&target=es2022");
    expect(map.imports["react/jsx-runtime"]).toBe("/npm/react@19.0.0/jsx-runtime?dev&target=es2022");
    expect(map.imports["react-dom/client"]).toBe("/npm/react-dom@19.0.0/client?dev&target=es2022");
    // Non-shared packages carry ?external=react,react-dom,vue so only 1 React instance loads.
    expect(map.imports["lucide-react"]).toContain("external=react,react-dom,vue");
    expect(map.imports["lucide-react"]).toContain("lucide-react@0.468.0");
    // Subpath prefix map exists.
    expect(map.imports["dayjs/"]).toContain("dayjs@1.11.13/");

    // Fallback CDN provider maps to /npm/@cdn/cdn.jsdelivr.net/npm/...
    const fallbackCdn = await selectCdnWithFallback(async (cdn) => cdn !== "esm.sh");
    expect(fallbackCdn).toBe("cdn.jsdelivr.net");
    const fallbackMap = buildImportMap({ ...lock, cdn: fallbackCdn }, { dev: false });
    expect(fallbackMap.imports["react"]).toContain("/npm/@cdn/cdn.jsdelivr.net/npm/react@19.0.0");
  });

  it("bundles React + lucide-react + CSS + assets + env with esbuild-wasm, enforces single React & incremental rebuild", async () => {
    const vfs = VirtualFS.fromRecord({
      "package.json": JSON.stringify({
        dependencies: {
          react: "19.0.0",
          "react-dom": "19.0.0",
          "lucide-react": "0.468.0",
        },
      }),
      "index.html": `<!doctype html><html><head><title>App</title></head><body><div id="root"></div><script type="module" src="/src/main.tsx"></script></body></html>`,
      "src/logo.svg": `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>`,
      "src/note.txt": "hello-raw-note",
      "src/styles.css": `.hero { background: url('./logo.svg'); color: #111; }`,
      "src/App.tsx": `
import React from "react";
import { Sparkles } from "lucide-react";
import "./styles.css";
import rawNote from "./note.txt?raw";
import logoUrl from "./logo.svg?url";

export function App() {
  const api = import.meta.env.VITE_API_URL;
  const leaked = import.meta.env.VITE_SECRET_API_KEY;
  return React.createElement("div", { "data-api": api, "data-leaked": String(leaked), "data-note": rawNote, "data-logo": logoUrl },
    React.createElement(Sparkles, { size: 16 }),
    "ReactSingletonOK"
  );
}
`,
      "src/main.tsx": `
import React from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
createRoot(document.getElementById("root")!).render(React.createElement(App));
`,
    });

    const transformer = new EsbuildWasmTransformer();
    const engine = new InstantWebPreviewEngine({ transformer });
    const lock: PreviewLock = {
      v: 1,
      cdn: "esm.sh",
      target: "es2022",
      shared: ["react", "react-dom", "vue"],
      packages: {
        react: { version: "19.0.0" },
        "react-dom": { version: "19.0.0" },
        "lucide-react": { version: "0.468.0" },
      },
    };

    const result = await engine.build({
      vfs,
      lock,
      env: {
        VITE_API_URL: "http://127.0.0.1:8000",
        VITE_SECRET_API_KEY: "sk-must-never-be-inlined",
      },
      previewPort: 45123,
      previewToken: "tok-test",
    });

    expect(result.ok).toBe(true);
    expect(result.bundleJs).toContain(`from "react"`);
    expect(result.bundleJs).toContain(`from "lucide-react"`);
    expect(result.bundleJs).toContain("http://127.0.0.1:8000");
    expect(result.bundleJs).not.toContain("sk-must-never-be-inlined");
    expect(result.bundleJs).toContain("hello-raw-note");
    expect(result.bundleJs).toContain("/__ac/asset/");
    expect(result.sourcemapJson).toBeTruthy();
    expect(result.assets.size).toBeGreaterThanOrEqual(1);
    expect(result.indexHtml).toContain(`<script type="importmap">`);
    expect(result.indexHtml).toContain(`"lucide-react": "/npm/lucide-react@0.468.0?dev&external=react,react-dom,vue&target=es2022"`);

    // Verify incremental rebuild picks up edits cleanly.
    const vfsUpdated = vfs.withFile("src/App.tsx", vfs.readText("src/App.tsx")!.replace("ReactSingletonOK", "IncrementalRebuildOK"));
    const result2 = await engine.build({
      vfs: vfsUpdated,
      lock,
      env: { VITE_API_URL: "http://127.0.0.1:8000" },
      previewPort: 45123,
      previewToken: "tok-test",
    });
    expect(result2.ok).toBe(true);
    expect(result2.bundleJs).toContain("IncrementalRebuildOK");

    await engine.dispose();
  });
});
