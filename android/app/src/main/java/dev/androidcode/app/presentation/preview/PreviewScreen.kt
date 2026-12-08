package dev.androidcode.app.presentation.preview

import android.annotation.SuppressLint
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.webkit.ConsoleMessage
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.BugReport
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.Web
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeMotion
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.AppleIconTile
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.DoubleBezelCard
import dev.androidcode.app.designsystem.GlassButtonStyle
import dev.androidcode.app.designsystem.GlassHairlineDivider
import dev.androidcode.app.designsystem.GlassThickness
import dev.androidcode.app.designsystem.GlassTone
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassChip
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.designsystem.LiquidGlassTextField
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.model.PreviewConsoleEntry
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.app.presentation.AdeViewModel
import java.io.ByteArrayOutputStream

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun PreviewScreen(
    state: AdeUiState,
    onUpdateUrl: (String) -> Boolean,
    onConsoleEvent: (level: String, message: String, sourceUrl: String, lineNumber: Int) -> Unit,
    onClearConsole: () -> Unit,
    onSendErrorToAgent: (PreviewConsoleEntry) -> Unit,
    onScreenshotCaptured: (requestId: String, jpegBytes: ByteArray, width: Int, height: Int, errorMessage: String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val colors = AdeTheme.colors
    var urlDraft by rememberSaveable(state.previewUrl) { mutableStateOf(state.previewUrl) }
    var invalidUrlError by remember { mutableStateOf(false) }
    var consoleOpen by rememberSaveable { mutableStateOf(false) }
    var webViewRef by remember { mutableStateOf<WebView?>(null) }
    var loadFailed by remember { mutableStateOf(false) }
    var hasLoadedContent by remember { mutableStateOf(false) }
    var lastAutoLoadedPortUrl by remember { mutableStateOf<String?>(null) }

    val triggerLoadUrl: () -> Unit = {
        val candidate = urlDraft.trim()
        if (onUpdateUrl(candidate)) {
            invalidUrlError = false
            loadFailed = false
            webViewRef?.loadUrl(candidate)
        } else {
            invalidUrlError = true
        }
    }

    // Automatically clear waiting state and load when a loopback dev server port is discovered
    LaunchedEffect(state.devServerPorts) {
        val firstEndpoint = state.devServerPorts.firstOrNull() ?: return@LaunchedEffect
        val targetUrl = if (
            AdeViewModel.isLoopbackUrl(state.previewUrl) &&
            state.devServerPorts.any { it.url == state.previewUrl }
        ) {
            state.previewUrl
        } else {
            firstEndpoint.url
        }
        if (lastAutoLoadedPortUrl != targetUrl || !hasLoadedContent || loadFailed) {
            lastAutoLoadedPortUrl = targetUrl
            loadFailed = false
            urlDraft = targetUrl
            if (onUpdateUrl(targetUrl)) {
                webViewRef?.loadUrl(targetUrl)
            }
        }
    }

    // Respond to `:core` PreviewScreenshotRequest with a 720px max-width JPEG capture
    LaunchedEffect(state.pendingScreenshotRequestId) {
        val reqId = state.pendingScreenshotRequestId ?: return@LaunchedEffect
        val wv = webViewRef
        if (wv == null || wv.width <= 0 || wv.height <= 0) {
            onScreenshotCaptured(reqId, ByteArray(0), 0, 0, "Preview WebView not laid out")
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

    val showWaitingOverlay = loadFailed || (!hasLoadedContent && state.devServerPorts.isEmpty())

    Column(
        modifier = modifier.fillMaxSize(),
    ) {
        // Safari / Arc-Style Floating Liquid Glass Browser Toolbar
        LiquidGlassSurface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp)
                .padding(top = 6.dp),
            shape = AdeRadii.Card,
            thickness = GlassThickness.Thick,
            shadowElevation = 6.dp,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                // Top inner row: Borderless monospaced URL capsule + Load pill + Refresh & Open-in-Chrome
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    LiquidGlassTextField(
                        value = urlDraft,
                        onValueChange = {
                            urlDraft = it
                            invalidUrlError = false
                        },
                        placeholder = stringResource(R.string.preview_url_placeholder),
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.Lock,
                                contentDescription = null,
                                tint = if (hasLoadedContent && !loadFailed) colors.emerald else colors.textMuted,
                                modifier = Modifier.size(15.dp),
                            )
                        },
                        textStyle = AdeCodeTextStyles.InlineCode,
                        singleLine = true,
                        shape = AdeRadii.Chip,
                        contentPadding = PaddingValues(horizontal = 11.dp, vertical = 9.dp),
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Go),
                        keyboardActions = KeyboardActions(onGo = { triggerLoadUrl() }),
                        modifier = Modifier.weight(1f),
                    )
                    LiquidGlassButton(
                        onClick = triggerLoadUrl,
                        style = GlassButtonStyle.Tinted,
                        shape = AdeRadii.Chip,
                        minHeight = 40.dp,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.preview_go),
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                        )
                    }
                    TactileIconButton(
                        icon = Icons.Rounded.Refresh,
                        contentDescription = stringResource(R.string.preview_reload),
                        glassCircle = true,
                        iconSize = 18.dp,
                        onClick = {
                            loadFailed = false
                            val currentUrl = webViewRef?.url.orEmpty()
                            if (
                                currentUrl.isBlank() ||
                                currentUrl.startsWith("chrome-error://") ||
                                currentUrl == "about:blank"
                            ) {
                                if (AdeViewModel.isLoopbackUrl(state.previewUrl)) {
                                    webViewRef?.loadUrl(state.previewUrl)
                                }
                            } else {
                                webViewRef?.reload()
                            }
                        },
                    )
                    TactileIconButton(
                        icon = Icons.AutoMirrored.Rounded.OpenInNew,
                        contentDescription = stringResource(R.string.preview_open_chrome),
                        glassCircle = true,
                        iconSize = 18.dp,
                        onClick = {
                            if (AdeViewModel.isLoopbackUrl(state.previewUrl)) {
                                runCatching {
                                    context.startActivity(
                                        Intent(Intent.ACTION_VIEW, Uri.parse(state.previewUrl)),
                                    )
                                }
                            }
                        },
                    )
                }

                // Loopback validation notice
                AnimatedVisibility(visible = invalidUrlError) {
                    LiquidGlassSurface(
                        modifier = Modifier.fillMaxWidth(),
                        shape = AdeRadii.InnerControl,
                        thickness = GlassThickness.Thin,
                        tone = GlassTone.Danger,
                        refractedSheen = false,
                    ) {
                        Text(
                            text = stringResource(R.string.preview_loopback_only_error),
                            style = MaterialTheme.typography.labelMedium,
                            color = colors.dangerText,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                        )
                    }
                }

                // Bottom inner row: Detected loopback dev-server port chips or subtle sandbox hint
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (state.devServerPorts.isEmpty()) {
                        CapabilityBadge(
                            label = stringResource(R.string.preview_local_badge),
                            containerColor = colors.accentSubtle,
                            contentColor = colors.accent,
                            borderColor = colors.accent.copy(alpha = 0.28f),
                        )
                        Text(
                            text = stringResource(R.string.preview_no_ports),
                            style = MaterialTheme.typography.labelMedium,
                            color = colors.textMuted,
                            maxLines = 1,
                        )
                    } else {
                        for (endpoint in state.devServerPorts) {
                            LiquidGlassChip(
                                label = "${endpoint.label.ifBlank { "localhost" }}:${endpoint.port}",
                                selected = state.previewUrl == endpoint.url,
                                leadingDotColor = if (endpoint.verifiedListening) colors.emerald else colors.amber,
                                compact = true,
                                onClick = {
                                    urlDraft = endpoint.url
                                    invalidUrlError = false
                                    loadFailed = false
                                    if (onUpdateUrl(endpoint.url)) {
                                        webViewRef?.loadUrl(endpoint.url)
                                    }
                                },
                            )
                        }
                    }
                }
            }
        }

        // Framed Hardened Loopback WebView + Native Dark/Light Liquid Glass Waiting/Offline State
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 6.dp)
                .clip(AdeRadii.Card)
                .background(if (colors.isDark) colors.canvasElevated else colors.surface, AdeRadii.Card)
                .border(1.dp, colors.hairlineBorder, AdeRadii.Card),
        ) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    WebView(ctx).apply {
                        setBackgroundColor(android.graphics.Color.TRANSPARENT)
                        settings.apply {
                            javaScriptEnabled = true
                            domStorageEnabled = true
                            allowFileAccess = false
                            allowContentAccess = false
                            @Suppress("DEPRECATION")
                            allowFileAccessFromFileURLs = false
                            @Suppress("DEPRECATION")
                            allowUniversalAccessFromFileURLs = false
                            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                        }
                        webChromeClient = object : WebChromeClient() {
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
                                return !AdeViewModel.isLoopbackUrl(target)
                            }

                            override fun onPageStarted(
                                view: WebView?,
                                url: String?,
                                favicon: Bitmap?,
                            ) {
                                if (!url.orEmpty().startsWith("chrome-error://")) {
                                    loadFailed = false
                                }
                            }

                            override fun onReceivedError(
                                view: WebView?,
                                request: WebResourceRequest?,
                                error: WebResourceError?,
                            ) {
                                if (request?.isForMainFrame == true) {
                                    loadFailed = true
                                    hasLoadedContent = false
                                }
                            }

                            override fun onPageFinished(
                                view: WebView?,
                                url: String?,
                            ) {
                                val resolved = url.orEmpty()
                                val isErrorPage = resolved.startsWith("chrome-error://") ||
                                    resolved == "about:blank"
                                if (!loadFailed && !isErrorPage) {
                                    hasLoadedContent = true
                                }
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
                        if (AdeViewModel.isLoopbackUrl(state.previewUrl)) {
                            loadUrl(state.previewUrl)
                        }
                        webViewRef = this
                    }
                },
                update = { view ->
                    webViewRef = view
                },
            )

            // Native Dark Obsidian & Light Porcelain Liquid Glass Waiting / Offline State
            if (showWaitingOverlay) {
                PreviewWaitingOverlay(
                    targetUrl = state.previewUrl,
                    onRetry = {
                        loadFailed = false
                        if (AdeViewModel.isLoopbackUrl(state.previewUrl)) {
                            webViewRef?.loadUrl(state.previewUrl)
                        }
                    },
                )
            }
        }

        // Floating Glass Console Bar & Collapsible Drawer
        val latestError = remember(state.previewConsoleEntries) {
            state.previewConsoleEntries.lastOrNull { it.level == "error" || it.level == "http_error" }
        }
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp)
                .padding(bottom = 6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            AnimatedVisibility(
                visible = consoleOpen,
                enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
                exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
            ) {
                DoubleBezelCard(
                    modifier = Modifier.fillMaxWidth(),
                    innerColor = colors.codeBackground,
                    shadowElevation = 6.dp,
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = stringResource(R.string.preview_console_toggle, state.previewConsoleEntries.size),
                            style = AdeCodeTextStyles.TabularMetric,
                            color = colors.textSecondary,
                        )
                        LiquidGlassButton(
                            onClick = onClearConsole,
                            style = GlassButtonStyle.Glass,
                            shape = AdeRadii.Chip,
                            minHeight = 30.dp,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        ) {
                            Text(
                                text = stringResource(R.string.preview_console_clear),
                                style = MaterialTheme.typography.labelSmall,
                            )
                        }
                    }
                    GlassHairlineDivider()
                    if (state.previewConsoleEntries.isEmpty()) {
                        Text(
                            text = stringResource(R.string.preview_console_empty),
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.textMuted,
                            modifier = Modifier.padding(12.dp),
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
                                    "error", "http_error" -> colors.dangerText
                                    "warn" -> colors.warnText
                                    else -> colors.textPrimary
                                }
                                val levelBg = when (entry.level) {
                                    "error", "http_error" -> colors.coralContainer
                                    "warn" -> colors.amberContainer
                                    else -> colors.elevated
                                }
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(AdeRadii.InnerControl)
                                        .background(colors.surface)
                                        .border(0.75.dp, colors.subtleBorder, AdeRadii.InnerControl)
                                        .padding(8.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Column(
                                        modifier = Modifier.weight(1f),
                                        verticalArrangement = Arrangement.spacedBy(4.dp),
                                    ) {
                                        Row(
                                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                                            verticalAlignment = Alignment.CenterVertically,
                                        ) {
                                            CapabilityBadge(
                                                label = entry.level.uppercase(),
                                                containerColor = levelBg,
                                                contentColor = levelFg,
                                                borderColor = levelFg.copy(alpha = 0.25f),
                                            )
                                            if (entry.sourceUrl.isNotBlank()) {
                                                Text(
                                                    text = "${entry.sourceUrl}:${entry.lineNumber}",
                                                    style = AdeCodeTextStyles.TabularMetric,
                                                    color = colors.textMuted,
                                                    maxLines = 1,
                                                    overflow = TextOverflow.Ellipsis,
                                                )
                                            }
                                        }
                                        Text(
                                            text = entry.message,
                                            style = AdeCodeTextStyles.CodeBlock,
                                            color = levelFg,
                                            maxLines = 3,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                    if (isErr) {
                                        Spacer(modifier = Modifier.width(8.dp))
                                        LiquidGlassButton(
                                            onClick = { onSendErrorToAgent(entry) },
                                            style = GlassButtonStyle.Danger,
                                            shape = AdeRadii.Chip,
                                            minHeight = 32.dp,
                                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 5.dp),
                                        ) {
                                            Text(
                                                text = stringResource(R.string.preview_send_error_to_agent),
                                                style = MaterialTheme.typography.labelSmall,
                                                maxLines = 1,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            LiquidGlassSurface(
                modifier = Modifier.fillMaxWidth(),
                shape = AdeRadii.Card,
                thickness = GlassThickness.Regular,
                shadowElevation = 4.dp,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 6.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    LiquidGlassButton(
                        onClick = { consoleOpen = !consoleOpen },
                        style = if (consoleOpen) GlassButtonStyle.Tinted else GlassButtonStyle.Glass,
                        shape = AdeRadii.Chip,
                        minHeight = 36.dp,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Terminal,
                            contentDescription = null,
                            modifier = Modifier.size(15.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text(
                            text = stringResource(R.string.preview_console_toggle, state.previewConsoleEntries.size),
                            style = AdeCodeTextStyles.TabularMetric,
                            maxLines = 1,
                        )
                    }

                    if (latestError != null) {
                        Spacer(modifier = Modifier.width(8.dp))
                        LiquidGlassButton(
                            onClick = { onSendErrorToAgent(latestError) },
                            style = GlassButtonStyle.Danger,
                            shape = AdeRadii.Chip,
                            minHeight = 36.dp,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.BugReport,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(
                                text = stringResource(R.string.preview_send_error_to_agent),
                                style = MaterialTheme.typography.labelLarge,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PreviewWaitingOverlay(
    targetUrl: String,
    onRetry: () -> Unit,
) {
    val colors = AdeTheme.colors
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.canvasElevated)
            .drawBehind {
                val maxDim = maxOf(size.width, size.height).coerceAtLeast(1f)
                drawCircle(
                    brush = Brush.radialGradient(
                        colors = listOf(colors.ambientSecondary, Color.Transparent),
                        center = Offset(size.width * 0.5f, size.height * 0.34f),
                        radius = maxDim * 0.58f,
                    ),
                    radius = maxDim * 0.58f,
                    center = Offset(size.width * 0.5f, size.height * 0.34f),
                )
                drawCircle(
                    brush = Brush.radialGradient(
                        colors = listOf(colors.ambientPrimary, Color.Transparent),
                        center = Offset(size.width * 0.25f, size.height * 0.78f),
                        radius = maxDim * 0.45f,
                    ),
                    radius = maxDim * 0.45f,
                    center = Offset(size.width * 0.25f, size.height * 0.78f),
                )
            }
            .verticalScroll(rememberScrollState())
            .padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        DoubleBezelCard(
            modifier = Modifier.widthIn(max = 420.dp),
            innerColor = colors.surface,
            tone = GlassTone.Info,
            shadowElevation = 10.dp,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp, vertical = 26.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                // Concentric Liquid Glass globe/preview emblem
                LiquidGlassSurface(
                    modifier = Modifier.size(70.dp),
                    shape = CircleShape,
                    thickness = GlassThickness.Regular,
                    tone = GlassTone.Info,
                    shadowElevation = 6.dp,
                    contentAlignment = Alignment.Center,
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.Web,
                        tileColor = colors.tileTeal,
                        size = 44.dp,
                        iconSize = 24.dp,
                    )
                }

                CapabilityBadge(
                    label = stringResource(R.string.preview_local_badge),
                    containerColor = colors.accentSubtle,
                    contentColor = colors.accent,
                    borderColor = colors.accent.copy(alpha = 0.30f),
                )

                Text(
                    text = stringResource(R.string.preview_waiting_title),
                    style = MaterialTheme.typography.titleLarge,
                    color = colors.textPrimary,
                    textAlign = TextAlign.Center,
                )

                Text(
                    text = stringResource(R.string.preview_waiting_subtitle),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                    textAlign = TextAlign.Center,
                )

                // Monospaced target URL glass pill
                LiquidGlassSurface(
                    shape = AdeRadii.Chip,
                    thickness = GlassThickness.Thin,
                    refractedSheen = false,
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 7.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        StatusDot(color = colors.amber, size = 6.5.dp, glow = true)
                        Text(
                            text = targetUrl,
                            style = AdeCodeTextStyles.InlineCode,
                            color = colors.textPrimary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }

                Spacer(modifier = Modifier.height(2.dp))

                LiquidGlassButton(
                    onClick = onRetry,
                    style = GlassButtonStyle.Primary,
                    shape = AdeRadii.Chip,
                    minHeight = 44.dp,
                    contentPadding = PaddingValues(horizontal = 20.dp, vertical = 10.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Refresh,
                        contentDescription = null,
                        modifier = Modifier.size(17.dp),
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    Text(
                        text = stringResource(R.string.preview_retry_connection),
                        style = MaterialTheme.typography.labelLarge,
                    )
                }
            }
        }
    }
}
