package dev.androidcode.app.presentation

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.HelpOutline
import androidx.compose.material.icons.automirrored.rounded.ViewSidebar
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Gavel
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Inventory2
import androidx.compose.material.icons.rounded.Menu
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.Web
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationDrawerItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.presentation.chat.AgentChatScreen
import dev.androidcode.app.presentation.editor.CodeEditorScreen
import dev.androidcode.app.presentation.panels.LicensesOverlay
import dev.androidcode.app.presentation.panels.McpServersOverlay
import dev.androidcode.app.presentation.panels.MemoryBrowserOverlay
import dev.androidcode.app.presentation.panels.OnboardingOverlay
import dev.androidcode.app.presentation.panels.RuntimePacksOverlay
import dev.androidcode.app.presentation.panels.SkillsOverlay
import dev.androidcode.app.presentation.preview.PreviewScreen
import dev.androidcode.app.presentation.settings.ProviderSettingsScreen
import dev.androidcode.app.presentation.terminal.TerminalScreen
import kotlinx.coroutines.launch

/**
 * Adaptive Mobile + Tablet/iPad/Foldable ADE Shell gated by `BoxWithConstraints` down to 320dp:
 * - Phone (`< 600dp`): `topbar-single` + unified `ModalNavigationDrawer` + 4-tab `NavigationBar`
 * - Tablet/Foldable (`>= 600dp` / `>= 840dp`): persistent `72dp` `NavigationRail` + Split Pane
 *   (Agent Chat alongside Code Editor / Terminal / Preview) without resetting active streams on resize.
 */
@Composable
fun AdaptiveAdeScaffold(
    state: AdeUiState,
    viewModel: AdeViewModel,
    onImportSafFolder: () -> Unit,
    onExportSafFolder: () -> Unit,
    onPickImageAttachment: () -> Unit = {},
    modifier: Modifier = Modifier,
) {
    val drawerState = rememberDrawerState(initialValue = DrawerValue.Closed)
    val coroutineScope = rememberCoroutineScope()
    var showNewWorkspaceDialog by rememberSaveable { mutableStateOf(false) }

    BackHandler(enabled = drawerState.isOpen) {
        coroutineScope.launch { drawerState.close() }
    }
    BackHandler(enabled = state.overlayPanel != OverlayPanel.NONE) {
        viewModel.closeOverlay()
    }

    ModalNavigationDrawer(
        drawerState = drawerState,
        gesturesEnabled = state.overlayPanel == OverlayPanel.NONE,
        drawerContent = {
            AdeNavigationDrawerContent(
                state = state,
                onSelectWorkspace = { wsId ->
                    viewModel.selectWorkspace(wsId)
                    coroutineScope.launch { drawerState.close() }
                },
                onNewWorkspace = {
                    coroutineScope.launch { drawerState.close() }
                    showNewWorkspaceDialog = true
                },
                onImportSaf = {
                    coroutineScope.launch { drawerState.close() }
                    onImportSafFolder()
                },
                onExportSaf = {
                    coroutineScope.launch { drawerState.close() }
                    onExportSafFolder()
                },
                onSelectSession = { sid ->
                    viewModel.selectSession(sid)
                    coroutineScope.launch { drawerState.close() }
                },
                onNewSession = {
                    viewModel.createNewSession()
                    coroutineScope.launch { drawerState.close() }
                },
                onOpenOverlay = { panel ->
                    viewModel.openOverlay(panel)
                    coroutineScope.launch { drawerState.close() }
                },
                onSetLanguage = { tag -> viewModel.setLanguageTag(tag) },
                onSetTheme = { mode -> viewModel.setThemeMode(mode) },
            )
        },
        modifier = modifier.fillMaxSize(),
    ) {
        Box(modifier = Modifier.fillMaxSize()) {
            BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
                val paneWidth = maxWidth
                val isTablet = paneWidth >= 600.dp
                val isExpanded = paneWidth >= 840.dp
                val showSplit = isTablet && state.splitPaneEnabled

                Scaffold(
                    containerColor = AdeTheme.colors.canvas,
                    topBar = {
                        Column {
                            AdeTopBar(
                                state = state,
                                isTablet = isTablet,
                                showCompactModelPill = paneWidth >= 340.dp,
                                onOpenDrawer = { coroutineScope.launch { drawerState.open() } },
                                onOpenProviders = { viewModel.openOverlay(OverlayPanel.PROVIDERS) },
                                onToggleSplit = { viewModel.toggleSplitPane() },
                            )
                            if (state.showOnboardingBanner) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .background(AdeTheme.colors.accentBlueContainer)
                                        .padding(horizontal = 12.dp, vertical = 4.dp),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        text = stringResource(R.string.onboarding_title),
                                        style = MaterialTheme.typography.labelMedium,
                                        color = AdeTheme.colors.accentBlue,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f),
                                    )
                                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                        TextButton(
                                            onClick = { viewModel.openOverlay(OverlayPanel.ONBOARDING) },
                                        ) {
                                            Text(stringResource(R.string.drawer_onboarding))
                                        }
                                        TextButton(onClick = viewModel::dismissOnboardingBanner) {
                                            Text(stringResource(R.string.action_dismiss))
                                        }
                                    }
                                }
                                HorizontalDivider(color = AdeTheme.colors.hairlineBorder)
                            }
                        }
                    },
                    bottomBar = {
                        if (!isTablet) {
                            AdeBottomNavBar(
                                activeTab = state.activeTab,
                                onSelectTab = viewModel::selectTab,
                            )
                        }
                    },
                ) { innerPadding ->
                    Row(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(innerPadding),
                    ) {
                        if (isTablet) {
                            AdeNavigationRail(
                                activeTab = state.activeTab,
                                splitActive = showSplit,
                                splitSecondaryTab = state.splitSecondaryTab,
                                onSelectTab = { tab ->
                                    if (showSplit && tab != PrimaryTab.AGENT) {
                                        viewModel.selectSplitSecondaryTab(tab)
                                    } else {
                                        viewModel.selectTab(tab)
                                    }
                                },
                                onOpenProviders = { viewModel.openOverlay(OverlayPanel.PROVIDERS) },
                            )
                            Box(
                                modifier = Modifier
                                    .width(1.dp)
                                    .fillMaxHeight()
                                    .background(AdeTheme.colors.hairlineBorder),
                            )
                        }

                        if (showSplit) {
                            val chatWeight = if (isExpanded) 0.44f else 0.48f
                            Box(
                                modifier = Modifier
                                    .weight(chatWeight)
                                    .fillMaxHeight(),
                            ) {
                                RenderPrimaryPane(
                                    tab = PrimaryTab.AGENT,
                                    state = state,
                                    viewModel = viewModel,
                                    onImportSafFolder = onImportSafFolder,
                                    onExportSafFolder = onExportSafFolder,
                                    onPickImageAttachment = onPickImageAttachment,
                                )
                            }
                            Box(
                                modifier = Modifier
                                    .width(1.dp)
                                    .fillMaxHeight()
                                    .background(AdeTheme.colors.hairlineBorder),
                            )
                            Box(
                                modifier = Modifier
                                    .weight(1f - chatWeight)
                                    .fillMaxHeight(),
                            ) {
                                RenderPrimaryPane(
                                    tab = state.splitSecondaryTab,
                                    state = state,
                                    viewModel = viewModel,
                                    onImportSafFolder = onImportSafFolder,
                                    onExportSafFolder = onExportSafFolder,
                                    onPickImageAttachment = onPickImageAttachment,
                                )
                            }
                        } else {
                            Box(modifier = Modifier.weight(1f).fillMaxHeight()) {
                                RenderPrimaryPane(
                                    tab = state.activeTab,
                                    state = state,
                                    viewModel = viewModel,
                                    onImportSafFolder = onImportSafFolder,
                                    onExportSafFolder = onExportSafFolder,
                                    onPickImageAttachment = onPickImageAttachment,
                                )
                            }
                        }
                    }
                }
            }

            // Full-screen Overlays (Providers, Packs, Skills, MCP, Memory, Licenses, Onboarding)
            when (state.overlayPanel) {
                OverlayPanel.NONE -> Unit
                OverlayPanel.PROVIDERS -> ProviderSettingsScreen(
                    state = state,
                    onClose = viewModel::closeOverlay,
                    onSelectProvider = viewModel::selectProviderForEditing,
                    onAddFromPreset = viewModel::addProviderFromPreset,
                    onAddCustomProvider = viewModel::addCustomProvider,
                    onSaveProfile = viewModel::saveProviderProfile,
                    onDeleteProfile = viewModel::deleteProviderProfile,
                    onTestConnection = viewModel::testProviderConnection,
                    modifier = Modifier.statusBarsPadding(),
                )
                OverlayPanel.PACKS -> Box(Modifier.fillMaxSize().statusBarsPadding()) {
                    RuntimePacksOverlay(
                        packs = state.runtimePacks,
                        onInstallPack = viewModel::installRuntimePack,
                        onClose = viewModel::closeOverlay,
                    )
                }
                OverlayPanel.SKILLS -> Box(Modifier.fillMaxSize().statusBarsPadding()) {
                    SkillsOverlay(
                        skills = state.skills,
                        onClose = viewModel::closeOverlay,
                    )
                }
                OverlayPanel.MCP -> Box(Modifier.fillMaxSize().statusBarsPadding()) {
                    McpServersOverlay(
                        servers = state.mcpServers,
                        onSaveServer = viewModel::saveMcpServer,
                        onClose = viewModel::closeOverlay,
                    )
                }
                OverlayPanel.MEMORY -> Box(Modifier.fillMaxSize().statusBarsPadding()) {
                    MemoryBrowserOverlay(
                        notes = state.memoryNotes,
                        onSearch = viewModel::searchMemory,
                        onSaveNote = viewModel::saveMemoryNote,
                        onClose = viewModel::closeOverlay,
                    )
                }
                OverlayPanel.LICENSES -> Box(Modifier.fillMaxSize().statusBarsPadding()) {
                    LicensesOverlay(onClose = viewModel::closeOverlay)
                }
                OverlayPanel.ONBOARDING -> Box(Modifier.fillMaxSize().statusBarsPadding()) {
                    OnboardingOverlay(
                        onOpenProviders = { viewModel.openOverlay(OverlayPanel.PROVIDERS) },
                        onOpenPacks = { viewModel.openOverlay(OverlayPanel.PACKS) },
                        onDismiss = viewModel::closeOverlay,
                    )
                }
            }
        }
    }

    if (showNewWorkspaceDialog) {
        NewWorkspaceDialog(
            onDismiss = { showNewWorkspaceDialog = false },
            onCreate = { name ->
                viewModel.createWorkspace(name)
                showNewWorkspaceDialog = false
            },
        )
    }
}

@Composable
private fun RenderPrimaryPane(
    tab: PrimaryTab,
    state: AdeUiState,
    viewModel: AdeViewModel,
    onImportSafFolder: () -> Unit,
    onExportSafFolder: () -> Unit,
    onPickImageAttachment: () -> Unit,
) {
    when (tab) {
        PrimaryTab.AGENT -> AgentChatScreen(
            state = state,
            onSubmitPrompt = viewModel::submitPrompt,
            onCancelTurn = viewModel::cancelActiveTurn,
            onSelectMode = viewModel::setAgentMode,
            onRespondApproval = viewModel::respondApproval,
            onLoadCheckpointDiff = viewModel::loadCheckpointDiff,
            onRollbackCheckpoint = viewModel::rollbackCheckpoint,
            onOpenSideChat = viewModel::toggleSideChat,
            onSubmitSideChat = viewModel::submitSideChat,
            onClearSideChat = viewModel::clearSideChat,
            onCompactSession = viewModel::compactActiveSession,
            onPickImageAttachment = onPickImageAttachment,
            onRemoveAttachment = viewModel::removeImageAttachment,
        )
        PrimaryTab.CODE -> CodeEditorScreen(
            state = state,
            onOpenFile = viewModel::openFile,
            onCloseTab = viewModel::closeFileTab,
            onCreateNewFile = viewModel::createNewFile,
            onContentChanged = viewModel::onEditorContentChanged,
            onSaveFile = viewModel::saveActiveFile,
            onRefreshTree = viewModel::refreshFileTree,
            onOpenGitSheet = viewModel::openGitSheet,
            onLoadGitDiff = viewModel::loadGitDiff,
            onCommitGit = viewModel::commitGitChanges,
            onImportSafFolder = onImportSafFolder,
            onExportSafFolder = onExportSafFolder,
        )
        PrimaryTab.TERMINAL -> TerminalScreen(
            state = state,
            sessionProvider = viewModel::getTerminalSession,
            onCreateTab = viewModel::createTerminalTab,
            onSelectTab = viewModel::selectTerminalTab,
            onCloseTab = viewModel::closeTerminalTab,
            onSendSignal = viewModel::sendTerminalSignal,
        )
        PrimaryTab.PREVIEW -> PreviewScreen(
            state = state,
            onUpdateUrl = viewModel::updatePreviewUrl,
            onConsoleEvent = viewModel::recordPreviewConsoleEvent,
            onClearConsole = viewModel::clearPreviewConsole,
            onSendErrorToAgent = viewModel::sendPreviewErrorToAgent,
            onScreenshotCaptured = viewModel::submitPreviewScreenshotReply,
        )
    }
}

@Composable
private fun AdeTopBar(
    state: AdeUiState,
    isTablet: Boolean,
    showCompactModelPill: Boolean,
    onOpenDrawer: () -> Unit,
    onOpenProviders: () -> Unit,
    onToggleSplit: () -> Unit,
) {
    val healthColor = when {
        state.health.degradedModeActive -> AdeTheme.colors.amber
        state.health.coreConnected -> AdeTheme.colors.emerald
        else -> AdeTheme.colors.textMuted
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(AdeTheme.colors.surface)
            .statusBarsPadding(),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 6.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.weight(1f),
            ) {
                TactileIconButton(
                    icon = Icons.Rounded.Menu,
                    contentDescription = stringResource(R.string.nav_drawer_open),
                    onClick = onOpenDrawer,
                )
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .clickable(onClick = onOpenDrawer)
                        .padding(horizontal = 4.dp),
                ) {
                    Text(
                        text = state.activeWorkspace?.name ?: stringResource(R.string.app_name),
                        style = MaterialTheme.typography.titleSmall,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = state.activeSession?.title ?: stringResource(R.string.drawer_sessions),
                        style = MaterialTheme.typography.labelSmall,
                        color = AdeTheme.colors.textMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (showCompactModelPill) {
                    Row(
                        modifier = Modifier
                            .defaultMinSize(minHeight = 36.dp)
                            .clip(AdeRadii.Chip)
                            .background(AdeTheme.colors.elevated)
                            .border(1.dp, AdeTheme.colors.hairlineBorder, AdeRadii.Chip)
                            .clickable(onClick = onOpenProviders)
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        StatusDot(color = healthColor, size = 7.dp)
                        Text(
                            text = state.activeModelLabel.ifBlank { stringResource(R.string.topbar_model_unselected) },
                            style = AdeCodeTextStyles.TabularMetric,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.width(if (isTablet) 140.dp else 96.dp),
                        )
                    }
                } else {
                    StatusDot(color = healthColor, size = 8.dp)
                }

                if (isTablet) {
                    TactileIconButton(
                        icon = Icons.AutoMirrored.Rounded.ViewSidebar,
                        contentDescription = stringResource(R.string.topbar_toggle_split),
                        tint = if (state.splitPaneEnabled) AdeTheme.colors.accentBlue else AdeTheme.colors.textMuted,
                        onClick = onToggleSplit,
                    )
                }

                TactileIconButton(
                    icon = Icons.Rounded.Settings,
                    contentDescription = stringResource(R.string.nav_settings),
                    onClick = onOpenProviders,
                )
            }
        }
        HorizontalDivider(color = AdeTheme.colors.hairlineBorder)
    }
}

private data class NavTabSpec(val tab: PrimaryTab, val labelRes: Int, val icon: ImageVector)

private val NAV_TABS = listOf(
    NavTabSpec(PrimaryTab.AGENT, R.string.nav_agent, Icons.Rounded.AutoAwesome),
    NavTabSpec(PrimaryTab.CODE, R.string.nav_code, Icons.Rounded.Code),
    NavTabSpec(PrimaryTab.TERMINAL, R.string.nav_terminal, Icons.Rounded.Terminal),
    NavTabSpec(PrimaryTab.PREVIEW, R.string.nav_preview, Icons.Rounded.Web),
)

@Composable
private fun AdeBottomNavBar(
    activeTab: PrimaryTab,
    onSelectTab: (PrimaryTab) -> Unit,
) {
    Column {
        HorizontalDivider(color = AdeTheme.colors.hairlineBorder)
        NavigationBar(
            containerColor = AdeTheme.colors.surface,
            tonalElevation = 0.dp,
        ) {
            for (spec in NAV_TABS) {
                NavigationBarItem(
                    selected = activeTab == spec.tab,
                    onClick = { onSelectTab(spec.tab) },
                    icon = {
                        Icon(
                            imageVector = spec.icon,
                            contentDescription = stringResource(spec.labelRes),
                        )
                    },
                    label = {
                        Text(
                            text = stringResource(spec.labelRes),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    },
                )
            }
        }
    }
}

@Composable
private fun AdeNavigationRail(
    activeTab: PrimaryTab,
    splitActive: Boolean,
    splitSecondaryTab: PrimaryTab,
    onSelectTab: (PrimaryTab) -> Unit,
    onOpenProviders: () -> Unit,
) {
    NavigationRail(
        containerColor = AdeTheme.colors.surface,
        modifier = Modifier
            .width(72.dp)
            .fillMaxHeight(),
    ) {
        Spacer(modifier = Modifier.size(8.dp))
        for (spec in NAV_TABS) {
            val selected = if (splitActive) {
                spec.tab == PrimaryTab.AGENT || spec.tab == splitSecondaryTab
            } else {
                activeTab == spec.tab
            }
            NavigationRailItem(
                selected = selected,
                onClick = { onSelectTab(spec.tab) },
                icon = {
                    Icon(
                        imageVector = spec.icon,
                        contentDescription = stringResource(spec.labelRes),
                    )
                },
                label = {
                    Text(
                        text = stringResource(spec.labelRes),
                        style = MaterialTheme.typography.labelSmall,
                        maxLines = 1,
                    )
                },
            )
        }
        Spacer(modifier = Modifier.weight(1f))
        TactileIconButton(
            icon = Icons.Rounded.Settings,
            contentDescription = stringResource(R.string.nav_settings),
            onClick = onOpenProviders,
        )
        Spacer(modifier = Modifier.size(8.dp))
    }
}

@Composable
private fun AdeNavigationDrawerContent(
    state: AdeUiState,
    onSelectWorkspace: (String) -> Unit,
    onNewWorkspace: () -> Unit,
    onImportSaf: () -> Unit,
    onExportSaf: () -> Unit,
    onSelectSession: (String) -> Unit,
    onNewSession: () -> Unit,
    onOpenOverlay: (OverlayPanel) -> Unit,
    onSetLanguage: (String) -> Unit,
    onSetTheme: (AppThemeMode) -> Unit,
) {
    ModalDrawerSheet(
        drawerContainerColor = AdeTheme.colors.surface,
        modifier = Modifier.width(300.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 12.dp, vertical = 14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(
                text = stringResource(R.string.app_name),
                style = MaterialTheme.typography.headlineSmall,
                modifier = Modifier.padding(horizontal = 8.dp),
            )

            // Health summary row
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(AdeRadii.InnerControl)
                    .background(AdeTheme.colors.elevated)
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    StatusDot(
                        color = if (state.health.coreConnected) AdeTheme.colors.emerald else AdeTheme.colors.amber,
                    )
                    Text(
                        text = if (state.health.coreConnected) {
                            stringResource(R.string.health_connected)
                        } else {
                            stringResource(R.string.health_offline)
                        },
                        style = MaterialTheme.typography.labelMedium,
                    )
                }
                Text(
                    text = stringResource(R.string.health_mem_mb, state.health.availableMemoryMb),
                    style = AdeCodeTextStyles.TabularMetric,
                    color = AdeTheme.colors.textMuted,
                )
            }

            HorizontalDivider(color = AdeTheme.colors.subtleBorder)

            // Workspaces
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.drawer_workspaces),
                    style = MaterialTheme.typography.labelLarge,
                    color = AdeTheme.colors.textMuted,
                )
                TextButton(onClick = onNewWorkspace) {
                    Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(16.dp))
                    Text(stringResource(R.string.action_create))
                }
            }
            for (ws in state.workspaces) {
                NavigationDrawerItem(
                    label = { Text(ws.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    selected = ws.id == state.activeWorkspaceId,
                    onClick = { onSelectWorkspace(ws.id) },
                    icon = { Icon(Icons.Rounded.Folder, contentDescription = null) },
                )
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedButton(
                    onClick = onImportSaf,
                    shape = AdeRadii.InnerControl,
                    modifier = Modifier.weight(1f),
                ) {
                    Text(stringResource(R.string.drawer_import_saf), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                OutlinedButton(
                    onClick = onExportSaf,
                    shape = AdeRadii.InnerControl,
                    modifier = Modifier.weight(1f),
                ) {
                    Text(stringResource(R.string.drawer_export_saf), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }

            HorizontalDivider(color = AdeTheme.colors.subtleBorder)

            // Sessions
            Row(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.drawer_sessions),
                    style = MaterialTheme.typography.labelLarge,
                    color = AdeTheme.colors.textMuted,
                )
                TextButton(onClick = onNewSession) {
                    Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(16.dp))
                    Text(stringResource(R.string.drawer_new_session))
                }
            }
            for (sess in state.sessions.take(6)) {
                NavigationDrawerItem(
                    label = { Text(sess.title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    selected = sess.id == state.activeSessionId,
                    onClick = { onSelectSession(sess.id) },
                    icon = { Icon(Icons.Rounded.AutoAwesome, contentDescription = null) },
                )
            }

            HorizontalDivider(color = AdeTheme.colors.subtleBorder)

            // Extensions & Runtime
            Text(
                text = stringResource(R.string.drawer_section_tools),
                style = MaterialTheme.typography.labelLarge,
                color = AdeTheme.colors.textMuted,
                modifier = Modifier.padding(horizontal = 8.dp),
            )
            NavigationDrawerItem(
                label = { Text(stringResource(R.string.drawer_providers)) },
                selected = false,
                onClick = { onOpenOverlay(OverlayPanel.PROVIDERS) },
                icon = { Icon(Icons.Rounded.Settings, contentDescription = null) },
            )
            NavigationDrawerItem(
                label = { Text(stringResource(R.string.drawer_packs)) },
                selected = false,
                onClick = { onOpenOverlay(OverlayPanel.PACKS) },
                icon = { Icon(Icons.Rounded.Inventory2, contentDescription = null) },
            )
            NavigationDrawerItem(
                label = { Text(stringResource(R.string.drawer_skills)) },
                selected = false,
                onClick = { onOpenOverlay(OverlayPanel.SKILLS) },
                icon = { Icon(Icons.Rounded.Extension, contentDescription = null) },
            )
            NavigationDrawerItem(
                label = { Text(stringResource(R.string.drawer_mcp)) },
                selected = false,
                onClick = { onOpenOverlay(OverlayPanel.MCP) },
                icon = { Icon(Icons.Rounded.Hub, contentDescription = null) },
            )
            NavigationDrawerItem(
                label = { Text(stringResource(R.string.drawer_memory)) },
                selected = false,
                onClick = { onOpenOverlay(OverlayPanel.MEMORY) },
                icon = { Icon(Icons.Rounded.Psychology, contentDescription = null) },
            )

            HorizontalDivider(color = AdeTheme.colors.subtleBorder)

            // Language & Theme Switchers
            Text(
                text = stringResource(R.string.language_title),
                style = MaterialTheme.typography.labelLarge,
                color = AdeTheme.colors.textMuted,
                modifier = Modifier.padding(horizontal = 8.dp),
            )
            Row(
                modifier = Modifier.padding(horizontal = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                FilterChip(
                    selected = state.languageTag.startsWith("en"),
                    onClick = { onSetLanguage("en") },
                    label = { Text(stringResource(R.string.language_en)) },
                )
                FilterChip(
                    selected = state.languageTag.startsWith("vi"),
                    onClick = { onSetLanguage("vi") },
                    label = { Text(stringResource(R.string.language_vi)) },
                )
            }

            Text(
                text = stringResource(R.string.theme_title),
                style = MaterialTheme.typography.labelLarge,
                color = AdeTheme.colors.textMuted,
                modifier = Modifier.padding(horizontal = 8.dp),
            )
            Row(
                modifier = Modifier.padding(horizontal = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                FilterChip(
                    selected = state.themeMode == AppThemeMode.DARK,
                    onClick = { onSetTheme(AppThemeMode.DARK) },
                    label = { Text(stringResource(R.string.theme_dark), style = MaterialTheme.typography.labelSmall) },
                )
                FilterChip(
                    selected = state.themeMode == AppThemeMode.LIGHT,
                    onClick = { onSetTheme(AppThemeMode.LIGHT) },
                    label = { Text(stringResource(R.string.theme_light), style = MaterialTheme.typography.labelSmall) },
                )
            }

            HorizontalDivider(color = AdeTheme.colors.subtleBorder)

            NavigationDrawerItem(
                label = { Text(stringResource(R.string.drawer_onboarding)) },
                selected = false,
                onClick = { onOpenOverlay(OverlayPanel.ONBOARDING) },
                icon = { Icon(Icons.AutoMirrored.Rounded.HelpOutline, contentDescription = null) },
            )
            NavigationDrawerItem(
                label = { Text(stringResource(R.string.drawer_licenses)) },
                selected = false,
                onClick = { onOpenOverlay(OverlayPanel.LICENSES) },
                icon = { Icon(Icons.Rounded.Gavel, contentDescription = null) },
            )
        }
    }
}

@Composable
private fun NewWorkspaceDialog(
    onDismiss: () -> Unit,
    onCreate: (String) -> Unit,
) {
    var name by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        shape = AdeRadii.Dialog,
        containerColor = AdeTheme.colors.surface,
        title = { Text(stringResource(R.string.drawer_new_workspace)) },
        text = {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it },
                placeholder = { Text(stringResource(R.string.workspace_name_placeholder)) },
                singleLine = true,
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            Button(
                onClick = { onCreate(name.trim()) },
                enabled = name.isNotBlank(),
                shape = AdeRadii.InnerControl,
            ) {
                Text(stringResource(R.string.action_create))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}
