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
