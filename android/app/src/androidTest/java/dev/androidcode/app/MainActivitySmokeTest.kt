package dev.androidcode.app

import android.Manifest
import android.os.Build
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.core.CoreForegroundService
import dev.androidcode.app.ui.openRuntimeEnvironments
import dev.androidcode.app.ui.waitForMainWebJs
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class MainActivitySmokeTest {

    private val composeRule = createAndroidComposeRule<MainActivity>()

    @get:Rule
    val chain: TestRule = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        RuleChain.outerRule(GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS))
            .around(composeRule)
    } else {
        composeRule
    }

    @Test
    fun launchesModernWebViewShellWithBotsAndRuntimeEnvironments() {
        val ctx = composeRule.activity

        // Verify :core Unix domain socket core.sock exists on Android 15 16KB device
        val sockFile = CoreForegroundService.socketFile(ctx)
        val deadline = System.currentTimeMillis() + 15_000L
        while (!sockFile.exists() && System.currentTimeMillis() < deadline) {
            Thread.sleep(100)
        }
        assertTrue("Expected :core IPC socket at ${sockFile.absolutePath}", sockFile.exists())

        // Wait for live WebView connected to :core and verify Bots sidebar entry is mounted
        composeRule.waitForMainWebJs(
            what = "WebView connected to :core",
            timeoutMs = 60_000L,
            expr = "typeof window.__AC_RUN_LIVE_PREVIEW__ === 'function'",
        )
        composeRule.waitForMainWebJs(
            what = "Bots sidebar entry present in DOM",
            timeoutMs = 15_000L,
            expr = "document.querySelector('[data-testid=\"androidcode-sidebar-bots\"]') !== null || (function(){var b=document.querySelector('[aria-label=\"Toggle sidebar\"],[data-testid=\"toggle-sidebar\"]'); if(b){b.click();} return document.querySelector('[data-testid=\"androidcode-sidebar-bots\"]') !== null;})()",
        )

        // Open Settings -> Runtime Environments directly from the live modern WebView shell
        composeRule.openRuntimeEnvironments()

        // Confirm legacy "Runtime / Kiri" entry is completely gone
        assertTrue(
            "Legacy 'Runtime / Kiri' must not render",
            composeRule.onAllNodesWithText("Runtime / Kiri", substring = true, ignoreCase = true)
                .fetchSemanticsNodes()
                .isEmpty(),
        )

        // Confirm Instant runtime row renders from the real :core daemon
        assertFalse(
            "Instant runtime row must be present",
            composeRule.onAllNodesWithText(ctx.getString(R.string.runtime_kind_instant))
                .fetchSemanticsNodes()
                .isEmpty(),
        )

        InstrumentationRegistry.getInstrumentation().waitForIdleSync()
    }
}
