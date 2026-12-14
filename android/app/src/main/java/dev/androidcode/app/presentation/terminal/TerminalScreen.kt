package dev.androidcode.app.presentation.terminal

import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.StopCircle
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.TextDecrease
import androidx.compose.material.icons.rounded.TextIncrease
import androidx.compose.material.icons.rounded.VerticalAlignBottom
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.terminal.ExternalFdTerminalSession
import dev.androidcode.terminal.TerminalCanvasView
import dev.androidcode.terminal.TerminalSpecialKey
import java.util.Locale
import kotlin.math.roundToInt

/**
 * Monochrome obsidian palette aligned 1:1 with ZCode's modern dark/light Web UI.
 * Avoids legacy teal glass gradients, glows, and oversized floating capsules.
 */
private data class TerminalPalette(
    val surface: Color,
    val chrome: Color,
    val elevated: Color,
    val canvas: Color,
    val border: Color,
    val keyBorder: Color,
    val textPrimary: Color,
    val textMuted: Color,
    val accent: Color,
    val danger: Color,
    val latchedBg: Color,
    val latchedFg: Color,
    val canvasTextPrimary: Color,
    val canvasTextMuted: Color,
)

private val DarkTerminalPalette = TerminalPalette(
    surface = Color(0xFF161616),
    chrome = Color(0xFF1C1C1E),
    elevated = Color(0xFF262629),
    canvas = Color(0xFF0D0D0F),
    border = Color(0xFF2C2C30),
    keyBorder = Color(0xFF323236),
    textPrimary = Color(0xFFF2F2F2),
    textMuted = Color(0xFF8E8E93),
    accent = Color(0xFF38BDF8),
    danger = Color(0xFFEF4444),
    latchedBg = Color(0xFFF2F2F2),
    latchedFg = Color(0xFF161616),
    canvasTextPrimary = Color(0xFFF2F2F2),
    canvasTextMuted = Color(0xFF8E8E93),
)

private val LightTerminalPalette = TerminalPalette(
    surface = Color(0xFFF8F8F8),
    chrome = Color(0xFFFFFFFF),
    elevated = Color(0xFFEFEFF1),
    canvas = Color(0xFF121316),
    border = Color(0xFFE2E2E6),
    keyBorder = Color(0xFFD4D4D8),
    textPrimary = Color(0xFF161616),
    textMuted = Color(0xFF6B7280),
    accent = Color(0xFF0284C7),
    danger = Color(0xFFDC2626),
    latchedBg = Color(0xFF161616),
    latchedFg = Color(0xFFFFFFFF),
    canvasTextPrimary = Color(0xFFF2F2F2),
    canvasTextMuted = Color(0xFF9CA3AF),
)

private val TabShape = RoundedCornerShape(8.dp)
private val KeyShape = RoundedCornerShape(8.dp)
private val FieldShape = RoundedCornerShape(8.dp)
private val ActionButtonShape = RoundedCornerShape(8.dp)

@Composable
fun TerminalScreen(
    state: AdeUiState,
    sessionProvider: (String) -> ExternalFdTerminalSession?,
    onCreateTab: () -> Unit,
    onSelectTab: (String) -> Unit,
    onCloseTab: (String) -> Unit,
    onSendSignal: (String, Int) -> Unit,
    onOpenPreviewUrl: (String) -> Unit = {},
    onFontSizeChanged: (Float) -> Unit = {},
    onBack: (() -> Unit)? = null,
    onClose: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val density = LocalDensity.current
    val clipboard = LocalClipboardManager.current
    val isDark = AdeTheme.colors.isDark
    val palette = if (isDark) DarkTerminalPalette else LightTerminalPalette

    var ctrlSticky by remember { mutableStateOf(false) }
    var altSticky by remember { mutableStateOf(false) }
    var fontSizeSp by rememberSaveable { mutableFloatStateOf(state.terminalFontSizeSp) }
    var autoSpawned by rememberSaveable { mutableStateOf(false) }
    var searchOpen by rememberSaveable { mutableStateOf(false) }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var searchMatchIndex by remember { mutableIntStateOf(0) }
    var optionsMenuOpen by remember { mutableStateOf(false) }
    var terminalViewRef by remember { mutableStateOf<TerminalCanvasView?>(null) }

    BackHandler(enabled = searchOpen) {
        searchOpen = false
        searchQuery = ""
        terminalViewRef?.clearSearchHighlight()
    }

    LaunchedEffect(state.terminalFontSizeSp) {
        if (fontSizeSp != state.terminalFontSizeSp) {
            fontSizeSp = state.terminalFontSizeSp
            terminalViewRef?.setFontSizeSp(fontSizeSp)
        }
    }

    LaunchedEffect(state.activeWorkspaceId, state.terminalTabs.isEmpty()) {
        if (!autoSpawned && state.activeWorkspaceId.isNotBlank() && state.terminalTabs.isEmpty()) {
            autoSpawned = true
            onCreateTab()
        }
    }

    val activeTab = remember(state.terminalTabs, state.activePtyId) {
        state.terminalTabs.firstOrNull { it.ptyId == state.activePtyId }
            ?: state.terminalTabs.firstOrNull()
    }
    val activeSession = remember(activeTab?.ptyId) {
        activeTab?.ptyId?.let(sessionProvider)
    }
    val revision by (activeSession?.revision?.collectAsState() ?: remember { mutableStateOf(0L) })

    LaunchedEffect(revision, activeSession) {
        terminalViewRef?.refreshFromSession()
    }

    LaunchedEffect(activeTab?.ptyId, searchOpen) {
        if (!searchOpen) {
            terminalViewRef?.requestFocus()
        }
    }

    // Live scrollback search matches computed cleanly from TerminalSnapshot
    val searchMatches = remember(searchOpen, searchQuery, revision, activeSession) {
        val q = searchQuery.trim()
        if (!searchOpen || q.isEmpty() || activeSession == null) {
            emptyList()
        } else {
            activeSession.snapshot().lines.mapIndexedNotNull { idx, row ->
                val text = row.toPlainText()
                if (text.contains(q, ignoreCase = true)) idx to text else null
            }
        }
    }
    LaunchedEffect(searchMatches.size) {
        searchMatchIndex = if (searchMatches.isEmpty()) 0 else searchMatchIndex.coerceIn(0, searchMatches.lastIndex)
    }
    LaunchedEffect(searchOpen, searchQuery, searchMatchIndex, terminalViewRef) {
        val view = terminalViewRef ?: return@LaunchedEffect
        if (searchOpen && searchQuery.isNotBlank()) {
            view.setSearchQuery(searchQuery.trim(), searchMatchIndex)
        } else {
            view.clearSearchHighlight()
        }
    }

    val gridDimensions = remember(revision, activeSession) {
        val snap = activeSession?.snapshot()
        if (snap != null && snap.cols > 0 && snap.rows > 0) {
            "${snap.cols}×${snap.rows}"
        } else {
            null
        }
    }

    val adjustFontSize: (Float) -> Unit = { delta ->
        val next = (fontSizeSp + delta).coerceIn(10f, 22f)
        fontSizeSp = next
        onFontSizeChanged(next)
        terminalViewRef?.setFontSizeSp(next)
    }

    val newTabDesc = stringResource(R.string.terminal_new_tab)
    val closeTabDesc = stringResource(R.string.terminal_close_tab)

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(palette.surface)
            .imePadding(),
    ) {
        // 1. Compact 48dp Flat Top Header (single row, 1dp bottom hairline)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .background(palette.chrome)
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (onBack != null) {
                HeaderIconButton(
                    icon = Icons.AutoMirrored.Rounded.ArrowBack,
                    contentDescription = stringResource(R.string.nav_back),
                    tint = palette.textPrimary,
                    pressedBg = palette.elevated,
                    onClick = onBack,
                )
            } else {
                Spacer(modifier = Modifier.width(8.dp))
            }

            Text(
                text = stringResource(R.string.nav_terminal),
                color = palette.textPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .weight(1f)
                    .padding(horizontal = 4.dp),
            )

            if (activeTab != null) {
                HeaderIconButton(
                    icon = Icons.Rounded.Search,
                    contentDescription = stringResource(R.string.terminal_search_toggle),
                    tint = if (searchOpen) palette.accent else palette.textMuted,
                    pressedBg = palette.elevated,
                    activeBg = if (searchOpen) palette.elevated else Color.Transparent,
                    onClick = { searchOpen = !searchOpen },
                )
                HeaderIconButton(
                    icon = Icons.Rounded.ContentCopy,
                    contentDescription = stringResource(R.string.terminal_copy_screen),
                    tint = palette.textMuted,
                    pressedBg = palette.elevated,
                    onClick = { terminalViewRef?.copyVisibleScreenToClipboard() },
                )
                HeaderIconButton(
                    icon = Icons.Rounded.StopCircle,
                    contentDescription = stringResource(R.string.terminal_send_sigint),
                    tint = palette.danger.copy(alpha = 0.88f),
                    pressedBg = palette.elevated,
                    onClick = {
                        onSendSignal(activeTab.ptyId, SIGINT)
                        activeSession?.sendModifiedChar('c', ctrl = true, alt = false)
                    },
                )
                Box {
                    HeaderIconButton(
                        icon = Icons.Rounded.MoreVert,
                        contentDescription = stringResource(R.string.terminal_more_actions),
                        tint = palette.textMuted,
                        pressedBg = palette.elevated,
                        activeBg = if (optionsMenuOpen) palette.elevated else Color.Transparent,
                        onClick = { optionsMenuOpen = true },
                    )
                    DropdownMenu(
                        expanded = optionsMenuOpen,
                        onDismissRequest = { optionsMenuOpen = false },
                        containerColor = palette.chrome,
                        shape = RoundedCornerShape(10.dp),
                        border = BorderStroke(1.dp, palette.border),
                        modifier = Modifier.widthIn(min = 216.dp),
                    ) {
                        // Inline Font Size Stepper row (A- / 13.5sp / A+)
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 12.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(
                                text = stringResource(R.string.terminal_font_size),
                                color = palette.textPrimary,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.Medium,
                                modifier = Modifier.weight(1f),
                                maxLines = 1,
                            )
                            MenuStepButton(
                                icon = Icons.Rounded.TextDecrease,
                                contentDescription = stringResource(R.string.terminal_font_smaller),
                                palette = palette,
                                onClick = { adjustFontSize(-1.5f) },
                            )
                            Text(
                                text = String.format(Locale.US, "%.1f", fontSizeSp),
                                color = palette.textMuted,
                                fontSize = 12.sp,
                                fontFamily = FontFamily.Monospace,
                                fontWeight = FontWeight.Medium,
                                maxLines = 1,
                                softWrap = false,
                                style = TextStyle(fontFeatureSettings = "tnum"),
                            )
                            MenuStepButton(
                                icon = Icons.Rounded.TextIncrease,
                                contentDescription = stringResource(R.string.terminal_font_larger),
                                palette = palette,
                                onClick = { adjustFontSize(1.5f) },
                            )
                        }
                        HorizontalDivider(thickness = 1.dp, color = palette.border)
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = stringResource(R.string.terminal_paste),
                                    color = palette.textPrimary,
                                    fontSize = 13.sp,
                                )
                            },
                            leadingIcon = {
                                Icon(
                                    imageVector = Icons.Rounded.ContentPaste,
                                    contentDescription = null,
                                    tint = palette.textMuted,
                                    modifier = Modifier.size(17.dp),
                                )
                            },
                            onClick = {
                                optionsMenuOpen = false
                                terminalViewRef?.pasteFromClipboard()
                            },
                        )
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = stringResource(R.string.terminal_clear_screen),
                                    color = palette.textPrimary,
                                    fontSize = 13.sp,
                                )
                            },
                            leadingIcon = {
                                Icon(
                                    imageVector = Icons.Rounded.CleaningServices,
                                    contentDescription = null,
                                    tint = palette.textMuted,
                                    modifier = Modifier.size(17.dp),
                                )
                            },
                            onClick = {
                                optionsMenuOpen = false
                                activeSession?.sendModifiedChar('l', ctrl = true, alt = false)
                            },
                        )
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = stringResource(R.string.terminal_scroll_bottom),
                                    color = palette.textPrimary,
                                    fontSize = 13.sp,
                                )
                            },
                            leadingIcon = {
                                Icon(
                                    imageVector = Icons.Rounded.VerticalAlignBottom,
                                    contentDescription = null,
                                    tint = palette.textMuted,
                                    modifier = Modifier.size(17.dp),
                                )
                            },
                            onClick = {
                                optionsMenuOpen = false
                                terminalViewRef?.scrollToBottom()
                            },
                        )
                    }
                }
            }

            if (onClose != null) {
                HeaderIconButton(
                    icon = Icons.Rounded.Close,
                    contentDescription = stringResource(R.string.nav_close),
                    tint = palette.textMuted,
                    pressedBg = palette.elevated,
                    onClick = onClose,
                )
            }
        }
        HairlineDivider(palette.border)

        // 2. Slim 36dp Flat Tab Strip (scrollable tabs + subtle grid dimensions + '+' button)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(36.dp)
                .background(palette.chrome)
                .padding(horizontal = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (tab in state.terminalTabs) {
                    val selected = tab.ptyId == activeTab?.ptyId
                    val dotColor = when {
                        !tab.running -> palette.danger
                        selected -> palette.accent
                        else -> palette.textMuted.copy(alpha = 0.55f)
                    }
                    Row(
                        modifier = Modifier
                            .height(28.dp)
                            .clip(TabShape)
                            .background(if (selected) palette.elevated else Color.Transparent)
                            .then(
                                if (selected) {
                                    Modifier.border(1.dp, palette.border, TabShape)
                                } else {
                                    Modifier
                                },
                            )
                            .clickable(role = Role.Tab) { onSelectTab(tab.ptyId) }
                            .padding(start = 8.dp, end = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .size(6.dp)
                                .clip(CircleShape)
                                .background(dotColor),
                        )
                        Text(
                            text = tab.title,
                            color = if (selected) palette.textPrimary else palette.textMuted,
                            fontSize = 12.sp,
                            fontFamily = FontFamily.Monospace,
                            fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            style = TextStyle(fontFeatureSettings = "tnum"),
                            modifier = Modifier.widthIn(max = 156.dp),
                        )
                        Box(
                            modifier = Modifier
                                .size(24.dp)
                                .clip(RoundedCornerShape(6.dp))
                                .clickable(role = Role.Button) { onCloseTab(tab.ptyId) },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Close,
                                contentDescription = closeTabDesc,
                                tint = palette.textMuted,
                                modifier = Modifier.size(13.dp),
                            )
                        }
                    }
                }
            }

            if (gridDimensions != null) {
                Text(
                    text = gridDimensions,
                    color = palette.textMuted.copy(alpha = 0.78f),
                    fontSize = 11.sp,
                    fontFamily = FontFamily.Monospace,
                    maxLines = 1,
                    softWrap = false,
                    style = TextStyle(fontFeatureSettings = "tnum"),
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
            }

            Box(
                modifier = Modifier
                    .size(30.dp)
                    .clip(TabShape)
                    .clickable(role = Role.Button, onClick = onCreateTab)
                    .semantics { contentDescription = newTabDesc },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Add,
                    contentDescription = null,
                    tint = palette.textPrimary,
                    modifier = Modifier.size(17.dp),
                )
            }
        }
        HairlineDivider(palette.border)

        // 3. Collapsible Inline Buffer Search Bar (only when toggled)
        AnimatedVisibility(
            visible = searchOpen && activeTab != null,
            enter = expandVertically(tween(150)) + fadeIn(tween(140)),
            exit = shrinkVertically(tween(130)) + fadeOut(tween(110)),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.chrome),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .height(36.dp)
                            .clip(FieldShape)
                            .background(palette.elevated)
                            .border(1.dp, palette.border, FieldShape)
                            .padding(horizontal = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Search,
                            contentDescription = null,
                            tint = palette.textMuted,
                            modifier = Modifier.size(15.dp),
                        )
                        Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                            if (searchQuery.isEmpty()) {
                                Text(
                                    text = stringResource(R.string.terminal_search_placeholder),
                                    color = palette.textMuted,
                                    fontSize = 13.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            BasicTextField(
                                value = searchQuery,
                                onValueChange = { searchQuery = it },
                                singleLine = true,
                                textStyle = TextStyle(
                                    color = palette.textPrimary,
                                    fontSize = 13.sp,
                                    fontFamily = FontFamily.Monospace,
                                ),
                                cursorBrush = SolidColor(palette.accent),
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        Text(
                            text = if (searchMatches.isEmpty()) {
                                stringResource(R.string.terminal_search_no_matches)
                            } else {
                                stringResource(
                                    R.string.terminal_search_matches,
                                    searchMatchIndex + 1,
                                    searchMatches.size,
                                )
                            },
                            color = if (searchMatches.isNotEmpty()) palette.accent else palette.textMuted,
                            fontSize = 11.sp,
                            fontFamily = FontFamily.Monospace,
                            maxLines = 1,
                            softWrap = false,
                            style = TextStyle(fontFeatureSettings = "tnum"),
                        )
                    }

                    HeaderIconButton(
                        icon = Icons.Rounded.KeyboardArrowUp,
                        contentDescription = stringResource(R.string.editor_find_prev),
                        tint = palette.textMuted,
                        pressedBg = palette.elevated,
                        sizeDp = 36,
                        onClick = {
                            if (searchMatches.isNotEmpty()) {
                                searchMatchIndex = (searchMatchIndex - 1 + searchMatches.size) % searchMatches.size
                            }
                        },
                    )
                    HeaderIconButton(
                        icon = Icons.Rounded.KeyboardArrowDown,
                        contentDescription = stringResource(R.string.editor_find_next),
                        tint = palette.textMuted,
                        pressedBg = palette.elevated,
                        sizeDp = 36,
                        onClick = {
                            if (searchMatches.isNotEmpty()) {
                                searchMatchIndex = (searchMatchIndex + 1) % searchMatches.size
                            }
                        },
                    )
                    HeaderIconButton(
                        icon = Icons.Rounded.Close,
                        contentDescription = stringResource(R.string.nav_close),
                        tint = palette.textMuted,
                        pressedBg = palette.elevated,
                        sizeDp = 36,
                        onClick = {
                            searchOpen = false
                            searchQuery = ""
                            terminalViewRef?.clearSearchHighlight()
                        },
                    )
                }

                val activeMatch = searchMatches.getOrNull(searchMatchIndex)
                if (activeMatch != null) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(start = 8.dp, end = 8.dp, bottom = 6.dp)
                            .clip(FieldShape)
                            .background(palette.canvas)
                            .border(1.dp, palette.border, FieldShape)
                            .clickable { clipboard.setText(AnnotatedString(activeMatch.second)) }
                            .padding(horizontal = 10.dp, vertical = 5.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = "L${activeMatch.first + 1}: ${activeMatch.second}",
                            color = palette.canvasTextPrimary,
                            fontSize = 12.sp,
                            fontFamily = FontFamily.Monospace,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            style = TextStyle(fontFeatureSettings = "tnum"),
                            modifier = Modifier.weight(1f),
                        )
                        Icon(
                            imageVector = Icons.Rounded.ContentCopy,
                            contentDescription = stringResource(R.string.terminal_copy_screen),
                            tint = palette.canvasTextMuted,
                            modifier = Modifier.size(13.dp),
                        )
                    }
                }
                HairlineDivider(palette.border)
            }
        }

        // 4. Compact Detected Localhost Dev Server Strip (flat, 1-tap preview)
        val primaryServer = state.devServerPorts.firstOrNull()
        if (primaryServer != null) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.chrome)
                    .padding(horizontal = 12.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(7.dp)
                        .clip(CircleShape)
                        .background(palette.accent),
                )
                Text(
                    text = primaryServer.url,
                    color = palette.textPrimary,
                    fontSize = 12.sp,
                    fontFamily = FontFamily.Monospace,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Box(
                    modifier = Modifier
                        .height(30.dp)
                        .clip(ActionButtonShape)
                        .background(palette.elevated)
                        .border(1.dp, palette.border, ActionButtonShape)
                        .clickable(role = Role.Button) { onOpenPreviewUrl(primaryServer.url) }
                        .padding(horizontal = 10.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = stringResource(R.string.terminal_open_preview),
                        color = palette.accent,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
            HairlineDivider(palette.border)
        }

        // 5. Compact Phantom Process Killer (SIGKILL) Diagnostic Strip
        if (activeTab?.suspectedPhantomKill == true) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(palette.chrome)
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.WarningAmber,
                        contentDescription = null,
                        tint = palette.danger,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = stringResource(R.string.terminal_phantom_banner_title),
                        color = palette.danger,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                }
                Text(
                    text = stringResource(R.string.terminal_phantom_banner_body),
                    color = palette.textMuted,
                    fontSize = 12.sp,
                    lineHeight = 17.sp,
                )
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    Row(
                        modifier = Modifier
                            .height(36.dp)
                            .clip(ActionButtonShape)
                            .background(palette.elevated)
                            .border(1.dp, palette.danger.copy(alpha = 0.45f), ActionButtonShape)
                            .clickable(role = Role.Button) {
                                runCatching {
                                    context.startActivity(
                                        Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS).addFlags(
                                            Intent.FLAG_ACTIVITY_NEW_TASK,
                                        ),
                                    )
                                }
                            }
                            .padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Settings,
                            contentDescription = null,
                            tint = palette.danger,
                            modifier = Modifier.size(15.dp),
                        )
                        Text(
                            text = stringResource(R.string.terminal_phantom_open_settings),
                            color = palette.textPrimary,
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
            HairlineDivider(palette.border)
        }

        // 6. Edge-to-Edge Full-Width Terminal Viewport (maximizes rows & columns)
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .background(palette.canvas),
        ) {
            if (activeSession == null) {
                Column(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(horizontal = 24.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Terminal,
                        contentDescription = null,
                        tint = palette.canvasTextMuted,
                        modifier = Modifier.size(28.dp),
                    )
                    Text(
                        text = stringResource(R.string.terminal_empty_title),
                        color = palette.canvasTextPrimary,
                        fontSize = 15.sp,
                        fontWeight = FontWeight.Medium,
                    )
                    Row(
                        modifier = Modifier
                            .height(40.dp)
                            .clip(ActionButtonShape)
                            .background(Color(0xFF262629))
                            .border(1.dp, Color(0xFF323236), ActionButtonShape)
                            .clickable(role = Role.Button, onClick = onCreateTab)
                            .padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Add,
                            contentDescription = null,
                            tint = Color(0xFFF2F2F2),
                            modifier = Modifier.size(16.dp),
                        )
                        Text(
                            text = stringResource(R.string.terminal_empty_action),
                            color = Color(0xFFF2F2F2),
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            } else {
                val padH = with(density) { 8.dp.toPx().roundToInt() }
                val padV = with(density) { 6.dp.toPx().roundToInt() }
                AndroidView(
                    modifier = Modifier.fillMaxSize(),
                    factory = { ctx ->
                        TerminalCanvasView(ctx).apply {
                            setBackgroundColor(palette.canvas.toArgb())
                            setPadding(padH, padV, padH, padV)
                            setFontSizeSp(fontSizeSp)
                            attachSession(activeSession)
                            onModifierConsumed = {
                                ctrlSticky = false
                                altSticky = false
                            }
                            terminalViewRef = this
                        }
                    },
                    update = { view ->
                        terminalViewRef = view
                        view.setBackgroundColor(palette.canvas.toArgb())
                        view.ctrlSticky = ctrlSticky
                        view.altSticky = altSticky
                        view.attachSession(activeSession)
                    },
                )
            }
        }

        // 7. Sleek 44dp Flat Monochrome Extra-Key Bar (1dp top hairline, flush above IME/nav bar)
        HairlineDivider(palette.border)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(44.dp)
                .background(palette.chrome)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 6.dp),
            horizontalArrangement = Arrangement.spacedBy(5.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_esc),
                active = false,
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.ESC, ctrlSticky, altSticky) },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_tab),
                active = false,
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.TAB, ctrlSticky, altSticky) },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_ctrl),
                active = ctrlSticky,
                palette = palette,
                onClick = { ctrlSticky = !ctrlSticky },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_alt),
                active = altSticky,
                palette = palette,
                onClick = { altSticky = !altSticky },
            )
            ExtraKeyIconButton(
                icon = Icons.Rounded.KeyboardArrowUp,
                contentDescription = "Up",
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.UP, ctrlSticky, altSticky) },
            )
            ExtraKeyIconButton(
                icon = Icons.Rounded.KeyboardArrowDown,
                contentDescription = "Down",
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.DOWN, ctrlSticky, altSticky) },
            )
            ExtraKeyIconButton(
                icon = Icons.AutoMirrored.Rounded.KeyboardArrowLeft,
                contentDescription = "Left",
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.LEFT, ctrlSticky, altSticky) },
            )
            ExtraKeyIconButton(
                icon = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                contentDescription = "Right",
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.RIGHT, ctrlSticky, altSticky) },
            )
            ExtraKeyButton(
                label = "|",
                active = false,
                palette = palette,
                onClick = { activeSession?.writeText("|") },
            )
            ExtraKeyButton(
                label = "/",
                active = false,
                palette = palette,
                onClick = { activeSession?.writeText("/") },
            )
            ExtraKeyButton(
                label = "-",
                active = false,
                palette = palette,
                onClick = { activeSession?.writeText("-") },
            )
            ExtraKeyButton(
                label = "~",
                active = false,
                palette = palette,
                onClick = { activeSession?.writeText("~") },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_ctrl_c),
                active = false,
                danger = true,
                palette = palette,
                onClick = {
                    activeTab?.let { onSendSignal(it.ptyId, SIGINT) }
                    activeSession?.sendModifiedChar('c', ctrl = true, alt = false)
                },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_ctrl_d),
                active = false,
                palette = palette,
                onClick = { activeSession?.sendModifiedChar('d', ctrl = true, alt = false) },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_ctrl_l),
                active = false,
                palette = palette,
                onClick = { activeSession?.sendModifiedChar('l', ctrl = true, alt = false) },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_home),
                active = false,
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.HOME, ctrlSticky, altSticky) },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_end),
                active = false,
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.END, ctrlSticky, altSticky) },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_pgup),
                active = false,
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.PAGE_UP, ctrlSticky, altSticky) },
            )
            ExtraKeyButton(
                label = stringResource(R.string.terminal_key_pgdn),
                active = false,
                palette = palette,
                onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.PAGE_DOWN, ctrlSticky, altSticky) },
            )
        }
    }
}

@Composable
private fun HairlineDivider(color: Color) {
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .height(1.dp)
            .background(color),
    )
}

@Composable
private fun HeaderIconButton(
    icon: ImageVector,
    contentDescription: String,
    tint: Color,
    pressedBg: Color,
    activeBg: Color = Color.Transparent,
    sizeDp: Int = 40,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.94f else 1f,
        animationSpec = tween(durationMillis = 100),
        label = "terminal_header_icon_scale",
    )
    Box(
        modifier = Modifier
            .size(sizeDp.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(ActionButtonShape)
            .background(if (pressed) pressedBg else activeBg)
            .clickable(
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
            modifier = Modifier.size(19.dp),
        )
    }
}

@Composable
private fun MenuStepButton(
    icon: ImageVector,
    contentDescription: String,
    palette: TerminalPalette,
    onClick: () -> Unit,
) {
    Box(
        modifier = Modifier
            .size(30.dp)
            .clip(RoundedCornerShape(6.dp))
            .background(palette.elevated)
            .border(1.dp, palette.border, RoundedCornerShape(6.dp))
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { this.contentDescription = contentDescription },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = palette.textPrimary,
            modifier = Modifier.size(16.dp),
        )
    }
}

@Composable
private fun ExtraKeyButton(
    label: String,
    active: Boolean,
    palette: TerminalPalette,
    danger: Boolean = false,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.95f else 1f,
        animationSpec = tween(durationMillis = 90),
        label = "terminal_key_scale",
    )
    val bgColor = if (active) palette.latchedBg else palette.elevated
    val borderColor = if (active) palette.accent else palette.keyBorder
    val fgColor = when {
        active -> palette.latchedFg
        danger -> palette.danger
        else -> palette.textPrimary
    }

    Box(
        modifier = Modifier
            .height(36.dp)
            .defaultMinSize(minWidth = 38.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(KeyShape)
            .background(bgColor)
            .border(1.dp, borderColor, KeyShape)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            )
            .padding(horizontal = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = fgColor,
            fontSize = 12.sp,
            fontFamily = FontFamily.Monospace,
            fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
            maxLines = 1,
            softWrap = false,
            style = TextStyle(fontFeatureSettings = "tnum"),
        )
    }
}

@Composable
private fun ExtraKeyIconButton(
    icon: ImageVector,
    contentDescription: String,
    palette: TerminalPalette,
    onClick: () -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }
    val pressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.95f else 1f,
        animationSpec = tween(durationMillis = 90),
        label = "terminal_key_icon_scale",
    )

    Box(
        modifier = Modifier
            .height(36.dp)
            .defaultMinSize(minWidth = 38.dp)
            .graphicsLayer {
                scaleX = scale
                scaleY = scale
            }
            .clip(KeyShape)
            .background(palette.elevated)
            .border(1.dp, palette.keyBorder, KeyShape)
            .clickable(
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
            tint = palette.textPrimary,
            modifier = Modifier.size(18.dp),
        )
    }
}

private const val SIGINT: Int = 2
