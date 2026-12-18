import http from "node:http";
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { execFileSync } from "node:child_process";

const require = createRequire(import.meta.url);
const esbuildWasmPath = require.resolve("esbuild-wasm/esbuild.wasm");
const esbuildBrowserPath = require.resolve("esbuild-wasm/esm/browser.min.js");

// Step 1: Node-side ArrayBuffer fallback verification of esbuild-wasm
async function runNodeVerification() {
  const esbuild = await import("esbuild-wasm");
  const t0 = performance.now();
  const wasmBytes = await readFile(esbuildWasmPath);
  const wasmModule = await WebAssembly.compile(wasmBytes);
  const tCompile = performance.now() - t0;

  // In Node, esbuild-wasm runs via its bundled service; verify bundling TSX with bare external imports
  const vfs = {
    "/src/main.tsx": `
      import React, { useState } from "react";
      import { createRoot } from "react-dom/client";
      import { Sparkles } from "lucide-react";

      export function App() {
        const [count, setCount] = useState(1);
        return (
          <div data-testid="poc-root">
            <Sparkles size={16} />
            <button onClick={() => setCount((c) => c + 1)}>Count: {count}</button>
          </div>
        );
      }
      const rootEl = document.getElementById("root");
      if (rootEl) createRoot(rootEl).render(<App />);
    `,
  };

  const tBuildStart = performance.now();
  const result = await esbuild.build({
    entryPoints: ["/src/main.tsx"],
    bundle: true,
    write: false,
    outfile: "/bundle.js",
    format: "esm",
    jsx: "automatic",
    target: "es2020",
    sourcemap: "external",
    plugins: [
      {
        name: "poc-vfs",
        setup(build) {
          build.onResolve({ filter: /.*/ }, (args) => {
            if (args.path.startsWith("/") || args.path.startsWith(".")) {
              return { path: args.path, namespace: "vfs" };
            }
            return { path: args.path, external: true };
          });
          build.onLoad({ filter: /.*/, namespace: "vfs" }, (args) => {
            const contents = vfs[args.path];
            if (!contents) throw new Error(`Missing VFS file: ${args.path}`);
            return { contents, loader: "tsx" };
          });
        },
      },
    ],
  });
  const tBuildMs = performance.now() - tBuildStart;

  const jsFile = result.outputFiles.find((f) => f.path.endsWith(".js"));
  const mapFile = result.outputFiles.find((f) => f.path.endsWith(".map"));
  if (!jsFile || !mapFile) {
    throw new Error("Expected both bundle JS and external sourcemap");
  }

  return {
    wasmBytes: wasmBytes.byteLength,
    nodeWasmCompileMs: Math.round(tCompile),
    nodeBundleMs: Math.round(tBuildMs),
    bundleSize: jsFile.text.length,
    sourcemapSize: mapFile.text.length,
    hasBareReactImport: /from\s*["']react["']/.test(jsFile.text),
    hasBareLucideImport: /from\s*["']lucide-react["']/.test(jsFile.text),
  };
}

// Step 2: Serve live HTML PoC for Android emulator WebView / Chrome to prove:
//  (a) WebAssembly.compileStreaming with Content-Type: application/wasm
//  (b) WebAssembly.compile(ArrayBuffer) fallback when MIME is application/octet-stream
//  (c) esbuild-wasm initialize({ wasmModule, worker: false }) + build() in browser
//  (d) importmap + esm.sh ?external=react,react-dom => window.__AC_REACT_COUNT === 1 & React hooks + lucide-react render
async function runAndroidBrowserVerification(serial) {
  const [wasmBytes, browserJsBytes] = await Promise.all([
    readFile(esbuildWasmPath),
    readFile(esbuildBrowserPath),
  ]);

  let resolveReport;
  const reportPromise = new Promise((resolve) => {
    resolveReport = resolve;
  });

  const pocHtml = `<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <title>AndroidCode P0-07 PoC</title>
  <script type="importmap">
  {
    "imports": {
      "react": "https://esm.sh/react@19.0.0?target=es2022",
      "react/": "https://esm.sh/react@19.0.0&target=es2022/",
      "react-dom": "https://esm.sh/react-dom@19.0.0?target=es2022",
      "react-dom/": "https://esm.sh/react-dom@19.0.0&target=es2022/",
      "lucide-react": "https://esm.sh/lucide-react@0.468.0?external=react,react-dom&target=es2022"
    }
  }
  </script>
</head>
<body>
  <div id="root">Booting P0-07 PoC...</div>
  <script type="module">
    const report = {
      userAgent: navigator.userAgent,
      streamingOk: false,
      arrayBufferFallbackOk: false,
      esbuildInitMs: -1,
      esbuildBundleMs: -1,
      reactInstanceCount: 0,
      renderedText: "",
      svgCount: 0,
      error: null
    };

    async function sendReport() {
      try {
        await fetch("/report", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(report)
        });
      } catch (e) {}
    }

    try {
      // 1. Test streaming compile with proper application/wasm MIME (mirrors UiAssetsPathHandler)
      try {
        const modStream = await WebAssembly.compileStreaming(fetch("/esbuild.wasm"));
        report.streamingOk = modStream instanceof WebAssembly.Module;
      } catch (e) {
        report.streamingError = String(e);
      }

      // 2. Test ArrayBuffer fallback when MIME is application/octet-stream (older WebView resilience)
      const t0 = performance.now();
      const resBadMime = await fetch("/esbuild-badmime.wasm");
      let wasmModule;
      try {
        wasmModule = await WebAssembly.compileStreaming(resBadMime.clone());
      } catch (_expectedMimeError) {
        const buf = await resBadMime.arrayBuffer();
        wasmModule = await WebAssembly.compile(buf);
        report.arrayBufferFallbackOk = wasmModule instanceof WebAssembly.Module;
      }

      // 3. Initialize esbuild-wasm using compiled wasmModule (no streaming dependency)
      const esbuild = await import("/esbuild-browser.mjs");
      await esbuild.initialize({ wasmModule, worker: false });
      report.esbuildInitMs = Math.round(performance.now() - t0);

      // 4. Bundle a React TSX + lucide-react app in-browser with bare imports externalized
      const tBuild = performance.now();
      const tsxSource = \`
        import React, { useState, useEffect } from "react";
        import { createRoot } from "react-dom/client";
        import { Sparkles } from "lucide-react";

        const seen = (window.__AC_REACT_INSTANCES = window.__AC_REACT_INSTANCES || new Set());
        seen.add(React);
        window.__AC_REACT_COUNT = seen.size;

        function App() {
          const [count, setCount] = useState(42);
          useEffect(() => {
            window.__AC_MOUNTED = true;
          }, []);
          return (
            <div id="poc-rendered">
              <Sparkles size={20} />
              <span>ReactSingletonOK:{count}</span>
            </div>
          );
        }

        createRoot(document.getElementById("root")).render(<App />);
      \`;

      const built = await esbuild.build({
        entryPoints: ["/app.tsx"],
        bundle: true,
        write: false,
        format: "esm",
        jsx: "automatic",
        target: "es2020",
        plugins: [{
          name: "inline-vfs",
          setup(b) {
            b.onResolve({ filter: /.*/ }, (args) =>
              args.path.startsWith("/") ? { path: args.path, namespace: "vfs" } : { path: args.path, external: true }
            );
            b.onLoad({ filter: /.*/, namespace: "vfs" }, () => ({ contents: tsxSource, loader: "tsx" }));
          }
        }]
      });
      report.esbuildBundleMs = Math.round(performance.now() - tBuild);

      // 5. Also import react & lucide-react directly to prove identity equality across modules
      const [directReact, lucideMod] = await Promise.all([
        import("react"),
        import("lucide-react")
      ]);
      const seen = (window.__AC_REACT_INSTANCES = window.__AC_REACT_INSTANCES || new Set());
      seen.add(directReact.default || directReact);

      // Execute bundled app via Blob ESM URL
      const blobUrl = URL.createObjectURL(new Blob([built.outputFiles[0].text], { type: "text/javascript" }));
      await import(blobUrl);

      // Wait briefly for React 19 concurrent render + effect flush
      await new Promise((r) => setTimeout(r, 400));

      report.reactInstanceCount = window.__AC_REACT_COUNT || 0;
      report.lucideExportOk = typeof lucideMod.Sparkles === "object" || typeof lucideMod.Sparkles === "function";
      report.mounted = Boolean(window.__AC_MOUNTED);
      const el = document.getElementById("poc-rendered");
      report.renderedText = el ? el.textContent.trim() : "";
      report.svgCount = document.querySelectorAll("#poc-rendered svg").length;
    } catch (err) {
      report.error = String(err && err.stack ? err.stack : err);
    }

    await sendReport();
  </script>
</body>
</html>`;

  const server = http.createServer((req, res) => {
    console.log(`[HTTP] ${req.method} ${req.url}`);
    if (req.url === "/poc.html") {
      res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store" });
      res.end(pocHtml);
      return;
    }
    if (req.url === "/esbuild.wasm") {
      res.writeHead(200, { "Content-Type": "application/wasm", "Cache-Control": "no-store" });
      res.end(wasmBytes);
      return;
    }
    if (req.url === "/esbuild-badmime.wasm") {
      res.writeHead(200, { "Content-Type": "application/octet-stream", "Cache-Control": "no-store" });
      res.end(wasmBytes);
      return;
    }
    if (req.url === "/esbuild-browser.mjs") {
      res.writeHead(200, { "Content-Type": "application/javascript; charset=utf-8" });
      res.end(browserJsBytes);
      return;
    }
    if (req.url === "/report" && req.method === "POST") {
      const chunks = [];
      req.on("data", (c) => chunks.push(c));
      req.on("end", () => {
        const body = Buffer.concat(chunks).toString("utf8");
        res.writeHead(200, { "Content-Type": "application/json" });
        res.end('{"ok":true}');
        try {
          resolveReport(JSON.parse(body));
        } catch (e) {
          resolveReport({ error: `Invalid JSON report: ${body}` });
        }
      });
      return;
    }
    res.writeHead(404);
    res.end("Not found");
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();

  try {
    execFileSync("adb", ["-s", serial, "reverse", `tcp:${port}`, `tcp:${port}`], { stdio: "pipe" });
    const url = `http://127.0.0.1:${port}/poc.html`;
    execFileSync(
      "adb",
      [
        "-s",
        serial,
        "shell",
        "am",
        "start",
        "-a",
        "android.intent.action.VIEW",
        "-p",
        "com.android.chrome",
        "-d",
        url,
      ],
      { stdio: "pipe" },
    );

    const timeout = new Promise((_, reject) =>
      setTimeout(() => reject(new Error("Timed out waiting 45s for Android browser report")), 45000),
    );
    return await Promise.race([reportPromise, timeout]);
  } finally {
    try {
      execFileSync("adb", ["-s", serial, "reverse", "--remove", `tcp:${port}`], { stdio: "pipe" });
    } catch {}
    server.close();
  }
}

const serial = process.argv[2] || "emulator-5554";
const nodeRes = await runNodeVerification();
console.log("NODE_RESULT=" + JSON.stringify(nodeRes));

let androidRes = null;
try {
  androidRes = await runAndroidBrowserVerification(serial);
  console.log("ANDROID_RESULT=" + JSON.stringify(androidRes));
} catch (err) {
  console.error("ANDROID_ERROR=" + String(err));
  process.exitCode = 1;
}

const ok =
  nodeRes.hasBareReactImport &&
  nodeRes.hasBareLucideImport &&
  androidRes &&
  !androidRes.error &&
  androidRes.streamingOk === true &&
  androidRes.arrayBufferFallbackOk === true &&
  androidRes.reactInstanceCount === 1 &&
  androidRes.mounted === true &&
  androidRes.svgCount >= 1 &&
  androidRes.renderedText.includes("ReactSingletonOK:42");

if (!ok) {
  console.error("P0-07_VERDICT=FAIL");
  process.exit(1);
}
console.log("P0-07_VERDICT=PASS");
