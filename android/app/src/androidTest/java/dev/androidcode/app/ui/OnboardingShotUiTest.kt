package dev.androidcode.app.ui

import android.content.Context
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onFirst
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.androidcode.app.MainActivity
import dev.androidcode.app.R
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith

/** Clears `onboarding_dismissed` so the first-run Onboarding pill shows, and restores the previous value afterwards. */
class OnboardingFirstRunPrefsRule : ExternalResource() {
    private var hadValue = false
    private var previous = false

    private fun prefs() = InstrumentationRegistry.getInstrumentation().targetContext
        .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    override fun before() {
        val p = prefs()
        hadValue = p.contains(KEY_ONBOARDING_DISMISSED)
        previous = p.getBoolean(KEY_ONBOARDING_DISMISSED, false)
        p.edit().remove(KEY_ONBOARDING_DISMISSED).commit()
    }

    override fun after() {
        val e = prefs().edit()
        if (hadValue) e.putBoolean(KEY_ONBOARDING_DISMISSED, previous) else e.remove(KEY_ONBOARDING_DISMISSED)
        e.commit()
    }

    private companion object {
        const val PREFS_NAME = "androidcode_ui_prefs"
        const val KEY_ONBOARDING_DISMISSED = "onboarding_dismissed"
    }
}

/**
 * P3-05: first-run Onboarding in the native Compose shell (pill -> overlay) for the host-side screencap watcher
 * (`UI_SHOT` log lines). Runs unchanged for the play and sideload flavors.
 */
@RunWith(AndroidJUnit4::class)
class OnboardingShotUiTest {
    private val compose = createAndroidComposeRule<MainActivity>()

    @get:Rule
    val chain: TestRule = RuleChain.outerRule(OnboardingFirstRunPrefsRule()).around(uiRuleChain(compose))

    @Test
    fun onboardingPillOpensOnboardingOverlay() {
        val ctx = compose.activity
        val title = ctx.getString(R.string.onboarding_title)
        val subtitle = ctx.getString(R.string.onboarding_subtitle)

        compose.waitUntil(timeoutMillis = 30_000) { compose.onAllNodesWithText(title).fetchSemanticsNodes().isNotEmpty() }
        requestHostScreenshot("p3-05-onboarding-pill")

        // The pill title is static text; the real entry point is the "Setup Guide" button inside the pill.
        val openButton = ctx.getString(R.string.drawer_onboarding)
        compose.waitUntil(timeoutMillis = 10_000) { compose.onAllNodesWithText(openButton).fetchSemanticsNodes().isNotEmpty() }
        compose.onAllNodesWithText(openButton).onFirst().performClick()
        compose.waitUntil(timeoutMillis = 15_000) { compose.onAllNodesWithText(subtitle).fetchSemanticsNodes().isNotEmpty() }
        requestHostScreenshot("p3-05-onboarding-overlay")
    }
}
