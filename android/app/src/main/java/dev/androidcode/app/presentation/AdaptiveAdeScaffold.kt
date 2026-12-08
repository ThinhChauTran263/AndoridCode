package dev.androidcode.app.presentation

import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.HelpOutline
import androidx.compose.material.icons.automirrored.rounded.ViewSidebar
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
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
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeMotion
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.AppleIconTile
import dev.androidcode.app.designsystem.CapabilityBadge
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
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.designsystem.tactilePressScale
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
 * - Atmospheric [LiquidGlassBackdrop] beneath all floating chrome in Dark Obsidian & Light Porcelain.
 * - Phone (`< 600dp`): Floating Liquid Glass top capsule + unified `ModalNavigationDrawer` +
 *   floating iOS 26 Liquid Glass bottom dock.
 * - Tablet/Foldable (`>= 600dp` / `>= 840dp`): floating `74dp` Liquid Glass navigation rail +
 *   concentric rounded split panes without resetting active streams on resize.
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
        LiquidGlassBackdrop(modifier = Modifier.fillMaxSize()) {
            BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
                val paneWidth = maxWidth
                val isTablet = paneWidth >= 600.dp
                val isExpanded = paneWidth >= 840.dp
                val showSplit = isTablet && state.splitPaneEnabled
                val colors = AdeTheme.colors

                Scaffold(
                    containerColor = Color.Transparent,
                    topBar = {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .statusBarsPadding()
                                .padding(bottom = 4.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            AdeTopBar(
                                state = state,
                                isTablet = isTablet,
                                showCompactModelPill = paneWidth >= 340.dp,
                                onOpenDrawer = { coroutineScope.launch { drawerState.open() } },
                                onOpenProviders = { viewModel.openOverlay(OverlayPanel.PROVIDERS) },
                                onToggleSplit = { viewModel.toggleSplitPane() },
                            )
                            if (state.showOnboardingBanner) {
                                OnboardingGlassPill(
                                    onOpenOnboarding = { viewModel.openOverlay(OverlayPanel.ONBOARDING) },
                                    onDismiss = viewModel::dismissOnboardingBanner,
                                )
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
                        }

                        if (showSplit) {
                            val chatWeight = if (isExpanded) 0.44f else 0.48f
                            Row(
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxHeight()
                                    .padding(start = 8.dp, end = 10.dp, top = 4.dp, bottom = 10.dp),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                ConcentricPaneFrame(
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
                                ConcentricPaneFrame(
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
                            }
                        } else if (isTablet) {
                            ConcentricPaneFrame(
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxHeight()
                                    .padding(start = 8.dp, end = 10.dp, top = 4.dp, bottom = 10.dp),
                            ) {
                                RenderPrimaryPane(
                                    tab = state.activeTab,
                                    state = state,
                                    viewModel = viewModel,
                                    onImportSafFolder = onImportSafFolder,
                                    onExportSafFolder = onExportSafFolder,
                                    onPickImageAttachment = onPickImageAttachment,
                                )
                            }
                        } else {
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .fillMaxHeight(),
                            ) {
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

                // Full-screen Overlays (Providers, Packs, Skills, MCP, Memory, Licenses, Onboarding)
                if (state.overlayPanel != OverlayPanel.NONE) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(colors.canvas),
                    ) {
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
                                onTestConnection = viewModel::saveAndTestProviderConnection,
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
private fun ConcentricPaneFrame(
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val colors = AdeTheme.colors
    Box(
        modifier = modifier
            .clip(AdeRadii.OuterBezel)
            .background(colors.canvas.copy(alpha = if (colors.isDark) 0.52f else 0.62f))
            .border(1.dp, colors.hairlineBorder, AdeRadii.OuterBezel),
    ) {
        content()
    }
}

@Composable
private fun OnboardingGlassPill(
    onOpenOnboarding: () -> Unit,
    onDismiss: () -> Unit,
) {
    val colors = AdeTheme.colors
    LiquidGlassSurface(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp),
        shape = AdeRadii.Chip,
        thickness = GlassThickness.Regular,
        tone = GlassTone.Accent,
        shadowElevation = 4.dp,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 10.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AppleIconTile(
                icon = Icons.Rounded.AutoAwesome,
                tileColor = colors.tileEmerald,
                size = 24.dp,
                iconSize = 14.dp,
            )
            Text(
                text = stringResource(R.string.onboarding_title),
                style = MaterialTheme.typography.labelMedium,
                color = colors.textPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            LiquidGlassButton(
                onClick = onOpenOnboarding,
                style = GlassButtonStyle.Tinted,
                minHeight = 32.dp,
                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
            ) {
                Text(
                    text = stringResource(R.string.drawer_onboarding),
                    style = MaterialTheme.typography.labelSmall,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            TactileIconButton(
                icon = Icons.Rounded.Close,
                contentDescription = stringResource(R.string.action_dismiss),
                tint = colors.textSecondary,
                iconSize = 16.dp,
                onClick = onDismiss,
            )
        }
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
    val colors = AdeTheme.colors
    val healthColor = when {
        state.health.degradedModeActive -> colors.amber
        state.health.coreConnected -> colors.emerald
        else -> colors.textMuted
    }

    LiquidGlassSurface(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 12.dp, end = 12.dp, top = 6.dp),
        shape = AdeRadii.FloatingDock,
        thickness = GlassThickness.Thick,
        shadowElevation = 6.dp,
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
                    tint = colors.textPrimary,
                    onClick = onOpenDrawer,
                )
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .clip(AdeRadii.InnerControl)
                        .clickable(onClick = onOpenDrawer)
                        .padding(horizontal = 6.dp, vertical = 2.dp),
                ) {
                    Text(
                        text = state.activeWorkspace?.name ?: stringResource(R.string.app_name),
                        style = MaterialTheme.typography.titleSmall,
                        color = colors.textPrimary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = state.activeSession?.title ?: stringResource(R.string.drawer_sessions),
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.textMuted,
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
                    LiquidGlassSurface(
                        shape = AdeRadii.Chip,
                        thickness = GlassThickness.Thin,
                        tone = if (state.health.degradedModeActive) GlassTone.Warn else GlassTone.Neutral,
                        refractedSheen = false,
                        onClick = onOpenProviders,
                    ) {
                        Row(
                            modifier = Modifier
                                .defaultMinSize(minHeight = 34.dp)
                                .padding(horizontal = 10.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            StatusDot(color = healthColor, size = 7.dp, glow = true)
                            Text(
                                text = state.activeModelLabel.ifBlank {
                                    stringResource(R.string.topbar_model_unselected)
                                },
                                style = AdeCodeTextStyles.TabularMetric,
                                color = colors.textPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.widthIn(max = if (isTablet) 148.dp else 94.dp),
                            )
                        }
                    }
                } else {
                    StatusDot(color = healthColor, size = 8.dp, glow = true)
                }

                if (isTablet) {
                    TactileIconButton(
                        icon = Icons.AutoMirrored.Rounded.ViewSidebar,
                        contentDescription = stringResource(R.string.topbar_toggle_split),
                        tint = if (state.splitPaneEnabled) colors.accent else colors.textMuted,
                        glassCircle = state.splitPaneEnabled,
                        onClick = onToggleSplit,
                    )
                }

                TactileIconButton(
                    icon = Icons.Rounded.Settings,
                    contentDescription = stringResource(R.string.nav_settings),
                    tint = colors.textPrimary,
                    onClick = onOpenProviders,
                )
            }
        }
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
    val colors = AdeTheme.colors
    Box(
        modifier = Modifier
            .fillMaxWidth()
            .navigationBarsPadding()
            .padding(horizontal = 14.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        LiquidGlassSurface(
            modifier = Modifier
                .fillMaxWidth()
                .height(62.dp),
            shape = AdeRadii.FloatingDock,
            thickness = GlassThickness.Thick,
            shadowElevation = 12.dp,
        ) {
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 6.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (spec in NAV_TABS) {
                    val isSelected = activeTab == spec.tab
                    val interactionSource = remember { MutableInteractionSource() }
                    val itemColor by animateColorAsState(
                        targetValue = if (isSelected) colors.accent else colors.textMuted,
                        animationSpec = AdeMotion.effects(),
                        label = "dock_tab_color",
                    )
                    val activePillAlpha by animateFloatAsState(
                        targetValue = if (isSelected) 1f else 0f,
                        animationSpec = AdeMotion.effects(),
                        label = "dock_pill_alpha",
                    )

                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .tactilePressScale(interactionSource, pressedScale = 0.94f)
                            .clip(AdeRadii.Chip)
                            .semantics(mergeDescendants = true) {
                                selected = isSelected
                                role = Role.Tab
                            }
                            .clickable(
                                interactionSource = interactionSource,
                                indication = null,
                                onClick = { onSelectTab(spec.tab) },
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (activePillAlpha > 0.01f) {
                            LiquidGlassSurface(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .graphicsLayer { alpha = activePillAlpha },
                                shape = AdeRadii.Chip,
                                thickness = GlassThickness.Thin,
                                tone = GlassTone.Accent,
                                refractedSheen = true,
                            ) {}
                        }
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            Icon(
                                imageVector = spec.icon,
                                contentDescription = null,
                                tint = itemColor,
                                modifier = Modifier.size(20.dp),
                            )
                            Text(
                                text = stringResource(spec.labelRes),
                                style = MaterialTheme.typography.labelSmall,
                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                                color = itemColor,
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
private fun AdeNavigationRail(
    activeTab: PrimaryTab,
    splitActive: Boolean,
    splitSecondaryTab: PrimaryTab,
    onSelectTab: (PrimaryTab) -> Unit,
    onOpenProviders: () -> Unit,
) {
    val colors = AdeTheme.colors
    Box(
        modifier = Modifier
            .fillMaxHeight()
            .padding(start = 10.dp, top = 4.dp, bottom = 10.dp),
    ) {
        LiquidGlassSurface(
            modifier = Modifier
                .width(74.dp)
                .fillMaxHeight(),
            shape = AdeRadii.FloatingRail,
            thickness = GlassThickness.Thick,
            shadowElevation = 8.dp,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 6.dp, vertical = 10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                for (spec in NAV_TABS) {
                    val isSelected = if (splitActive) {
                        spec.tab == PrimaryTab.AGENT || spec.tab == splitSecondaryTab
                    } else {
                        activeTab == spec.tab
                    }
                    val interactionSource = remember { MutableInteractionSource() }
                    val itemColor by animateColorAsState(
                        targetValue = if (isSelected) colors.accent else colors.textMuted,
                        animationSpec = AdeMotion.effects(),
                        label = "rail_tab_color",
                    )
                    val activePillAlpha by animateFloatAsState(
                        targetValue = if (isSelected) 1f else 0f,
                        animationSpec = AdeMotion.effects(),
                        label = "rail_pill_alpha",
                    )

                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(54.dp)
                            .tactilePressScale(interactionSource, pressedScale = 0.94f)
                            .clip(AdeRadii.InnerControl)
                            .semantics(mergeDescendants = true) {
                                selected = isSelected
                                role = Role.Tab
                            }
                            .clickable(
                                interactionSource = interactionSource,
                                indication = null,
                                onClick = { onSelectTab(spec.tab) },
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (activePillAlpha > 0.01f) {
                            LiquidGlassSurface(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .graphicsLayer { alpha = activePillAlpha },
                                shape = AdeRadii.InnerControl,
                                thickness = GlassThickness.Thin,
                                tone = GlassTone.Accent,
                                refractedSheen = true,
                            ) {}
                        }
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            Icon(
                                imageVector = spec.icon,
                                contentDescription = null,
                                tint = itemColor,
                                modifier = Modifier.size(20.dp),
                            )
                            Text(
                                text = stringResource(spec.labelRes),
                                style = MaterialTheme.typography.labelSmall,
                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                                color = itemColor,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                Spacer(modifier = Modifier.weight(1f))
                GlassHairlineDivider(modifier = Modifier.padding(horizontal = 6.dp))
                TactileIconButton(
                    icon = Icons.Rounded.Settings,
                    contentDescription = stringResource(R.string.drawer_providers),
                    tint = colors.textSecondary,
                    glassCircle = true,
                    onClick = onOpenProviders,
                )
            }
        }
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
    val colors = AdeTheme.colors

    ModalDrawerSheet(
        drawerContainerColor = colors.canvasElevated,
        drawerShape = RoundedCornerShape(topEnd = 26.dp, bottomEnd = 26.dp),
        modifier = Modifier.width(308.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            // Brand header
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp, vertical = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                AppleIconTile(
                    icon = Icons.Rounded.AutoAwesome,
                    tileColor = colors.tileEmerald,
                    size = 34.dp,
                    iconSize = 19.dp,
                )
                Text(
                    text = stringResource(R.string.app_name),
                    style = MaterialTheme.typography.headlineSmall,
                    color = colors.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            // System health glass pill
            LiquidGlassSurface(
                modifier = Modifier.fillMaxWidth(),
                shape = AdeRadii.Card,
                thickness = GlassThickness.Regular,
                tone = if (state.health.coreConnected) GlassTone.Accent else GlassTone.Warn,
                refractedSheen = false,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 9.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.weight(1f),
                    ) {
                        StatusDot(
                            color = if (state.health.coreConnected) colors.emerald else colors.amber,
                            size = 7.5.dp,
                            glow = true,
                        )
                        Text(
                            text = if (state.health.coreConnected) {
                                stringResource(R.string.health_connected)
                            } else {
                                stringResource(R.string.health_offline)
                            },
                            style = MaterialTheme.typography.labelMedium,
                            color = colors.textPrimary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    CapabilityBadge(
                        label = stringResource(R.string.health_mem_mb, state.health.availableMemoryMb),
                        containerColor = colors.surface,
                        contentColor = colors.textSecondary,
                        style = AdeCodeTextStyles.TabularMetric,
                    )
                }
            }

            GlassHairlineDivider()

            // Workspaces
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.drawer_workspaces),
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textSecondary,
                )
                LiquidGlassChip(
                    label = stringResource(R.string.action_create),
                    selected = false,
                    leadingIcon = Icons.Rounded.Add,
                    compact = true,
                    onClick = onNewWorkspace,
                )
            }
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                for (ws in state.workspaces) {
                    DrawerLinearRow(
                        label = ws.name,
                        icon = Icons.Rounded.Folder,
                        selected = ws.id == state.activeWorkspaceId,
                        onClick = { onSelectWorkspace(ws.id) },
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                LiquidGlassButton(
                    onClick = onImportSaf,
                    style = GlassButtonStyle.Glass,
                    shape = AdeRadii.InnerControl,
                    minHeight = 38.dp,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Text(
                        text = stringResource(R.string.drawer_import_saf),
                        style = MaterialTheme.typography.labelMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                LiquidGlassButton(
                    onClick = onExportSaf,
                    style = GlassButtonStyle.Glass,
                    shape = AdeRadii.InnerControl,
                    minHeight = 38.dp,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 6.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Text(
                        text = stringResource(R.string.drawer_export_saf),
                        style = MaterialTheme.typography.labelMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            GlassHairlineDivider()

            // Sessions
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.drawer_sessions),
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textSecondary,
                )
                LiquidGlassChip(
                    label = stringResource(R.string.drawer_new_session),
                    selected = false,
                    leadingIcon = Icons.Rounded.Add,
                    compact = true,
                    onClick = onNewSession,
                )
            }
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                for (sess in state.sessions.take(6)) {
                    DrawerLinearRow(
                        label = sess.title,
                        icon = Icons.Rounded.AutoAwesome,
                        selected = sess.id == state.activeSessionId,
                        onClick = { onSelectSession(sess.id) },
                    )
                }
            }

            GlassHairlineDivider()

            // Extensions & Runtime (Apple Settings grouped icon tiles)
            Text(
                text = stringResource(R.string.drawer_section_tools),
                style = MaterialTheme.typography.titleSmall,
                color = colors.textSecondary,
                modifier = Modifier.padding(horizontal = 4.dp),
            )
            HairlineCard(
                containerColor = colors.surface,
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            ) {
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_providers),
                    icon = Icons.Rounded.Settings,
                    tileColor = colors.tileBlue,
                    onClick = { onOpenOverlay(OverlayPanel.PROVIDERS) },
                )
                GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_packs),
                    icon = Icons.Rounded.Inventory2,
                    tileColor = colors.tileEmerald,
                    onClick = { onOpenOverlay(OverlayPanel.PACKS) },
                )
                GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_skills),
                    icon = Icons.Rounded.Extension,
                    tileColor = colors.tileIndigo,
                    onClick = { onOpenOverlay(OverlayPanel.SKILLS) },
                )
                GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_mcp),
                    icon = Icons.Rounded.Hub,
                    tileColor = colors.tileTeal,
                    onClick = { onOpenOverlay(OverlayPanel.MCP) },
                )
                GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_memory),
                    icon = Icons.Rounded.Psychology,
                    tileColor = colors.tileAmber,
                    onClick = { onOpenOverlay(OverlayPanel.MEMORY) },
                )
            }

            GlassHairlineDivider()

            // Preferences (Language + Appearance)
            Text(
                text = stringResource(R.string.drawer_section_system),
                style = MaterialTheme.typography.titleSmall,
                color = colors.textSecondary,
                modifier = Modifier.padding(horizontal = 4.dp),
            )
            Column(
                modifier = Modifier.padding(horizontal = 2.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = stringResource(R.string.language_title),
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.textMuted,
                    modifier = Modifier.padding(horizontal = 2.dp),
                )
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    LiquidGlassChip(
                        label = stringResource(R.string.language_en),
                        selected = state.languageTag.startsWith("en"),
                        compact = true,
                        onClick = { onSetLanguage("en") },
                    )
                    LiquidGlassChip(
                        label = stringResource(R.string.language_vi),
                        selected = state.languageTag.startsWith("vi"),
                        compact = true,
                        onClick = { onSetLanguage("vi") },
                    )
                }

                Text(
                    text = stringResource(R.string.theme_title),
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.textMuted,
                    modifier = Modifier.padding(horizontal = 2.dp),
                )
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    LiquidGlassChip(
                        label = stringResource(R.string.theme_dark),
                        selected = state.themeMode == AppThemeMode.DARK,
                        compact = true,
                        onClick = { onSetTheme(AppThemeMode.DARK) },
                    )
                    LiquidGlassChip(
                        label = stringResource(R.string.theme_light),
                        selected = state.themeMode == AppThemeMode.LIGHT,
                        compact = true,
                        onClick = { onSetTheme(AppThemeMode.LIGHT) },
                    )
                    LiquidGlassChip(
                        label = stringResource(R.string.theme_system),
                        selected = state.themeMode == AppThemeMode.SYSTEM,
                        compact = true,
                        onClick = { onSetTheme(AppThemeMode.SYSTEM) },
                    )
                }
            }

            GlassHairlineDivider()

            // Setup Guide & Licenses
            HairlineCard(
                containerColor = colors.surface,
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            ) {
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_onboarding),
                    icon = Icons.AutoMirrored.Rounded.HelpOutline,
                    tileColor = colors.tileSlate,
                    onClick = { onOpenOverlay(OverlayPanel.ONBOARDING) },
                )
                GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_licenses),
                    icon = Icons.Rounded.Gavel,
                    tileColor = colors.tileSlate,
                    onClick = { onOpenOverlay(OverlayPanel.LICENSES) },
                )
            }
        }
    }
}

@Composable
private fun DrawerLinearRow(
    label: String,
    icon: ImageVector,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    val interactionSource = remember { MutableInteractionSource() }
    val bgColor by animateColorAsState(
        targetValue = if (selected) colors.accentSubtle else Color.Transparent,
        animationSpec = AdeMotion.effects(),
        label = "drawer_row_bg",
    )
    val borderColor by animateColorAsState(
        targetValue = if (selected) colors.accent.copy(alpha = 0.28f) else Color.Transparent,
        animationSpec = AdeMotion.effects(),
        label = "drawer_row_border",
    )
    val fgColor by animateColorAsState(
        targetValue = if (selected) colors.accent else colors.textPrimary,
        animationSpec = AdeMotion.effects(),
        label = "drawer_row_fg",
    )

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 42.dp)
            .tactilePressScale(interactionSource, pressedScale = 0.98f)
            .clip(AdeRadii.InnerControl)
            .background(bgColor, AdeRadii.InnerControl)
            .border(0.75.dp, borderColor, AdeRadii.InnerControl)
            .semantics(mergeDescendants = true) { this.selected = selected }
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick,
            )
            .padding(horizontal = 8.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            modifier = Modifier
                .width(3.dp)
                .height(18.dp)
                .clip(AdeRadii.Chip)
                .background(if (selected) colors.accent else Color.Transparent),
        )
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = if (selected) colors.accent else colors.textMuted,
            modifier = Modifier.size(18.dp),
        )
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
            color = fgColor,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
private fun DrawerSettingsTileRow(
    label: String,
    icon: ImageVector,
    tileColor: Color,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    val interactionSource = remember { MutableInteractionSource() }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 46.dp)
            .tactilePressScale(interactionSource, pressedScale = 0.98f)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                onClick = onClick,
            )
            .padding(horizontal = 12.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        AppleIconTile(
            icon = icon,
            tileColor = tileColor,
            size = 28.dp,
            iconSize = 16.dp,
        )
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = colors.textPrimary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Icon(
            imageVector = Icons.Rounded.ChevronRight,
            contentDescription = null,
            tint = colors.textMuted,
            modifier = Modifier.size(18.dp),
        )
    }
}

@Composable
private fun NewWorkspaceDialog(
    onDismiss: () -> Unit,
    onCreate: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    var name by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        shape = AdeRadii.Dialog,
        containerColor = colors.canvasElevated,
        title = {
            Text(
                text = stringResource(R.string.drawer_new_workspace),
                style = MaterialTheme.typography.titleLarge,
                color = colors.textPrimary,
            )
        },
        text = {
            LiquidGlassTextField(
                value = name,
                onValueChange = { name = it },
                placeholder = stringResource(R.string.workspace_name_placeholder),
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            LiquidGlassButton(
                onClick = { onCreate(name.trim()) },
                style = GlassButtonStyle.Primary,
                enabled = name.isNotBlank(),
                minHeight = 40.dp,
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            ) {
                Text(
                    text = stringResource(R.string.action_create),
                    style = MaterialTheme.typography.labelLarge,
                )
            }
        },
        dismissButton = {
            LiquidGlassButton(
                onClick = onDismiss,
                style = GlassButtonStyle.Glass,
                minHeight = 40.dp,
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
            ) {
                Text(
                    text = stringResource(R.string.action_cancel),
                    style = MaterialTheme.typography.labelLarge,
                )
            }
        },
    )
}
