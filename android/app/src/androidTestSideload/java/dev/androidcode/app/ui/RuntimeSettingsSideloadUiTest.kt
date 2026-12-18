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

/**
 * P2-09 (C7): the real Settings -> Runtime Environments screen of the SIDELOAD build on a real emulator, fed by the
 * real `:core` daemon. PRoot must be Unavailable/Needs setup (never Ready), AVF Unavailable with the deferral reason
 * (C1) and the Cloud row hidden (C6).
 */
@RunWith(AndroidJUnit4::class)
class RuntimeSettingsSideloadUiTest {
    private val composeRule = createAndroidComposeRule<MainActivity>()

    @get:Rule
    val chain: TestRule = uiRuleChain(composeRule)

    private fun rowText(kind: String): String = composeRule.onNodeWithTag("runtime_row_$kind").mergedText()

    @Test
    fun sideloadShowsRealStatusForProotAndAvfAndHidesCloud() {
        val ctx = composeRule.activity
        composeRule.openRuntimeEnvironments()
        composeRule.waitUntil(timeoutMillis = 20_000) {
            composeRule.onAllNodesWithTag("runtime_row_proot_linux").fetchSemanticsNodes().isNotEmpty()
        }

        val ready = ctx.getString(R.string.runtime_state_ready)
        val unavailable = ctx.getString(R.string.runtime_state_unavailable)
        val needsSetup = ctx.getString(R.string.runtime_state_needs_setup)

        // Sideload lists T1/T2A rows.
        listOf("instant", "local_pack", "external_termux", "proot_linux", "avf_linux", "remote_ssh").forEach { kind ->
            assertEquals("row $kind must be listed in sideload", 1, composeRule.onAllNodesWithTag("runtime_row_$kind").fetchSemanticsNodes().size)
        }

        // PRoot: honest status, never a fake Ready.
        val proot = rowText("proot_linux")
        assertTrue("PRoot must be Unavailable or Needs setup, got: $proot", proot.contains(unavailable) || proot.contains(needsSetup))
        assertFalse("PRoot must never be Ready, got: $proot", proot.contains(ready))

        // AVF (C1): Unavailable with the deferral reason.
        val avf = rowText("avf_linux")
        assertTrue("AVF must be Unavailable, got: $avf", avf.contains(unavailable))
        assertFalse("AVF must not be Ready, got: $avf", avf.contains(ready))
        assertFalse("AVF must not be Needs setup, got: $avf", avf.contains(needsSetup))
        assertTrue("AVF reason must carry the deferral text, got: $avf", avf.contains("hoãn v1") && avf.contains("Tầng 3 SSH thay thế"))

        // Cloud (C6): hidden entirely.
        assertEquals(0, composeRule.onAllNodesWithTag("runtime_row_cloud_sandbox").fetchSemanticsNodes().size)
        assertEquals(0, composeRule.onAllNodesWithText(ctx.getString(R.string.runtime_kind_cloud_sandbox), ignoreCase = true).fetchSemanticsNodes().size)

        requestHostScreenshot("p2-09-sideload-runtime-environments")
    }
}
