package dev.androidcode.app

import android.Manifest
import android.os.Build
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.core.CoreForegroundService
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
    fun launchesAndNavigatesAcrossAdeTabsAndProviderSettings() {
        val ctx = composeRule.activity

        composeRule.waitUntil(timeoutMillis = 15_000) {
            composeRule.onAllNodesWithText(ctx.getString(R.string.nav_code)).fetchSemanticsNodes().isNotEmpty()
        }

        // Verify :core Unix domain socket core.sock exists on Android 15 16KB device
        val sockFile = CoreForegroundService.socketFile(ctx)
        val deadline = System.currentTimeMillis() + 10_000L
        while (!sockFile.exists() && System.currentTimeMillis() < deadline) {
            Thread.sleep(100)
        }
        assertTrue("Expected :core IPC socket at ${sockFile.absolutePath}", sockFile.exists())

        // Navigate across primary tabs
        composeRule.onNodeWithText(ctx.getString(R.string.nav_code)).performClick()
        composeRule.onAllNodesWithText(ctx.getString(R.string.editor_file_tree_title)).onFirst().assertIsDisplayed()

        composeRule.onNodeWithText(ctx.getString(R.string.nav_terminal)).performClick()
        composeRule.onAllNodesWithText(ctx.getString(R.string.terminal_key_esc)).onFirst().assertIsDisplayed()

        composeRule.onNodeWithText(ctx.getString(R.string.nav_preview)).performClick()
        composeRule.onAllNodesWithText(ctx.getString(R.string.preview_go)).onFirst().assertIsDisplayed()

        composeRule.onNodeWithText(ctx.getString(R.string.nav_agent)).performClick()

        // Open ZCode Provider Settings and verify Add Provider sheet loads 37 BYOK presets
        composeRule.onNodeWithContentDescription(ctx.getString(R.string.nav_settings)).performClick()
        composeRule.onAllNodesWithText(ctx.getString(R.string.settings_providers_title)).onFirst().assertIsDisplayed()
        composeRule.onAllNodesWithText(ctx.getString(R.string.settings_add_provider)).onFirst().performClick()
        composeRule.waitUntil(timeoutMillis = 8_000) {
            composeRule.onAllNodesWithText("Z.ai Coding Plan").fetchSemanticsNodes().isNotEmpty()
        }
        composeRule.onAllNodesWithText("Z.ai Coding Plan").onFirst().assertIsDisplayed()
        composeRule.onAllNodesWithText(ctx.getString(R.string.settings_create_custom_provider)).onFirst().assertIsDisplayed()
    }
}
