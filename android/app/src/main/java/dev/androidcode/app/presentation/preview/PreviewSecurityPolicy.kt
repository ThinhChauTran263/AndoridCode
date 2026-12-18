package dev.androidcode.app.presentation.preview

import android.webkit.WebSettings
import java.net.URI
import java.util.Locale

enum class PreviewNavigationDecision {
    ALLOW,
    PROMPT_EXTERNAL_BROWSER,
    DENY_UNSAFE,
}

/**
 * Security boundary policy for Tier 0 `PreviewHost` WebView tabs (Design Doc §1.8 — P1-11).
 *
 * - Enforces disabled file/content/universal access and no JS bridge injection.
 * - When a tab is locked to a `PreviewHost` origin (`http://127.0.0.1:<preview-port>`),
 *   same-origin routes stay in-WebView, external `https://` links require explicit user
 *   confirmation to open in the system browser, and cross-port loopback / `file://` /
 *   `javascript:` navigations are hard-denied.
 */
object PreviewSecurityPolicy {

    fun extractOrigin(url: String): String? {
        val uri = runCatching { URI(url.trim()) }.getOrNull() ?: return null
        val scheme = uri.scheme?.lowercase(Locale.US) ?: return null
        val host = uri.host?.lowercase(Locale.US) ?: return null
        val defaultPort = when (scheme) {
            "http" -> 80
            "https" -> 443
            else -> -1
        }
        val effectivePort = if (uri.port > 0) uri.port else defaultPort
        return if (effectivePort > 0) "$scheme://$host:$effectivePort" else "$scheme://$host"
    }

    fun isLoopbackPreviewOrigin(url: String): Boolean {
        val uri = runCatching { URI(url.trim()) }.getOrNull() ?: return false
        val scheme = uri.scheme?.lowercase(Locale.US)
        val host = uri.host?.lowercase(Locale.US)
        return scheme == "http" && (host == "127.0.0.1" || host == "localhost") && uri.port > 0
    }

    fun evaluateNavigation(
        lockedPreviewOrigin: String?,
        targetUrl: String,
    ): PreviewNavigationDecision {
        val trimmed = targetUrl.trim()
        if (trimmed.isEmpty()) return PreviewNavigationDecision.DENY_UNSAFE

        val targetUri = runCatching { URI(trimmed) }.getOrNull()
            ?: return PreviewNavigationDecision.DENY_UNSAFE
        val scheme = targetUri.scheme?.lowercase(Locale.US)
            ?: return PreviewNavigationDecision.DENY_UNSAFE
        if (scheme != "http" && scheme != "https") {
            return PreviewNavigationDecision.DENY_UNSAFE
        }

        if (lockedPreviewOrigin.isNullOrBlank()) {
            return PreviewNavigationDecision.ALLOW
        }

        val lockedNorm = extractOrigin(lockedPreviewOrigin) ?: return PreviewNavigationDecision.DENY_UNSAFE
        val targetNorm = extractOrigin(trimmed) ?: return PreviewNavigationDecision.DENY_UNSAFE
        if (lockedNorm == targetNorm) {
            return PreviewNavigationDecision.ALLOW
        }

        // Never let a Tier 0 preview page navigate to a different loopback port (e.g. ws_bridge/daemon).
        val host = targetUri.host?.lowercase(Locale.US).orEmpty()
        if (host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]") {
            return PreviewNavigationDecision.DENY_UNSAFE
        }

        return if (scheme == "https") {
            PreviewNavigationDecision.PROMPT_EXTERNAL_BROWSER
        } else {
            PreviewNavigationDecision.DENY_UNSAFE
        }
    }

    fun applyPreviewWebViewHardening(settings: WebSettings) {
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        @Suppress("DEPRECATION")
        settings.allowFileAccessFromFileURLs = false
        @Suppress("DEPRECATION")
        settings.allowUniversalAccessFromFileURLs = false
        settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
    }
}
