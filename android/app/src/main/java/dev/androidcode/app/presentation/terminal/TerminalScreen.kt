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
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.StopCircle
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.TextDecrease
import androidx.compose.material.icons.rounded.TextIncrease
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.terminal.ExternalFdTerminalSession
import dev.androidcode.terminal.TerminalCanvasView
import dev.androidcode.terminal.TerminalSpecialKey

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

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(AdeTheme.colors.canvas)
            .imePadding(),
    ) {
        // Multi-Tab Strip
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(AdeTheme.colors.surface)
                .padding(horizontal = 6.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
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
                    Row(
                        modifier = Modifier
                            .defaultMinSize(minHeight = 40.dp)
                            .clip(AdeRadii.InnerControl)
                            .background(if (selected) AdeTheme.colors.elevated else AdeTheme.colors.surface)
                            .border(
                                1.dp,
                                if (selected) AdeTheme.colors.accentBlue else AdeTheme.colors.hairlineBorder,
                                AdeRadii.InnerControl,
                            )
                            .clickable { onSelectTab(tab.ptyId) }
                            .padding(start = 10.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        StatusDot(
                            color = if (tab.running) AdeTheme.colors.emerald else AdeTheme.colors.coral,
                            size = 7.dp,
                        )
                        Text(
                            text = tab.title,
                            style = AdeCodeTextStyles.TabularMetric,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Box(
                            modifier = Modifier
                                .size(28.dp)
                                .clip(AdeRadii.Chip)
                                .clickable { onCloseTab(tab.ptyId) },
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Close,
                                contentDescription = stringResource(R.string.terminal_close_tab),
                                tint = AdeTheme.colors.textMuted,
                                modifier = Modifier.size(14.dp),
                            )
                        }
                    }
                }
                TactileIconButton(
                    icon = Icons.Rounded.Add,
                    contentDescription = stringResource(R.string.terminal_new_tab),
                    tint = AdeTheme.colors.accentBlue,
                    onClick = onCreateTab,
                )
            }

            Row(verticalAlignment = Alignment.CenterVertically) {
                if (activeTab != null) {
                    TactileIconButton(
                        icon = Icons.Rounded.TextDecrease,
                        contentDescription = stringResource(R.string.terminal_font_smaller),
                        tint = AdeTheme.colors.textMuted,
                        onClick = {
                            fontSizeSp = (fontSizeSp - 1.5f).coerceAtLeast(10f)
                            terminalViewRef?.setFontSizeSp(fontSizeSp)
                        },
                    )
                    TactileIconButton(
                        icon = Icons.Rounded.TextIncrease,
                        contentDescription = stringResource(R.string.terminal_font_larger),
                        tint = AdeTheme.colors.textMuted,
                        onClick = {
                            fontSizeSp = (fontSizeSp + 1.5f).coerceAtMost(22f)
                            terminalViewRef?.setFontSizeSp(fontSizeSp)
                        },
                    )
                    TactileIconButton(
                        icon = Icons.Rounded.ContentCopy,
                        contentDescription = stringResource(R.string.terminal_copy_screen),
                        tint = AdeTheme.colors.textMuted,
                        onClick = { terminalViewRef?.copyVisibleScreenToClipboard() },
                    )
                    TactileIconButton(
                        icon = Icons.Rounded.StopCircle,
                        contentDescription = stringResource(R.string.terminal_send_sigint),
                        tint = AdeTheme.colors.coral,
                        onClick = {
                            onSendSignal(activeTab.ptyId, SIGINT)
                            activeSession?.sendModifiedChar('c', ctrl = true, alt = false)
                        },
                    )
                }
            }
        }
        HorizontalDivider(color = AdeTheme.colors.hairlineBorder)

        // Phantom Process Killer (SIGKILL) Diagnostic Banner
        if (activeTab?.suspectedPhantomKill == true) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(AdeTheme.colors.coralContainer)
                    .padding(horizontal = 14.dp, vertical = 10.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.WarningAmber,
                        contentDescription = null,
                        tint = AdeTheme.colors.coral,
                    )
                    Text(
                        text = stringResource(R.string.terminal_phantom_banner_title),
                        style = MaterialTheme.typography.titleSmall,
                        color = AdeTheme.colors.coral,
                    )
                }
                Text(
                    text = stringResource(R.string.terminal_phantom_banner_body),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    OutlinedButton(
                        onClick = {
                            runCatching {
                                context.startActivity(
                                    Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS).addFlags(
                                        Intent.FLAG_ACTIVITY_NEW_TASK,
                                    ),
                                )
                            }
                        },
                        shape = AdeRadii.InnerControl,
                    ) {
                        Text(stringResource(R.string.terminal_phantom_open_settings))
                    }
                }
            }
            HorizontalDivider(color = AdeTheme.colors.coral.copy(alpha = 0.4f))
        }

        // Terminal Canvas Viewport
        if (activeSession == null) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .padding(24.dp),
                contentAlignment = Alignment.Center,
            ) {
                HairlineCard(containerColor = AdeTheme.colors.surface) {
                    Column(
                        modifier = Modifier.padding(20.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Terminal,
                            contentDescription = null,
                            tint = AdeTheme.colors.accentBlue,
                            modifier = Modifier.size(30.dp),
                        )
                        Text(
                            text = stringResource(R.string.terminal_empty_title),
                            style = MaterialTheme.typography.titleMedium,
                        )
                        Button(
                            onClick = onCreateTab,
                            shape = AdeRadii.InnerControl,
                        ) {
                            Text(stringResource(R.string.terminal_empty_action))
                        }
                    }
                }
            }
        } else {
            AndroidView(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                factory = { ctx ->
                    TerminalCanvasView(ctx).apply {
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

        // Touch Extra Keys Bar (ESC, sticky CTRL, sticky ALT, TAB, Arrows, HOME, END, PGUP, PGDN)
        HorizontalDivider(color = AdeTheme.colors.hairlineBorder)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .background(AdeTheme.colors.surface)
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 6.dp, vertical = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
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
            Spacer(modifier = Modifier.width(4.dp))
        }
    }
}

@Composable
private fun ExtraKeyButton(
    label: String,
    active: Boolean,
    onClick: () -> Unit,
) {
    val bg = if (active) AdeTheme.colors.accentBlueContainer else AdeTheme.colors.elevated
    val border = if (active) AdeTheme.colors.accentBlue else AdeTheme.colors.hairlineBorder
    val fg = if (active) AdeTheme.colors.accentBlue else MaterialTheme.colorScheme.onSurface

    Box(
        modifier = Modifier
            .defaultMinSize(minWidth = 44.dp, minHeight = 40.dp)
            .clip(AdeRadii.InnerControl)
            .background(bg)
            .border(1.dp, border, AdeRadii.InnerControl)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            style = AdeCodeTextStyles.TabularMetric,
            color = fg,
        )
    }
}

private const val SIGINT: Int = 2
