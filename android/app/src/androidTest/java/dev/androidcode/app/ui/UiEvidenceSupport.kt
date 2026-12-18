package dev.androidcode.app.ui

import android.Manifest
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.View
import android.view.ViewGroup
import android.webkit.WebView
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.MainActivity
import dev.androidcode.app.R
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/** Grants POST_NOTIFICATIONS on API 33+ and wraps the Compose rule (ZCode WebView is the sole UI shell). */
fun uiRuleChain(compose: TestRule): TestRule =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        RuleChain.outerRule(GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS))
            .around(compose)
    } else {
        compose
    }

/** Marks a frame the host watcher captures with `adb exec-out screencap -p`, then waits for it. */
fun requestHostScreenshot(name: String, settleMs: Long = 3_500L) {
    Log.i("UI_SHOT", name)
    Thread.sleep(settleMs)
}

/** All text of a node (merged descendants) joined with `|`. */
fun SemanticsNodeInteraction.mergedText(): String {
    val list = fetchSemanticsNode().config.getOrNull(SemanticsProperties.Text).orEmpty()
    return list.joinToString("|") { it.text }
}

private fun findFirstWebView(view: View): WebView? {
    if (view is WebView) return view
    if (view is ViewGroup) {
        for (i in 0 until view.childCount) findFirstWebView(view.getChildAt(i))?.let { return it }
    }
    return null
}

private fun evalWebJs(webView: WebView, script: String): String? {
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

private fun evalWebString(webView: WebView, expr: String): String {
    val raw = evalWebJs(webView, "String($expr)") ?: return ""
    val t = raw.trim()
    return if (t.startsWith("\"") && t.endsWith("\"")) JSONObject("{\"v\":$t}").getString("v") else t
}

private fun waitForWebCondition(webView: WebView, what: String, timeoutMs: Long, expr: String) {
    val deadline = SystemClock.elapsedRealtime() + timeoutMs
    while (SystemClock.elapsedRealtime() < deadline) {
        if (evalWebString(webView, "Boolean($expr)") == "true") return
        SystemClock.sleep(200)
    }
    throw AssertionError("Timed out after ${timeoutMs}ms waiting for: $what")
}

/**
 * Finds the mounted main [WebView] inside [MainActivity], pumping Compose's test frame clock via
 * [AndroidComposeTestRule.waitUntil] so cold-boot `:core` endpoint publication triggers recomposition.
 */
fun AndroidComposeTestRule<*, MainActivity>.awaitMainWebView(timeoutMillis: Long = 30_000L): WebView {
    val webViewRef = AtomicReference<WebView?>(null)
    waitUntil(timeoutMillis = timeoutMillis) {
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            activity.window?.decorView?.let { webViewRef.set(findFirstWebView(it)) }
        }
        webViewRef.get() != null
    }
    return webViewRef.get() ?: throw AssertionError("No WebView found in MainActivity within ${timeoutMillis}ms")
}

/**
 * Evaluates a JS boolean condition against the live main [WebView] until true or timeout.
 */
fun AndroidComposeTestRule<*, MainActivity>.waitForMainWebJs(
    what: String,
    timeoutMs: Long,
    expr: String,
) {
    val wv = awaitMainWebView()
    waitForWebCondition(wv, what, timeoutMs, expr)
}

/**
 * Opens Settings -> Runtime Environments from the live modern ZCode WebView shell
 * (`androidcode:open-extensions` -> `Native Tools` -> `Runtime Environments`).
 */
fun AndroidComposeTestRule<*, MainActivity>.openRuntimeEnvironments() {
    val ctx = activity
    val wv = awaitMainWebView(timeoutMillis = 30_000L)

    waitForWebCondition(
        wv,
        "WebView connected to :core",
        60_000L,
        "typeof window.__AC_RUN_LIVE_PREVIEW__ === 'function'",
    )

    evalWebJs(wv, "window.dispatchEvent(new Event('androidcode:open-extensions')); 1")
    waitForWebCondition(
        wv,
        "extensions drawer",
        20_000L,
        "document.querySelector('[data-androidcode-extensions-drawer]') !== null",
    )

    val tabClick =
        "(function(){var t=Array.prototype.slice.call(document.querySelectorAll('[role=tab]')).filter(function(x){return (x.textContent||'').indexOf('Native Tools')>=0;})[0];if(!t){return 'missing';}t.click();return 'ok';})()"
    assertEquals("ok", evalWebString(wv, tabClick))

    val hasButton =
        "Array.prototype.slice.call(document.querySelectorAll('button')).some(function(x){return (x.textContent||'').indexOf('Runtime Environments')>=0;})"
    waitForWebCondition(wv, "Runtime Environments button", 10_000L, hasButton)

    val btnClick =
        "(function(){var b=Array.prototype.slice.call(document.querySelectorAll('button')).filter(function(x){return (x.textContent||'').indexOf('Runtime Environments')>=0;})[0];if(!b){return 'missing';}b.click();return 'ok';})()"
    assertEquals("ok", evalWebString(wv, btnClick))

    waitUntil(timeoutMillis = 20_000) {
        onAllNodesWithText(ctx.getString(R.string.runtime_kind_instant)).fetchSemanticsNodes().isNotEmpty()
    }
}
