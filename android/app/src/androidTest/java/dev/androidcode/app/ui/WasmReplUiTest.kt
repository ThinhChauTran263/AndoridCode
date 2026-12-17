package dev.androidcode.app.ui

import android.Manifest
import android.os.Build
import android.os.SystemClock
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.MainActivity
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith

/**
 * P3-03 (C7, C8): Tier 0B WASM REPL (Pyodide, sql.js, PGlite) inside the real ZCode WebView on emulator-5554.
 * php-wasm is out of v1 (C8): the REPL must not offer a PHP runtime at all.
 * Screenshots: this test writes `UI_SHOT` log lines, a host-side watcher runs `adb -s emulator-5554 exec-out screencap -p`.
 */
@RunWith(AndroidJUnit4::class)
class WasmReplUiTest {
    @get:Rule
    val chain: TestRule = run {
        val base = RuleChain.outerRule(WebShellPrefsRule())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            base.around(GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS))
        } else {
            base
        }
    }

    private fun waitScreen(ui: WebShellDriver, what: String, needle: String, timeoutMs: Long) {
        ui.waitUntil(what, timeoutMs, "window.__acWasm.screen().indexOf(${JSONObject.quote(needle)}) >= 0")
    }

    private fun send(ui: WebShellDriver, text: String) {
        ui.evalRaw("window.__acWasm.input(${JSONObject.quote(text)}); 1")
    }

    @Test
    fun pythonSqliteAndPostgresReplRunOfflineInWebView() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val ui = WebShellDriver(scenario)
            ui.awaitWebView(30_000L)
            ui.waitUntil("shell connected to :core", 60_000L, "typeof window.__AC_RUN_LIVE_PREVIEW__ === 'function'")
            ui.evalRaw(HELPERS_JS)

            ui.evalRaw("window.dispatchEvent(new Event('androidcode:open-extensions')); 1")
            ui.waitUntil("extensions drawer", 20_000L, "document.querySelector('[data-androidcode-extensions-drawer]') !== null")
            ui.waitUntil("WASM REPL tab button", 10_000L, "window.__acW.tabButton('WASM REPL') !== null")
            assertEquals("ok", ui.evalString("window.__acW.clickTab('WASM REPL')"))
            ui.waitUntil("repl hook", 20_000L, "typeof window.__acWasm === 'object' && window.__acWasm !== null")

            // C8: php-wasm is not part of v1, so there is no PHP choice.
            assertEquals("php must not be offered", "0", ui.evalString("document.querySelectorAll('[data-testid=\"wasm-rt-php\"]').length"))
            assertEquals("3 runtimes offered", "3", ui.evalString("document.querySelectorAll('[data-testid^=\"wasm-rt-\"]').length"))

            // Python (Pyodide): stdout, last-expression value, exception, Ctrl-C kills a runaway loop and the worker restarts.
            waitScreen(ui, "python prompt", "python> ", 30_000L)
            send(ui, "print(sum(range(10))*7)\r")
            waitScreen(ui, "python print output 315", "315", 240_000L)
            send(ui, "6*7\r")
            waitScreen(ui, "python value 42", "42", 60_000L)
            send(ui, "1/0\r")
            waitScreen(ui, "python exception", "ZeroDivisionError", 60_000L)
            requestHostScreenshot("p3-03-wasm-python")

            send(ui, "while True: pass\r")
            SystemClock.sleep(3_000L)
            send(ui, "\u0003")
            waitScreen(ui, "worker restart notice", "runtime restarted", 30_000L)
            send(ui, "print(11*11)\r")
            waitScreen(ui, "python works again after Ctrl-C", "121", 240_000L)
            requestHostScreenshot("p3-03-wasm-python-ctrl-c")

            // SQLite (sql.js).
            assertEquals("ok", ui.evalString("window.__acW.clickRuntime('sqlite')"))
            waitScreen(ui, "sqlite prompt", "sqlite> ", 30_000L)
            send(ui, "create table t(a integer);\rinsert into t values (1),(2),(3);\rselect sum(a)*100 from t;\r")
            waitScreen(ui, "sqlite result 600", "600", 120_000L)
            requestHostScreenshot("p3-03-wasm-sqlite")

            // PostgreSQL (PGlite).
            assertEquals("ok", ui.evalString("window.__acW.clickRuntime('postgres')"))
            waitScreen(ui, "psql prompt", "psql> ", 30_000L)
            send(ui, "select 6*7 as answer;\r")
            waitScreen(ui, "psql result row", "(1 row)", 240_000L)
            val pg = ui.evalString("window.__acWasm.screen()")
            assertTrue("psql must print 42 in the result table: ${pg.takeLast(300)}", Regex("answer[\\s\\S]*42").containsMatchIn(pg))
            requestHostScreenshot("p3-03-wasm-postgres")

            // Offline: assets are served by the APK asset loader with the right MIME, and no resource came from a foreign origin.
            ui.evalRaw("window.__acMime = null; fetch(new URL('wasm-runtime/pglite/pglite.wasm', document.baseURI)).then(function(r){window.__acMime = r.headers.get('content-type');}).catch(function(e){window.__acMime = 'ERR ' + e;}); 1")
            ui.waitUntil("mime probe", 30_000L, "window.__acMime !== null")
            assertEquals("application/wasm", ui.evalString("window.__acMime").substringBefore(';').trim())
            val foreign = ui.evalString(
                "performance.getEntriesByType('resource').map(function(e){return e.name;}).filter(function(n){return n.indexOf('https://appassets.androidplatform.net/') !== 0 && n.indexOf('http://127.0.0.1') !== 0 && n.indexOf('blob:') !== 0 && n.indexOf('data:') !== 0;}).join(',')",
            )
            assertEquals("no resource may come from a foreign origin", "", foreign)
        }
    }

    private companion object {
        val HELPERS_JS = """
            (function() {
              window.__acW = {
                norm: function(s) { return (s || '').replace(/\s+/g, ' ').trim(); },
                tabButton: function(label) {
                  var ts = document.querySelectorAll('[role="tab"]');
                  for (var i = 0; i < ts.length; i++) { if (this.norm(ts[i].textContent).indexOf(label) === 0) return ts[i]; }
                  return null;
                },
                clickTab: function(label) { var b = this.tabButton(label); if (!b) return 'nobtn'; b.click(); return 'ok'; },
                clickRuntime: function(id) {
                  var b = document.querySelector('[data-testid="wasm-rt-' + id + '"]');
                  if (!b) return 'nobtn';
                  b.click();
                  return 'ok';
                }
              };
              return 1;
            })()
        """.trimIndent()
    }
}
