package dev.androidcode.app.presentation.preview

import android.Manifest
import android.net.Uri
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.MainActivity
import dev.androidcode.app.core.CoreProcessManager
import dev.androidcode.app.core.WsBridgeEndpoint
import dev.androidcode.app.data.preferences.AppPreferences
import dev.androidcode.app.data.preferences.UiShellMode
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TestRule
import org.junit.runner.RunWith
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * End-to-end real-WebView acceptance & regression test for BUG-WV / P1-13 (Design Doc §1.4, §1.8, §1.10).
 *
 * Exercises BOTH real Android WebViews inside the app against the real `:core` Rust `ac-daemon`:
 * 1. Main WebView (`ZCodeWebViewShell` via `WebViewAssetLoader` -> `UiAssetsPathHandler`):
 *    - Verifies `esbuild.wasm` loads with MIME `application/wasm` (`compileStreaming`) AND `ArrayBuffer` fallback.
 *    - Executes `window.__AC_RUN_LIVE_PREVIEW__(workspacePath)` using bundled `esbuild-wasm` and publishes
 *      `react-tailwind-lucide` to the live `PreviewHost` over `ws_bridge`.
 * 2. Preview WebView (`http://127.0.0.1:<preview-port>/` with `PreviewSecurityPolicy`):
 *    - Verifies `importmap` & `ac-preview-shim` carry non-empty CSP `nonce` and produce 0 CSP/runtime errors.
 *    - Verifies `/npm/<spec>` & `/__ac/events` run on `preview-port` with `HttpOnly; SameSite=Strict` cookie auth.
 *    - Verifies `tailwindcss-browser.js` loads with HTTP 200 and applies Tailwind v4 flex layout.
 *    - Verifies `window.__AC_REACT_COUNT === 1` and `lucide-react` SVG icon renders.
 *    - Verifies Preview WebView CANNOT reach `ws_bridge` (HTTP `fetch` & `WebSocket` both rejected).
 *    - Measures real cold (`<= 2000ms` after engine/cache warm) and warm cached (`<= 1000ms`) paint timings.
 */
@RunWith(AndroidJUnit4::class)
class Tier0WebViewAcceptanceTest {

    @get:Rule
    val notificationGrant: TestRule = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS)
    } else {
        TestRule { base, _ -> base }
    }

    @Test
    fun mainAndPreviewWebViewsEnforceWasmCspCookieIsolationAndLatency() {
        val targetCtx = InstrumentationRegistry.getInstrumentation().targetContext
        AppPreferences(targetCtx).setUiShellMode(UiShellMode.ZCODE_WEB)

        // Stage exact react-tailwind-lucide fixture inside app private filesDir
        val wsDir = File(targetCtx.filesDir, "home/projects/bug_wv_react_fixture")
        if (wsDir.exists()) wsDir.deleteRecursively()
        writeReactTailwindLucideFixture(wsDir)

        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            // 1. Wait for real :core ac-daemon ws_bridge endpoint
            val wsEndpoint = waitForWsBridge(targetCtx, timeoutMs = 20_000L)
            assertNotNull("Expected live :core ws_bridge endpoint", wsEndpoint)
            val wsPort = wsEndpoint!!.port
            val wsToken = wsEndpoint.token
            Log.i(TAG, "WS_BRIDGE_READY port=$wsPort")

            // 2. Locate the live Main WebView mounted by ZCodeWebViewShell and wait for __AC_RUN_LIVE_PREVIEW__
            val mainWebView = waitForMainWebView(scenario, timeoutMs = 25_000L)
            assertNotNull("Expected live Main WebView in MainActivity", mainWebView)
            waitUntilJsTrue(
                mainWebView!!,
                "typeof window.__AC_RUN_LIVE_PREVIEW__ === 'function'",
                timeoutMs = 25_000L,
            )

            // 3. Prove esbuild.wasm loads via WebViewAssetLoader with application/wasm MIME + ArrayBuffer fallback
            val wasmCheckJson = evalAsyncJs(
                mainWebView,
                """
                (async () => {
                  const res = await fetch("./preview-engine/esbuild.wasm");
                  const status = res.status;
                  const ct = res.headers.get("content-type") || "";
                  let streamingOk = false;
                  let streamingErr = "";
                  try {
                    const m = await WebAssembly.compileStreaming(res.clone());
                    streamingOk = m instanceof WebAssembly.Module;
                  } catch (e) {
                    streamingErr = String(e);
                  }
                  let arrayBufOk = false;
                  try {
                    const buf = await res.arrayBuffer();
                    const m2 = await WebAssembly.compile(buf);
                    arrayBufOk = m2 instanceof WebAssembly.Module;
                  } catch (e) {}
                  return JSON.stringify({
                    origin: location.origin,
                    status,
                    contentType: ct,
                    streamingOk,
                    streamingErr,
                    arrayBufOk
                  });
                })()
                """.trimIndent(),
                timeoutMs = 20_000L,
            )
            Log.i(TAG, "MAIN_WEBVIEW_WASM=$wasmCheckJson")
            val wasmObj = JSONObject(wasmCheckJson)
            assertEquals("https://appassets.androidplatform.net", wasmObj.getString("origin"))
            assertEquals(200, wasmObj.getInt("status"))
            assertTrue(
                "Expected application/wasm MIME, got ${wasmObj.getString("contentType")}",
                wasmObj.getString("contentType").contains("application/wasm", ignoreCase = true),
            )
            assertTrue(
                "Expected either compileStreaming or ArrayBuffer fallback to succeed: $wasmCheckJson",
                wasmObj.getBoolean("streamingOk") || wasmObj.getBoolean("arrayBufOk"),
            )
            assertTrue("Expected ArrayBuffer fallback to succeed: $wasmCheckJson", wasmObj.getBoolean("arrayBufOk"))

            // 4. Invoke real window.__AC_RUN_LIVE_PREVIEW__ to bundle with esbuild-wasm & publish to PreviewHost
            val wsPathEsc = JSONObject.quote(wsDir.absolutePath)
            val publishStart = SystemClock.elapsedRealtime()
            val launchJson = evalAsyncJs(
                mainWebView,
                """
                (async () => {
                  const res = await window.__AC_RUN_LIVE_PREVIEW__($wsPathEsc);
                  return JSON.stringify(res || {});
                })()
                """.trimIndent(),
                timeoutMs = 30_000L,
            )
            val buildAndPublishMs = SystemClock.elapsedRealtime() - publishStart
            Log.i(TAG, "MAIN_WEBVIEW_PUBLISH ms=$buildAndPublishMs res=$launchJson")
            val launchObj = JSONObject(launchJson)
            assertTrue("Expected __AC_RUN_LIVE_PREVIEW__ ok=true, got: $launchJson", launchObj.optBoolean("ok", false))
            val previewUrl = launchObj.optString("url", "")
            assertTrue("Expected loopback PreviewHost URL, got: $previewUrl", previewUrl.startsWith("http://127.0.0.1:"))
            val previewUri = Uri.parse(previewUrl)
            val previewPort = previewUri.port
            assertTrue("PreviewHost must run on a distinct port from ws_bridge ($wsPort)", previewPort > 0 && previewPort != wsPort)
            val previewOrigin = "http://127.0.0.1:$previewPort"

            // 5. Mount real Preview WebView configured identically to PreviewScreen.kt
            val httpErrors = CopyOnWriteArrayList<String>()
            val consoleErrors = CopyOnWriteArrayList<String>()
            val previewWebViewRef = AtomicReference<WebView?>(null)
            val previewReadyLatch = CountDownLatch(1)

            scenario.onActivity { activity ->
                val root = activity.findViewById<ViewGroup>(android.R.id.content)
                CookieManager.getInstance().setAcceptCookie(true)
                val pv = WebView(activity).apply {
                    layoutParams = ViewGroup.LayoutParams(400, 600)
                    settings.apply {
                        javaScriptEnabled = true
                        domStorageEnabled = true
                        PreviewSecurityPolicy.applyPreviewWebViewHardening(this)
                    }
                    webChromeClient = object : WebChromeClient() {
                        override fun onConsoleMessage(cm: ConsoleMessage): Boolean {
                            if (cm.messageLevel() == ConsoleMessage.MessageLevel.ERROR) {
                                consoleErrors.add("${cm.sourceId()}:${cm.lineNumber()} ${cm.message()}")
                            }
                            return true
                        }
                    }
                    webViewClient = object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(
                            view: WebView?,
                            request: WebResourceRequest?,
                        ): Boolean {
                            val target = request?.url?.toString().orEmpty()
                            return PreviewSecurityPolicy.evaluateNavigation(previewOrigin, target) !=
                                PreviewNavigationDecision.ALLOW
                        }

                        override fun onReceivedHttpError(
                            view: WebView?,
                            request: WebResourceRequest?,
                            errorResponse: WebResourceResponse?,
                        ) {
                            val url = request?.url?.toString().orEmpty()
                            val code = errorResponse?.statusCode ?: -1
                            // Ignore intentional ws_bridge isolation probe (handled explicitly below)
                            if (!url.contains(":$wsPort/")) {
                                httpErrors.add("HTTP $code $url")
                            }
                        }

                        override fun onReceivedError(
                            view: WebView?,
                            request: WebResourceRequest?,
                            error: WebResourceError?,
                        ) {
                            val url = request?.url?.toString().orEmpty()
                            if (!url.contains(":$wsPort/")) {
                                httpErrors.add("ERR ${error?.errorCode} ${error?.description} $url")
                            }
                        }
                    }
                }
                root.addView(pv)
                previewWebViewRef.set(pv)
                previewReadyLatch.countDown()
            }
            assertTrue("Preview WebView mount timed out", previewReadyLatch.await(10, TimeUnit.SECONDS))
            val previewWebView = previewWebViewRef.get()!!

            try {
                // 6. Cold load in Preview WebView
                val coldStart = SystemClock.elapsedRealtime()
                InstrumentationRegistry.getInstrumentation().runOnMainSync {
                    previewWebView.loadUrl(previewUrl)
                }
                val coldState = waitForPreviewRendered(previewWebView, timeoutMs = 25_000L)
                val coldPaintMs = SystemClock.elapsedRealtime() - coldStart
                val coldPageConsoleErrors = consoleErrors.toList()
                val coldPageHttpErrors = httpErrors.toList()
                Log.i(TAG, "PREVIEW_COLD ms=$coldPaintMs state=$coldState httpErrors=$coldPageHttpErrors consoleErrors=$coldPageConsoleErrors")

                // 7. Verify cookie token + cookie-authenticated /__ac/events WS on preview-port + ws_bridge rejection
                val cookieHeader = CookieManager.getInstance().getCookie(previewOrigin).orEmpty()
                Log.i(TAG, "PREVIEW_COOKIE_PRESENT=${cookieHeader.contains("ac_preview_token=")}")
                assertTrue(
                    "Expected PreviewHost to set HttpOnly ac_preview_token cookie for $previewOrigin",
                    cookieHeader.contains("ac_preview_token="),
                )

                val securityJson = evalAsyncJs(
                    previewWebView,
                    """
                    (async () => {
                      const out = {
                        importMapNoncePresent: false,
                        shimNoncePresent: false,
                        eventsWsCookieOk: false,
                        wsBridgeFetchBlocked: false,
                        wsBridgeFetchStatus: "",
                        wsBridgeWsBlocked: false,
                        wsBridgeWsOutcome: ""
                      };
                      const im = document.querySelector('script[type="importmap"]');
                      const sh = document.querySelector('script[data-ac-shim="1"]');
                      out.importMapNoncePresent = Boolean(im && (im.nonce || im.getAttribute("nonce")));
                      out.shimNoncePresent = Boolean(sh && (sh.nonce || sh.getAttribute("nonce")));

                      // A. Cookie-authenticated WS to /__ac/events on preview-port (NO ?token= query!)
                      out.eventsWsCookieOk = await new Promise((resolve) => {
                        let done = false;
                        const finish = (v) => { if (!done) { done = true; resolve(v); } };
                        const timer = setTimeout(() => finish(false), 4000);
                        try {
                          const ws = new WebSocket("ws://127.0.0.1:$previewPort/__ac/events");
                          ws.onopen = () => { clearTimeout(timer); try { ws.close(); } catch(_) {} finish(true); };
                          ws.onerror = () => { clearTimeout(timer); finish(false); };
                          ws.onclose = () => { clearTimeout(timer); finish(false); };
                        } catch (_) {
                          clearTimeout(timer);
                          finish(false);
                        }
                      });

                      // B. Preview WebView attempting HTTP fetch to daemon ws_bridge WITH real Bearer token -> MUST be rejected!
                      // (Bearer header avoids printing any ephemeral token in Chromium URL console logs — Invariant I-4.)
                      try {
                        const r = await fetch("http://127.0.0.1:$wsPort/local-preview/probe", {
                          headers: { "Authorization": "Bearer ${wsToken}" }
                        });
                        out.wsBridgeFetchStatus = "HTTP_" + r.status;
                        out.wsBridgeFetchBlocked = (r.status === 403 || r.status === 401);
                      } catch (e) {
                        out.wsBridgeFetchStatus = "BLOCKED_EXCEPTION:" + String(e);
                        out.wsBridgeFetchBlocked = true;
                      }

                      // C. Preview WebView attempting WebSocket to daemon ws_bridge -> MUST be rejected (CSP + 403 Origin check)!
                      const wsProbe = await new Promise((resolve) => {
                        let done = false;
                        const finish = (blocked, outcome) => { if (!done) { done = true; resolve({ blocked, outcome }); } };
                        const timer = setTimeout(() => finish(true, "TIMEOUT_BLOCKED"), 4000);
                        try {
                          const ws = new WebSocket("ws://127.0.0.1:$wsPort/");
                          ws.onopen = () => { clearTimeout(timer); try { ws.close(); } catch(_) {} finish(false, "UNEXPECTED_OPEN"); };
                          ws.onerror = () => { clearTimeout(timer); finish(true, "REJECTED_ONERROR"); };
                          ws.onclose = (ev) => { clearTimeout(timer); finish(true, "REJECTED_CLOSE_" + ev.code); };
                        } catch (e) {
                          clearTimeout(timer);
                          finish(true, "BLOCKED_EXCEPTION:" + String(e));
                        }
                      });
                      out.wsBridgeWsBlocked = wsProbe.blocked;
                      out.wsBridgeWsOutcome = wsProbe.outcome;

                      return JSON.stringify(out);
                    })()
                    """.trimIndent(),
                    timeoutMs = 15_000L,
                )
                Log.i(TAG, "PREVIEW_SECURITY=$securityJson")
                val secObj = JSONObject(securityJson)

                // 8. Warm cached load (EsmMirror populated + incremental rebuild)
                consoleErrors.clear()
                httpErrors.clear()
                val warmBuildStart = SystemClock.elapsedRealtime()
                val warmLaunchJson = evalAsyncJs(
                    mainWebView,
                    """
                    (async () => {
                      const res = await window.__AC_RUN_LIVE_PREVIEW__($wsPathEsc);
                      return JSON.stringify(res || {});
                    })()
                    """.trimIndent(),
                    timeoutMs = 15_000L,
                )
                val warmBuildMs = SystemClock.elapsedRealtime() - warmBuildStart

                val warmPaintStart = SystemClock.elapsedRealtime()
                InstrumentationRegistry.getInstrumentation().runOnMainSync {
                    previewWebView.loadUrl("about:blank")
                }
                SystemClock.sleep(50)
                InstrumentationRegistry.getInstrumentation().runOnMainSync {
                    previewWebView.loadUrl(previewUrl)
                }
                val warmState = waitForPreviewRendered(previewWebView, timeoutMs = 10_000L)
                val warmPaintMs = SystemClock.elapsedRealtime() - warmPaintStart
                val warmPageConsoleErrors = consoleErrors.toList()
                val warmPageHttpErrors = httpErrors.toList()

                val telemetry = JSONObject().apply {
                    put("deviceModel", Build.MODEL)
                    put("sdkInt", Build.VERSION.SDK_INT)
                    put("buildAndPublishColdMs", buildAndPublishMs)
                    put("coldPaintMs", coldPaintMs)
                    put("warmBuildMs", warmBuildMs)
                    put("warmPaintMs", warmPaintMs)
                    put("coldState", coldState)
                    put("warmState", warmState)
                    put("security", secObj)
                    put("coldHttpErrors", coldPageHttpErrors)
                    put("coldConsoleErrors", coldPageConsoleErrors)
                    put("warmHttpErrors", warmPageHttpErrors)
                    put("warmConsoleErrors", warmPageConsoleErrors)
                }
                Log.i(TAG, "BUG_WV_TELEMETRY=$telemetry")

                // Strict DoD assertions (no weakened thresholds)
                assertTrue("Expected zero cold PreviewHost HTTP errors, got: $coldPageHttpErrors", coldPageHttpErrors.isEmpty())
                assertTrue("Expected zero warm PreviewHost HTTP errors, got: $warmPageHttpErrors", warmPageHttpErrors.isEmpty())
                assertTrue("Expected zero cold Preview WebView console errors, got: $coldPageConsoleErrors", coldPageConsoleErrors.isEmpty())
                assertTrue("Expected zero warm Preview WebView console errors, got: $warmPageConsoleErrors", warmPageConsoleErrors.isEmpty())
                assertTrue("Expected importmap CSP nonce", secObj.getBoolean("importMapNoncePresent"))
                assertTrue("Expected ac-preview-shim CSP nonce", secObj.getBoolean("shimNoncePresent"))
                assertTrue("Expected cookie-auth /__ac/events WS to open", secObj.getBoolean("eventsWsCookieOk"))
                assertTrue("Expected ws_bridge HTTP fetch to be rejected: $securityJson", secObj.getBoolean("wsBridgeFetchBlocked"))
                assertTrue("Expected ws_bridge WebSocket to be rejected: $securityJson", secObj.getBoolean("wsBridgeWsBlocked"))

                assertEquals(1, coldState.getInt("reactCount"))
                assertEquals(1, warmState.getInt("reactCount"))
                assertTrue("Expected ReactTailwindLucideOK text", coldState.getString("text").contains("ReactTailwindLucideOK"))
                assertTrue("Expected lucide-react SVG rendered", coldState.getInt("svgCount") >= 1)
                assertTrue("Expected Tailwind v4 flex layout applied in Preview WebView", coldState.getBoolean("tailwindApplied"))
                assertTrue("Expected Tailwind v4 flex layout applied on warm reload", warmState.getBoolean("tailwindApplied"))
                assertEquals("Expected zero CSP violations on cold load", 0, coldState.getInt("cspViolations"))
                assertEquals("Expected zero CSP violations on warm load", 0, warmState.getInt("cspViolations"))
                assertTrue("Expected warmBuildMs <= 1000ms, got ${warmBuildMs}ms", warmBuildMs <= 1000L)
                assertTrue("Expected warmPaintMs <= 1000ms, got ${warmPaintMs}ms", warmPaintMs <= 1000L)
                assertTrue("Expected coldPaintMs <= 2000ms, got ${coldPaintMs}ms", coldPaintMs <= 2000L)
            } finally {
                InstrumentationRegistry.getInstrumentation().runOnMainSync {
                    (previewWebView.parent as? ViewGroup)?.removeView(previewWebView)
                    previewWebView.destroy()
                }
                wsDir.deleteRecursively()
            }
        }
    }

    private fun writeReactTailwindLucideFixture(root: File) {
        File(root, "src/components").mkdirs()
        File(root, "package.json").writeText(
            """
            {
              "name": "fixture-react-tailwind-lucide",
              "private": true,
              "type": "module",
              "dependencies": {
                "react": "19.0.0",
                "react-dom": "19.0.0",
                "lucide-react": "0.468.0",
                "tailwindcss": "^4.0.0"
              }
            }
            """.trimIndent(),
        )
        File(root, "index.html").writeText(
            """
            <!doctype html>
            <html lang="en">
              <head>
                <meta charset="UTF-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1.0" />
                <title>BUG-WV React Tailwind Lucide</title>
              </head>
              <body>
                <div id="root"></div>
                <script type="module" src="/src/main.tsx"></script>
              </body>
            </html>
            """.trimIndent(),
        )
        File(root, "src/index.css").writeText(
            """
            @import "tailwindcss";
            @theme {
              --color-brand: #2563eb;
            }
            """.trimIndent(),
        )
        File(root, "src/components/CounterBadge.tsx").writeText(
            """
            import React from "react";
            import { Sparkles } from "lucide-react";

            export function CounterBadge({ count, onInc }: { count: number; onInc: () => void }) {
              return (
                <button
                  type="button"
                  onClick={onInc}
                  className="inline-flex items-center gap-2 rounded-lg bg-blue-600 px-4 py-2 text-white"
                >
                  <Sparkles size={16} />
                  <span>Count: {count}</span>
                </button>
              );
            }
            """.trimIndent(),
        )
        File(root, "src/main.tsx").writeText(
            """
            import React, { useState } from "react";
            import { createRoot } from "react-dom/client";
            import "./index.css";
            import { CounterBadge } from "./components/CounterBadge";

            const seen = ((window as any).__AC_REACT_INSTANCES__ ??= new Set());
            seen.add(React);
            (window as any).__AC_REACT_COUNT = seen.size;
            (window as any).__AC_CSP_VIOLATIONS = (window as any).__AC_CSP_VIOLATIONS || 0;
            window.addEventListener("securitypolicyviolation", () => {
              (window as any).__AC_CSP_VIOLATIONS = ((window as any).__AC_CSP_VIOLATIONS || 0) + 1;
            });

            function App() {
              const [count, setCount] = useState(42);
              return (
                <main className="flex min-h-screen flex-col items-center justify-center gap-4 p-6">
                  <h1 className="text-2xl font-bold">ReactTailwindLucideOK</h1>
                  <CounterBadge count={count} onInc={() => setCount((c) => c + 1)} />
                </main>
              );
            }

            createRoot(document.getElementById("root")!).render(<App />);
            """.trimIndent(),
        )
    }

    private fun waitForWsBridge(ctx: android.content.Context, timeoutMs: Long): WsBridgeEndpoint? {
        val deadline = SystemClock.elapsedRealtime() + timeoutMs
        while (SystemClock.elapsedRealtime() < deadline) {
            val ep = CoreProcessManager.refreshWsBridgeEndpoint(ctx, verifyReachable = true)
            if (ep != null && ep.isValid) return ep
            SystemClock.sleep(150)
        }
        return null
    }

    private fun waitForMainWebView(
        scenario: ActivityScenario<MainActivity>,
        timeoutMs: Long,
    ): WebView? {
        val deadline = SystemClock.elapsedRealtime() + timeoutMs
        while (SystemClock.elapsedRealtime() < deadline) {
            val found = AtomicReference<WebView?>(null)
            scenario.onActivity { activity ->
                val root = activity.window?.decorView
                if (root != null) {
                    found.set(findFirstWebView(root))
                }
            }
            if (found.get() != null) return found.get()
            SystemClock.sleep(200)
        }
        return null
    }

    private fun findFirstWebView(view: View): WebView? {
        if (view is WebView) return view
        if (view is ViewGroup) {
            for (i in 0 until view.childCount) {
                val found = findFirstWebView(view.getChildAt(i))
                if (found != null) return found
            }
        }
        return null
    }

    private fun waitUntilJsTrue(webView: WebView, expr: String, timeoutMs: Long) {
        val deadline = SystemClock.elapsedRealtime() + timeoutMs
        while (SystemClock.elapsedRealtime() < deadline) {
            val res = evalSyncJs(webView, "Boolean($expr)")
            if (res == "true") return
            SystemClock.sleep(150)
        }
        throw AssertionError("Timed out waiting for JS condition: $expr")
    }

    private fun waitForPreviewRendered(webView: WebView, timeoutMs: Long): JSONObject {
        val deadline = SystemClock.elapsedRealtime() + timeoutMs
        var lastRaw = "{}"
        while (SystemClock.elapsedRealtime() < deadline) {
            val raw = evalSyncJs(
                webView,
                """
                (function() {
                  var text = (document.body && document.body.textContent || "").trim();
                  var main = document.querySelector("main");
                  var display = main ? getComputedStyle(main).display : "";
                  return JSON.stringify({
                    ready: text.indexOf("ReactTailwindLucideOK") !== -1 && (window.__AC_REACT_COUNT || 0) >= 1,
                    text: text,
                    reactCount: window.__AC_REACT_COUNT || 0,
                    svgCount: document.querySelectorAll("svg").length,
                    tailwindApplied: display === "flex",
                    mainDisplay: display,
                    cspViolations: window.__AC_CSP_VIOLATIONS || 0
                  });
                })()
                """.trimIndent(),
            )
            if (raw != null && raw != "null") {
                val decoded = unquoteJsString(raw)
                lastRaw = decoded
                val obj = runCatching { JSONObject(decoded) }.getOrNull()
                if (obj != null && obj.optBoolean("ready", false)) {
                    // Give Tailwind v4 browser MutationObserver up to 250ms if flex style is still flushing
                    if (obj.optBoolean("tailwindApplied", false)) {
                        return obj
                    }
                    // Keep polling up to 1s more for Tailwind v4 style application; otherwise return state
                    if (deadline - SystemClock.elapsedRealtime() < timeoutMs - 2000L) {
                        return obj
                    }
                }
            }
            SystemClock.sleep(60)
        }
        return runCatching { JSONObject(lastRaw) }.getOrDefault(JSONObject())
    }

    private fun evalSyncJs(webView: WebView, script: String): String? {
        val latch = CountDownLatch(1)
        val out = AtomicReference<String?>(null)
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            webView.evaluateJavascript(script) { value ->
                out.set(value)
                latch.countDown()
            }
        }
        latch.await(5, TimeUnit.SECONDS)
        return out.get()
    }

    private fun evalAsyncJs(webView: WebView, asyncIife: String, timeoutMs: Long): String {
        val key = "__acTestRes_${System.nanoTime()}"
        val kick = """
            (function() {
              window["$key"] = { done: false };
              Promise.resolve($asyncIife).then(
                function(val) { window["$key"] = { done: true, value: String(val) }; },
                function(err) { window["$key"] = { done: true, error: String(err && err.stack ? err.stack : err) }; }
              );
            })();
        """.trimIndent()
        evalSyncJs(webView, kick)
        val deadline = SystemClock.elapsedRealtime() + timeoutMs
        while (SystemClock.elapsedRealtime() < deadline) {
            val raw = evalSyncJs(webView, "JSON.stringify(window[\"$key\"] || {done:false})")
            if (raw != null && raw != "null") {
                val obj = JSONObject(unquoteJsString(raw))
                if (obj.optBoolean("done", false)) {
                    evalSyncJs(webView, "delete window[\"$key\"];")
                    if (obj.has("error")) {
                        throw AssertionError("Async JS threw error: ${obj.getString("error")}")
                    }
                    return obj.optString("value", "")
                }
            }
            SystemClock.sleep(80)
        }
        throw AssertionError("Timed out waiting for async JS result after ${timeoutMs}ms")
    }

    private fun unquoteJsString(raw: String): String {
        val trimmed = raw.trim()
        return if (trimmed.startsWith("\"") && trimmed.endsWith("\"")) {
            JSONObject("{\"v\":$trimmed}").getString("v")
        } else {
            trimmed
        }
    }

    companion object {
        private const val TAG = "BUG_WV_TEST"
    }
}
