package dev.androidcode.app.connectors

import android.content.Context
import org.json.JSONObject

/**
 * Play Store compliant stub: Accessibility UI automation is strictly omitted from the `play`
 * flavor to comply with Google Play's AccessibilityService API policy.
 */
object AccessibilityConnectorBridge {
    fun isEnabled(context: Context): Boolean = false

    fun invoke(context: Context, toolName: String, args: JSONObject): String {
        throw IllegalStateException(
            "Accessibility UI automation ($toolName) is available only in the Sideload build.",
        )
    }
}
