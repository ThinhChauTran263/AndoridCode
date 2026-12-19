package dev.androidcode.app.ui

import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.androidcode.app.R
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.designsystem.AndroidCodeTheme
import dev.androidcode.app.presentation.web.AndroidCodeErrorStateView
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.io.FileOutputStream

@RunWith(AndroidJUnit4::class)
class ErrorStateScreenUiTest {

    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun framelessErrorStateShowsAndroidCodeBrandingAndRetryWorks() {
        val ctx = InstrumentationRegistry.getInstrumentation().targetContext
        val title = ctx.getString(R.string.web_shell_unavailable_title)
        val body = ctx.getString(R.string.web_shell_waiting_bridge_body)
        val retryLabel = ctx.getString(R.string.preview_retry_connection)
        var retries = 0

        composeRule.setContent {
            AndroidCodeTheme(themeMode = AppThemeMode.LIGHT) {
                AndroidCodeErrorStateView(
                    title = title,
                    message = body,
                    isConnectionLost = true,
                    onRetry = { retries += 1 },
                )
            }
        }

        composeRule.onNodeWithText(title).assertIsDisplayed()
        composeRule.onNodeWithText(body).assertIsDisplayed()
        assertEquals(0, composeRule.onAllNodesWithText("ZCode", substring = true, ignoreCase = true).fetchSemanticsNodes().size)

        val bitmap = composeRule.onRoot().captureToImage().asAndroidBitmap()
        val outFile = File(ctx.cacheDir, "error_state_after_redesign.png")
        FileOutputStream(outFile).use { fos ->
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, fos)
        }

        composeRule.onNodeWithText(retryLabel).performClick()
        assertEquals(1, retries)
    }
}
