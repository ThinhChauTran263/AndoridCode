package dev.androidcode.app.presentation.preview

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.view.ViewGroup
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Toast
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.BugReport
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ChevronLeft
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.CreditCard
import androidx.compose.material.icons.rounded.DeleteSweep
import androidx.compose.material.icons.rounded.Devices
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PhotoCamera
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.domain.model.PreviewConsoleEntry
import androidx.compose.runtime.rememberCoroutineScope
import dev.androidcode.app.core.KeystoreSecretStore
import dev.androidcode.app.core.VaultBiometricGate
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.coroutines.resume
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.app.presentation.AdeViewModel
import dev.androidcode.app.presentation.VaultBrowserAutofillState
import dev.androidcode.app.presentation.web.WebViewCrashLoopGuard
import dev.androidcode.app.presentation.web.installWebViewRenderProcessWatchdog
import dev.androidcode.app.presentation.web.safeDestroyWebView
import java.io.ByteArrayOutputStream
import java.net.URLDecoder
import java.util.UUID

private const val DESKTOP_CHROME_USER_AGENT =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"

private const val INJECT_CLEAN_TAP_HIGHLIGHT_JS =
    "(function(){try{" +
        "if(document.getElementById('__ac_tap_clean'))return;" +
        "var s=document.createElement('style');" +
        "s.id='__ac_tap_clean';" +
        "s.textContent='*,*::before,*::after{-webkit-tap-highlight-color:transparent!important;tap-highlight-color:transparent!important;}';" +
        "(document.head||document.documentElement).appendChild(s);" +
        "}catch(e){}})();"

// FX7 (RT-21 / RT-22 / RT-22h): Opt-in masked vision capture and in-page `getComputedStyle`
// veil verification are completely removed. While a Vault post-fill embargo is active,
// vision screenshot capture is ALWAYS unconditionally blocked (0 frames produced).

/**
 * Monochrome obsidian/light palette aligned 1:1 with `TerminalScreen` and AndroidCode's ZCode Web UI.
 */
private data class PreviewPalette(
    val surface: Color,
    val chrome: Color,
    val elevated: Color,
    val border: Color,
    val controlBorder: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textMuted: Color,
    val primaryButtonBg: Color,
    val primaryButtonFg: Color,
    val danger: Color,
    val dangerBg: Color,
    val warn: Color,
    val warnBg: Color,
    val liveDot: Color,
)

private val DarkPreviewPalette = PreviewPalette(
    surface = Color(0xFF161616),
    chrome = Color(0xFF1C1C1E),
    elevated = Color(0xFF262629),
    border = Color(0xFF2C2C30),
    controlBorder = Color(0xFF3A3A40),
    textPrimary = Color(0xFFF2F2F2),
    textSecondary = Color(0xFFC4C4CA),
    textMuted = Color(0xFF8E8E93),
    primaryButtonBg = Color(0xFFF2F2F2),
    primaryButtonFg = Color(0xFF161616),
    danger = Color(0xFFF87171),
    dangerBg = Color(0xFF2B1618),
    warn = Color(0xFFFBBF24),
    warnBg = Color(0xFF2A2112),
    liveDot = Color(0xFF22C55E),
)

private val LightPreviewPalette = PreviewPalette(
    surface = Color(0xFFF8F8F8),
    chrome = Color(0xFFFFFFFF),
    elevated = Color(0xFFEFEFF1),
    border = Color(0xFFE2E2E6),
    controlBorder = Color(0xFFD4D4D8),
    textPrimary = Color(0xFF161616),
    textSecondary = Color(0xFF3F3F46),
    textMuted = Color(0xFF6B7280),
    primaryButtonBg = Color(0xFF161616),
    primaryButtonFg = Color(0xFFFFFFFF),
    danger = Color(0xFFDC2626),
    dangerBg = Color(0xFFFEE2E2),
    warn = Color(0xFFD97706),
    warnBg = Color(0xFFFEF3C7),
    liveDot = Color(0xFF16A34A),
)

private data class BrowserTabState(
    val id: String = "tab-${UUID.randomUUID().toString().take(8)}",
    val url: String = "",
    val title: String = "",
    val canGoBack: Boolean = false,
    val canGoForward: Boolean = false,
    val isLoading: Boolean = false,
    val progress: Int = 0,
    val desktopMode: Boolean = false,
    val loadFailed: Boolean = false,
    val errorSummary: String? = null,
)

/**
 * Formats a URL into a clean, token-free display title for tabs and address bar.
 * Local artifact URLs (`http://127.0.0.1:<port>/local-preview/<token>/fs/.../pelican-bicycle.html`)
 * render as their decoded filename (`pelican-bicycle.html`) instead of leaking the auth token.
 */
internal fun formatPreviewDisplayTitle(rawUrl: String): String {
    val trimmed = rawUrl.trim()
    if (trimmed.isEmpty()) return "Browser"
    val fsMarker = "/fs/"
    val markerIdx = trimmed.indexOf("/local-preview/")
    if (markerIdx >= 0) {
        val fsIdx = trimmed.indexOf(fsMarker, startIndex = markerIdx)
        if (fsIdx >= 0) {
            val cleanPath = trimmed.substring(fsIdx + fsMarker.length)
                .substringBefore('?')
                .substringBefore('#')
                .trimEnd('/')
            val leaf = cleanPath.substringAfterLast('/')
            if (leaf.isNotBlank()) {
                return runCatching { URLDecoder.decode(leaf, "UTF-8") }.getOrDefault(leaf)
            }
        }
    }
    return trimmed
        .removePrefix("https://")
        .removePrefix("http://")
        .trimEnd('/')
        .ifEmpty { "Browser" }
}

private fun formatTabLabel(tab: BrowserTabState, defaultTitle: String): String {
    if (tab.url.isBlank()) return defaultTitle
    if (tab.url.contains("/local-preview/")) {
        return formatPreviewDisplayTitle(tab.url)
    }
    val explicitTitle = tab.title.trim()
    if (explicitTitle.isNotEmpty() && !explicitTitle.startsWith("http://") && !explicitTitle.startsWith("https://")) {
        return explicitTitle
    }
    return formatPreviewDisplayTitle(tab.url).substringBefore('/')
}

private fun formatAddressBarDisplay(url: String): String {
    if (url.isBlank()) return ""
    val markerIdx = url.indexOf("/local-preview/")
    if (markerIdx >= 0) {
        val fsIdx = url.indexOf("/fs/", startIndex = markerIdx)
        if (fsIdx >= 0) {
            val cleanPath = url.substring(fsIdx + 4)
                .substringBefore('?')
                .substringBefore('#')
                .trimEnd('/')
            val decoded = runCatching { URLDecoder.decode(cleanPath, "UTF-8") }.getOrDefault(cleanPath)
            val projectsIdx = decoded.indexOf("/home/projects/")
            if (projectsIdx >= 0) {
                val rel = decoded.substring(projectsIdx + "/home/projects/".length).trimStart('/')
                if (rel.isNotBlank()) return rel
            }
            val workspaceIdx = decoded.indexOf("/home/workspace/")
            if (workspaceIdx >= 0) {
                val rel = decoded.substring(workspaceIdx + "/home/workspace/".length).trimStart('/')
                if (rel.isNotBlank()) return rel
            }
        }
        return formatPreviewDisplayTitle(url)
    }
    return url
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun PreviewScreen(
    state: AdeUiState,
    onUpdateUrl: (String) -> Boolean,
    onConsoleEvent: (level: String, message: String, sourceUrl: String, lineNumber: Int) -> Unit,
    onClearConsole: () -> Unit,
    onSendErrorToAgent: (PreviewConsoleEntry) -> Unit,
    onScreenshotCaptured: (requestId: String, jpegBytes: ByteArray, width: Int, height: Int, errorMessage: String) -> Unit,
    onAttachVisionScreenshot: (ByteArray) -> Unit = {},
    onClearVaultAutofill: () -> Unit = {},
    onBack: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val focusManager = LocalFocusManager.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val coroutineScope = rememberCoroutineScope()
    val isDark = AdeTheme.colors.isDark
    val palette = if (isDark) DarkPreviewPalette else LightPreviewPalette
    val defaultBrowserTitle = stringResource(R.string.browser_title)

    val tabs = remember {
        mutableStateListOf(
            BrowserTabState(
                url = state.previewUrl.trim().takeIf { AdeViewModel.isSafeBrowserUrl(it) }.orEmpty(),
            ),
        )
    }
    var activeTabId by remember { mutableStateOf(tabs.first().id) }
    val activeTabIndex = tabs.indexOfFirst { it.id == activeTabId }.coerceAtLeast(0)
    val activeTab = tabs.getOrNull(activeTabIndex) ?: BrowserTabState()

    var addressDraft by remember(activeTab.id, activeTab.url) {
        mutableStateOf(formatAddressBarDisplay(activeTab.url))
    }
    var addressFocused by remember { mutableStateOf(false) }
    var invalidUrlError by remember { mutableStateOf(false) }
    var consoleOpen by rememberSaveable { mutableStateOf(false) }
    var moreMenuExpanded by remember { mutableStateOf(false) }
    var webViewRef by remember { mutableStateOf<WebView?>(null) }
    var defaultUserAgent by remember { mutableStateOf<String?>(null) }
    var webViewGeneration by remember { mutableIntStateOf(0) }
    val crashLoopGuard = remember { WebViewCrashLoopGuard() }
    var lastHandledOpenNonce by remember { mutableIntStateOf(-1) }
    val secretStore = remember(context) { KeystoreSecretStore(context.applicationContext) }
    var vaultStatusMessage by remember(state.pendingVaultAutofill?.nonce) { mutableStateOf<String?>(null) }
    var vaultStatusIsError by remember(state.pendingVaultAutofill?.nonce) { mutableStateOf(false) }
    var vaultFillEmbargoActive by remember { mutableStateOf(false) }
    var vaultFillEmbargoUrl by remember { mutableStateOf("") }
    var cardFillOrigin by remember { mutableStateOf("") }
    var userOnlyBankVerificationActive by remember { mutableStateOf(false) }
    var autoTriggeredVaultNonce by remember { mutableIntStateOf(-1) }
    var pendingExternalLinkUrl by remember { mutableStateOf<String?>(null) }

    fun updateTab(tabId: String, transform: (BrowserTabState) -> BrowserTabState) {
        val idx = tabs.indexOfFirst { it.id == tabId }
        if (idx >= 0) {
            tabs[idx] = transform(tabs[idx])
        }
    }

    fun openNewBlankTab() {
        val fresh = BrowserTabState()
        tabs.add(fresh)
        activeTabId = fresh.id
        invalidUrlError = false
        addressDraft = ""
        onUpdateUrl("")
    }

    fun closeTab(tabId: String) {
        val idx = tabs.indexOfFirst { it.id == tabId }
        if (idx < 0) return
        if (tabs.size == 1) {
            val replacement = BrowserTabState()
            tabs[0] = replacement
            activeTabId = replacement.id
            addressDraft = ""
            invalidUrlError = false
            onUpdateUrl("")
            return
        }
        tabs.removeAt(idx)
        if (activeTabId == tabId) {
            val next = tabs[(idx - 1).coerceAtLeast(0)]
            activeTabId = next.id
            addressDraft = formatAddressBarDisplay(next.url)
            onUpdateUrl(next.url)
        }
    }

    fun navigateActiveTab(rawInput: String) {
        val normalized = AdeViewModel.normalizeBrowserInput(rawInput)
        if (normalized == null) {
            invalidUrlError = true
            return
        }
        invalidUrlError = false
        focusManager.clearFocus(force = true)
        addressFocused = false
        if (normalized.isEmpty()) {
            updateTab(activeTab.id) {
                it.copy(
                    url = "",
                    title = "",
                    isLoading = false,
                    progress = 0,
                    loadFailed = false,
                    errorSummary = null,
                    canGoBack = false,
                    canGoForward = false,
                )
            }
            addressDraft = ""
            onUpdateUrl("")
            return
        }
        if (onUpdateUrl(normalized)) {
            updateTab(activeTab.id) {
                it.copy(
                    url = normalized,
                    loadFailed = false,
                    errorSummary = null,
                    isLoading = true,
                    progress = 12,
                )
            }
            addressDraft = formatAddressBarDisplay(normalized)
            webViewRef?.loadUrl(normalized)
        } else {
            invalidUrlError = true
        }
    }

    // Respond to external preview/browser open requests (e.g., Side Pane Browser [Open] or Open in Browser)
    LaunchedEffect(state.previewOpenNonce, state.previewUrl) {
        if (lastHandledOpenNonce == state.previewOpenNonce && lastHandledOpenNonce != -1) {
            return@LaunchedEffect
        }
        lastHandledOpenNonce = state.previewOpenNonce
        val target = state.previewUrl.trim()
        if (target.isEmpty()) {
            val existingBlank = tabs.firstOrNull { it.url.isBlank() }
            if (existingBlank != null) {
                activeTabId = existingBlank.id
            } else {
                val fresh = BrowserTabState()
                tabs.add(fresh)
                activeTabId = fresh.id
            }
            addressDraft = ""
            invalidUrlError = false
            return@LaunchedEffect
        }
        if (!AdeViewModel.isSafeBrowserUrl(target)) return@LaunchedEffect
        val existingMatch = tabs.firstOrNull { it.url == target }
        if (existingMatch != null) {
            activeTabId = existingMatch.id
            addressDraft = formatAddressBarDisplay(target)
        } else if (activeTab.url.isBlank()) {
            updateTab(activeTab.id) {
                it.copy(url = target, loadFailed = false, errorSummary = null, isLoading = true, progress = 12)
            }
            addressDraft = formatAddressBarDisplay(target)
        } else {
            val created = BrowserTabState(url = target, isLoading = true, progress = 12)
            tabs.add(created)
            activeTabId = created.id
            addressDraft = formatAddressBarDisplay(target)
        }
        invalidUrlError = false
    }

    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            val wv = webViewRef ?: return@LifecycleEventObserver
            when (event) {
                Lifecycle.Event.ON_STOP -> runCatching { wv.onPause() }
                Lifecycle.Event.ON_RESUME -> {
                    runCatching { wv.onResume() }
                    runCatching { wv.resumeTimers() }
                    runCatching { wv.postInvalidateOnAnimation() }
                }
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    LaunchedEffect(state.pendingScreenshotRequestId) {
        val reqId = state.pendingScreenshotRequestId ?: return@LaunchedEffect
        val wv = webViewRef
        if (wv == null || wv.width <= 0 || wv.height <= 0) {
            onScreenshotCaptured(reqId, ByteArray(0), 0, 0, "Browser WebView not laid out")
            return@LaunchedEffect
        }
        // FX7 (RT-21 / RT-22 / RT-22h): Vision capture is ALWAYS unconditionally blocked while
        // a Vault post-fill embargo or pending autofill is active (zero frames produced; no opt-in bypass).
        val visionCaptureBlocked = vaultFillEmbargoActive || state.pendingVaultAutofill != null
        if (visionCaptureBlocked) {
            onScreenshotCaptured(
                reqId,
                ByteArray(0),
                0,
                0,
                "visionCaptureBlocked: screenshots are always blocked during Vault post-fill embargo until navigation",
            )
            return@LaunchedEffect
        }
        val maxW = state.pendingScreenshotMaxWidth.coerceAtLeast(240)
        runCatching {
            val scale = minOf(1f, maxW.toFloat() / wv.width.toFloat())
            val outW = (wv.width * scale).toInt().coerceAtLeast(1)
            val outH = (wv.height * scale).toInt().coerceAtLeast(1)
            val bitmap = Bitmap.createBitmap(outW, outH, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            canvas.scale(scale, scale)
            wv.draw(canvas)
            val baos = ByteArrayOutputStream()
            bitmap.compress(Bitmap.CompressFormat.JPEG, 78, baos)
            bitmap.recycle()
            onScreenshotCaptured(reqId, baos.toByteArray(), outW, outH, "")
        }.onFailure { err ->
            onScreenshotCaptured(reqId, ByteArray(0), 0, 0, err.message ?: "Screenshot capture failed")
        }
    }

    val captureCurrentPreviewJpeg: (Int) -> Triple<ByteArray, Int, Int>? = { maxWidthPx ->
        val wv = webViewRef
        if (wv == null || wv.width <= 0 || wv.height <= 0 || activeTab.url.isBlank()) {
            null
        } else {
            runCatching {
                val maxW = maxWidthPx.coerceAtLeast(240)
                val scale = minOf(1f, maxW.toFloat() / wv.width.toFloat())
                val outW = (wv.width * scale).toInt().coerceAtLeast(1)
                val outH = (wv.height * scale).toInt().coerceAtLeast(1)
                val bitmap = Bitmap.createBitmap(outW, outH, Bitmap.Config.ARGB_8888)
                val canvas = Canvas(bitmap)
                canvas.scale(scale, scale)
                wv.draw(canvas)
                val baos = ByteArrayOutputStream()
                bitmap.compress(Bitmap.CompressFormat.JPEG, 78, baos)
                bitmap.recycle()
                Triple(baos.toByteArray(), outW, outH)
            }.getOrNull()
        }
    }

    val errorEntries = remember(state.previewConsoleEntries) {
        state.previewConsoleEntries.filter { it.level == "error" || it.level == "http_error" }
    }
    val hasActiveUrl = activeTab.url.isNotBlank() && AdeViewModel.isSafeBrowserUrl(activeTab.url)

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(palette.surface)
            .imePadding(),
    ) {
        // Row 1 — Desktop-parity Multi-Tab Strip (44dp monochrome bar)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(44.dp)
                .background(palette.chrome)
                .padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (onBack != null) {
                BrowserIconButton(
                    icon = Icons.AutoMirrored.Rounded.ArrowBack,
                    contentDescription = stringResource(R.string.nav_back),
                    tint = palette.textPrimary,
                    size = 34.dp,
                    iconSize = 18.dp,
                    onClick = onBack,
                )
            }

            Row(
                modifier = Modifier
                    .weight(1f)
                    .horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (tab in tabs) {
                    val isSelected = tab.id == activeTab.id
                    val tabLabel = formatTabLabel(tab, defaultBrowserTitle)
                    Row(
                        modifier = Modifier
                            .height(32.dp)
                            .widthIn(min = 96.dp, max = 186.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(if (isSelected) palette.elevated else Color.Transparent)
                            .border(
                                width = 1.dp,
                                color = if (isSelected) palette.border else Color.Transparent,
                                shape = RoundedCornerShape(8.dp),
                            )
                            .clickable(role = Role.Tab) {
                                activeTabId = tab.id
                                addressDraft = formatAddressBarDisplay(tab.url)
                                invalidUrlError = false
                            }
                            .padding(start = 8.dp, end = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Language,
                            contentDescription = null,
                            tint = if (isSelected) palette.textPrimary else palette.textMuted,
                            modifier = Modifier.size(14.dp),
                        )
                        Text(
                            text = tabLabel,
                            color = if (isSelected) palette.textPrimary else palette.textMuted,
                            fontSize = 12.5.sp,
                            fontWeight = if (isSelected) FontWeight.Medium else FontWeight.Normal,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        Box(
                            modifier = Modifier
                                .size(22.dp)
                                .clip(RoundedCornerShape(5.dp))
                                .clickable(role = Role.Button) { closeTab(tab.id) }
                                .semantics { contentDescription = "Close tab" },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Close,
                                contentDescription = stringResource(R.string.browser_close_tab),
                                tint = palette.textMuted,
                                modifier = Modifier.size(13.dp),
                            )
                        }
                    }
                }
            }

            BrowserIconButton(
                icon = Icons.Rounded.Add,
                contentDescription = stringResource(R.string.browser_new_tab),
                tint = palette.textSecondary,
                size = 34.dp,
                iconSize = 18.dp,
                onClick = { openNewBlankTab() },
            )
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(1.dp)
                .background(palette.border),
        )

        // Row 2 — Desktop-parity Browser Navigation & Address Toolbar (48dp)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .background(palette.chrome)
                .padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            BrowserIconButton(
                icon = Icons.Rounded.ChevronLeft,
                contentDescription = stringResource(R.string.browser_back),
                tint = palette.textSecondary,
                enabled = hasActiveUrl && activeTab.canGoBack,
                size = 32.dp,
                iconSize = 19.dp,
                onClick = { webViewRef?.goBack() },
            )
            BrowserIconButton(
                icon = Icons.Rounded.ChevronRight,
                contentDescription = stringResource(R.string.browser_forward),
                tint = palette.textSecondary,
                enabled = hasActiveUrl && activeTab.canGoForward,
                size = 32.dp,
                iconSize = 19.dp,
                onClick = { webViewRef?.goForward() },
            )
            BrowserIconButton(
                icon = if (activeTab.isLoading) Icons.Rounded.Close else Icons.Rounded.Refresh,
                contentDescription = stringResource(
                    if (activeTab.isLoading) R.string.browser_stop else R.string.preview_reload,
                ),
                tint = palette.textSecondary,
                enabled = hasActiveUrl,
                size = 32.dp,
                iconSize = 17.dp,
                onClick = {
                    val wv = webViewRef
                    if (activeTab.isLoading) {
                        wv?.stopLoading()
                        updateTab(activeTab.id) { it.copy(isLoading = false, progress = 0) }
                    } else if (hasActiveUrl) {
                        updateTab(activeTab.id) { it.copy(loadFailed = false, errorSummary = null, isLoading = true) }
                        val currentWvUrl = wv?.url.orEmpty()
                        if (
                            currentWvUrl.isBlank() ||
                            currentWvUrl == "about:blank" ||
                            currentWvUrl.startsWith("chrome-error://")
                        ) {
                            wv?.loadUrl(activeTab.url)
                        } else {
                            wv?.reload()
                        }
                    }
                },
            )

            // Pill Address Input matching Desktop ZCode ("Enter a URL and press Enter")
            Row(
                modifier = Modifier
                    .weight(1f)
                    .height(34.dp)
                    .clip(RoundedCornerShape(17.dp))
                    .background(palette.elevated)
                    .border(
                        width = 1.dp,
                        color = if (addressFocused) palette.controlBorder else palette.border,
                        shape = RoundedCornerShape(17.dp),
                    )
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                BasicTextField(
                    value = addressDraft,
                    onValueChange = {
                        addressDraft = it
                        invalidUrlError = false
                    },
                    singleLine = true,
                    textStyle = TextStyle(
                        color = palette.textPrimary,
                        fontSize = 13.sp,
                        fontFamily = FontFamily.SansSerif,
                        textAlign = if (addressFocused || addressDraft.isEmpty()) TextAlign.Start else TextAlign.Start,
                    ),
                    cursorBrush = SolidColor(palette.textPrimary),
                    keyboardOptions = KeyboardOptions(
                        keyboardType = KeyboardType.Uri,
                        imeAction = ImeAction.Go,
                    ),
                    keyboardActions = KeyboardActions(
                        onGo = { navigateActiveTab(addressDraft) },
                    ),
                    modifier = Modifier
                        .weight(1f)
                        .onPreviewKeyEvent { keyEvent ->
                            if (
                                keyEvent.type == KeyEventType.KeyDown &&
                                (keyEvent.key == Key.Enter || keyEvent.key == Key.NumPadEnter)
                            ) {
                                navigateActiveTab(addressDraft)
                                true
                            } else {
                                false
                            }
                        }
                        .onFocusChanged { focusState ->
                            val nowFocused = focusState.isFocused
                            if (nowFocused && !addressFocused) {
                                addressDraft = if (activeTab.url.contains("/local-preview/")) {
                                    ""
                                } else {
                                    activeTab.url
                                }
                            } else if (!nowFocused && addressFocused) {
                                addressDraft = formatAddressBarDisplay(activeTab.url)
                            }
                            addressFocused = nowFocused
                        },
                    decorationBox = { innerTextField ->
                        Box(contentAlignment = Alignment.CenterStart) {
                            if (addressDraft.isEmpty()) {
                                Text(
                                    text = stringResource(R.string.browser_address_placeholder),
                                    color = palette.textMuted,
                                    fontSize = 12.5.sp,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            innerTextField()
                        }
                    },
                )
                if (addressFocused && addressDraft.isNotEmpty()) {
                    Box(
                        modifier = Modifier
                            .size(20.dp)
                            .clip(CircleShape)
                            .clickable(role = Role.Button) { addressDraft = "" },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Close,
                            contentDescription = stringResource(R.string.action_cancel),
                            tint = palette.textMuted,
                            modifier = Modifier.size(13.dp),
                        )
                    }
                }
            }

            // Mobile / Desktop Viewport Toggle (Desktop Ảnh 1 responsive icon)
            BrowserIconButton(
                icon = Icons.Rounded.Devices,
                contentDescription = stringResource(
                    if (activeTab.desktopMode) R.string.browser_mobile_mode else R.string.browser_desktop_mode,
                ),
                tint = if (activeTab.desktopMode) palette.textPrimary else palette.textSecondary,
                active = activeTab.desktopMode,
                palette = palette,
                size = 32.dp,
                iconSize = 17.dp,
                onClick = {
                    val nextDesktop = !activeTab.desktopMode
                    updateTab(activeTab.id) { it.copy(desktopMode = nextDesktop) }
                    webViewRef?.let { wv ->
                        wv.settings.userAgentString = if (nextDesktop) {
                            DESKTOP_CHROME_USER_AGENT
                        } else {
                            defaultUserAgent ?: WebSettings.getDefaultUserAgent(context)
                        }
                        wv.settings.useWideViewPort = true
                        wv.settings.loadWithOverviewMode = true
                        if (hasActiveUrl) {
                            wv.reload()
                        }
                    }
                },
            )

            // Capture viewport screenshot to Agent
            BrowserIconButton(
                icon = Icons.Rounded.PhotoCamera,
                contentDescription = stringResource(R.string.preview_capture_vision),
                tint = palette.textSecondary,
                enabled = hasActiveUrl,
                size = 32.dp,
                iconSize = 17.dp,
                onClick = {
                    // FX7: Unconditionally block vision screenshots during Vault post-fill embargo.
                    val visionCaptureBlocked = vaultFillEmbargoActive || state.pendingVaultAutofill != null
                    if (visionCaptureBlocked) {
                        Toast.makeText(
                            context,
                            "Screenshot blocked during Vault post-fill embargo until navigation.",
                            Toast.LENGTH_SHORT,
                        ).show()
                        return@BrowserIconButton
                    }
                    coroutineScope.launch {
                        val shot = captureCurrentPreviewJpeg(720)
                        if (shot != null && shot.first.isNotEmpty()) {
                            onAttachVisionScreenshot(shot.first)
                            Toast.makeText(
                                context,
                                context.getString(R.string.preview_vision_attached),
                                Toast.LENGTH_SHORT,
                            ).show()
                        }
                    }
                },
            )

            // Overflow menu (...) matching Desktop Ảnh 1
            Box {
                BrowserIconButton(
                    icon = Icons.Rounded.MoreHoriz,
                    contentDescription = stringResource(R.string.browser_more_options),
                    tint = palette.textSecondary,
                    active = consoleOpen || errorEntries.isNotEmpty(),
                    palette = palette,
                    size = 32.dp,
                    iconSize = 18.dp,
                    onClick = { moreMenuExpanded = true },
                )
                DropdownMenu(
                    expanded = moreMenuExpanded,
                    onDismissRequest = { moreMenuExpanded = false },
                    modifier = Modifier
                        .background(palette.chrome)
                        .border(1.dp, palette.border, RoundedCornerShape(10.dp)),
                ) {
                    DropdownMenuItem(
                        text = {
                            Text(
                                text = stringResource(R.string.preview_open_chrome),
                                color = if (hasActiveUrl) palette.textPrimary else palette.textMuted,
                                fontSize = 13.sp,
                            )
                        },
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.OpenInNew,
                                contentDescription = null,
                                tint = palette.textSecondary,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                        enabled = hasActiveUrl,
                        onClick = {
                            moreMenuExpanded = false
                            if (hasActiveUrl) {
                                runCatching {
                                    val browse = Intent(Intent.ACTION_VIEW, Uri.parse(activeTab.url)).apply {
                                        addCategory(Intent.CATEGORY_BROWSABLE)
                                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                    }
                                    context.startActivity(browse)
                                }
                            }
                        },
                    )
                    DropdownMenuItem(
                        text = {
                            Text(
                                text = stringResource(R.string.browser_copy_url),
                                color = if (hasActiveUrl) palette.textPrimary else palette.textMuted,
                                fontSize = 13.sp,
                            )
                        },
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.ContentCopy,
                                contentDescription = null,
                                tint = palette.textSecondary,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                        enabled = hasActiveUrl,
                        onClick = {
                            moreMenuExpanded = false
                            if (hasActiveUrl) {
                                val textToCopy = if (activeTab.url.contains("/local-preview/")) {
                                    formatPreviewDisplayTitle(activeTab.url)
                                } else {
                                    activeTab.url
                                }
                                runCatching {
                                    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                                    cm?.setPrimaryClip(ClipData.newPlainText("URL", textToCopy))
                                    Toast.makeText(
                                        context,
                                        context.getString(R.string.browser_url_copied),
                                        Toast.LENGTH_SHORT,
                                    ).show()
                                }
                            }
                        },
                    )
                    DropdownMenuItem(
                        text = {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Text(
                                    text = stringResource(
                                        R.string.preview_console_toggle,
                                        state.previewConsoleEntries.size,
                                    ),
                                    color = palette.textPrimary,
                                    fontSize = 13.sp,
                                )
                                if (errorEntries.isNotEmpty()) {
                                    Text(
                                        text = "${errorEntries.size}",
                                        color = palette.danger,
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(4.dp))
                                            .background(palette.dangerBg)
                                            .padding(horizontal = 5.dp, vertical = 1.dp),
                                    )
                                }
                            }
                        },
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.Terminal,
                                contentDescription = null,
                                tint = palette.textSecondary,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                        onClick = {
                            moreMenuExpanded = false
                            consoleOpen = !consoleOpen
                        },
                    )
                    DropdownMenuItem(
                        text = {
                            Text(
                                text = stringResource(R.string.browser_clear_data),
                                color = palette.textPrimary,
                                fontSize = 13.sp,
                            )
                        },
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.DeleteSweep,
                                contentDescription = null,
                                tint = palette.textSecondary,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                        onClick = {
                            moreMenuExpanded = false
                            runCatching {
                                webViewRef?.clearCache(true)
                                webViewRef?.clearHistory()
                                CookieManager.getInstance().removeAllCookies(null)
                                Toast.makeText(
                                    context,
                                    context.getString(R.string.browser_data_cleared),
                                    Toast.LENGTH_SHORT,
                                ).show()
                            }
                        },
                    )
                    if (state.devServerPorts.isNotEmpty()) {
                        HorizontalDivider(color = palette.border)
                        for (endpoint in state.devServerPorts) {
                            DropdownMenuItem(
                                text = {
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    ) {
                                        Box(
                                            modifier = Modifier
                                                .size(7.dp)
                                                .clip(CircleShape)
                                                .background(
                                                    if (endpoint.verifiedListening) palette.liveDot else palette.warn,
                                                ),
                                        )
                                        Text(
                                            text = "${endpoint.label.ifBlank { "localhost" }}:${endpoint.port}",
                                            color = palette.textPrimary,
                                            fontSize = 13.sp,
                                            fontFamily = FontFamily.Monospace,
                                        )
                                    }
                                },
                                onClick = {
                                    moreMenuExpanded = false
                                    navigateActiveTab(endpoint.url)
                                },
                            )
                        }
                    }
                }
            }
        }

        // Smooth 2dp page load progress bar
        if (activeTab.isLoading && activeTab.progress in 1..99) {
            val fraction = (activeTab.progress / 100f).coerceIn(0.05f, 1f)
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(2.dp)
                    .background(palette.border),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth(fraction)
                        .fillMaxHeight()
                        .background(palette.textPrimary),
                )
            }
        } else {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(palette.border),
            )
        }

        // URL validation error banner
        AnimatedVisibility(
            visible = invalidUrlError,
            enter = expandVertically(tween(180)) + fadeIn(tween(150)),
            exit = shrinkVertically(tween(150)) + fadeOut(tween(120)),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.dangerBg)
                    .padding(horizontal = 14.dp, vertical = 7.dp),
            ) {
                Text(
                    text = stringResource(R.string.browser_invalid_url_error),
                    color = palette.danger,
                    fontSize = 12.sp,
                    maxLines = 2,
                )
            }
        }

        // FX-G6 (RT-29h): Cross-origin 3DS bank verification banner (bot input/reads disabled; user touches ungated)
        AnimatedVisibility(
            visible = userOnlyBankVerificationActive,
            enter = expandVertically(tween(200)) + fadeIn(tween(180)),
            exit = shrinkVertically(tween(160)) + fadeOut(tween(140)),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(Color(0xFF1E3A8A))
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "Complete your bank verification — Bot access is paused on this page.",
                    color = Color.White,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.weight(1f).padding(end = 8.dp),
                )
                Text(
                    text = "Done",
                    color = Color(0xFFBFDBFE),
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier
                        .clickable {
                            userOnlyBankVerificationActive = false
                            cardFillOrigin = ""
                        }
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                )
            }
        }

        // Mediated Hardware-Encrypted Vault Auto-Fill Bar (raw secrets decrypted ONLY in native memory)
        val pendingVault = state.pendingVaultAutofill
        val invokeVaultFill: (VaultBrowserAutofillState) -> Unit = { targetVault ->
            val wv = webViewRef
            if (wv == null) {
                vaultStatusMessage = "Wait for the page to load before filling."
                vaultStatusIsError = true
            } else {
                val liveUrl = wv.url ?: activeTab.url
                val liveLow = liveUrl.trim().lowercase()
                val liveHost = extractBrowserHost(liveUrl)
                val liveOrigin = extractBrowserOrigin(liveUrl)
                if (liveLow.isBlank() ||
                    liveLow.startsWith("about:") ||
                    liveLow.startsWith("data:") ||
                    liveLow.startsWith("javascript:") ||
                    liveLow.startsWith("blob:")
                ) {
                    vaultStatusMessage = "Blocked: opaque_origin ($liveUrl) cannot receive Vault autofill."
                    vaultStatusIsError = true
                } else if (targetVault.allowedDomains.isNotEmpty() &&
                    !vaultHostMatchesAllowed(liveHost, targetVault.allowedDomains)
                ) {
                    vaultStatusMessage = "Blocked: current domain ($liveHost) does not match this Vault entry."
                    vaultStatusIsError = true
                } else {
                    val executeFill: (String?) -> Unit = { authNote ->
                        val script = buildMediatedVaultAutofillJs(targetVault, secretStore)
                        if (script == null) {
                            vaultStatusMessage = "Could not decrypt Vault entry from Android Keystore. Re-save it in Settings → Vault."
                            vaultStatusIsError = true
                        } else {
                            wv.evaluateJavascript(script) { rawResult ->
                                val unquoted = rawResult?.trim()?.trim('"')?.replace("\\\"", "\"") ?: ""
                                val parsedObj = runCatching { org.json.JSONObject(unquoted) }.getOrNull()
                                val errCode = parsedObj?.optString("error", "").orEmpty()
                                val count = parsedObj?.optInt("filled", 0) ?: unquoted.toIntOrNull() ?: 0
                                if (errCode.isNotBlank()) {
                                    vaultStatusMessage = "Blocked ($errCode): refused unsafe frame or opaque origin."
                                    vaultStatusIsError = true
                                } else if (count > 0) {
                                    vaultFillEmbargoActive = true
                                    vaultFillEmbargoUrl = liveUrl
                                    if (targetVault.kind == "card") {
                                        cardFillOrigin = liveOrigin
                                        dev.androidcode.app.connectors.AgentNotificationListener.freezeReadsForDuration()
                                    }
                                    val suffix = if (!authNote.isNullOrBlank()) " ($authNote)" else ""
                                    vaultStatusMessage = "Filled $count visible field${if (count == 1) "" else "s"} locally$suffix. Secret values were never shown to your Bot."
                                    vaultStatusIsError = false
                                } else {
                                    vaultStatusMessage = "Could not find matching visible form fields yet. Tap the sign-in/checkout form and retry."
                                    vaultStatusIsError = true
                                }
                            }
                        }
                    }

                    if (targetVault.biometricRequired || targetVault.kind == "card") {
                        val displayOrigin = targetVault.targetOrigin.ifBlank { liveOrigin.ifBlank { liveHost } }
                        val promptTitle = targetVault.biometricPromptTitle.ifBlank {
                            "Allow $displayOrigin to receive ${targetVault.label}"
                        }
                        VaultBiometricGate.authenticate(
                            context = context,
                            title = promptTitle,
                            subtitle = "Zero-Trust Vault fills fields locally only; you control any checkout button.",
                            onAuthenticated = { method, deviceSecure ->
                                val note = if (deviceSecure) "verified via $method" else "verified"
                                executeFill(note)
                            },
                            onDenied = { reason ->
                                vaultStatusMessage = "Verification cancelled: $reason"
                                vaultStatusIsError = true
                            },
                        )
                    } else {
                        executeFill(null)
                    }
                }
            }
        }

        // FX-G5 (RT-29b/c/f): On an already-approved card origin, trigger the single biometric
        // sheet automatically once the page finishes loading (no extra Approve & Fill sheet).
        LaunchedEffect(pendingVault?.nonce, activeTab.isLoading, activeTab.url) {
            val pv = pendingVault ?: return@LaunchedEffect
            if (activeTab.isLoading || webViewRef == null) return@LaunchedEffect
            if (pv.kind != "card" || !pv.originApproved || !pv.autoTriggerBiometric || pv.requiresOriginApproval) {
                return@LaunchedEffect
            }
            if (autoTriggeredVaultNonce == pv.nonce) return@LaunchedEffect
            val liveUrl = webViewRef?.url?.takeIf { it.isNotBlank() } ?: activeTab.url
            val liveOrigin = extractBrowserOrigin(liveUrl)
            if (pv.targetOrigin.isNotBlank() && liveOrigin != pv.targetOrigin) return@LaunchedEffect
            autoTriggeredVaultNonce = pv.nonce
            invokeVaultFill(pv)
        }

        val showVaultBanner = pendingVault != null && (
            !pendingVault.autoTriggerBiometric ||
                pendingVault.requiresOriginApproval ||
                vaultStatusMessage != null
            )
        AnimatedVisibility(
            visible = showVaultBanner,
            enter = expandVertically(tween(200)) + fadeIn(tween(180)),
            exit = shrinkVertically(tween(160)) + fadeOut(tween(140)),
        ) {
            if (pendingVault != null) {
                val activeUrlForVault = webViewRef?.url?.takeIf { it.isNotBlank() } ?: activeTab.url
                val currentHost = extractBrowserHost(activeUrlForVault)
                val domainVerified = pendingVault.allowedDomains.isEmpty() ||
                    vaultHostMatchesAllowed(currentHost, pendingVault.allowedDomains)
                VaultAutofillBanner(
                    vault = pendingVault,
                    isDark = isDark,
                    palette = palette,
                    currentHost = currentHost,
                    domainVerified = domainVerified,
                    statusMessage = vaultStatusMessage,
                    statusIsError = vaultStatusIsError,
                    onFillClick = { invokeVaultFill(pendingVault) },
                    onDoneReturn = {
                        runCatching { CookieManager.getInstance().flush() }
                        onClearVaultAutofill()
                        onBack?.invoke()
                    },
                    onDismiss = {
                        onClearVaultAutofill()
                    },
                )
            }
        }

        // Main Browser Viewport (Empty Start State matching Desktop Ảnh 1 OR live WebView)
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .background(palette.surface),
        ) {
            if (!hasActiveUrl) {
                BrowserEmptyStartPage(
                    palette = palette,
                    devServerPorts = state.devServerPorts,
                    onOpenUrl = { url -> navigateActiveTab(url) },
                )
            } else {
                key(activeTab.id, webViewGeneration) {
                    val tabIdForWebView = activeTab.id
                    val initialTabUrl = activeTab.url
                    val isDesktopInitial = activeTab.desktopMode
                    AndroidView(
                        modifier = Modifier.fillMaxSize(),
                        factory = { ctx ->
                            WebView(ctx).apply {
                                layoutParams = ViewGroup.LayoutParams(
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                    ViewGroup.LayoutParams.MATCH_PARENT,
                                )
                                setBackgroundColor(
                                    if (isDark) android.graphics.Color.rgb(22, 22, 22)
                                    else android.graphics.Color.WHITE,
                                )
                                val baseUa = settings.userAgentString
                                if (defaultUserAgent == null) {
                                    defaultUserAgent = baseUa
                                }
                                settings.apply {
                                    javaScriptEnabled = true
                                    domStorageEnabled = true
                                    useWideViewPort = true
                                    loadWithOverviewMode = true
                                    builtInZoomControls = true
                                    displayZoomControls = false
                                    PreviewSecurityPolicy.applyPreviewWebViewHardening(this)
                                    @Suppress("DEPRECATION")
                                    saveFormData = false
                                    if (isDesktopInitial) {
                                        userAgentString = DESKTOP_CHROME_USER_AGENT
                                    }
                                }
                                // Persist signed-in cookies (Facebook, Google, shops, etc.) across Bot tasks
                                runCatching {
                                    val cm = CookieManager.getInstance()
                                    cm.setAcceptCookie(true)
                                    cm.setAcceptThirdPartyCookies(this, true)
                                }
                                webChromeClient = object : WebChromeClient() {
                                    override fun onProgressChanged(view: WebView?, newProgress: Int) {
                                        updateTab(tabIdForWebView) {
                                            it.copy(
                                                progress = newProgress,
                                                isLoading = newProgress in 1..99,
                                            )
                                        }
                                    }

                                    override fun onReceivedTitle(view: WebView?, title: String?) {
                                        val cleanTitle = title?.trim().orEmpty()
                                        if (cleanTitle.isNotEmpty() && cleanTitle != "about:blank") {
                                            updateTab(tabIdForWebView) { it.copy(title = cleanTitle) }
                                        }
                                    }

                                    override fun onConsoleMessage(consoleMessage: ConsoleMessage): Boolean {
                                        val level = when (consoleMessage.messageLevel()) {
                                            ConsoleMessage.MessageLevel.ERROR -> "error"
                                            ConsoleMessage.MessageLevel.WARNING -> "warn"
                                            else -> "log"
                                        }
                                        onConsoleEvent(
                                            level,
                                            consoleMessage.message().orEmpty(),
                                            consoleMessage.sourceId().orEmpty(),
                                            consoleMessage.lineNumber(),
                                        )
                                        return true
                                    }
                                }
                                webViewClient = object : WebViewClient() {
                                    override fun shouldOverrideUrlLoading(
                                        view: WebView?,
                                        request: WebResourceRequest?,
                                    ): Boolean {
                                        val target = request?.url?.toString().orEmpty()
                                        if (!AdeViewModel.isSafeBrowserUrl(target)) {
                                            return true
                                        }
                                        val lockedOrigin = initialTabUrl
                                            .takeIf { PreviewSecurityPolicy.isLoopbackPreviewOrigin(it) }
                                        return when (PreviewSecurityPolicy.evaluateNavigation(lockedOrigin, target)) {
                                            PreviewNavigationDecision.ALLOW -> false
                                            PreviewNavigationDecision.PROMPT_EXTERNAL_BROWSER -> {
                                                pendingExternalLinkUrl = target
                                                true
                                            }
                                            PreviewNavigationDecision.DENY_UNSAFE -> true
                                        }
                                    }

                                    override fun onPageStarted(
                                        view: WebView?,
                                        url: String?,
                                        favicon: Bitmap?,
                                    ) {
                                        val startedUrl = url.orEmpty()
                                        PreviewOtpHandoffHolder.updateActiveDocument(view, startedUrl)
                                        if (cardFillOrigin.isNotBlank() && startedUrl.isNotBlank()) {
                                            val startedOrigin = extractBrowserOrigin(startedUrl)
                                            if (startedOrigin.isNotBlank() && startedOrigin != cardFillOrigin) {
                                                userOnlyBankVerificationActive = true
                                            }
                                        }
                                        if (vaultFillEmbargoActive && startedUrl.isNotBlank() && startedUrl != vaultFillEmbargoUrl) {
                                            vaultFillEmbargoActive = false
                                            vaultFillEmbargoUrl = ""
                                            view?.clearFormData()
                                        }
                                        if (startedUrl.isNotBlank() && !startedUrl.startsWith("chrome-error://")) {
                                            updateTab(tabIdForWebView) {
                                                it.copy(
                                                    url = if (AdeViewModel.isSafeBrowserUrl(startedUrl)) startedUrl else it.url,
                                                    isLoading = true,
                                                    loadFailed = false,
                                                    errorSummary = null,
                                                    canGoBack = view?.canGoBack() == true,
                                                    canGoForward = view?.canGoForward() == true,
                                                )
                                            }
                                            if (tabIdForWebView == activeTabId && !addressFocused && AdeViewModel.isSafeBrowserUrl(startedUrl)) {
                                                addressDraft = formatAddressBarDisplay(startedUrl)
                                            }
                                        }
                                    }

                                    override fun doUpdateVisitedHistory(
                                        view: WebView?,
                                        url: String?,
                                        isReload: Boolean,
                                    ) {
                                        val visited = url.orEmpty()
                                        updateTab(tabIdForWebView) {
                                            it.copy(
                                                url = if (AdeViewModel.isSafeBrowserUrl(visited)) visited else it.url,
                                                canGoBack = view?.canGoBack() == true,
                                                canGoForward = view?.canGoForward() == true,
                                            )
                                        }
                                        if (tabIdForWebView == activeTabId && !addressFocused && AdeViewModel.isSafeBrowserUrl(visited)) {
                                            addressDraft = formatAddressBarDisplay(visited)
                                        }
                                    }

                                    override fun onReceivedError(
                                        view: WebView?,
                                        request: WebResourceRequest?,
                                        error: WebResourceError?,
                                    ) {
                                        if (request?.isForMainFrame == true) {
                                            updateTab(tabIdForWebView) {
                                                it.copy(
                                                    isLoading = false,
                                                    progress = 0,
                                                    loadFailed = true,
                                                    errorSummary = error?.description?.toString(),
                                                )
                                            }
                                        }
                                    }

                                    override fun onPageCommitVisible(view: WebView?, url: String?) {
                                        view?.clearFormData()
                                        view?.evaluateJavascript(INJECT_CLEAN_TAP_HIGHLIGHT_JS, null)
                                    }

                                    override fun onPageFinished(view: WebView?, url: String?) {
                                        val finishedUrl = url.orEmpty()
                                        val isErrorPage = finishedUrl.startsWith("chrome-error://")
                                        if (!isErrorPage) {
                                            view?.evaluateJavascript(INJECT_CLEAN_TAP_HIGHLIGHT_JS, null)
                                            runCatching { CookieManager.getInstance().flush() }
                                        }
                                        updateTab(tabIdForWebView) {
                                            it.copy(
                                                url = if (!isErrorPage && AdeViewModel.isSafeBrowserUrl(finishedUrl)) {
                                                    finishedUrl
                                                } else {
                                                    it.url
                                                },
                                                title = view?.title?.takeIf { t ->
                                                    t.isNotBlank() && t != "about:blank"
                                                } ?: it.title,
                                                isLoading = false,
                                                progress = 100,
                                                canGoBack = view?.canGoBack() == true,
                                                canGoForward = view?.canGoForward() == true,
                                            )
                                        }
                                        if (
                                            tabIdForWebView == activeTabId &&
                                            !addressFocused &&
                                            !isErrorPage &&
                                            AdeViewModel.isSafeBrowserUrl(finishedUrl)
                                        ) {
                                            addressDraft = formatAddressBarDisplay(finishedUrl)
                                        }
                                    }

                                    override fun onRenderProcessGone(
                                        view: WebView?,
                                        detail: RenderProcessGoneDetail?,
                                    ): Boolean {
                                        if (webViewRef === view) webViewRef = null
                                        safeDestroyWebView(view)
                                        updateTab(tabIdForWebView) {
                                            it.copy(isLoading = false, loadFailed = true)
                                        }
                                        if (crashLoopGuard.recordCrash()) {
                                            webViewGeneration++
                                        }
                                        return true
                                    }

                                    override fun onReceivedHttpError(
                                        view: WebView?,
                                        request: WebResourceRequest?,
                                        errorResponse: WebResourceResponse?,
                                    ) {
                                        val code = errorResponse?.statusCode ?: 500
                                        val reason = errorResponse?.reasonPhrase.orEmpty()
                                        onConsoleEvent(
                                            "http_error",
                                            "HTTP $code $reason",
                                            request?.url?.toString().orEmpty(),
                                            0,
                                        )
                                    }
                                }
                                installWebViewRenderProcessWatchdog(
                                    view = this,
                                    onFallbackRecover = { wedged ->
                                        if (webViewRef === wedged) webViewRef = null
                                        safeDestroyWebView(wedged)
                                        updateTab(tabIdForWebView) {
                                            it.copy(isLoading = false, loadFailed = true)
                                        }
                                        if (crashLoopGuard.recordCrash()) {
                                            webViewGeneration++
                                        }
                                    },
                                )
                                loadUrl(initialTabUrl)
                                webViewRef = this
                            }
                        },
                        update = { view ->
                            webViewRef = view
                            PreviewOtpHandoffHolder.updateActiveDocument(view, view.url ?: activeTab.url)
                        },
                        onRelease = { view ->
                            if (webViewRef === view) webViewRef = null
                            PreviewOtpHandoffHolder.clearActiveWebView(view)
                            safeDestroyWebView(view)
                        },
                    )
                }

                if (activeTab.loadFailed) {
                    BrowserLoadErrorOverlay(
                        displayTarget = formatPreviewDisplayTitle(activeTab.url),
                        errorSummary = activeTab.errorSummary,
                        palette = palette,
                        onRetry = {
                            updateTab(activeTab.id) {
                                it.copy(loadFailed = false, errorSummary = null, isLoading = true, progress = 12)
                            }
                            webViewRef?.loadUrl(activeTab.url)
                        },
                    )
                }
            }
        }

        // Collapsible Monochrome Console Drawer (toggled via ... -> Console)
        AnimatedVisibility(
            visible = consoleOpen,
            enter = expandVertically(tween(200)) + fadeIn(tween(160)),
            exit = shrinkVertically(tween(150)) + fadeOut(tween(120)),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.surface),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(1.dp)
                        .background(palette.border),
                )
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(palette.chrome)
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Terminal,
                        contentDescription = null,
                        tint = palette.textMuted,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = stringResource(R.string.preview_console_toggle, state.previewConsoleEntries.size),
                        color = palette.textSecondary,
                        fontSize = 12.sp,
                        fontFamily = FontFamily.Monospace,
                        maxLines = 1,
                        modifier = Modifier.weight(1f),
                    )
                    PreviewCompactChip(
                        label = stringResource(R.string.preview_console_clear),
                        icon = Icons.Rounded.DeleteSweep,
                        bg = palette.elevated,
                        fg = palette.textSecondary,
                        border = palette.border,
                        onClick = onClearConsole,
                    )
                    BrowserIconButton(
                        icon = Icons.Rounded.Close,
                        contentDescription = stringResource(R.string.action_cancel),
                        tint = palette.textMuted,
                        size = 28.dp,
                        iconSize = 15.dp,
                        onClick = { consoleOpen = false },
                    )
                }
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(1.dp)
                        .background(palette.border),
                )
                if (state.previewConsoleEntries.isEmpty()) {
                    Text(
                        text = stringResource(R.string.preview_console_empty),
                        color = palette.textMuted,
                        fontSize = 12.sp,
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                    )
                } else {
                    LazyColumn(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 200.dp),
                        contentPadding = PaddingValues(8.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        items(state.previewConsoleEntries, key = { it.id }) { entry ->
                            val isErr = entry.level == "error" || entry.level == "http_error"
                            val levelFg = when (entry.level) {
                                "error", "http_error" -> palette.danger
                                "warn" -> palette.warn
                                else -> palette.textPrimary
                            }
                            val levelBg = when (entry.level) {
                                "error", "http_error" -> palette.dangerBg
                                "warn" -> palette.warnBg
                                else -> palette.elevated
                            }
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(palette.chrome)
                                    .border(1.dp, palette.border, RoundedCornerShape(8.dp))
                                    .padding(9.dp),
                                verticalArrangement = Arrangement.spacedBy(5.dp),
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        text = entry.level.uppercase(),
                                        color = levelFg,
                                        fontSize = 10.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        fontFamily = FontFamily.Monospace,
                                        modifier = Modifier
                                            .clip(RoundedCornerShape(4.dp))
                                            .background(levelBg)
                                            .padding(horizontal = 6.dp, vertical = 2.dp),
                                    )
                                    if (entry.sourceUrl.isNotBlank()) {
                                        Text(
                                            text = "${formatPreviewDisplayTitle(entry.sourceUrl)}:${entry.lineNumber}",
                                            color = palette.textMuted,
                                            fontSize = 11.sp,
                                            fontFamily = FontFamily.Monospace,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.weight(1f),
                                        )
                                    }
                                }
                                Text(
                                    text = entry.message,
                                    color = levelFg,
                                    fontSize = 12.sp,
                                    fontFamily = FontFamily.Monospace,
                                    maxLines = 3,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                if (isErr) {
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        horizontalArrangement = Arrangement.End,
                                    ) {
                                        PreviewCompactChip(
                                            label = stringResource(R.string.preview_send_error_to_agent),
                                            icon = Icons.Rounded.BugReport,
                                            bg = palette.dangerBg,
                                            fg = palette.danger,
                                            border = palette.danger.copy(alpha = 0.35f),
                                            onClick = { onSendErrorToAgent(entry) },
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    pendingExternalLinkUrl?.let { externalUrl ->
        AlertDialog(
            onDismissRequest = { pendingExternalLinkUrl = null },
            title = { Text("Open external link?") },
            text = {
                Text("This preview page tried to navigate outside its sandbox origin:\n$externalUrl")
            },
            confirmButton = {
                TextButton(
                    onClick = {
                        pendingExternalLinkUrl = null
                        runCatching {
                            context.startActivity(
                                Intent(Intent.ACTION_VIEW, Uri.parse(externalUrl))
                                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                            )
                        }
                    },
                ) {
                    Text("Open in browser")
                }
            },
            dismissButton = {
                TextButton(onClick = { pendingExternalLinkUrl = null }) {
                    Text("Cancel")
                }
            },
        )
    }
}

@Composable
private fun BrowserEmptyStartPage(
    palette: PreviewPalette,
    devServerPorts: List<dev.androidcode.app.domain.model.DevServerEndpoint>,
    onOpenUrl: (String) -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(palette.surface)
            .padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier.widthIn(max = 320.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.Language,
                contentDescription = null,
                tint = palette.textMuted.copy(alpha = 0.72f),
                modifier = Modifier.size(48.dp),
            )
            Spacer(modifier = Modifier.height(2.dp))
            Text(
                text = stringResource(R.string.browser_title),
                color = palette.textPrimary,
                fontSize = 16.sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
            )
            Text(
                text = stringResource(R.string.browser_empty_subtitle),
                color = palette.textMuted,
                fontSize = 13.sp,
                lineHeight = 19.sp,
                textAlign = TextAlign.Center,
            )

            if (devServerPorts.isNotEmpty()) {
                Spacer(modifier = Modifier.height(8.dp))
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    for (endpoint in devServerPorts) {
                        PreviewCompactChip(
                            label = "${endpoint.label.ifBlank { "localhost" }}:${endpoint.port}",
                            dotColor = if (endpoint.verifiedListening) palette.liveDot else palette.warn,
                            bg = palette.elevated,
                            fg = palette.textPrimary,
                            border = palette.border,
                            onClick = { onOpenUrl(endpoint.url) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun BrowserLoadErrorOverlay(
    displayTarget: String,
    errorSummary: String?,
    palette: PreviewPalette,
    onRetry: () -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(palette.surface)
            .padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier
                .widthIn(max = 320.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(palette.chrome)
                .border(1.dp, palette.border, RoundedCornerShape(12.dp))
                .padding(horizontal = 20.dp, vertical = 22.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.ErrorOutline,
                contentDescription = null,
                tint = palette.textMuted,
                modifier = Modifier.size(28.dp),
            )
            Text(
                text = stringResource(R.string.browser_load_failed_title),
                color = palette.textPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
            )
            Text(
                text = errorSummary?.takeIf { it.isNotBlank() } ?: displayTarget,
                color = palette.textMuted,
                fontSize = 12.5.sp,
                lineHeight = 18.sp,
                textAlign = TextAlign.Center,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(modifier = Modifier.height(2.dp))
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(8.dp))
                    .background(palette.primaryButtonBg)
                    .clickable(role = Role.Button, onClick = onRetry)
                    .padding(horizontal = 16.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Refresh,
                    contentDescription = null,
                    tint = palette.primaryButtonFg,
                    modifier = Modifier.size(15.dp),
                )
                Text(
                    text = stringResource(R.string.preview_retry_connection),
                    color = palette.primaryButtonFg,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Medium,
                )
            }
        }
    }
}

@Composable
private fun BrowserIconButton(
    icon: ImageVector,
    contentDescription: String,
    tint: Color,
    onClick: () -> Unit,
    enabled: Boolean = true,
    active: Boolean = false,
    palette: PreviewPalette? = null,
    size: Dp = 36.dp,
    iconSize: Dp = 18.dp,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed && enabled) 0.92f else 1f,
        animationSpec = tween(100),
        label = "browserIconScale",
    )
    Box(
        modifier = Modifier
            .size(size)
            .alpha(if (enabled) 1f else 0.36f)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(8.dp))
            .background(
                if (active && palette != null) palette.elevated else Color.Transparent,
            )
            .clickable(
                enabled = enabled,
                interactionSource = interactionSource,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            )
            .semantics { this.contentDescription = contentDescription },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(iconSize),
        )
    }
}

@Composable
private fun PreviewCompactChip(
    label: String,
    bg: Color,
    fg: Color,
    border: Color,
    onClick: () -> Unit,
    icon: ImageVector? = null,
    dotColor: Color? = null,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.96f else 1f,
        animationSpec = tween(100),
        label = "previewChipScale",
    )
    Row(
        modifier = Modifier
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(RoundedCornerShape(8.dp))
            .background(bg)
            .border(1.dp, border, RoundedCornerShape(8.dp))
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            )
            .padding(horizontal = 10.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        if (dotColor != null) {
            Box(
                modifier = Modifier
                    .size(7.dp)
                    .clip(CircleShape)
                    .background(dotColor),
            )
        }
        if (icon != null) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = fg,
                modifier = Modifier.size(14.dp),
            )
        }
        Text(
            text = label,
            color = fg,
            fontSize = 12.sp,
            fontWeight = FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
        )
    }
}

private fun extractBrowserOrigin(rawUrl: String): String {
    val trimmed = rawUrl.trim()
    if (trimmed.isEmpty()) return ""
    return runCatching {
        val u = Uri.parse(trimmed)
        val scheme = u.scheme?.lowercase().orEmpty()
        val host = u.host?.trim()?.trimEnd('.')?.lowercase().orEmpty()
        if ((scheme != "http" && scheme != "https") || host.isEmpty()) return ""
        val port = u.port
        val isDefault = (scheme == "http" && (port == -1 || port == 80)) ||
            (scheme == "https" && (port == -1 || port == 443))
        if (isDefault) "$scheme://$host" else "$scheme://$host:$port"
    }.getOrDefault("")
}

private fun extractBrowserHost(rawUrl: String): String {
    val trimmed = rawUrl.trim()
    if (trimmed.isEmpty()) return ""
    return runCatching {
        Uri.parse(trimmed).host?.trim()?.trimEnd('.')?.lowercase().orEmpty()
    }.getOrDefault("")
}

private fun registrableDomainForHost(host: String): String {
    val parts = host.split('.').filter { it.isNotEmpty() }
    if (parts.size <= 2) return parts.joinToString(".")
    val last2 = "${parts[parts.size - 2]}.${parts[parts.size - 1]}"
    val multiPartTlds = setOf(
        "co.uk", "org.uk", "ac.uk", "com.vn", "net.vn", "org.vn", "edu.vn", "gov.vn",
        "com.au", "net.au", "co.jp", "ne.jp", "or.jp", "co.kr", "com.sg", "com.br",
        "com.mx", "com.tw", "com.hk", "co.in", "co.nz",
    )
    return if (last2 in multiPartTlds && parts.size >= 3) {
        "${parts[parts.size - 3]}.$last2"
    } else {
        last2
    }
}

private fun vaultHostMatchesAllowed(currentHost: String, allowedDomains: List<String>): Boolean {
    if (currentHost.isBlank()) return false
    if (currentHost == "127.0.0.1" || currentHost == "localhost") {
        // Allow localhost only if explicitly listed in allowedDomains
        return allowedDomains.any { d ->
            val clean = d.trim().lowercase().removePrefix("https://").removePrefix("http://").substringBefore('/').substringBefore(':')
            clean == "localhost" || clean == "127.0.0.1"
        }
    }
    val curReg = registrableDomainForHost(currentHost)
    return allowedDomains.any { raw ->
        val clean = raw.trim().lowercase().removePrefix("https://").removePrefix("http://").substringBefore('/').substringBefore(':')
        if (clean.isEmpty()) return@any false
        currentHost == clean || (curReg.isNotEmpty() && curReg == registrableDomainForHost(clean))
    }
}

private fun buildOtpHandoffFillJs(
    expectedOrigin: String,
    fieldLocator: String,
    codeChars: CharArray,
): String {
    val payload = org.json.JSONObject().apply {
        put("expectedOrigin", expectedOrigin.trim().lowercase())
        put("locator", fieldLocator.trim().ifEmpty { "input[autocomplete='one-time-code']" })
        put("code", String(codeChars))
    }
    val serialized = payload.toString()
    return """
        (function() {
          try {
            var p = $serialized;
            var proto = (window.location && window.location.protocol) || '';
            var curOrigin = ((window.location && window.location.origin) || '').toLowerCase();
            if (!curOrigin || curOrigin === 'null' || proto === 'about:' || proto === 'data:' || proto === 'javascript:' || proto === 'blob:' || (window.frameElement && window.frameElement.hasAttribute && window.frameElement.hasAttribute('srcdoc'))) {
              return JSON.stringify({ filled: 0, discarded: true, error: 'opaque_origin' });
            }
            if (window !== window.top) {
              try {
                if ((window.top.location.origin || '').toLowerCase() !== curOrigin) {
                  return JSON.stringify({ filled: 0, discarded: true, error: 'cross_origin_frame' });
                }
              } catch (_e) {
                return JSON.stringify({ filled: 0, discarded: true, error: 'cross_origin_frame' });
              }
            }
            if (p.expectedOrigin && curOrigin !== p.expectedOrigin) {
              return JSON.stringify({ filled: 0, discarded: true, error: 'origin_changed' });
            }
            var el = null;
            try { el = document.querySelector(p.locator); } catch (_e) {}
            if (!el) el = document.querySelector('input[autocomplete="one-time-code"], input[name*="otp" i], input[id*="otp" i]');
            if (!el || el.tagName !== 'INPUT' || el.disabled || el.readOnly) {
              return JSON.stringify({ filled: 0, error: 'field_not_found' });
            }
            var rect = el.getBoundingClientRect();
            var cs = window.getComputedStyle(el);
            if (!rect || rect.width <= 0 || rect.height <= 0 || cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity || '1') <= 0.01) {
              return JSON.stringify({ filled: 0, error: 'hidden_field' });
            }
            var setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set;
            if (setter) setter.call(el, p.code); else el.value = p.code;
            el.dispatchEvent(new Event('input', { bubbles: true }));
            el.dispatchEvent(new Event('change', { bubbles: true }));
            p.code = '';
            return JSON.stringify({ filled: 1 });
          } catch (err) {
            return JSON.stringify({ filled: 0, error: String(err && err.message || err) });
          }
        })();
    """.trimIndent()
}

/**
 * V21.3 H2 (RT-31a..e): Process-local ephemeral carrier bridging the trusted app UI
 * OTP handoff sheet directly into the live In-App Browser WebView without passing the
 * code through Compose state, SQLite, daemon RPC, or the LLM. Always zeroizes `CharArray`.
 */
internal object PreviewOtpHandoffHolder {
    private val lock = Any()
    private val docSeq = java.util.concurrent.atomic.AtomicLong(0L)
    private var activeWebView: java.lang.ref.WeakReference<WebView>? = null
    private var activeUrl: String = ""
    private var activeOrigin: String = ""
    private var activeDocumentId: String = ""

    fun updateActiveDocument(webView: WebView?, url: String?) {
        val cleanUrl = url.orEmpty().trim()
        synchronized(lock) {
            if (webView != null) {
                activeWebView = java.lang.ref.WeakReference(webView)
            }
            if (cleanUrl.isNotEmpty() && cleanUrl != activeUrl) {
                activeUrl = cleanUrl
                activeOrigin = extractBrowserOrigin(cleanUrl)
                activeDocumentId = "doc_${docSeq.incrementAndGet()}"
            }
        }
    }

    fun clearActiveWebView(webView: WebView?) {
        synchronized(lock) {
            if (webView == null || activeWebView?.get() === webView) {
                activeWebView = null
                activeUrl = ""
                activeOrigin = ""
                activeDocumentId = ""
            }
        }
    }

    fun getCurrentDocumentJson(): String {
        val (orig, doc) = synchronized(lock) { activeOrigin to activeDocumentId }
        return org.json.JSONObject().apply {
            put("origin", orig)
            put("documentId", doc)
        }.toString()
    }

    fun submitOtpHandoff(
        expectedOrigin: String,
        expectedDocumentId: String,
        fieldLocator: String,
        rawCode: CharArray,
    ): String {
        try {
            val expOrig = expectedOrigin.trim().lowercase()
            val expDoc = expectedDocumentId.trim()
            val (wv, curOrig, curDoc) = synchronized(lock) {
                Triple(activeWebView?.get(), activeOrigin.lowercase(), activeDocumentId)
            }
            if (expOrig.isNotEmpty() && curOrig.isNotEmpty() && curOrig != expOrig) {
                return """{"ok":false,"discarded":true,"error":"origin_changed"}"""
            }
            if (expDoc.isNotEmpty() && curDoc.isNotEmpty() && curDoc != expDoc) {
                return """{"ok":false,"discarded":true,"error":"document_changed"}"""
            }
            if (wv == null) {
                return """{"ok":false,"error":"preview_not_open"}"""
            }
            val script = buildOtpHandoffFillJs(expOrig, fieldLocator, rawCode)
            wv.post { wv.evaluateJavascript(script, null) }
            return """{"ok":true,"status":"filled"}"""
        } finally {
            rawCode.fill('\u0000')
        }
    }
}

private fun buildMediatedVaultAutofillJs(
    vault: VaultBrowserAutofillState,
    secretStore: KeystoreSecretStore,
): String? {
    val payloadObj = org.json.JSONObject()
    payloadObj.put("kind", vault.kind)

    when (vault.kind) {
        "login" -> {
            payloadObj.put("username", vault.username)
            if (vault.keystoreRef.isNotBlank()) {
                var ok = false
                secretStore.withDecryptedSecretBytes(vault.keystoreRef) { bytes ->
                    payloadObj.put("password", String(bytes, Charsets.UTF_8))
                    ok = true
                    0
                }
                if (!ok && vault.username.isBlank()) return null
            }
        }
        "contact" -> {
            val contactObj = runCatching { org.json.JSONObject(vault.contactJson) }.getOrElse { org.json.JSONObject() }
            payloadObj.put("contact", contactObj)
        }
        "card" -> {
            payloadObj.put("cardholderName", vault.cardholderName)
            payloadObj.put("expiry", vault.expiry)
            if (vault.contactJson.isNotBlank()) {
                runCatching { payloadObj.put("contact", org.json.JSONObject(vault.contactJson)) }
            }
            if (vault.keystoreRef.isBlank()) return null
            var ok = false
            secretStore.withDecryptedSecretBytes(vault.keystoreRef) { bytes ->
                val raw = String(bytes, Charsets.UTF_8)
                val cardJson = runCatching { org.json.JSONObject(raw) }.getOrNull()
                if (cardJson != null) {
                    payloadObj.put("cardNumber", cardJson.optString("number", ""))
                    payloadObj.put("cvv", cardJson.optString("cvv", cardJson.optString("securityCode", "")))
                    if (vault.expiry.isBlank()) {
                        payloadObj.put("expiry", cardJson.optString("expiry", ""))
                    }
                    if (vault.cardholderName.isBlank()) {
                        payloadObj.put("cardholderName", cardJson.optString("cardholderName", ""))
                    }
                } else {
                    payloadObj.put("cardNumber", raw)
                }
                ok = true
                0
            }
            if (!ok) return null
        }
        else -> return null
    }

    val serialized = payloadObj.toString()
    // WS6 (RT-18 / RT-19): Build React/Vue/DOM-compatible autofill script with strict
    // opaque-origin guard, cross-origin frame guard, and full bounding-rect/computed-style visibility filter.
    return """
        (function() {
          try {
            var proto = (window.location && window.location.protocol) || '';
            var curOrigin = (window.location && window.location.origin) || '';
            if (!curOrigin || curOrigin === 'null' || proto === 'about:' || proto === 'data:' || proto === 'javascript:' || proto === 'blob:' || (window.frameElement && window.frameElement.hasAttribute && window.frameElement.hasAttribute('srcdoc'))) {
              return JSON.stringify({ filled: 0, error: 'opaque_origin' });
            }
            if (window !== window.top) {
              try {
                if (window.top.location.origin !== curOrigin) {
                  return JSON.stringify({ filled: 0, error: 'cross_origin_frame' });
                }
              } catch (frameSecErr) {
                return JSON.stringify({ filled: 0, error: 'cross_origin_frame' });
              }
            }
            var data = $serialized;
            var filled = 0;
            var setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value');
            var isElementTrulyVisible = function(el) {
              if (!el || el.disabled || el.readOnly) return false;
              var t = (el.type || 'text').toLowerCase();
              if (t === 'hidden') return false;
              var node = el;
              while (node && node.nodeType === 1) {
                if (node.hasAttribute && (node.hasAttribute('hidden') || node.getAttribute('aria-hidden') === 'true')) return false;
                var st = window.getComputedStyle(node);
                if (!st) return false;
                if (st.display === 'none' || st.visibility === 'hidden' || st.visibility === 'collapse') return false;
                if (parseFloat(st.opacity) <= 0.05) return false;
                if (st.overflow === 'hidden') {
                  var nr = node.getBoundingClientRect();
                  if (nr.width <= 2 || nr.height <= 2) return false;
                }
                node = node.parentElement;
              }
              var rect = el.getBoundingClientRect();
              if (!rect || rect.width < 8 || rect.height < 8) return false;
              var vw = window.innerWidth || document.documentElement.clientWidth || 1024;
              var vh = window.innerHeight || document.documentElement.clientHeight || 1024;
              if (rect.right <= 0 || rect.bottom <= 0 || rect.left >= vw || rect.top >= vh) return false;
              return true;
            };
            var setNative = function(el, val) {
              if (!isElementTrulyVisible(el) || !val) return false;
              el.setAttribute('data-ac-vault-filled', '1');
              el.focus();
              if (setter && setter.set) { setter.set.call(el, val); } else { el.value = val; }
              el.dispatchEvent(new Event('input', { bubbles: true }));
              el.dispatchEvent(new Event('change', { bubbles: true }));
              el.dispatchEvent(new Event('blur', { bubbles: true }));
              filled++;
              return true;
            };
            var allInputs = Array.prototype.slice.call(document.querySelectorAll('input, textarea'));
            var findMatch = function(pred) {
              for (var i = 0; i < allInputs.length; i++) {
                var el = allInputs[i];
                if (el.dataset && el.dataset.__acVaultFilled === '1') continue;
                var t = (el.type || 'text').toLowerCase();
                if (t === 'hidden' || t === 'submit' || t === 'button' || t === 'checkbox' || t === 'radio' || t === 'file') continue;
                if (!isElementTrulyVisible(el)) continue;
                var sig = ((el.name || '') + ' ' + (el.id || '') + ' ' + (el.autocomplete || '') + ' ' + (el.placeholder || '') + ' ' + (el.getAttribute('aria-label') || '')).toLowerCase();
                if (pred(el, t, sig)) {
                  if (!el.dataset) el.dataset = {};
                  el.dataset.__acVaultFilled = '1';
                  return el;
                }
              }
              return null;
            };
            if (data.kind === 'login') {
              if (data.username) {
                var u = findMatch(function(el, t, s) {
                  return t === 'email' || s.indexOf('email') >= 0 || s.indexOf('user') >= 0 || s.indexOf('login') >= 0 || s.indexOf('phone') >= 0 || s.indexOf('identifier') >= 0 || s.indexOf('account') >= 0;
                }) || findMatch(function(el, t) { return t === 'text' || t === 'tel'; });
                if (u) setNative(u, data.username);
              }
              if (data.password) {
                var p = findMatch(function(el, t, s) {
                  return t === 'password' || s.indexOf('pass') >= 0 || s.indexOf('pwd') >= 0;
                });
                if (p) setNative(p, data.password);
              }
            } else if (data.kind === 'contact' && data.contact) {
              var c = data.contact;
              var pairs = [
                [c.fullName, function(el, t, s) { return s.indexOf('name') >= 0 && s.indexOf('user') < 0 && s.indexOf('card') < 0; }],
                [(c.emails && c.emails[0]) || c.email, function(el, t, s) { return t === 'email' || s.indexOf('email') >= 0; }],
                [(c.phones && c.phones[0]) || c.phone, function(el, t, s) { return t === 'tel' || s.indexOf('phone') >= 0 || s.indexOf('mobile') >= 0; }],
                [c.address, function(el, t, s) { return s.indexOf('address') >= 0 || s.indexOf('street') >= 0 || s.indexOf('addr') >= 0; }],
                [c.city, function(el, t, s) { return s.indexOf('city') >= 0 || s.indexOf('town') >= 0; }],
                [c.state, function(el, t, s) { return s.indexOf('state') >= 0 || s.indexOf('province') >= 0 || s.indexOf('region') >= 0; }],
                [c.postalCode, function(el, t, s) { return s.indexOf('zip') >= 0 || s.indexOf('postal') >= 0 || s.indexOf('postcode') >= 0; }]
              ];
              for (var k = 0; k < pairs.length; k++) {
                if (pairs[k][0]) {
                  var m = findMatch(pairs[k][1]);
                  if (m) setNative(m, pairs[k][0]);
                }
              }
            } else if (data.kind === 'card') {
              if (data.cardNumber) {
                var cn = findMatch(function(el, t, s) { return s.indexOf('card') >= 0 && (s.indexOf('num') >= 0 || s.indexOf('cc-number') >= 0) || s.indexOf('cc-number') >= 0 || s.indexOf('pan') >= 0; });
                if (cn) setNative(cn, data.cardNumber);
              }
              if (data.expiry) {
                var ex = findMatch(function(el, t, s) { return s.indexOf('exp') >= 0 || s.indexOf('mm') >= 0; });
                if (ex) setNative(ex, data.expiry);
              }
              if (data.cvv) {
                var cv = findMatch(function(el, t, s) { return s.indexOf('cvc') >= 0 || s.indexOf('cvv') >= 0 || s.indexOf('csc') >= 0 || s.indexOf('security') >= 0; });
                if (cv) setNative(cv, data.cvv);
              }
              if (data.cardholderName) {
                var nm = findMatch(function(el, t, s) { return s.indexOf('name') >= 0; });
                if (nm) setNative(nm, data.cardholderName);
              }
            }
            return JSON.stringify({ filled: filled, origin: curOrigin });
          } catch (e) {
            return JSON.stringify({ filled: 0, error: String(e) });
          }
        })();
    """.trimIndent()
}

@Composable
private fun VaultAutofillBanner(
    vault: VaultBrowserAutofillState,
    isDark: Boolean,
    palette: PreviewPalette,
    currentHost: String,
    domainVerified: Boolean,
    statusMessage: String?,
    statusIsError: Boolean,
    onFillClick: () -> Unit,
    onDoneReturn: () -> Unit,
    onDismiss: () -> Unit,
) {
    val bannerBg = if (isDark) Color(0xFF151C2C) else Color(0xFFEFF6FF)
    val bannerBorder = if (domainVerified) {
        if (isDark) Color(0xFF1D4ED8) else Color(0xFFBFDBFE)
    } else {
        palette.danger
    }
    val actionBlue = Color(0xFF2563EB)
    val icon = when (vault.kind) {
        "card" -> Icons.Rounded.CreditCard
        "contact" -> Icons.Rounded.Person
        else -> Icons.Rounded.Key
    }
    val ctaLabel = when {
        vault.requiresOriginApproval -> "Approve Origin & Fill"
        vault.kind == "card" -> "Approve & Fill"
        vault.kind == "contact" -> "Fill Address"
        else -> "Fill Login"
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(bannerBg)
            .border(1.dp, bannerBorder)
            .padding(horizontal = 12.dp, vertical = 9.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(30.dp)
                    .clip(RoundedCornerShape(8.dp))
                    .background(if (domainVerified) actionBlue.copy(alpha = 0.14f) else palette.dangerBg),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = icon,
                    contentDescription = null,
                    tint = if (domainVerified) actionBlue else palette.danger,
                    modifier = Modifier.size(16.dp),
                )
            }
            Column(modifier = Modifier.weight(1f)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(
                        text = vault.label,
                        color = palette.textPrimary,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (domainVerified) {
                        Icon(
                            imageVector = Icons.Rounded.VerifiedUser,
                            contentDescription = "Domain verified",
                            tint = Color(0xFF16A34A),
                            modifier = Modifier.size(13.dp),
                        )
                    }
                }
                val displayOrigin = vault.targetOrigin.ifBlank { currentHost }
                val punyNotice = if (vault.isPunycodeWarning) " [IDN/Punycode!] " else ""
                val subtitle = when {
                    !domainVerified -> "Domain mismatch ($currentHost) — auto-fill locked"
                    vault.requiresOriginApproval ->
                        "Unapproved origin: $punyNotice$displayOrigin · Verify before filling"
                    vault.kind == "login" && vault.username.isNotBlank() ->
                        "${vault.username} · $displayOrigin · Keystore"
                    vault.kind == "card" && vault.orderSummary.isNotBlank() ->
                        "${vault.orderSummary} · $displayOrigin"
                    vault.kind == "card" ->
                        "Owner biometric required · $displayOrigin"
                    else -> "Origin verified: $displayOrigin · Direct page fill"
                }
                Text(
                    text = subtitle,
                    color = if (domainVerified) palette.textSecondary else palette.danger,
                    fontSize = 11.5.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (domainVerified) {
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(actionBlue)
                        .clickable(role = Role.Button, onClick = onFillClick)
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                ) {
                    Text(
                        text = ctaLabel,
                        color = Color.White,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(palette.surface)
                    .border(1.dp, palette.border, RoundedCornerShape(999.dp))
                    .clickable(role = Role.Button, onClick = onDoneReturn)
                    .padding(horizontal = 9.dp, vertical = 6.dp),
            ) {
                Text(
                    text = "Done",
                    color = palette.textPrimary,
                    fontSize = 11.5.sp,
                    fontWeight = FontWeight.Medium,
                    maxLines = 1,
                )
            }
            Box(
                modifier = Modifier
                    .size(26.dp)
                    .clip(CircleShape)
                    .clickable(role = Role.Button, onClick = onDismiss),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Close,
                    contentDescription = "Dismiss Vault bar",
                    tint = palette.textMuted,
                    modifier = Modifier.size(15.dp),
                )
            }
        }
        if (!statusMessage.isNullOrBlank()) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Icon(
                    imageVector = if (statusIsError) Icons.Rounded.ErrorOutline else Icons.Rounded.CheckCircle,
                    contentDescription = null,
                    tint = if (statusIsError) palette.danger else Color(0xFF16A34A),
                    modifier = Modifier.size(13.dp),
                )
                Text(
                    text = statusMessage,
                    color = if (statusIsError) palette.danger else palette.textSecondary,
                    fontSize = 11.5.sp,
                    maxLines = 2,
                )
            }
        }
    }
}
