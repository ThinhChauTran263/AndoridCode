package dev.androidcode.app.connectors

import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import androidx.browser.customtabs.CustomTabColorSchemeParams
import androidx.browser.customtabs.CustomTabsIntent

/**
 * Launches Android Chrome Custom Tabs for 1-tap OAuth 2.1 + PKCE sign-in across
 * Notion, Firecrawl, Google Workspace MCP, Microsoft 365, GitHub, Atlassian, Figma, etc.
 */
object OAuthCustomTabLauncher {
    fun launch(context: Context, authUrl: String): Boolean {
        val trimmed = authUrl.trim()
        if (!trimmed.startsWith("https://") && !trimmed.startsWith("http://127.0.0.1")) {
            return false
        }
        val uri = runCatching { Uri.parse(trimmed) }.getOrNull() ?: return false

        val darkScheme = CustomTabColorSchemeParams.Builder()
            .setToolbarColor(Color.parseColor("#141416"))
            .setNavigationBarColor(Color.parseColor("#141416"))
            .build()

        val customTabsIntent = CustomTabsIntent.Builder()
            .setDefaultColorSchemeParams(darkScheme)
            .setShowTitle(true)
            .setShareState(CustomTabsIntent.SHARE_STATE_OFF)
            .build()

        if (context !is android.app.Activity) {
            customTabsIntent.intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }

        return runCatching {
            customTabsIntent.launchUrl(context, uri)
            true
        }.getOrElse {
            // Fallback to default system browser if no Custom Tabs provider is installed
            runCatching {
                val fallback = Intent(Intent.ACTION_VIEW, uri).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                context.startActivity(fallback)
                true
            }.getOrDefault(false)
        }
    }
}
