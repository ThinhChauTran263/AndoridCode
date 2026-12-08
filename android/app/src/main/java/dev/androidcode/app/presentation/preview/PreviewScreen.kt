package dev.androidcode.app.presentation.preview

import android.annotation.SuppressLint
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.webkit.ConsoleMessage
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.BugReport
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.CapabilityBadge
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
    var urlDraft by rememberSaveable(state.previewUrl) { mutableStateOf(state.previewUrl) }
    var invalidUrlError by remember { mutableStateOf(false) }
    var consoleOpen by rememberSaveable { mutableStateOf(false) }
    var webViewRef by remember { mutableStateOf<WebView?>(null) }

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

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(AdeTheme.colors.canvas),
    ) {
        // Detected Loopback Dev Server Port Chips
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(AdeTheme.colors.surface)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 10.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (state.devServerPorts.isEmpty()) {
                Text(
                    text = stringResource(R.string.preview_no_ports),
                    style = MaterialTheme.typography.bodySmall,
                    color = AdeTheme.colors.textMuted,
                    modifier = Modifier.padding(vertical = 4.dp),
                )
            } else {
                for (endpoint in state.devServerPorts) {
                    FilterChip(
                        selected = state.previewUrl == endpoint.url,
                        onClick = {
                            urlDraft = endpoint.url
                            invalidUrlError = false
                            if (onUpdateUrl(endpoint.url)) {
                                webViewRef?.loadUrl(endpoint.url)
                            }
                        },
                        label = {
                            Text(
                                text = "${endpoint.label.ifBlank { "localhost" }}:${endpoint.port}",
                                style = AdeCodeTextStyles.TabularMetric,
                            )
                        },
                    )
                }
            }
        }

        // URL Bar + Reload + Open in Chrome
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(AdeTheme.colors.surface)
                .padding(horizontal = 10.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            OutlinedTextField(
                value = urlDraft,
                onValueChange = {
                    urlDraft = it
                    invalidUrlError = false
                },
                placeholder = { Text(stringResource(R.string.preview_url_placeholder)) },
                textStyle = AdeCodeTextStyles.InlineCode,
                singleLine = true,
                shape = AdeRadii.Card,
                modifier = Modifier.weight(1f),
            )
            OutlinedButton(
                onClick = {
                    if (onUpdateUrl(urlDraft)) {
                        invalidUrlError = false
                        webViewRef?.loadUrl(urlDraft.trim())
                    } else {
                        invalidUrlError = true
                    }
                },
                shape = AdeRadii.InnerControl,
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 10.dp),
            ) {
                Text(stringResource(R.string.preview_go))
            }
            TactileIconButton(
                icon = Icons.Rounded.Refresh,
                contentDescription = stringResource(R.string.preview_reload),
                onClick = { webViewRef?.reload() },
            )
            TactileIconButton(
                icon = Icons.AutoMirrored.Rounded.OpenInNew,
                contentDescription = stringResource(R.string.preview_open_chrome),
                onClick = {
                    if (AdeViewModel.isLoopbackUrl(state.previewUrl)) {
                        runCatching {
                            context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(state.previewUrl)))
                        }
                    }
                },
            )
        }

        if (invalidUrlError) {
            Text(
                text = stringResource(R.string.preview_loopback_only_error),
                style = MaterialTheme.typography.labelMedium,
                color = AdeTheme.colors.coral,
                modifier = Modifier
                    .fillMaxWidth()
                    .background(AdeTheme.colors.coralContainer)
                    .padding(horizontal = 12.dp, vertical = 6.dp),
            )
        }
        HorizontalDivider(color = AdeTheme.colors.hairlineBorder)

        // Hardened Loopback WebView
        AndroidView(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            factory = { ctx ->
                WebView(ctx).apply {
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

        // Console Drawer Bar + 1-Tap "Send error to Agent"
        HorizontalDivider(color = AdeTheme.colors.hairlineBorder)
        val latestError = remember(state.previewConsoleEntries) {
            state.previewConsoleEntries.lastOrNull { it.level == "error" || it.level == "http_error" }
        }
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(AdeTheme.colors.surface)
                .padding(horizontal = 10.dp, vertical = 6.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedButton(
                onClick = { consoleOpen = !consoleOpen },
                shape = AdeRadii.InnerControl,
                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Terminal,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(6.dp))
                Text(
                    text = stringResource(R.string.preview_console_toggle, state.previewConsoleEntries.size),
                    style = AdeCodeTextStyles.TabularMetric,
                )
            }

            if (latestError != null) {
                Button(
                    onClick = { onSendErrorToAgent(latestError) },
                    shape = AdeRadii.InnerControl,
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.BugReport,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(stringResource(R.string.preview_send_error_to_agent))
                }
            }
        }

        AnimatedVisibility(visible = consoleOpen) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 220.dp)
                    .background(AdeTheme.colors.codeBackground)
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = stringResource(R.string.preview_console_toggle, state.previewConsoleEntries.size),
                        style = AdeCodeTextStyles.TabularMetric,
                        color = AdeTheme.colors.textMuted,
                    )
                    TextButton(onClick = onClearConsole) {
                        Text(stringResource(R.string.preview_console_clear))
                    }
                }
                if (state.previewConsoleEntries.isEmpty()) {
                    Text(
                        text = stringResource(R.string.preview_console_empty),
                        style = MaterialTheme.typography.bodySmall,
                        color = AdeTheme.colors.textMuted,
                    )
                } else {
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        items(state.previewConsoleEntries, key = { it.id }) { entry ->
                            val isErr = entry.level == "error" || entry.level == "http_error"
                            val color = when (entry.level) {
                                "error", "http_error" -> AdeTheme.colors.coral
                                "warn" -> AdeTheme.colors.amber
                                else -> MaterialTheme.colorScheme.onSurface
                            }
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(AdeRadii.InnerControl)
                                    .background(AdeTheme.colors.surface)
                                    .border(1.dp, AdeTheme.colors.subtleBorder, AdeRadii.InnerControl)
                                    .padding(8.dp),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                        CapabilityBadge(
                                            label = entry.level.uppercase(),
                                            contentColor = color,
                                        )
                                        if (entry.sourceUrl.isNotBlank()) {
                                            Text(
                                                text = "${entry.sourceUrl}:${entry.lineNumber}",
                                                style = AdeCodeTextStyles.TabularMetric,
                                                color = AdeTheme.colors.textMuted,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                    }
                                    Text(
                                        text = entry.message,
                                        style = AdeCodeTextStyles.CodeBlock,
                                        color = color,
                                        maxLines = 3,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                                if (isErr) {
                                    TextButton(onClick = { onSendErrorToAgent(entry) }) {
                                        Text(stringResource(R.string.preview_send_error_to_agent))
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
