package dev.androidcode.app.presentation.terminal

import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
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
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.CleaningServices
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.KeyboardArrowUp
import androidx.compose.material.icons.rounded.Public
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.StopCircle
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.TextDecrease
import androidx.compose.material.icons.rounded.TextIncrease
import androidx.compose.material.icons.rounded.VerticalAlignBottom
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material.icons.rounded.Web
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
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
import dev.androidcode.app.designsystem.GlassThickness
import dev.androidcode.app.designsystem.GlassTone
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.designsystem.LiquidGlassTextField
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.terminal.ExternalFdTerminalSession
import dev.androidcode.terminal.TerminalCanvasView
import dev.androidcode.terminal.TerminalSpecialKey
import java.util.Locale

private val TerminalObsidianBg = Color(0xFF080A0F)
private val TerminalChromeBg = Color(0xFF0E121B)
private val TerminalChromeDivider = Color(0x1CFFFFFF)
private val TerminalChromeTitle = Color(0xFFE6EDF3)
private val TerminalChromeMuted = Color(0xFF8B96A8)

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
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    val colors = AdeTheme.colors
    var ctrlSticky by remember { mutableStateOf(false) }
    var altSticky by remember { mutableStateOf(false) }
    var fontSizeSp by rememberSaveable { mutableFloatStateOf(state.terminalFontSizeSp) }
    var autoSpawned by rememberSaveable { mutableStateOf(false) }
    var searchOpen by rememberSaveable { mutableStateOf(false) }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var searchMatchIndex by remember { mutableIntStateOf(0) }
    var terminalViewRef by remember { mutableStateOf<TerminalCanvasView?>(null) }

    BackHandler(enabled = searchOpen) {
        searchOpen = false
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

    val newTabDesc = stringResource(R.string.terminal_new_tab)
    val closeTabDesc = stringResource(R.string.terminal_close_tab)

    Column(
        modifier = modifier
            .fillMaxSize()
            .imePadding(),
    ) {
        // 2-Tier Floating Liquid Glass Pro Terminal Header (Zero clipping on 360dp!)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp)
                .padding(top = 6.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            // Tier 1: Scrollable PTY Tab Pills + Pinned (+) New Shell
            LiquidGlassSurface(
                modifier = Modifier.fillMaxWidth(),
                shape = AdeRadii.Card,
                thickness = GlassThickness.Regular,
                shadowElevation = 4.dp,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 6.dp, vertical = 5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        for (tab in state.terminalTabs) {
                            val selected = tab.ptyId == activeTab?.ptyId
                            LiquidGlassSurface(
                                shape = AdeRadii.Chip,
                                thickness = if (selected) GlassThickness.Thick else GlassThickness.UltraThin,
                                tone = if (selected) GlassTone.Accent else GlassTone.Neutral,
                                refractedSheen = selected,
                                onClick = { onSelectTab(tab.ptyId) },
                            ) {
                                Row(
                                    modifier = Modifier
                                        .defaultMinSize(minHeight = 36.dp)
                                        .padding(start = 10.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    StatusDot(
                                        color = if (tab.running) colors.emerald else colors.coral,
                                        size = 6.5.dp,
                                        glow = true,
                                    )
                                    Icon(
                                        imageVector = Icons.Rounded.Terminal,
                                        contentDescription = null,
                                        tint = if (selected) colors.accent else colors.textMuted,
                                        modifier = Modifier.size(13.dp),
                                    )
                                    Text(
                                        text = tab.title,
                                        style = AdeCodeTextStyles.TabularMetric,
                                        fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                        color = if (selected) colors.textPrimary else colors.textSecondary,
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.widthIn(max = 172.dp),
                                    )
                                    Box(
                                        modifier = Modifier
                                            .size(28.dp)
                                            .clip(CircleShape)
                                            .clickable(role = Role.Button) { onCloseTab(tab.ptyId) },
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.Close,
                                            contentDescription = closeTabDesc,
                                            tint = if (selected) colors.textSecondary else colors.textMuted,
                                            modifier = Modifier.size(13.dp),
                                        )
                                    }
                                }
                            }
                        }
                    }

                    LiquidGlassSurface(
                        modifier = Modifier
                            .size(40.dp)
                            .semantics { contentDescription = newTabDesc },
                        shape = AdeRadii.InnerControl,
                        thickness = GlassThickness.Thin,
                        tone = GlassTone.Accent,
                        refractedSheen = false,
                        onClick = onCreateTab,
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Add,
                            contentDescription = null,
                            tint = colors.accent,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                }
            }

            // Tier 2: Horizontally Scrollable Pro Action Toolbar (Clear, Copy, Search, A-, A+, Bottom, ^C)
            if (activeTab != null) {
                LiquidGlassSurface(
                    modifier = Modifier.fillMaxWidth(),
                    shape = AdeRadii.Chip,
                    thickness = GlassThickness.Thin,
                    refractedSheen = false,
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        TerminalToolbarPill(
                            icon = Icons.Rounded.CleaningServices,
                            contentDescription = stringResource(R.string.terminal_clear_screen),
                            onClick = {
                                activeSession?.sendModifiedChar('l', ctrl = true, alt = false)
                            },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.ContentCopy,
                            contentDescription = stringResource(R.string.terminal_copy_screen),
                            onClick = { terminalViewRef?.copyVisibleScreenToClipboard() },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.Search,
                            contentDescription = stringResource(R.string.terminal_search_toggle),
                            tone = if (searchOpen) GlassTone.Accent else GlassTone.Neutral,
                            tint = if (searchOpen) colors.accent else colors.textSecondary,
                            onClick = { searchOpen = !searchOpen },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.TextDecrease,
                            contentDescription = stringResource(R.string.terminal_font_smaller),
                            onClick = {
                                val next = (fontSizeSp - 1.5f).coerceAtLeast(10f)
                                fontSizeSp = next
                                onFontSizeChanged(next)
                                terminalViewRef?.setFontSizeSp(next)
                            },
                        )
                        CapabilityBadge(
                            label = String.format(Locale.US, "%.1fsp", fontSizeSp),
                            containerColor = colors.surface,
                            contentColor = colors.textSecondary,
                            style = AdeCodeTextStyles.TabularMetric,
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.TextIncrease,
                            contentDescription = stringResource(R.string.terminal_font_larger),
                            onClick = {
                                val next = (fontSizeSp + 1.5f).coerceAtMost(22f)
                                fontSizeSp = next
                                onFontSizeChanged(next)
                                terminalViewRef?.setFontSizeSp(next)
                            },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.VerticalAlignBottom,
                            contentDescription = stringResource(R.string.terminal_scroll_bottom),
                            onClick = { terminalViewRef?.scrollToBottom() },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.StopCircle,
                            contentDescription = stringResource(R.string.terminal_send_sigint),
                            tone = GlassTone.Danger,
                            tint = colors.coral,
                            onClick = {
                                onSendSignal(activeTab.ptyId, SIGINT)
                                activeSession?.sendModifiedChar('c', ctrl = true, alt = false)
                            },
                        )
                    }
                }
            }
        }

        // Collapsible Terminal Buffer Search Bar
        AnimatedVisibility(
            visible = searchOpen && activeTab != null,
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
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
                        .padding(8.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(5.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        LiquidGlassTextField(
                            value = searchQuery,
                            onValueChange = { searchQuery = it },
                            placeholder = stringResource(R.string.terminal_search_placeholder),
                            leadingIcon = {
                                Icon(
                                    imageVector = Icons.Rounded.Search,
                                    contentDescription = null,
                                    modifier = Modifier.size(16.dp),
                                )
                            },
                            singleLine = true,
                            textStyle = AdeCodeTextStyles.InlineCode,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                            modifier = Modifier.weight(1f),
                        )
                        CapabilityBadge(
                            label = if (searchMatches.isEmpty()) {
                                stringResource(R.string.terminal_search_no_matches)
                            } else {
                                stringResource(
                                    R.string.terminal_search_matches,
                                    searchMatchIndex + 1,
                                    searchMatches.size,
                                )
                            },
                            containerColor = colors.surface,
                            contentColor = if (searchMatches.isNotEmpty()) colors.accent else colors.textMuted,
                            style = AdeCodeTextStyles.TabularMetric,
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.KeyboardArrowUp,
                            contentDescription = stringResource(R.string.editor_find_prev),
                            onClick = {
                                if (searchMatches.isNotEmpty()) {
                                    searchMatchIndex = (searchMatchIndex - 1 + searchMatches.size) % searchMatches.size
                                }
                            },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.KeyboardArrowDown,
                            contentDescription = stringResource(R.string.editor_find_next),
                            onClick = {
                                if (searchMatches.isNotEmpty()) {
                                    searchMatchIndex = (searchMatchIndex + 1) % searchMatches.size
                                }
                            },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.Close,
                            contentDescription = stringResource(R.string.nav_close),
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
                                .clip(AdeRadii.InnerControl)
                                .background(colors.codeBackground)
                                .clickable {
                                    clipboard.setText(AnnotatedString(activeMatch.second))
                                }
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = "L${activeMatch.first + 1}: ${activeMatch.second}",
                                style = AdeCodeTextStyles.CodeBlock,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            Icon(
                                imageVector = Icons.Rounded.ContentCopy,
                                contentDescription = stringResource(R.string.terminal_copy_screen),
                                tint = colors.textMuted,
                                modifier = Modifier.size(14.dp),
                            )
                        }
                    }
                }
            }
        }

        // Live Detected Dev Server Banner with 1-tap Open Preview
        val primaryServer = state.devServerPorts.firstOrNull()
        if (primaryServer != null) {
            LiquidGlassSurface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 10.dp)
                    .padding(top = 6.dp),
                shape = AdeRadii.Card,
                thickness = GlassThickness.Regular,
                tone = GlassTone.Accent,
                shadowElevation = 4.dp,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 10.dp, vertical = 7.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.Public,
                        tileColor = colors.tileEmerald,
                        size = 28.dp,
                        iconSize = 15.dp,
                    )
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = stringResource(R.string.terminal_dev_server_banner),
                            style = MaterialTheme.typography.labelSmall,
                            color = colors.okText,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = primaryServer.url,
                            style = AdeCodeTextStyles.InlineCode,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    LiquidGlassButton(
                        onClick = { onOpenPreviewUrl(primaryServer.url) },
                        style = GlassButtonStyle.Primary,
                        shape = AdeRadii.Chip,
                        minHeight = 40.dp,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Web,
                            contentDescription = null,
                            modifier = Modifier.size(15.dp),
                        )
                        Spacer(modifier = Modifier.width(5.dp))
                        Text(
                            text = stringResource(R.string.terminal_open_preview),
                            style = MaterialTheme.typography.labelMedium,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        // Phantom Process Killer (SIGKILL) Diagnostic Banner
        if (activeTab?.suspectedPhantomKill == true) {
            LiquidGlassSurface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 10.dp)
                    .padding(top = 6.dp),
                shape = AdeRadii.Card,
                thickness = GlassThickness.Thick,
                tone = GlassTone.Danger,
                shadowElevation = 4.dp,
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.WarningAmber,
                            tileColor = colors.tileCoral,
                            size = 28.dp,
                            iconSize = 16.dp,
                        )
                        Text(
                            text = stringResource(R.string.terminal_phantom_banner_title),
                            style = MaterialTheme.typography.titleSmall,
                            color = colors.dangerText,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    Text(
                        text = stringResource(R.string.terminal_phantom_banner_body),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                    )
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        LiquidGlassButton(
                            onClick = {
                                runCatching {
                                    context.startActivity(
                                        Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS).addFlags(
                                            Intent.FLAG_ACTIVITY_NEW_TASK,
                                        ),
                                    )
                                }
                            },
                            style = GlassButtonStyle.Danger,
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Settings,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(
                                text = stringResource(R.string.terminal_phantom_open_settings),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
        }

        // Framed Machined Double-Bezel Terminal Viewport
        DoubleBezelCard(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(horizontal = 10.dp, vertical = 6.dp),
            outerShape = AdeRadii.OuterBezel,
            innerShape = AdeRadii.InnerCore,
            bezelPadding = 4.dp,
            innerColor = TerminalObsidianBg,
            shadowElevation = 8.dp,
        ) {
            // Subtle machined top window hairline bar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(TerminalChromeBg)
                    .padding(horizontal = 12.dp, vertical = 7.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        Box(
                            modifier = Modifier
                                .size(7.5.dp)
                                .clip(CircleShape)
                                .background(Color(0x3DFFFFFF)),
                        )
                        Box(
                            modifier = Modifier
                                .size(7.5.dp)
                                .clip(CircleShape)
                                .background(Color(0x2BFFFFFF)),
                        )
                        Box(
                            modifier = Modifier
                                .size(7.5.dp)
                                .clip(CircleShape)
                                .background(Color(0x1EFFFFFF)),
                        )
                    }
                    Text(
                        text = activeTab?.title ?: stringResource(R.string.nav_terminal),
                        style = AdeCodeTextStyles.TabularMetric,
                        color = TerminalChromeTitle.copy(alpha = 0.88f),
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                val terminalStatusPill = remember(revision, activeSession, state.effectiveRuntimeBackend) {
                    val backendBadge = when (state.effectiveRuntimeBackend) {
                        "avf_kiri" -> "AVF·Kiri"
                        "termux" -> "Termux"
                        "ssh_kiri" -> "SSH·Kiri"
                        else -> "PTY"
                    }
                    val snap = activeSession?.snapshot()
                    if (snap != null && snap.cols > 0 && snap.rows > 0) {
                        "$backendBadge · ${snap.cols}×${snap.rows}"
                    } else {
                        backendBadge
                    }
                }
                val liveSuffix = stringResource(R.string.terminal_status_ready)
                val pillText = if (terminalStatusPill.contains('×')) {
                    terminalStatusPill
                } else {
                    "$terminalStatusPill · $liveSuffix"
                }
                Row(
                    modifier = Modifier
                        .clip(AdeRadii.Chip)
                        .background(Color(0x14FFFFFF))
                        .border(0.75.dp, Color(0x1FFFFFFF), AdeRadii.Chip)
                        .padding(horizontal = 7.dp, vertical = 2.dp),
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    StatusDot(
                        color = if (activeTab?.running == true) colors.emerald else TerminalChromeMuted,
                        size = 5.5.dp,
                        glow = activeTab?.running == true,
                    )
                    Text(
                        text = pillText,
                        style = AdeCodeTextStyles.TabularMetric,
                        color = TerminalChromeMuted,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(TerminalChromeDivider),
            )

            if (activeSession == null) {
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .padding(24.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.Terminal,
                            tileColor = colors.tileEmerald,
                            size = 44.dp,
                            iconSize = 22.dp,
                        )
                        Text(
                            text = stringResource(R.string.terminal_empty_title),
                            style = MaterialTheme.typography.titleMedium,
                            color = TerminalChromeTitle,
                        )
                        LiquidGlassButton(
                            onClick = onCreateTab,
                            style = GlassButtonStyle.Primary,
                            minHeight = 44.dp,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Add,
                                contentDescription = null,
                                modifier = Modifier.size(17.dp),
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(
                                text = stringResource(R.string.terminal_empty_action),
                                style = MaterialTheme.typography.labelLarge,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            } else {
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                ) {
                    AndroidView(
                        modifier = Modifier.fillMaxSize(),
                        factory = { ctx ->
                            TerminalCanvasView(ctx).apply {
                                setBackgroundColor(TerminalObsidianBg.toArgb())
                                setPadding(12, 8, 12, 8)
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
                            view.ctrlSticky = ctrlSticky
                            view.altSticky = altSticky
                            view.attachSession(activeSession)
                        },
                    )
                }
            }
        }

        // Scrollable Mobile Extra Keys Bar above keyboard (ESC, TAB, sticky CTRL, sticky ALT, Arrows, |, /, -, ~, ^C, ^D, ^L, HOME, END, PGUP, PGDN)
        LiquidGlassSurface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp)
                .padding(bottom = 6.dp),
            shape = AdeRadii.FloatingDock,
            thickness = GlassThickness.Thick,
            shadowElevation = 6.dp,
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 8.dp, vertical = 5.dp),
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_esc),
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.ESC, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_tab),
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.TAB, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_ctrl),
                    active = ctrlSticky,
                    onClick = { ctrlSticky = !ctrlSticky },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_alt),
                    active = altSticky,
                    onClick = { altSticky = !altSticky },
                )
                ExtraKeyIconButton(
                    icon = Icons.Rounded.KeyboardArrowUp,
                    contentDescription = "Up",
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.UP, ctrlSticky, altSticky) },
                )
                ExtraKeyIconButton(
                    icon = Icons.Rounded.KeyboardArrowDown,
                    contentDescription = "Down",
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.DOWN, ctrlSticky, altSticky) },
                )
                ExtraKeyIconButton(
                    icon = Icons.AutoMirrored.Rounded.KeyboardArrowLeft,
                    contentDescription = "Left",
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.LEFT, ctrlSticky, altSticky) },
                )
                ExtraKeyIconButton(
                    icon = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                    contentDescription = "Right",
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.RIGHT, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = "|",
                    active = false,
                    onClick = { activeSession?.writeText("|") },
                )
                ExtraKeyButton(
                    label = "/",
                    active = false,
                    onClick = { activeSession?.writeText("/") },
                )
                ExtraKeyButton(
                    label = "-",
                    active = false,
                    onClick = { activeSession?.writeText("-") },
                )
                ExtraKeyButton(
                    label = "~",
                    active = false,
                    onClick = { activeSession?.writeText("~") },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_ctrl_c),
                    active = false,
                    tone = GlassTone.Danger,
                    onClick = {
                        activeTab?.let { onSendSignal(it.ptyId, SIGINT) }
                        activeSession?.sendModifiedChar('c', ctrl = true, alt = false)
                    },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_ctrl_d),
                    active = false,
                    onClick = { activeSession?.sendModifiedChar('d', ctrl = true, alt = false) },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_ctrl_l),
                    active = false,
                    onClick = { activeSession?.sendModifiedChar('l', ctrl = true, alt = false) },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_home),
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.HOME, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_end),
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.END, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_pgup),
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.PAGE_UP, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_pgdn),
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.PAGE_DOWN, ctrlSticky, altSticky) },
                )
                Spacer(modifier = Modifier.width(2.dp))
            }
        }
    }
}

@Composable
private fun TerminalToolbarPill(
    icon: ImageVector,
    contentDescription: String,
    tone: GlassTone = GlassTone.Neutral,
    tint: Color = AdeTheme.colors.textSecondary,
    onClick: () -> Unit,
) {
    LiquidGlassSurface(
        modifier = Modifier
            .defaultMinSize(minWidth = 40.dp, minHeight = 38.dp)
            .semantics { this.contentDescription = contentDescription },
        shape = AdeRadii.Chip,
        thickness = if (tone == GlassTone.Neutral) GlassThickness.UltraThin else GlassThickness.Thin,
        tone = tone,
        refractedSheen = false,
        onClick = onClick,
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = tint,
            modifier = Modifier.size(17.dp),
        )
    }
}

@Composable
private fun ExtraKeyButton(
    label: String,
    active: Boolean,
    tone: GlassTone = if (active) GlassTone.Accent else GlassTone.Neutral,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    val fgColor = when {
        active -> colors.accent
        tone == GlassTone.Danger -> colors.dangerText
        else -> colors.textPrimary
    }
    LiquidGlassSurface(
        modifier = Modifier.defaultMinSize(minWidth = 44.dp, minHeight = 44.dp),
        shape = AdeRadii.InnerControl,
        thickness = if (active) GlassThickness.Regular else GlassThickness.Thin,
        tone = tone,
        refractedSheen = true,
        onClick = onClick,
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            style = AdeCodeTextStyles.TabularMetric,
            fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
            color = fgColor,
            maxLines = 1,
            softWrap = false,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
        )
    }
}

@Composable
private fun ExtraKeyIconButton(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    LiquidGlassSurface(
        modifier = Modifier
            .defaultMinSize(minWidth = 44.dp, minHeight = 44.dp)
            .semantics { this.contentDescription = contentDescription },
        shape = AdeRadii.InnerControl,
        thickness = GlassThickness.Thin,
        tone = GlassTone.Neutral,
        refractedSheen = true,
        onClick = onClick,
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = colors.textPrimary,
            modifier = Modifier.size(18.dp),
        )
    }
}

private const val SIGINT: Int = 2
