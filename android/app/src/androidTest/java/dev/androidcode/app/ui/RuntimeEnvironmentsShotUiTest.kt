package dev.androidcode.app.ui

import android.Manifest
import android.os.Build
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.MainActivity
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith

/**
 * P3-05: opens Settings -> Runtime Environments from the real ZCode WebView shell (Extensions drawer button)
 * so the host-side watcher can screencap the native screen on emulator-5554 (`UI_SHOT` log lines).
 */
@RunWith(AndroidJUnit4::class)
class RuntimeEnvironmentsShotUiTest {
    @get:Rule
    val chain: TestRule = run {
        val base = RuleChain.outerRule(WebShellPrefsRule())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            base.around(GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS))
        } else {
            base
        }
    }

    @Test
    fun runtimeEnvironmentsScreenOpensFromExtensionsDrawer() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val ui = WebShellDriver(scenario)
            ui.awaitWebView(30_000L)
            ui.waitUntil("shell connected to :core", 60_000L, "typeof window.__AC_RUN_LIVE_PREVIEW__ === 'function'")

            ui.evalRaw("window.dispatchEvent(new Event('androidcode:open-extensions')); 1")
            ui.waitUntil("extensions drawer", 20_000L, "document.querySelector('[data-androidcode-extensions-drawer]') !== null")
            requestHostScreenshot("p3-05-extensions-drawer")

            val click = "(function(){var b=Array.prototype.slice.call(document.querySelectorAll('button')).filter(function(x){return (x.textContent||'').indexOf('Runtime Environments')>=0;})[0];if(!b){return 'missing';}b.click();return 'ok';})()"
            val tabClick = "(function(){var t=Array.prototype.slice.call(document.querySelectorAll('[role=tab]')).filter(function(x){return (x.textContent||'').indexOf('Native Tools')>=0;})[0];if(!t){return 'missing';}t.click();return 'ok';})()"
            assertEquals("ok", ui.evalString(tabClick))
            val hasButton = "Array.prototype.slice.call(document.querySelectorAll('button')).some(function(x){return (x.textContent||'').indexOf('Runtime Environments')>=0;})"
            ui.waitUntil("Runtime Environments button", 10_000L, hasButton)
            assertEquals("ok", ui.evalString(click))
            // Native overlay is Compose, not the WebView: give the host watcher time to screencap it.
            requestHostScreenshot("p3-05-runtime-environments", settleMs = 8_000L)
            requestHostScreenshot("p3-05-runtime-environments-t20", settleMs = 12_000L)
            requestHostScreenshot("p3-05-runtime-environments-t35", settleMs = 15_000L)
            Thread.sleep(5_000L)
        }
    }
}
