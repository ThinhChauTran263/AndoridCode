package dev.androidcode.app

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class MainActivitySmokeTest {

    @get:Rule
    val composeRule = createAndroidComposeRule<MainActivity>()

    @Test
    fun launchesAndNavigatesAcrossAdeTabsAndProviderSettings() {
        val ctx = composeRule.activity

        // Navigate across primary tabs
        composeRule.onNodeWithText(ctx.getString(R.string.nav_code)).performClick()
        composeRule.onNodeWithText(ctx.getString(R.string.editor_file_tree_title)).assertIsDisplayed()

        composeRule.onNodeWithText(ctx.getString(R.string.nav_terminal)).performClick()
        composeRule.onNodeWithText(ctx.getString(R.string.terminal_key_esc)).assertIsDisplayed()

        composeRule.onNodeWithText(ctx.getString(R.string.nav_preview)).performClick()
        composeRule.onNodeWithText(ctx.getString(R.string.preview_go)).assertIsDisplayed()

        composeRule.onNodeWithText(ctx.getString(R.string.nav_agent)).performClick()

        // Open Provider Settings and verify Add Provider button is visible
        composeRule.onNodeWithContentDescription(ctx.getString(R.string.nav_settings)).performClick()
        composeRule.onNodeWithText(ctx.getString(R.string.settings_providers_title)).assertIsDisplayed()
        composeRule.onNodeWithText(ctx.getString(R.string.settings_add_provider)).assertIsDisplayed()
    }
}
