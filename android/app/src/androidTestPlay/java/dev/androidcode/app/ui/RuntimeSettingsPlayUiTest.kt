package dev.androidcode.app.ui

import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithTag
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.androidcode.app.MainActivity
import dev.androidcode.app.R
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TestRule
import org.junit.runner.RunWith

/** P2-09 (C7, I-1): the PLAY build must hide PRoot / LocalPack / Termux completely, and keep AVF Unavailable + no Cloud. */
@RunWith(AndroidJUnit4::class)
class RuntimeSettingsPlayUiTest {
    private val composeRule = createAndroidComposeRule<MainActivity>()

    @get:Rule
    val chain: TestRule = uiRuleChain(composeRule)

    @Test
    fun playHidesProotLocalPackTermuxAndCloud() {
        val ctx = composeRule.activity
        composeRule.openRuntimeEnvironments()
        composeRule.waitUntil(timeoutMillis = 20_000) {
            composeRule.onAllNodesWithTag("runtime_row_avf_linux").fetchSemanticsNodes().isNotEmpty()
        }

        listOf("instant", "avf_linux", "remote_ssh").forEach { kind ->
            assertEquals("row $kind must be listed in play", 1, composeRule.onAllNodesWithTag("runtime_row_$kind").fetchSemanticsNodes().size)
        }
        listOf("local_pack", "external_termux", "proot_linux", "local_kiri", "cloud_sandbox").forEach { kind ->
            assertEquals("row $kind must be absent in play", 0, composeRule.onAllNodesWithTag("runtime_row_$kind").fetchSemanticsNodes().size)
        }
        listOf("PRoot", "Termux", "Local pack", "LocalPack", "Cloud sandbox").forEach { word ->
            assertEquals("text '$word' must not render in play", 0, composeRule.onAllNodesWithText(word, substring = true, ignoreCase = true).fetchSemanticsNodes().size)
        }

        val avf = composeRule.onNodeWithTag("runtime_row_avf_linux").mergedText()
        assertTrue("AVF must be Unavailable, got: $avf", avf.contains(ctx.getString(R.string.runtime_state_unavailable)))
        assertFalse("AVF must not be Ready, got: $avf", avf.contains(ctx.getString(R.string.runtime_state_ready)))
        assertTrue("AVF reason must carry the deferral text, got: $avf", avf.contains("hoãn v1") && avf.contains("Tầng 3 SSH thay thế"))

        requestHostScreenshot("p2-09-play-runtime-environments")
    }
}
