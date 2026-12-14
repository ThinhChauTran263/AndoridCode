package dev.androidcode.app.presentation.panels

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color as AndroidColor
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.NavigateBefore
import androidx.compose.material.icons.automirrored.rounded.NavigateNext
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.ZoomIn
import androidx.compose.material.icons.rounded.ZoomOut
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.androidcode.app.R
import dev.androidcode.app.data.storage.SafProjectTransfer
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.AppleIconTile
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.DoubleBezelCard
import dev.androidcode.app.designsystem.GlassButtonStyle
import dev.androidcode.app.designsystem.GlassHairlineDivider
import dev.androidcode.app.designsystem.GlassThickness
import dev.androidcode.app.designsystem.GlassTone
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.LiquidGlassBackdrop
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassChip
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.designsystem.LiquidGlassTextField
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.catalog.BuiltinPluginsCatalog
import dev.androidcode.app.domain.document.DocumentParsers
import dev.androidcode.app.domain.document.SlideCardData
import dev.androidcode.app.domain.document.SpreadsheetTableData
import dev.androidcode.app.presentation.chat.StreamingMarkdownBody
import dev.androidcode.app.presentation.web.safeDestroyWebView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileInputStream

/**
 * Full-screen native on-device Document & Artifact Viewer supporting:
 * - PDF (`.pdf`) via Android SDK [PdfRenderer] with page navigation & pinch/button zoom
 * - Spreadsheets (`.csv`, `.tsv`, `.xlsx`) via pure-Kotlin RFC-4180 & OOXML parsers
 * - Documents (`.docx`, `.md`, `.txt`) via pure-Kotlin OOXML extractor + Markdown reader
 * - Presentations (`.pptx`) via pure-Kotlin slide deck extractor with 16:9 card viewer
 * - Interactive Web / Charts / Prototypes (`.html`, `.htm`, `.svg`) via hardened sandboxed [WebView]
 */
@Composable
fun DocumentViewerSheet(
    workspaceRootPath: String,
    relativePath: String,
    onClose: () -> Unit,
    onOpenInCodeEditor: ((String) -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    BackHandler(enabled = true) { onClose() }

    val fileName = remember(relativePath) { relativePath.substringAfterLast('/', relativePath) }
    val ext = remember(relativePath) { BuiltinPluginsCatalog.extensionOf(relativePath) }
    val (tileIcon, tileColor) = documentExtensionVisual(ext, colors)
    val isBinary = remember(ext) { BuiltinPluginsCatalog.isBinaryDocumentPath(relativePath) }

    val resolvedFile = remember(workspaceRootPath, relativePath) {
        if (workspaceRootPath.isBlank()) {
            null
        } else {
            runCatching { SafProjectTransfer.resolveSafeChild(File(workspaceRootPath), relativePath) }.getOrNull()
        }
    }

    LiquidGlassBackdrop(modifier = modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .imePadding(),
        ) {
            // Floating Liquid Glass Viewer Header
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 8.dp),
            ) {
                LiquidGlassSurface(
                    shape = AdeRadii.FloatingDock,
                    thickness = GlassThickness.Thick,
                    shadowElevation = 6.dp,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 8.dp, vertical = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TactileIconButton(
                            icon = Icons.AutoMirrored.Rounded.ArrowBack,
                            contentDescription = stringResource(R.string.nav_back),
                            glassCircle = true,
                            onClick = onClose,
                        )
                        AppleIconTile(
                            icon = tileIcon,
                            tileColor = tileColor,
                            size = 30.dp,
                            iconSize = 17.dp,
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = fileName,
                                style = MaterialTheme.typography.titleSmall,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = relativePath,
                                style = AdeCodeTextStyles.TabularMetric,
                                color = colors.textMuted,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (ext.isNotBlank()) {
                            CapabilityBadge(
                                label = ext.uppercase(),
                                containerColor = tileColor.copy(alpha = 0.16f),
                                contentColor = tileColor,
                                borderColor = tileColor.copy(alpha = 0.35f),
                                style = AdeCodeTextStyles.TabularMetric,
                            )
                        }
                        if (!isBinary && onOpenInCodeEditor != null) {
                            TactileIconButton(
                                icon = Icons.Rounded.Code,
                                contentDescription = stringResource(R.string.viewer_open_in_code),
                                glassCircle = true,
                                iconSize = 18.dp,
                                onClick = {
                                    onClose()
                                    onOpenInCodeEditor(relativePath)
                                },
                            )
                        }
                    }
                }
            }

            // Main Viewer Viewport
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                if (resolvedFile == null || !resolvedFile.exists() || !resolvedFile.isFile) {
                    ViewerErrorCard(
                        title = stringResource(R.string.viewer_file_missing_title),
                        detail = relativePath,
                    )
                } else {
                    when (ext) {
                        "pdf" -> PdfDocumentViewer(file = resolvedFile)
                        "csv", "tsv", "xlsx" -> SpreadsheetDocumentViewer(file = resolvedFile, ext = ext)
                        "docx", "md", "markdown", "txt" -> RichDocumentViewer(file = resolvedFile, ext = ext)
                        "pptx" -> PptxDeckViewer(file = resolvedFile)
                        "html", "htm", "svg" -> HtmlSvgWebViewer(file = resolvedFile, ext = ext)
                        else -> RichDocumentViewer(file = resolvedFile, ext = "txt")
                    }
                }
            }
        }
    }
}

@Composable
private fun PdfDocumentViewer(file: File) {
    val colors = AdeTheme.colors
    var pageIndex by rememberSaveable(file.absolutePath) { mutableIntStateOf(0) }
    var pageCount by remember(file.absolutePath) { mutableIntStateOf(0) }
    var zoom by rememberSaveable(file.absolutePath) { mutableFloatStateOf(1.0f) }
    var renderedBitmap by remember(file.absolutePath) { mutableStateOf<Bitmap?>(null) }
    var errorMessage by remember(file.absolutePath) { mutableStateOf<String?>(null) }
    var loading by remember(file.absolutePath) { mutableStateOf(true) }

    val rendererHolder = remember(file.absolutePath) {
        runCatching {
            val pfd = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
            val renderer = PdfRenderer(pfd)
            Pair(pfd, renderer)
        }.onFailure { err ->
            errorMessage = err.message ?: "Unable to open PDF"
        }.getOrNull()
    }

    DisposableEffect(rendererHolder) {
        pageCount = rendererHolder?.second?.pageCount ?: 0
        onDispose {
            renderedBitmap?.recycle()
            renderedBitmap = null
            runCatching { rendererHolder?.second?.close() }
            runCatching { rendererHolder?.first?.close() }
        }
    }

    LaunchedEffect(rendererHolder, pageIndex, zoom) {
        val renderer = rendererHolder?.second ?: run {
            loading = false
            return@LaunchedEffect
        }
        if (renderer.pageCount <= 0) {
            loading = false
            return@LaunchedEffect
        }
        loading = true
        val clampedIndex = pageIndex.coerceIn(0, renderer.pageCount - 1)
        val newBitmap = withContext(Dispatchers.IO) {
            runCatching {
                renderer.openPage(clampedIndex).use { page ->
                    val baseScale = (1080f / page.width.coerceAtLeast(1)).coerceIn(1f, 3f)
                    val targetW = (page.width * baseScale * zoom).toInt().coerceIn(240, 2048)
                    val targetH = (page.height * baseScale * zoom).toInt().coerceIn(240, 2896)
                    val bmp = Bitmap.createBitmap(targetW, targetH, Bitmap.Config.ARGB_8888)
                    val canvas = Canvas(bmp)
                    canvas.drawColor(AndroidColor.WHITE)
                    page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                    bmp
                }
            }.onFailure { err ->
                errorMessage = err.message ?: "Failed to render PDF page"
            }.getOrNull()
        }
        val old = renderedBitmap
        renderedBitmap = newBitmap
        if (old != null && old !== newBitmap) {
            old.recycle()
        }
        loading = false
    }

    if (errorMessage != null) {
        ViewerErrorCard(title = stringResource(R.string.viewer_parse_error), detail = errorMessage.orEmpty())
        return
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .clip(AdeRadii.Card)
                .background(colors.canvasElevated)
                .border(1.dp, colors.hairlineBorder, AdeRadii.Card)
                .pointerInput(Unit) {
                    detectTransformGestures { _, _, gestureZoom, _ ->
                        if (gestureZoom != 1f) {
                            zoom = (zoom * gestureZoom).coerceIn(0.75f, 2.5f)
                        }
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            val bmp = renderedBitmap
            if (bmp != null && !bmp.isRecycled) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState())
                        .horizontalScroll(rememberScrollState())
                        .padding(12.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Image(
                        bitmap = bmp.asImageBitmap(),
                        contentDescription = stringResource(
                            R.string.viewer_page_counter,
                            (pageIndex + 1).coerceAtMost(pageCount.coerceAtLeast(1)),
                            pageCount.coerceAtLeast(1),
                        ),
                        contentScale = ContentScale.Fit,
                        modifier = Modifier
                            .clip(AdeRadii.InnerControl)
                            .border(0.75.dp, colors.hairlineBorder, AdeRadii.InnerControl),
                    )
                }
            }
            if (loading) {
                CircularProgressIndicator(color = colors.accent, modifier = Modifier.size(28.dp))
            }
        }

        // Page & Zoom Liquid Glass Footer
        LiquidGlassSurface(
            shape = AdeRadii.FloatingDock,
            thickness = GlassThickness.Thick,
            shadowElevation = 6.dp,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 8.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TactileIconButton(
                    icon = Icons.AutoMirrored.Rounded.NavigateBefore,
                    contentDescription = stringResource(R.string.viewer_prev_page),
                    enabled = pageIndex > 0,
                    glassCircle = true,
                    onClick = { pageIndex = (pageIndex - 1).coerceAtLeast(0) },
                )
                CapabilityBadge(
                    label = stringResource(
                        R.string.viewer_page_counter,
                        if (pageCount == 0) 0 else pageIndex + 1,
                        pageCount,
                    ),
                    containerColor = colors.elevated,
                    contentColor = colors.textPrimary,
                    style = AdeCodeTextStyles.TabularMetric,
                )
                TactileIconButton(
                    icon = Icons.AutoMirrored.Rounded.NavigateNext,
                    contentDescription = stringResource(R.string.viewer_next_page),
                    enabled = pageIndex + 1 < pageCount,
                    glassCircle = true,
                    onClick = { pageIndex = (pageIndex + 1).coerceAtMost((pageCount - 1).coerceAtLeast(0)) },
                )
                Spacer(modifier = Modifier.width(8.dp))
                TactileIconButton(
                    icon = Icons.Rounded.ZoomOut,
                    contentDescription = stringResource(R.string.viewer_zoom_out),
                    enabled = zoom > 0.76f,
                    glassCircle = true,
                    onClick = { zoom = (zoom - 0.25f).coerceIn(0.75f, 2.5f) },
                )
                CapabilityBadge(
                    label = "${(zoom * 100).toInt()}%",
                    containerColor = colors.accentSubtle,
                    contentColor = colors.accent,
                    style = AdeCodeTextStyles.TabularMetric,
                )
                TactileIconButton(
                    icon = Icons.Rounded.ZoomIn,
                    contentDescription = stringResource(R.string.viewer_zoom_in),
                    enabled = zoom < 2.49f,
                    glassCircle = true,
                    onClick = { zoom = (zoom + 0.25f).coerceIn(0.75f, 2.5f) },
                )
            }
        }
    }
}

@Composable
private fun SpreadsheetDocumentViewer(file: File, ext: String) {
    val colors = AdeTheme.colors
    var table by remember(file.absolutePath) { mutableStateOf<SpreadsheetTableData?>(null) }
    var errorMessage by remember(file.absolutePath) { mutableStateOf<String?>(null) }
    var filterQuery by rememberSaveable(file.absolutePath) { mutableStateOf("") }

    LaunchedEffect(file.absolutePath, ext) {
        val loaded = withContext(Dispatchers.IO) {
            runCatching {
                when (ext) {
                    "xlsx" -> FileInputStream(file).use { DocumentParsers.parseXlsx(it) }
                    "tsv" -> DocumentParsers.parseTsv(file.readText(Charsets.UTF_8), sheetName = file.name)
                    else -> DocumentParsers.parseCsv(file.readText(Charsets.UTF_8), sheetName = file.name)
                }
            }
        }
        loaded
            .onSuccess { table = it }
            .onFailure { errorMessage = it.message ?: "Failed to parse spreadsheet" }
    }

    if (errorMessage != null) {
        ViewerErrorCard(title = stringResource(R.string.viewer_parse_error), detail = errorMessage.orEmpty())
        return
    }
    val data = table
    if (data == null) {
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(color = colors.accent, modifier = Modifier.size(28.dp))
        }
        return
    }

    val filteredRows = remember(data.rows, filterQuery) {
        val q = filterQuery.trim().lowercase()
        if (q.isEmpty()) data.rows else data.rows.filter { row ->
            row.any { it.lowercase().contains(q) }
        }
    }
    val hScroll = rememberScrollState()

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LiquidGlassTextField(
                value = filterQuery,
                onValueChange = { filterQuery = it },
                placeholder = stringResource(R.string.viewer_filter_rows_placeholder),
                leadingIcon = {
                    Icon(
                        imageVector = Icons.Rounded.Search,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                },
                singleLine = true,
                shape = AdeRadii.Chip,
                modifier = Modifier.weight(1f),
            )
            CapabilityBadge(
                label = stringResource(R.string.viewer_sheet_stats, filteredRows.size, data.columnCount),
                containerColor = colors.emeraldContainer,
                contentColor = colors.okText,
                style = AdeCodeTextStyles.TabularMetric,
            )
        }

        if (data.headers.isEmpty()) {
            ViewerErrorCard(title = stringResource(R.string.viewer_empty_document), detail = file.name)
        } else {
            DoubleBezelCard(
                innerColor = colors.surface,
                shadowElevation = 4.dp,
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                // Header row synchronized with horizontal scroll
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(colors.elevated)
                        .horizontalScroll(hScroll),
                ) {
                    Box(
                        modifier = Modifier
                            .width(44.dp)
                            .border(0.5.dp, colors.subtleBorder)
                            .padding(horizontal = 6.dp, vertical = 9.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = "#",
                            style = AdeCodeTextStyles.TabularMetric,
                            color = colors.textMuted,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                    for (header in data.headers) {
                        Box(
                            modifier = Modifier
                                .width(136.dp)
                                .border(0.5.dp, colors.subtleBorder)
                                .padding(horizontal = 10.dp, vertical = 9.dp),
                        ) {
                            Text(
                                text = header.ifBlank { "—" },
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.SemiBold,
                                color = colors.accent,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                GlassHairlineDivider()

                LazyColumn(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                ) {
                    itemsIndexed(filteredRows) { rowIdx, row ->
                        val rowBg = if (rowIdx % 2 == 1) {
                            colors.elevated.copy(alpha = 0.45f)
                        } else {
                            Color.Transparent
                        }
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(rowBg)
                                .horizontalScroll(hScroll),
                        ) {
                            Box(
                                modifier = Modifier
                                    .width(44.dp)
                                    .border(0.5.dp, colors.subtleBorder)
                                    .padding(horizontal = 6.dp, vertical = 8.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Text(
                                    text = "${rowIdx + 1}",
                                    style = AdeCodeTextStyles.TabularMetric,
                                    color = colors.textMuted,
                                )
                            }
                            for (colIdx in 0 until data.headers.size) {
                                val cellVal = row.getOrNull(colIdx).orEmpty()
                                Box(
                                    modifier = Modifier
                                        .width(136.dp)
                                        .border(0.5.dp, colors.subtleBorder)
                                        .padding(horizontal = 10.dp, vertical = 8.dp),
                                ) {
                                    Text(
                                        text = cellVal,
                                        style = AdeCodeTextStyles.TabularMetric,
                                        color = colors.textPrimary,
                                        maxLines = 2,
                                        overflow = TextOverflow.Ellipsis,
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

@Composable
private fun RichDocumentViewer(file: File, ext: String) {
    val colors = AdeTheme.colors
    val clipboard = LocalClipboardManager.current
    var content by remember(file.absolutePath) { mutableStateOf<String?>(null) }
    var errorMessage by remember(file.absolutePath) { mutableStateOf<String?>(null) }

    LaunchedEffect(file.absolutePath, ext) {
        val loaded = withContext(Dispatchers.IO) {
            runCatching {
                when (ext) {
                    "docx" -> FileInputStream(file).use { DocumentParsers.parseDocx(it).markdown }
                    else -> file.readText(Charsets.UTF_8).take(200_000)
                }
            }
        }
        loaded
            .onSuccess { content = it }
            .onFailure { errorMessage = it.message ?: "Failed to read document" }
    }

    if (errorMessage != null) {
        ViewerErrorCard(title = stringResource(R.string.viewer_parse_error), detail = errorMessage.orEmpty())
        return
    }
    val text = content
    if (text == null) {
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(color = colors.accent, modifier = Modifier.size(28.dp))
        }
        return
    }
    if (text.isBlank()) {
        ViewerErrorCard(title = stringResource(R.string.viewer_empty_document), detail = file.name)
        return
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.End,
        ) {
            LiquidGlassChip(
                label = stringResource(R.string.viewer_copy_text),
                selected = false,
                leadingIcon = Icons.Rounded.ContentCopy,
                compact = true,
                onClick = { clipboard.setText(AnnotatedString(text)) },
            )
        }
        HairlineCard(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
        ) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(16.dp),
            ) {
                if (ext == "docx" || ext == "md" || ext == "markdown") {
                    StreamingMarkdownBody(markdown = text)
                } else {
                    Text(
                        text = text,
                        style = AdeCodeTextStyles.CodeBlock,
                        color = colors.textPrimary,
                    )
                }
            }
        }
    }
}

@Composable
private fun PptxDeckViewer(file: File) {
    val colors = AdeTheme.colors
    var slides by remember(file.absolutePath) { mutableStateOf<List<SlideCardData>?>(null) }
    var activeIndex by rememberSaveable(file.absolutePath) { mutableIntStateOf(0) }
    var errorMessage by remember(file.absolutePath) { mutableStateOf<String?>(null) }

    LaunchedEffect(file.absolutePath) {
        val loaded = withContext(Dispatchers.IO) {
            runCatching {
                FileInputStream(file).use { DocumentParsers.parsePptx(it) }
            }
        }
        loaded
            .onSuccess { slides = it }
            .onFailure { errorMessage = it.message ?: "Failed to parse presentation" }
    }

    if (errorMessage != null) {
        ViewerErrorCard(title = stringResource(R.string.viewer_parse_error), detail = errorMessage.orEmpty())
        return
    }
    val deck = slides
    if (deck == null) {
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(color = colors.accent, modifier = Modifier.size(28.dp))
        }
        return
    }
    if (deck.isEmpty()) {
        ViewerErrorCard(title = stringResource(R.string.viewer_empty_document), detail = file.name)
        return
    }

    val safeIdx = activeIndex.coerceIn(0, deck.lastIndex)
    val slide = deck[safeIdx]

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        // 16:9 Slide Card Stage
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentAlignment = Alignment.Center,
        ) {
            DoubleBezelCard(
                tone = GlassTone.Accent,
                innerColor = colors.surface,
                shadowElevation = 8.dp,
                modifier = Modifier
                    .widthIn(max = 720.dp)
                    .fillMaxWidth()
                    .aspectRatio(16f / 10f, matchHeightConstraintsFirst = false),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState())
                        .padding(18.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        CapabilityBadge(
                            label = stringResource(R.string.viewer_slide_counter, safeIdx + 1, deck.size),
                            containerColor = colors.amberContainer,
                            contentColor = colors.warnText,
                            style = AdeCodeTextStyles.TabularMetric,
                        )
                    }
                    Text(
                        text = slide.title,
                        style = MaterialTheme.typography.titleLarge,
                        fontWeight = FontWeight.Bold,
                        color = colors.textPrimary,
                    )
                    GlassHairlineDivider()
                    for (bullet in slide.bullets) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.Top,
                        ) {
                            Box(
                                modifier = Modifier
                                    .padding(top = 7.dp)
                                    .size(6.dp)
                                    .clip(CircleShape)
                                    .background(colors.accent),
                            )
                            Text(
                                text = bullet,
                                style = MaterialTheme.typography.bodyMedium,
                                color = colors.textSecondary,
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
            }
        }

        // Slide Index Strip + Prev/Next Controls
        LiquidGlassSurface(
            shape = AdeRadii.FloatingDock,
            thickness = GlassThickness.Thick,
            shadowElevation = 6.dp,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TactileIconButton(
                    icon = Icons.AutoMirrored.Rounded.NavigateBefore,
                    contentDescription = stringResource(R.string.viewer_prev_page),
                    enabled = safeIdx > 0,
                    glassCircle = true,
                    onClick = { activeIndex = (safeIdx - 1).coerceAtLeast(0) },
                )
                Row(
                    modifier = Modifier
                        .weight(1f)
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    deck.forEachIndexed { idx, _ ->
                        LiquidGlassChip(
                            label = "${idx + 1}",
                            selected = idx == safeIdx,
                            compact = true,
                            onClick = { activeIndex = idx },
                        )
                    }
                }
                TactileIconButton(
                    icon = Icons.AutoMirrored.Rounded.NavigateNext,
                    contentDescription = stringResource(R.string.viewer_next_page),
                    enabled = safeIdx + 1 < deck.size,
                    glassCircle = true,
                    onClick = { activeIndex = (safeIdx + 1).coerceAtMost(deck.lastIndex) },
                )
            }
        }
    }
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
private fun HtmlSvgWebViewer(file: File, ext: String) {
    val colors = AdeTheme.colors
    var rawSource by remember(file.absolutePath) { mutableStateOf<String?>(null) }
    var showSource by rememberSaveable(file.absolutePath) { mutableStateOf(false) }
    var webViewGeneration by remember { mutableIntStateOf(0) }
    var errorMessage by remember(file.absolutePath) { mutableStateOf<String?>(null) }

    LaunchedEffect(file.absolutePath) {
        val loaded = withContext(Dispatchers.IO) {
            runCatching { file.readText(Charsets.UTF_8).take(512_000) }
        }
        loaded
            .onSuccess { rawSource = it }
            .onFailure { errorMessage = it.message ?: "Failed to read HTML/SVG file" }
    }

    if (errorMessage != null) {
        ViewerErrorCard(title = stringResource(R.string.viewer_parse_error), detail = errorMessage.orEmpty())
        return
    }
    val source = rawSource
    if (source == null) {
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(color = colors.accent, modifier = Modifier.size(28.dp))
        }
        return
    }

    val htmlPayload = remember(source, ext, colors.isDark) {
        if (ext == "svg") {
            DocumentParsers.buildSvgHtmlWrapper(source, colors.isDark)
        } else {
            source
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LiquidGlassChip(
                label = stringResource(if (showSource) R.string.viewer_mode_preview else R.string.viewer_mode_source),
                selected = showSource,
                leadingIcon = if (showSource) Icons.Rounded.Visibility else Icons.Rounded.Code,
                compact = true,
                onClick = { showSource = !showSource },
            )
            TactileIconButton(
                icon = Icons.Rounded.Refresh,
                contentDescription = stringResource(R.string.preview_reload),
                glassCircle = true,
                iconSize = 18.dp,
                onClick = { webViewGeneration++ },
            )
        }

        if (showSource) {
            HairlineCard(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                Text(
                    text = source,
                    style = AdeCodeTextStyles.CodeBlock,
                    color = colors.textPrimary,
                    modifier = Modifier
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState())
                        .horizontalScroll(rememberScrollState())
                        .padding(14.dp),
                )
            }
        } else {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .clip(AdeRadii.Card)
                    .background(if (colors.isDark) colors.canvasElevated else colors.surface)
                    .border(1.dp, colors.hairlineBorder, AdeRadii.Card),
            ) {
                key(webViewGeneration, htmlPayload.hashCode()) {
                    AndroidView(
                        modifier = Modifier.fillMaxSize(),
                        factory = { ctx ->
                            WebView(ctx).apply {
                                setBackgroundColor(AndroidColor.TRANSPARENT)
                                settings.apply {
                                    javaScriptEnabled = true
                                    domStorageEnabled = false
                                    allowFileAccess = false
                                    allowContentAccess = false
                                    @Suppress("DEPRECATION")
                                    allowFileAccessFromFileURLs = false
                                    @Suppress("DEPRECATION")
                                    allowUniversalAccessFromFileURLs = false
                                    builtInZoomControls = true
                                    displayZoomControls = false
                                    loadWithOverviewMode = true
                                    useWideViewPort = true
                                    mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                                }
                                webViewClient = object : WebViewClient() {
                                    override fun shouldOverrideUrlLoading(
                                        view: WebView?,
                                        request: WebResourceRequest?,
                                    ): Boolean {
                                        val url = request?.url?.toString().orEmpty()
                                        return !(url.startsWith("https://androidcode.local/") || url == "about:blank")
                                    }

                                    override fun onRenderProcessGone(
                                        view: WebView?,
                                        detail: RenderProcessGoneDetail?,
                                    ): Boolean {
                                        webViewGeneration++
                                        return true
                                    }
                                }
                                loadDataWithBaseURL(
                                    "https://androidcode.local/",
                                    htmlPayload,
                                    "text/html",
                                    "UTF-8",
                                    null,
                                )
                            }
                        },
                        onRelease = { view -> safeDestroyWebView(view) },
                    )
                }
            }
        }
    }
}

@Composable
private fun ViewerErrorCard(
    title: String,
    detail: String,
) {
    val colors = AdeTheme.colors
    Box(
        modifier = Modifier
            .fillMaxSize()
            .padding(20.dp),
        contentAlignment = Alignment.Center,
    ) {
        HairlineCard(
            modifier = Modifier
                .widthIn(max = 420.dp)
                .fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(20.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                AppleIconTile(
                    icon = Icons.Rounded.ErrorOutline,
                    tileColor = colors.tileAmber,
                    size = 40.dp,
                    iconSize = 22.dp,
                )
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.textPrimary,
                    textAlign = TextAlign.Center,
                )
                if (detail.isNotBlank()) {
                    Text(
                        text = detail,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                        textAlign = TextAlign.Center,
                    )
                }
            }
        }
    }
}
