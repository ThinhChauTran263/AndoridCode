import { readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import {
  InstantWebPreviewEngine,
  VirtualFS,
  type PreviewLock,
} from "../src/index.js";

const __dirname = dirname(fileURLToPath(import.meta.url));
const FIXTURES_ROOT = resolve(__dirname, "../../../../tests/fixtures/t0");

function loadFixtureVfs(fixtureName: string): VirtualFS {
  const root = join(FIXTURES_ROOT, fixtureName);
  const files: Record<string, string> = {};

  function walk(dir: string): void {
    for (const entry of readdirSync(dir)) {
      const full = join(dir, entry);
      const st = statSync(full);
      if (st.isDirectory()) {
        walk(full);
      } else if (st.isFile()) {
        const rel = relative(root, full).replace(/\\/g, "/");
        files[rel] = readFileSync(full, "utf8");
      }
    }
  }

  walk(root);
  return VirtualFS.fromRecord(files);
}

function lockFromPackageJson(vfs: VirtualFS): PreviewLock {
  const raw = vfs.readText("package.json");
  const packages: Record<string, { version: string }> = {};
  if (raw) {
    const parsed = JSON.parse(raw) as { dependencies?: Record<string, string> };
    for (const [name, range] of Object.entries(parsed.dependencies ?? {})) {
      if (name === "tailwindcss") continue;
      packages[name] = { version: range.replace(/^[\^~]/, "") };
    }
  }
  return {
    v: 1,
    cdn: "esm.sh",
    target: "es2022",
    shared: ["react", "react-dom", "vue"],
    packages,
  };
}

describe("P1-13 Đợt 1 acceptance: all 6 tests/fixtures/t0/* projects", () => {
  it("contains all 6 required fixture directories on disk", () => {
    const expected = [
      "nextjs-app",
      "preact-ts",
      "react-router-zustand-recharts",
      "react-tailwind-lucide",
      "static-site",
      "vue3-setup-pinia-router",
    ];
    const actual = readdirSync(FIXTURES_ROOT).sort();
    expect(actual).toEqual(expected);
  });

  it("1. react-tailwind-lucide: Tailwind v4, React singleton, incremental rebuild <= 1s", async () => {
    const engine = new InstantWebPreviewEngine();
    try {
      const vfs = loadFixtureVfs("react-tailwind-lucide");
      const lock = lockFromPackageJson(vfs);

      const cold = await engine.build({
        vfs,
        lock,
        previewPort: 45113,
        previewToken: "p1-13-token",
      });
      expect(cold.ok).toBe(true);
      expect(cold.errors).toEqual([]);
      expect(cold.detection.framework).toBe("react");
      expect(cold.detection.tailwind).toBe("v4");
      expect(cold.durationMs).toBeLessThanOrEqual(2000);
      expect(cold.importMap.imports["react"]).toBe("/npm/react@19.0.0?dev&target=es2022");
      expect(cold.importMap.imports["lucide-react"]).toContain("external=react,react-dom,vue");
      expect(cold.bundleJs).toContain("ReactTailwindLucideOK");
      expect(cold.bundleJs).toContain("__AC_REACT_COUNT");
      expect(cold.indexHtml).toContain("tailwindcss-browser.js");
      expect(cold.indexHtml).toContain('<style type="text/tailwindcss">');
      expect(cold.indexHtml).not.toMatch(/@import\s+["']tailwindcss["']/);
      expect(cold.indexHtml).toContain('data-ac-shim="1"');
      expect(cold.sourcemapJson).toBeTruthy();

      // Incremental CSS-only rebuild must be fast (<= 1s) and flagged cssOnly.
      const updatedCss = new Map<string, string>();
      for (const p of vfs.paths()) {
        updatedCss.set(p, vfs.readText(p) ?? "");
      }
      updatedCss.set(
        "src/index.css",
        `@import "tailwindcss";\n@theme { --color-brand: #0ea5e9; }\nbody { background: #ffffff; }\n`,
      );
      const warmVfs = VirtualFS.fromRecord(Object.fromEntries(updatedCss));
      const warm = await engine.build({
        vfs: warmVfs,
        lock,
        previewPort: 45113,
        previewToken: "p1-13-token",
      });
      expect(warm.ok).toBe(true);
      expect(warm.cssOnly).toBe(true);
      expect(warm.durationMs).toBeLessThanOrEqual(1000);
    } finally {
      await engine.dispose();
    }
  });

  it("2. vue3-setup-pinia-router: Vue 3 <script setup lang='ts'>, scoped CSS, runtime-only vue", async () => {
    const engine = new InstantWebPreviewEngine();
    try {
      const vfs = loadFixtureVfs("vue3-setup-pinia-router");
      const lock = lockFromPackageJson(vfs);

      const res = await engine.build({
        vfs,
        lock,
        previewPort: 45114,
        previewToken: "p1-13-vue",
      });
      expect(res.ok).toBe(true);
      expect(res.errors).toEqual([]);
      expect(res.detection.framework).toBe("vue");
      expect(res.durationMs).toBeLessThanOrEqual(2000);
      expect(res.importMap.imports["vue"]).toContain("vue@3.5.13");
      expect(res.importMap.imports["pinia"]).toContain("external=react,react-dom,vue");
      expect(res.importMap.imports["vue-router"]).toContain("external=react,react-dom,vue");
      expect(res.bundleJs).toContain("Vue3SetupPiniaRouterOK");
      expect(res.combinedCss).toMatch(/\.vue-card\[data-v-[a-f0-9]+\]/);
    } finally {
      await engine.dispose();
    }
  });

  it("3. react-router-zustand-recharts: externalized with React singleton", async () => {
    const engine = new InstantWebPreviewEngine();
    try {
      const vfs = loadFixtureVfs("react-router-zustand-recharts");
      const lock = lockFromPackageJson(vfs);

      const res = await engine.build({
        vfs,
        lock,
        previewPort: 45115,
        previewToken: "p1-13-rr",
      });
      expect(res.ok).toBe(true);
      expect(res.errors).toEqual([]);
      expect(res.detection.framework).toBe("react");
      expect(res.durationMs).toBeLessThanOrEqual(2000);
      expect(res.importMap.imports["react-router-dom"]).toContain("external=react,react-dom,vue");
      expect(res.importMap.imports["zustand"]).toContain("external=react,react-dom,vue");
      expect(res.importMap.imports["recharts"]).toContain("external=react,react-dom,vue");
      expect(res.bundleJs).toContain("ReactRouterZustandRechartsOK");
    } finally {
      await engine.dispose();
    }
  });

  it("4. preact-ts: TSX compiled with preact jsxImportSource", async () => {
    const engine = new InstantWebPreviewEngine();
    try {
      const vfs = loadFixtureVfs("preact-ts");
      const lock = lockFromPackageJson(vfs);

      const res = await engine.build({
        vfs,
        lock,
        previewPort: 45116,
        previewToken: "p1-13-preact",
      });
      expect(res.ok).toBe(true);
      expect(res.errors).toEqual([]);
      expect(res.detection.framework).toBe("preact");
      expect(res.durationMs).toBeLessThanOrEqual(2000);
      expect(res.bundleJs).toContain("PreactTsOK");
      expect(res.bundleJs).toContain("preact/jsx-runtime");
    } finally {
      await engine.dispose();
    }
  });

  it("5. static-site: fast path injects shim and exposes CSS/JS assets", async () => {
    const engine = new InstantWebPreviewEngine();
    try {
      const vfs = loadFixtureVfs("static-site");
      const lock = lockFromPackageJson(vfs);

      const res = await engine.build({
        vfs,
        lock,
        previewPort: 45117,
        previewToken: "p1-13-static",
      });
      expect(res.ok).toBe(true);
      expect(res.errors).toEqual([]);
      expect(res.detection.framework).toBe("static");
      expect(res.durationMs).toBeLessThanOrEqual(500);
      expect(res.indexHtml).toContain("StaticSiteOK");
      expect(res.indexHtml).toContain('data-ac-shim="1"');
      expect(res.assets.size).toBe(2);
    } finally {
      await engine.dispose();
    }
  });

  it("6. nextjs-app: gracefully rejected with suggested backend tiers instead of crashing", async () => {
    const engine = new InstantWebPreviewEngine();
    try {
      const vfs = loadFixtureVfs("nextjs-app");
      const lock = lockFromPackageJson(vfs);

      const res = await engine.build({
        vfs,
        lock,
        previewPort: 45118,
        previewToken: "p1-13-next",
      });
      expect(res.ok).toBe(false);
      expect(res.detection.supported).toBe(false);
      expect(res.detection.framework).toBe("ssr");
      expect(res.detection.unsupportedReason).toMatch(/next/i);
      expect(res.detection.suggestedTiers).toEqual([
        "local_pack",
        "avf_linux",
        "proot_linux",
        "remote_ssh",
      ]);
      expect(res.errors.length).toBeGreaterThan(0);
    } finally {
      await engine.dispose();
    }
  });
});
