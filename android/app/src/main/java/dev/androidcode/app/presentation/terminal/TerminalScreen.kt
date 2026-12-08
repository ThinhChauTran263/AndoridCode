package dev.androidcode.app.presentation.terminal

import android.content.Intent
import android.os.Build
import android.provider.Settings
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.StopCircle
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.TextDecrease
import androidx.compose.material.icons.rounded.TextIncrease
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.AppleIconTile
import dev.androidcode.app.designsystem.DoubleBezelCard
import dev.androidcode.app.designsystem.GlassButtonStyle
import dev.androidcode.app.designsystem.GlassThickness
import dev.androidcode.app.designsystem.GlassTone
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassSurface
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
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val colors = AdeTheme.colors
    var ctrlSticky by remember { mutableStateOf(false) }
    var altSticky by remember { mutableStateOf(false) }
    var fontSizeSp by rememberSaveable { mutableFloatStateOf(13.5f) }
    var autoSpawned by rememberSaveable { mutableStateOf(false) }
    var terminalViewRef by remember { mutableStateOf<TerminalCanvasView?>(null) }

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

    val newTabDesc = stringResource(R.string.terminal_new_tab)
    val closeTabDesc = stringResource(R.string.terminal_close_tab)

    Column(
        modifier = modifier
            .fillMaxSize()
            .imePadding(),
    ) {
        // Floating Liquid Glass Terminal Tab & Toolbar Strip
        LiquidGlassSurface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 10.dp)
                .padding(top = 6.dp),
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
                // Scrollable frosted pill tabs + New Tab (+) button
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
                                    .defaultMinSize(minHeight = 34.dp)
                                    .padding(start = 10.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                StatusDot(
                                    color = if (tab.running) colors.emerald else colors.coral,
                                    size = 6.5.dp,
                                    glow = true,
                                )
                                Text(
                                    text = tab.title,
                                    style = AdeCodeTextStyles.TabularMetric,
                                    fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                                    color = if (selected) colors.textPrimary else colors.textSecondary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Box(
                                    modifier = Modifier
                                        .size(24.dp)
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

                    LiquidGlassSurface(
                        modifier = Modifier
                            .size(34.dp)
                            .semantics { contentDescription = newTabDesc },
                        shape = AdeRadii.Chip,
                        thickness = GlassThickness.UltraThin,
                        refractedSheen = false,
                        onClick = onCreateTab,
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Add,
                            contentDescription = null,
                            tint = colors.accent,
                            modifier = Modifier.size(17.dp),
                        )
                    }
                }

                // Right: Compact glass action buttons (A-, A+, Copy, Ctrl+C Stop)
                if (activeTab != null) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        TerminalToolbarPill(
                            icon = Icons.Rounded.TextDecrease,
                            contentDescription = stringResource(R.string.terminal_font_smaller),
                            onClick = {
                                fontSizeSp = (fontSizeSp - 1.5f).coerceAtLeast(10f)
                                terminalViewRef?.setFontSizeSp(fontSizeSp)
                            },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.TextIncrease,
                            contentDescription = stringResource(R.string.terminal_font_larger),
                            onClick = {
                                fontSizeSp = (fontSizeSp + 1.5f).coerceAtMost(22f)
                                terminalViewRef?.setFontSizeSp(fontSizeSp)
                            },
                        )
                        TerminalToolbarPill(
                            icon = Icons.Rounded.ContentCopy,
                            contentDescription = stringResource(R.string.terminal_copy_screen),
                            onClick = { terminalViewRef?.copyVisibleScreenToClipboard() },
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
                            minHeight = 36.dp,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                        ) {
                            Text(
                                text = stringResource(R.string.terminal_phantom_open_settings),
                                style = MaterialTheme.typography.labelMedium,
                            )
                        }
                    }
                }
            }
        }

        // Framed Machined Double-Bezel Terminal Viewport (Obsidian interior framed in Dark or Porcelain glass)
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
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    // 3 subtle monochrome macOS-inspired hardware window dots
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
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                // Font size tabular readout (e.g. "13.5sp")
                Box(
                    modifier = Modifier
                        .clip(AdeRadii.Chip)
                        .background(Color(0x14FFFFFF))
                        .border(0.75.dp, Color(0x1FFFFFFF), AdeRadii.Chip)
                        .padding(horizontal = 7.dp, vertical = 2.dp),
                ) {
                    Text(
                        text = String.format(Locale.US, "%.1fsp", fontSizeSp),
                        style = AdeCodeTextStyles.TabularMetric,
                        color = TerminalChromeMuted,
                        maxLines = 1,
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
                            minHeight = 40.dp,
                        ) {
                            Text(
                                text = stringResource(R.string.terminal_empty_action),
                                style = MaterialTheme.typography.labelLarge,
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

        // Floating Tactile Liquid Glass Extra-Key Dock (ESC, sticky CTRL, sticky ALT, TAB, Arrows, HOME, END, PGUP, PGDN)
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
                    label = stringResource(R.string.terminal_key_ctrl),
                    active = ctrlSticky,
                    onClick = { ctrlSticky = !ctrlSticky },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_alt),
                    active = altSticky,
                    onClick = { altSticky = !altSticky },
                )
                ExtraKeyButton(
                    label = stringResource(R.string.terminal_key_tab),
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.TAB, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = "←",
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.LEFT, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = "↓",
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.DOWN, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = "↑",
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.UP, ctrlSticky, altSticky) },
                )
                ExtraKeyButton(
                    label = "→",
                    active = false,
                    onClick = { activeSession?.sendSpecialKey(TerminalSpecialKey.RIGHT, ctrlSticky, altSticky) },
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
            .size(32.dp)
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
            modifier = Modifier.size(16.dp),
        )
    }
}

@Composable
private fun ExtraKeyButton(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    LiquidGlassSurface(
        modifier = Modifier.defaultMinSize(minWidth = 42.dp, minHeight = 36.dp),
        shape = AdeRadii.InnerControl,
        thickness = if (active) GlassThickness.Regular else GlassThickness.Thin,
        tone = if (active) GlassTone.Accent else GlassTone.Neutral,
        refractedSheen = true,
        onClick = onClick,
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            style = AdeCodeTextStyles.TabularMetric,
            fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
            color = if (active) colors.accent else colors.textPrimary,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp),
        )
    }
}

private const val SIGINT: Int = 2
