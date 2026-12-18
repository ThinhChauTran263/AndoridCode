import { describe, expect, it } from "vitest";
import {
  InstantWebPreviewEngine,
  VirtualFS,
  compileTailwindV3Runtime,
  compileVueSfc,
  type PreviewLock,
} from "../src/index.js";

describe("P1-09 Vue 3 SFC, CSS Modules, and Tailwind v3/v4", () => {
  it("compiles Vue 3 <script setup lang='ts'> + <style scoped> + Pinia + Vue Router with runtime-only vue", async () => {
    const vfs = VirtualFS.fromRecord({
      "package.json": JSON.stringify({
        dependencies: {
          vue: "3.5.13",
          pinia: "2.3.0",
          "vue-router": "4.5.0",
        },
      }),
      "index.html": `<!doctype html><html><body><div id="app"></div><script type="module" src="/src/main.ts"></script></body></html>`,
      "src/stores/counter.ts": `
import { defineStore } from "pinia";
import { ref } from "vue";
export const useCounterStore = defineStore("counter", () => {
  const count = ref<number>(1);
  const inc = () => { count.value += 1; };
  return { count, inc };
});
`,
      "src/App.vue": `
<script setup lang="ts">
import { useCounterStore } from "./stores/counter";
const store = useCounterStore();
const heading: string = "Vue3SetupPiniaOK";
</script>

<template>
  <main class="shell">
    <h1>{{ heading }}</h1>
    <button @click="store.inc()">Count: {{ store.count }}</button>
  </main>
</template>

<style scoped>
.shell { padding: 16px; color: #0f172a; }
</style>
`,
      "src/main.ts": `
import { createApp } from "vue";
import { createPinia } from "pinia";
import { createRouter, createMemoryHistory } from "vue-router";
import App from "./App.vue";

const router = createRouter({
  history: createMemoryHistory(),
  routes: [{ path: "/", component: App }],
});
createApp(App).use(createPinia()).use(router).mount("#app");
`,
    });

    const single = compileVueSfc("src/App.vue", vfs.readText("src/App.vue")!);
    expect(single.loader).toBe("ts");
    expect(single.code).toContain("Vue3SetupPiniaOK");
    expect(single.styles.length).toBe(1);
    expect(single.styles[0]?.css).toContain("[data-v-");

    const engine = new InstantWebPreviewEngine();
    const lock: PreviewLock = {
      v: 1,
      cdn: "esm.sh",
      target: "es2022",
      shared: ["react", "react-dom", "vue"],
      packages: {
        vue: { version: "3.5.13" },
        pinia: { version: "2.3.0" },
        "vue-router": { version: "4.5.0" },
      },
    };

    const res = await engine.build({
      vfs,
      lock,
      previewPort: 45124,
      previewToken: "tok-vue",
    });

    expect(res.ok).toBe(true);
    expect(res.detection.framework).toBe("vue");
    expect(res.importMap.imports["vue"]).toContain("vue.runtime.esm-browser");
    expect(res.importMap.imports["pinia"]).toContain("external=react,react-dom,vue");
    expect(res.bundleJs).toContain("Vue3SetupPiniaOK");
    expect(res.combinedCss).toContain("[data-v-");

    await engine.dispose();
  });

  it("supports CSS Modules, Tailwind v4 browser compiler, Tailwind v3 runtime compiler, and Sass/PostCSS warnings", async () => {
    // 1. React + Tailwind v4 + CSS Modules
    const v4Vfs = VirtualFS.fromRecord({
      "package.json": JSON.stringify({
        dependencies: {
          react: "19.0.0",
          "react-dom": "19.0.0",
          "lucide-react": "0.468.0",
          tailwindcss: "^4.0.0",
        },
      }),
      "index.html": `<!doctype html><html><body><div id="root"></div><script type="module" src="/src/main.tsx"></script></body></html>`,
      "src/index.css": `@import "tailwindcss";\n@theme { --color-brand: #2563eb; }`,
      "src/Card.module.css": `.card { border-radius: 12px; } .title { font-weight: 700; }`,
      "src/main.tsx": `
import React from "react";
import { createRoot } from "react-dom/client";
import { Check } from "lucide-react";
import "./index.css";
import styles from "./Card.module.css";

function App() {
  return React.createElement("div", { className: "flex items-center gap-4 p-6 " + styles.card },
    React.createElement(Check, { size: 18 }),
    React.createElement("span", { className: styles.title }, "TailwindV4Ready")
  );
}
createRoot(document.getElementById("root")!).render(React.createElement(App));
`,
    });

    const engine = new InstantWebPreviewEngine();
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
    const v4Res = await engine.build({
      vfs: v4Vfs,
      lock,
      previewPort: 45125,
      previewToken: "tok-v4",
      tailwindAssetUrl: "/__ac/asset/tailwindcss-browser.js",
    });

    expect(v4Res.ok).toBe(true);
    expect(v4Res.detection.tailwind).toBe("v4");
    expect(v4Res.indexHtml).toContain("tailwindcss-browser.js");
    expect(v4Res.indexHtml).toContain(`type="text/tailwindcss"`);
    expect(v4Res.combinedCss).toMatch(/\.card_[0-9a-f]{6}/);
    expect(v4Res.bundleJs).toMatch(/card_[0-9a-f]{6}/);

    // 2. Tailwind v3 static compiler + Sass/PostCSS warning
    const v3Vfs = VirtualFS.fromRecord({
      "package.json": JSON.stringify({
        dependencies: { react: "19.0.0", "react-dom": "19.0.0", tailwindcss: "^3.4.0" },
      }),
      "tailwind.config.js": `export default { theme: { extend: { colors: { brand: "#0ea5e9" } } } }`,
      "postcss.config.js": `export default { plugins: { autoprefixer: {}, "postcss-nested": {} } }`,
      "src/legacy.scss": `$c: red; .x { color: $c; }`,
      "src/index.css": `@tailwind base;\n@tailwind components;\n@tailwind utilities;`,
      "src/main.tsx": `
import React from "react";
import "./index.css";
export const el = React.createElement("div", { className: "flex flex-col gap-4 p-4 rounded-xl bg-brand text-white font-bold" });
`,
    });
    const compiledV3 = compileTailwindV3Runtime(v3Vfs);
    expect(compiledV3.css).toContain(".flex");
    expect(compiledV3.css).toContain(".gap-4");
    expect(compiledV3.css).toContain(".p-4");
    expect(compiledV3.css).toContain("#0ea5e9");

    const v3Res = await engine.build({
      vfs: v3Vfs,
      lock,
      previewPort: 45125,
      previewToken: "tok-v3",
    });
    expect(v3Res.ok).toBe(true);
    expect(v3Res.detection.tailwind).toBe("v3");
    expect(v3Res.combinedCss).toContain(".gap-4");
    expect(v3Res.warnings.some((w) => /Sass/i.test(w))).toBe(true);
    expect(v3Res.warnings.some((w) => /PostCSS/i.test(w))).toBe(true);

    await engine.dispose();
  });
});
