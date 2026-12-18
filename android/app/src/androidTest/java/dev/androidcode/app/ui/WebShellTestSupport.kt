package dev.androidcode.app.ui

import android.content.Context
import android.os.SystemClock
import android.view.View
import android.view.ViewGroup
import android.webkit.WebView
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import dev.androidcode.app.MainActivity
import org.json.JSONObject
import org.junit.rules.ExternalResource
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/** Forces the ZCode WebView shell (the Hosts screen is React) and restores the user's previous value afterwards. */
class WebShellPrefsRule : ExternalResource() {
    private var hadValue = false
    private var previous: String? = null

    private fun prefs() = InstrumentationRegistry.getInstrumentation().targetContext
        .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    override fun before() {
        val p = prefs()
        hadValue = p.contains(KEY_UI_SHELL_MODE)
        previous = p.getString(KEY_UI_SHELL_MODE, null)
        p.edit().putString(KEY_UI_SHELL_MODE, "zcode_web").commit()
    }

    override fun after() {
        val e = prefs().edit()
        if (hadValue) e.putString(KEY_UI_SHELL_MODE, previous) else e.remove(KEY_UI_SHELL_MODE)
        e.commit()
    }

    private companion object {
        const val PREFS_NAME = "androidcode_ui_prefs"
        const val KEY_UI_SHELL_MODE = "ui_shell_mode"
    }
}

/** Thin helper around the live main WebView of [MainActivity]: synchronous JS, polling waits. */
class WebShellDriver(private val scenario: ActivityScenario<MainActivity>) {
    private val webViewRef = AtomicReference<WebView?>(null)

    fun awaitWebView(timeoutMs: Long): WebView {
        val deadline = SystemClock.elapsedRealtime() + timeoutMs
        while (SystemClock.elapsedRealtime() < deadline) {
            scenario.onActivity { activity ->
                activity.window?.decorView?.let { webViewRef.set(findFirstWebView(it)) }
            }
            webViewRef.get()?.let { return it }
            SystemClock.sleep(200)
        }
        throw AssertionError("No WebView found in MainActivity within ${timeoutMs}ms")
    }

    private fun findFirstWebView(view: View): WebView? {
        if (view is WebView) return view
        if (view is ViewGroup) {
            for (i in 0 until view.childCount) findFirstWebView(view.getChildAt(i))?.let { return it }
        }
        return null
    }

    /** Evaluates [script] and returns the raw JSON-encoded result, or null on timeout. */
    fun evalRaw(script: String): String? {
        val wv = webViewRef.get() ?: awaitWebView(10_000L)
        val latch = CountDownLatch(1)
        val out = AtomicReference<String?>(null)
        InstrumentationRegistry.getInstrumentation().runOnMainSync {
            wv.evaluateJavascript(script) { value ->
                out.set(value)
                latch.countDown()
            }
        }
        latch.await(5, TimeUnit.SECONDS)
        return out.get()
    }

    /** Evaluates an expression that yields a string. */
    fun evalString(expr: String): String {
        val raw = evalRaw("String($expr)") ?: return ""
        val t = raw.trim()
        return if (t.startsWith("\"") && t.endsWith("\"")) JSONObject("{\"v\":$t}").getString("v") else t
    }

    fun evalBool(expr: String): Boolean = evalString("Boolean($expr)") == "true"

    fun waitUntil(what: String, timeoutMs: Long, expr: String) {
        val deadline = SystemClock.elapsedRealtime() + timeoutMs
        while (SystemClock.elapsedRealtime() < deadline) {
            if (evalBool(expr)) return
            SystemClock.sleep(200)
        }
        throw AssertionError("Timed out after ${timeoutMs}ms waiting for: $what")
    }
}
