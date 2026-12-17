import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, statSync } from "node:fs";
import http from "node:http";
import { createRequire } from "node:module";
import { join, relative, resolve } from "node:path";

const serial = process.argv[2] || "emulator-5554";
const repoRoot = resolve(process.argv[3] || join(process.cwd()));

const require = createRequire(
  join(repoRoot, "web-ui", "packages", "preview-engine", "package.json"),
);
const esbuildBrowserPath = require.resolve("esbuild-wasm/esm/browser.min.js");
const esbuildWasmPath = join(
  repoRoot,
  "web-ui",
  "dist",
  "preview-engine",
  "esbuild.wasm",
);
const tailwindBrowserPath = join(
  repoRoot,
  "web-ui",
  "dist",
  "preview-engine",
  "tailwindcss-browser.js",
);

function readDirFiles(rootDir) {
  const files = {};
  function walk(dir) {
    for (const entry of readdirSync(dir)) {
      const full = join(dir, entry);
      const st = statSync(full);
      if (st.isDirectory()) {
        walk(full);
      } else if (st.isFile()) {
        const rel = relative(rootDir, full).replace(/\\/g, "/");
        files[rel] = readFileSync(full, "utf8");
      }
    }
  }
  walk(rootDir);
  return files;
}

function sha256Hex(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex");
}

function rewriteEsmImports(source) {
  let out = source
    .replaceAll("https://esm.sh/", "/npm/")
    .replaceAll("https://cdn.jsdelivr.net/", "/npm/@cdn/cdn.jsdelivr.net/")
    .replaceAll("https://unpkg.com/", "/npm/@cdn/unpkg.com/");
  out = out.replace(
    /(\b(?:from|import)\s*\(?\s*)(["'])\/([^"']+)(["'])/g,
    (m, kw, q, rest, q2) => {
      if (
        q !== q2 ||
        rest.startsWith("npm/") ||
        rest.startsWith("__ac/") ||
        rest.startsWith("bundle/")
      ) {
        return m;
      }
      return `${kw}${q}/npm/${rest}${q2}`;
    },
  );
  return out;
}

async function main() {
  const [wasmBytes, esbuildBrowserBytes, tailwindBytes] = [
    readFileSync(esbuildWasmPath),
    readFileSync(esbuildBrowserPath),
    readFileSync(tailwindBrowserPath),
  ];

  const reactFixtureDir = join(
    repoRoot,
    "tests",
    "fixtures",
    "t0",
    "react-tailwind-lucide",
  );
  const reactFiles = readDirFiles(reactFixtureDir);

  // Local SHA-256 content-verified ESM mirror cache (mirrors ac-daemon EsmMirror)
  const esmCache = new Map(); // urlKey -> { bytes: Buffer, sha256: string, contentType: string }
  let offlineMode = false;
  let onlineFetches = 0;
  let offlineCacheHits = 0;
  let corruptRedownloadDetected = false;
  let currentBundleJs = "";
  let currentTailwindCss = reactFiles["src/index.css"] || "";

  async function fetchEsm(specWithQuery) {
    const key = specWithQuery;
    const cached = esmCache.get(key);
    if (cached) {
      const actualHash = sha256Hex(cached.bytes);
      if (actualHash === cached.sha256) {
        if (offlineMode) offlineCacheHits += 1;
        return cached;
      }
      // Tampered/corrupt blob detected (Invariant I-7): delete and redownload
      corruptRedownloadDetected = true;
      esmCache.delete(key);
    }

    if (offlineMode) {
      const err = new Error(`ESM_NOT_CACHED ${key}`);
      err.code = "ESM_NOT_CACHED";
      throw err;
    }

    const upstreamUrl = `https://esm.sh/${specWithQuery}`;
    const res = await fetch(upstreamUrl, {
      redirect: "follow",
      signal: AbortSignal.timeout(15000),
    });
    if (!res.ok) {
      throw new Error(`Upstream HTTP ${res.status} for ${upstreamUrl}`);
    }
    const contentType =
      res.headers.get("content-type") || "application/javascript; charset=utf-8";
    const rawText = await res.text();
    const rewritten = rewriteEsmImports(rawText);
    const bytes = Buffer.from(rewritten, "utf8");
    const entry = {
      bytes,
      sha256: sha256Hex(bytes),
      contentType,
    };
    esmCache.set(key, entry);
    onlineFetches += 1;
    return entry;
  }

  let resolveReport;
  const reportPromise = new Promise((resolve) => {
    resolveReport = resolve;
  });

  const importMapJson = JSON.stringify(
    {
      imports: {
        react: "/npm/react@19.0.0?dev&target=es2022",
        "react/": "/npm/react@19.0.0&dev&target=es2022/",
        "react/jsx-runtime": "/npm/react@19.0.0/jsx-runtime?dev&target=es2022",
        "react/jsx-dev-runtime":
          "/npm/react@19.0.0/jsx-dev-runtime?dev&target=es2022",
        "react-dom": "/npm/react-dom@19.0.0?dev&target=es2022",
        "react-dom/": "/npm/react-dom@19.0.0&dev&target=es2022/",
        "react-dom/client": "/npm/react-dom@19.0.0/client?dev&target=es2022",
        "lucide-react":
          "/npm/lucide-react@0.468.0?external=react,react-dom,vue&dev&target=es2022",
      },
    },
    null,
    2,
  );

  function renderPreviewHtml(nonce, runTag) {
    return `<!doctype html>
<html lang="en" data-ac-run="${runTag}">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>React + Tailwind + Lucide Preview</title>
  <script type="importmap" nonce="${nonce}">${importMapJson}</script>
  <script nonce="${nonce}">
    window.__AC_CSP_VIOLATIONS = [];
    window.__AC_ERRORS = [];
    window.addEventListener("securitypolicyviolation", (e) => {
      window.__AC_CSP_VIOLATIONS.push(e.violatedDirective + ":" + e.blockedURI);
    });
    window.addEventListener("error", (e) => {
      window.__AC_ERRORS.push(String(e.message || e.error));
    });
    window.addEventListener("unhandledrejection", (e) => {
      window.__AC_ERRORS.push(String(e.reason));
    });
  </script>
  <script src="/preview-engine/tailwindcss-browser.js" nonce="${nonce}"></script>
  <style type="text/tailwindcss">${currentTailwindCss}</style>
</head>
<body>
  <div id="root"></div>
  <script type="module" src="/bundle/bundle.js?run=${runTag}" nonce="${nonce}"></script>
</body>
</html>`;
  }

  const harnessHtml = `<!doctype html>
<html>
<head>
  <meta charset="utf-8" />
  <title>AndroidCode P1-13 Tier 0 Live Acceptance</title>
</head>
<body>
  <div id="status">Running P1-13 Live Tier 0 Acceptance...</div>
  <iframe id="preview-frame" style="width:360px;height:480px;border:1px solid #cbd5e1;"></iframe>
  <script type="module">
    const report = {
      userAgent: navigator.userAgent,
      wasmStreamingOk: false,
      wasmArrayBufferFallbackOk: false,
      esbuildInitMs: -1,
      coldBundleMs: -1,
      coldFirstPaintMs: -1,
      warmOfflinePaintMs: -1,
      reactInstanceCount: 0,
      warmReactInstanceCount: 0,
      renderedText: "",
      warmRenderedText: "",
      svgCount: 0,
      tailwindApplied: false,
      cspViolations: [],
      runtimeErrors: [],
      error: null
    };

    async function waitForPreviewPaint(frame, expectedRun, expectedText, timeoutMs = 20000) {
      const start = performance.now();
      while (performance.now() - start < timeoutMs) {
        try {
          const doc = frame.contentDocument;
          const win = frame.contentWindow;
          const runAttr = doc?.documentElement?.getAttribute("data-ac-run");
          const text = doc?.body?.textContent || "";
          if (runAttr === expectedRun && text.includes(expectedText) && win && win.__AC_REACT_COUNT >= 1) {
            return {
              paintMs: Math.round(performance.now() - start),
              text: text.trim(),
              reactCount: win.__AC_REACT_COUNT,
              svgCount: doc.querySelectorAll("svg").length,
              cspViolations: [...(win.__AC_CSP_VIOLATIONS || [])],
              runtimeErrors: [...(win.__AC_ERRORS || [])],
              tailwindApplied: (() => {
                const main = doc.querySelector("main");
                if (!main) return false;
                const cs = win.getComputedStyle(main);
                return cs.display === "flex";
              })()
            };
          }
        } catch {}
        await new Promise((r) => setTimeout(r, 25));
      }
      throw new Error("Timed out waiting for preview iframe paint for run=" + expectedRun);
    }

    try {
      const fixtureFiles = await (await fetch("/fixture/react-tailwind-lucide")).json();

      // 1. Verify bundled APK esbuild.wasm with application/wasm + ArrayBuffer fallback
      try {
        const m = await WebAssembly.compileStreaming(fetch("/preview-engine/esbuild.wasm"));
        report.wasmStreamingOk = m instanceof WebAssembly.Module;
      } catch {}

      const tInit = performance.now();
      const badRes = await fetch("/preview-engine/esbuild-badmime.wasm");
      let wasmModule;
      try {
        wasmModule = await WebAssembly.compileStreaming(badRes.clone());
      } catch {
        wasmModule = await WebAssembly.compile(await badRes.arrayBuffer());
        report.wasmArrayBufferFallbackOk = wasmModule instanceof WebAssembly.Module;
      }

      const esbuild = await import("/esbuild-browser.mjs");
      await esbuild.initialize({ wasmModule, worker: false });
      report.esbuildInitMs = Math.round(performance.now() - tInit);

      // 2. Cold bundle of tests/fixtures/t0/react-tailwind-lucide in browser
      const tBundle = performance.now();
      const built = await esbuild.build({
        entryPoints: ["/src/main.tsx"],
        bundle: true,
        write: false,
        outfile: "/bundle.js",
        format: "esm",
        jsx: "automatic",
        target: "es2020",
        sourcemap: "external",
        plugins: [{
          name: "p1-13-vfs",
          setup(b) {
            b.onResolve({ filter: /.*/ }, (args) => {
              if (args.path.startsWith("/") || args.path.startsWith(".")) {
                const baseDir = args.importer ? args.importer.replace(/^\\/+/,"").split("/").slice(0, -1) : [];
                const parts = args.path.startsWith("/")
                  ? args.path.slice(1).split("/")
                  : [...baseDir, ...args.path.split("/")];
                const resolved = [];
                for (const p of parts) {
                  if (!p || p === ".") continue;
                  if (p === "..") resolved.pop();
                  else resolved.push(p);
                }
                const rel = resolved.join("/");
                const candidates = [rel, rel + ".tsx", rel + ".ts", rel + ".jsx", rel + ".js", rel + "/index.tsx", rel + "/index.ts"];
                for (const c of candidates) {
                  if (fixtureFiles[c] !== undefined) {
                    return { path: "/" + c, namespace: "vfs" };
                  }
                }
                return { path: "/" + rel, namespace: "vfs" };
              }
              return { path: args.path, external: true };
            });
            b.onLoad({ filter: /.*/, namespace: "vfs" }, (args) => {
              const rel = args.path.slice(1);
              const content = fixtureFiles[rel] || "";
              if (rel.endsWith(".css")) {
                return { contents: "", loader: "js" };
              }
              const loader = rel.endsWith(".tsx") ? "tsx" : rel.endsWith(".ts") ? "ts" : "js";
              return { contents: content, loader };
            });
          }
        }]
      });
      report.coldBundleMs = Math.round(performance.now() - tBundle);

      const jsFile = built.outputFiles.find((f) => f.path.endsWith(".js")) || built.outputFiles[0];
      await fetch("/publish", {
        method: "POST",
        headers: { "Content-Type": "text/javascript" },
        body: jsFile.text
      });

      // 3. Cold online load through local EsmMirror (populates SHA-256 cache)
      const frame = document.getElementById("preview-frame");
      frame.src = "/preview.html?run=cold";
      const coldPaint = await waitForPreviewPaint(frame, "cold", "ReactTailwindLucideOK", 25000);
      report.coldFirstPaintMs = coldPaint.paintMs;
      report.reactInstanceCount = coldPaint.reactCount;
      report.renderedText = coldPaint.text;
      report.svgCount = coldPaint.svgCount;
      report.tailwindApplied = coldPaint.tailwindApplied;
      report.cspViolations.push(...coldPaint.cspViolations);
      report.runtimeErrors.push(...coldPaint.runtimeErrors);

      // 4. Switch EsmMirror to OFFLINE mode (upstream CDN blocked) and mount brand-new iframe to prove <= 1s cached paint
      await fetch("/api/offline?on=1", { method: "POST" });
      frame.remove();
      const warmFrame = document.createElement("iframe");
      warmFrame.id = "preview-frame-warm";
      warmFrame.style.cssText = "width:360px;height:480px;border:1px solid #cbd5e1;";
      document.body.appendChild(warmFrame);
      warmFrame.src = "/preview.html?run=warm_offline";
      const warmPaint = await waitForPreviewPaint(warmFrame, "warm_offline", "ReactTailwindLucideOK", 10000);
      report.warmOfflinePaintMs = warmPaint.paintMs;
      report.warmReactInstanceCount = warmPaint.reactCount;
      report.warmRenderedText = warmPaint.text;
      report.cspViolations.push(...warmPaint.cspViolations);
      report.runtimeErrors.push(...warmPaint.runtimeErrors);
    } catch (err) {
      report.error = String(err && err.stack ? err.stack : err);
    }

    await fetch("/report", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(report)
    });
  </script>
</body>
</html>`;

  const server = http.createServer(async (req, res) => {
    try {
      const url = new URL(req.url || "/", "http://127.0.0.1");
      if (url.pathname === "/harness.html") {
        res.writeHead(200, {
          "Content-Type": "text/html; charset=utf-8",
          "Cache-Control": "no-store",
        });
        res.end(harnessHtml);
        return;
      }
      if (url.pathname === "/fixture/react-tailwind-lucide") {
        res.writeHead(200, { "Content-Type": "application/json; charset=utf-8" });
        res.end(JSON.stringify(reactFiles));
        return;
      }
      if (url.pathname === "/preview-engine/esbuild.wasm") {
        res.writeHead(200, {
          "Content-Type": "application/wasm",
          "Cache-Control": "no-store",
        });
        res.end(wasmBytes);
        return;
      }
      if (url.pathname === "/preview-engine/esbuild-badmime.wasm") {
        res.writeHead(200, {
          "Content-Type": "application/octet-stream",
          "Cache-Control": "no-store",
        });
        res.end(wasmBytes);
        return;
      }
      if (url.pathname === "/preview-engine/tailwindcss-browser.js") {
        res.writeHead(200, {
          "Content-Type": "application/javascript; charset=utf-8",
          "Cache-Control": "no-store",
        });
        res.end(tailwindBytes);
        return;
      }
      if (url.pathname === "/esbuild-browser.mjs") {
        res.writeHead(200, {
          "Content-Type": "application/javascript; charset=utf-8",
        });
        res.end(esbuildBrowserBytes);
        return;
      }
      if (url.pathname === "/publish" && req.method === "POST") {
        const chunks = [];
        for await (const c of req) chunks.push(c);
        currentBundleJs = Buffer.concat(chunks).toString("utf8");
        res.writeHead(200, { "Content-Type": "application/json" });
        res.end('{"ok":true}');
        return;
      }
      if (url.pathname === "/api/offline" && req.method === "POST") {
        offlineMode = url.searchParams.get("on") === "1";
        res.writeHead(200, { "Content-Type": "application/json" });
        res.end(JSON.stringify({ offlineMode }));
        return;
      }
      if (url.pathname === "/preview.html") {
        const nonce = crypto.randomBytes(16).toString("base64url");
        const runTag = url.searchParams.get("run") || "cold";
        const { port } = server.address();
        const csp = [
          "default-src 'self' data: blob:",
          `script-src 'nonce-${nonce}' 'self' 'unsafe-eval' 'wasm-unsafe-eval'`,
          "style-src 'self' 'unsafe-inline'",
          `connect-src 'self' ws://127.0.0.1:${port}`,
          "img-src 'self' data: blob:",
          "font-src 'self' data:",
        ].join("; ");
        res.writeHead(200, {
          "Content-Type": "text/html; charset=utf-8",
          "Content-Security-Policy": csp,
          "Cache-Control": "no-store",
        });
        res.end(renderPreviewHtml(nonce, runTag));
        return;
      }
      if (url.pathname === "/bundle/bundle.js") {
        res.writeHead(200, {
          "Content-Type": "application/javascript; charset=utf-8",
          "Cache-Control": "no-store",
        });
        res.end(currentBundleJs);
        return;
      }
      if (url.pathname.startsWith("/npm/")) {
        const spec = req.url.slice("/npm/".length);
        try {
          const item = await fetchEsm(spec);
          res.writeHead(200, {
            "Content-Type": item.contentType,
            "Cache-Control": "no-store",
          });
          res.end(item.bytes);
        } catch (err) {
          res.writeHead(err.code === "ESM_NOT_CACHED" ? 503 : 502, {
            "Content-Type": "text/plain; charset=utf-8",
          });
          res.end(String(err.message || err));
        }
        return;
      }
      if (url.pathname === "/report" && req.method === "POST") {
        const chunks = [];
        for await (const c of req) chunks.push(c);
        const body = Buffer.concat(chunks).toString("utf8");
        res.writeHead(200, { "Content-Type": "application/json" });
        res.end('{"ok":true}');
        resolveReport(JSON.parse(body));
        return;
      }
      res.writeHead(404);
      res.end("Not found");
    } catch (err) {
      res.writeHead(500);
      res.end(String(err));
    }
  });

  await new Promise((resolveListen) => server.listen(0, "127.0.0.1", resolveListen));
  const { port } = server.address();

  try {
    execFileSync("adb", ["-s", serial, "reverse", `tcp:${port}`, `tcp:${port}`], {
      stdio: "pipe",
    });
    const url = `http://127.0.0.1:${port}/harness.html`;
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
      setTimeout(
        () => reject(new Error("Timed out waiting 60s for Android Chrome P1-13 report")),
        60000,
      ),
    );
    const report = await Promise.race([reportPromise, timeout]);

    // 5. Verify SHA-256 corrupt-blob detection & automatic redownload (Invariant I-7)
    offlineMode = false;
    const firstKey = esmCache.keys().next().value;
    if (firstKey) {
      const entry = esmCache.get(firstKey);
      const tampered = Buffer.from(entry.bytes);
      tampered[0] = tampered[0] ^ 0xff;
      entry.bytes = tampered;
      const repaired = await fetchEsm(firstKey);
      if (sha256Hex(repaired.bytes) !== repaired.sha256) {
        throw new Error("Repaired blob failed SHA-256 verification");
      }
    }

    const summary = {
      ...report,
      mirrorStats: {
        cachedModules: esmCache.size,
        onlineFetches,
        offlineCacheHits,
        corruptRedownloadDetected,
      },
    };
    console.log("P1_13_LIVE_RESULT=" + JSON.stringify(summary, null, 2));

    const ok =
      !report.error &&
      report.wasmStreamingOk === true &&
      report.wasmArrayBufferFallbackOk === true &&
      report.coldBundleMs <= 2000 &&
      report.warmOfflinePaintMs <= 1000 &&
      report.reactInstanceCount === 1 &&
      report.warmReactInstanceCount === 1 &&
      report.renderedText.includes("ReactTailwindLucideOK") &&
      report.warmRenderedText.includes("ReactTailwindLucideOK") &&
      report.svgCount >= 1 &&
      report.tailwindApplied === true &&
      report.cspViolations.length === 0 &&
      report.runtimeErrors.length === 0 &&
      offlineCacheHits > 0 &&
      corruptRedownloadDetected === true;

    if (!ok) {
      console.error("P1_13_LIVE_VERDICT=FAIL");
      process.exitCode = 1;
    } else {
      console.log("P1_13_LIVE_VERDICT=PASS");
    }
  } finally {
    try {
      execFileSync("adb", ["-s", serial, "reverse", "--remove", `tcp:${port}`], {
        stdio: "pipe",
      });
    } catch {}
    server.closeAllConnections?.();
    server.close();
  }
}

main()
  .then(() => {
    process.exit(process.exitCode ?? 0);
  })
  .catch((err) => {
    console.error("P1_13_LIVE_FATAL=" + String(err && err.stack ? err.stack : err));
    process.exit(1);
  });
