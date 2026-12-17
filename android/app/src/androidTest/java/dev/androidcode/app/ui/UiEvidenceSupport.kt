package dev.androidcode.app.ui

import android.Manifest
import android.content.Context
import android.os.Build
import android.util.Log
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.MainActivity
import dev.androidcode.app.R
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.rules.TestRule

/** Forces the native Compose shell (so Settings screens are reachable via semantics) and restores the user's value. */
class NativeShellPrefsRule : ExternalResource() {
    private var hadValue = false
    private var previous: String? = null

    private fun prefs() = InstrumentationRegistry.getInstrumentation().targetContext
        .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    override fun before() {
        val p = prefs()
        hadValue = p.contains(KEY_UI_SHELL_MODE)
        previous = p.getString(KEY_UI_SHELL_MODE, null)
        p.edit().putString(KEY_UI_SHELL_MODE, "native_compose").commit()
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

fun uiRuleChain(compose: TestRule): TestRule {
    val chain = RuleChain.outerRule(NativeShellPrefsRule())
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        RuleChain.outerRule(GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS))
            .around(NativeShellPrefsRule())
            .around(compose)
    } else {
        chain.around(compose)
    }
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

fun AndroidComposeTestRule<*, MainActivity>.openRuntimeEnvironments() {
    val ctx = activity
    waitUntil(timeoutMillis = 20_000) {
        onAllNodesWithContentDescription(ctx.getString(R.string.nav_drawer_open)).fetchSemanticsNodes().isNotEmpty()
    }
    onAllNodesWithContentDescription(ctx.getString(R.string.nav_drawer_open)).onFirst().performClick()
    val tile = ctx.getString(R.string.settings_runtime_environments)
    waitUntil(timeoutMillis = 10_000) { onAllNodesWithText(tile).fetchSemanticsNodes().isNotEmpty() }
    onAllNodesWithText(tile).onFirst().performScrollTo().performClick()
    waitUntil(timeoutMillis = 20_000) {
        onAllNodesWithText(ctx.getString(R.string.runtime_kind_instant)).fetchSemanticsNodes().isNotEmpty()
    }
}
