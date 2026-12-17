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
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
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
import androidx.compose.material.icons.rounded.BrightnessAuto
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.CreateNewFolder
import androidx.compose.material.icons.rounded.DarkMode
import androidx.compose.material.icons.rounded.DashboardCustomize
import androidx.compose.material.icons.rounded.ElectricalServices
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.FileDownload
import androidx.compose.material.icons.rounded.FileUpload
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Gavel
import androidx.compose.material.icons.rounded.Groups
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Inventory2
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.LightMode
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Menu
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Storage
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.Translate
import androidx.compose.material.icons.rounded.Web
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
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
import dev.androidcode.app.data.preferences.UiShellMode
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
import dev.androidcode.app.presentation.panels.DocumentViewerSheet
import dev.androidcode.app.presentation.panels.LicensesOverlay
import dev.androidcode.app.presentation.panels.OnboardingOverlay
import dev.androidcode.app.presentation.panels.WorkspaceHubOverlay
import dev.androidcode.app.presentation.preview.PreviewScreen
import dev.androidcode.app.presentation.settings.ProviderSettingsScreen
import dev.androidcode.app.presentation.settings.RuntimeEnvironmentsScreen
import dev.androidcode.app.presentation.settings.StorageSettingsScreen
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
    onStartVoiceInput: () -> Unit = {},
    webShellAvailable: Boolean = false,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val drawerState = rememberDrawerState(initialValue = DrawerValue.Closed)
    val coroutineScope = rememberCoroutineScope()
    var showNewWorkspaceDialog by rememberSaveable { mutableStateOf(false) }

    fun handleOpenPluginViewer(plugin: dev.androidcode.app.domain.model.BuiltinPluginItem) {
        val opened = viewModel.openViewerForPlugin(plugin)
        if (!opened) {
            val extLabel = plugin.viewerExtensions.firstOrNull()?.uppercase()?.let { ".$it" } ?: plugin.name
            viewModel.notifyStatusMessage(
                context.getString(R.string.plugins_no_matching_file_toast, extLabel, plugin.skillCommand),
            )
            viewModel.updateComposerText("${plugin.skillCommand} ")
            viewModel.selectTab(PrimaryTab.AGENT)
        }
    }

    // System back / swipe-back LIFO priority (last enabled BackHandler wins):
    // Document Viewer -> Overlay panels (Workspace Hub, Provider Settings, Onboarding, Licenses) -> Side Chat -> Drawer.
    BackHandler(enabled = drawerState.isOpen) {
        coroutineScope.launch { drawerState.close() }
    }
    BackHandler(enabled = state.sideChatOpen) {
        viewModel.toggleSideChat(false)
    }
    BackHandler(enabled = state.overlayPanel != OverlayPanel.NONE) {
        viewModel.closeOverlay()
    }
    BackHandler(enabled = state.activeDocumentViewerPath != null) {
        viewModel.closeDocumentViewer()
    }

    ModalNavigationDrawer(
        drawerState = drawerState,
        gesturesEnabled = state.overlayPanel == OverlayPanel.NONE,
        drawerContent = {
            AdeNavigationDrawerContent(
                state = state,
                showRuntimeSettings = viewModel.runtimeSettings != null,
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
                onOpenWorkspaceHub = { hubTab ->
                    viewModel.openWorkspaceHub(hubTab)
                    coroutineScope.launch { drawerState.close() }
                },
                onSetLanguage = { tag -> viewModel.setLanguageTag(tag) },
                onSetTheme = { mode -> viewModel.setThemeMode(mode) },
                webShellAvailable = webShellAvailable,
                onSetUiShellMode = { shellMode ->
                    viewModel.setUiShellMode(shellMode)
                    coroutineScope.launch { drawerState.close() }
                },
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
                val density = LocalDensity.current
                val isImeVisible = WindowInsets.ime.getBottom(density) > 0

                Scaffold(
                    containerColor = Color.Transparent,
                    contentWindowInsets = WindowInsets(0, 0, 0, 0),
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
                                isCompactPhone = paneWidth < 380.dp,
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
                        if (!isTablet && !isImeVisible) {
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
                            .padding(innerPadding)
                            .then(if (isTablet) Modifier.navigationBarsPadding() else Modifier),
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
                                onOpenWorkspaceHub = { viewModel.openWorkspaceHub(WorkspaceHubTab.FILES) },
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
                                        onStartVoiceInput = onStartVoiceInput,
                                        onOpenPluginViewer = ::handleOpenPluginViewer,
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
                                        onStartVoiceInput = onStartVoiceInput,
                                        onOpenPluginViewer = ::handleOpenPluginViewer,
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
                                    onStartVoiceInput = onStartVoiceInput,
                                    onOpenPluginViewer = ::handleOpenPluginViewer,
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
                                    onStartVoiceInput = onStartVoiceInput,
                                    onOpenPluginViewer = ::handleOpenPluginViewer,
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
                            OverlayPanel.WORKSPACE_HUB,
                            OverlayPanel.PACKS,
                            OverlayPanel.SKILLS,
                            OverlayPanel.MCP,
                            OverlayPanel.MEMORY,
                            -> Box(Modifier.fillMaxSize().statusBarsPadding()) {
                                WorkspaceHubOverlay(
                                    state = state,
                                    activeTab = state.activeWorkspaceHubTab,
                                    onSelectTab = viewModel::selectWorkspaceHubTab,
                                    onClose = viewModel::closeOverlay,
                                    onOpenFile = { path ->
                                        viewModel.openFile(path)
                                        viewModel.selectTab(PrimaryTab.CODE)
                                    },
                                    onOpenDocumentViewer = { path ->
                                        viewModel.openDocumentViewer(path)
                                    },
                                    onToggleBuiltinPlugin = viewModel::toggleBuiltinPlugin,
                                    onActivateBuiltinPlugin = { plugin ->
                                        if (plugin.opensPreviewTab) {
                                            viewModel.selectTab(PrimaryTab.PREVIEW)
                                        } else {
                                            viewModel.updateComposerText("${plugin.skillCommand} ")
                                            viewModel.selectTab(PrimaryTab.AGENT)
                                        }
                                    },
                                    onOpenPluginViewer = ::handleOpenPluginViewer,
                                    onRefreshFiles = viewModel::refreshFileTree,
                                    onImportSaf = onImportSafFolder,
                                    onExportSaf = onExportSafFolder,
                                    onLoadGitDiff = viewModel::loadGitDiff,
                                    onCommitGit = viewModel::commitGitChanges,
                                    onLoadCheckpointDiff = viewModel::loadCheckpointDiff,
                                    onRollbackCheckpoint = viewModel::rollbackCheckpoint,
                                    onInvokeSkill = { skillName ->
                                        viewModel.runCommandInAgent("/skill $skillName")
                                    },
                                    onSaveMcpServer = viewModel::saveMcpServer,
                                    onRunAgentCommand = viewModel::runCommandInAgent,
                                    onSelectAgentMode = { mode ->
                                        viewModel.setAgentMode(mode)
                                        viewModel.selectTab(PrimaryTab.AGENT)
                                    },
                                    onSearchMemory = viewModel::searchMemory,
                                    onSaveMemoryNote = viewModel::saveMemoryNote,
                                    onSelectRuntimeBackend = viewModel::selectRuntimeBackend,
                                    onInstallRuntimePack = viewModel::installRuntimePack,
                                )
                            }
                            OverlayPanel.RUNTIME_ENVIRONMENTS -> viewModel.runtimeSettings?.let { controller ->
                                RuntimeEnvironmentsScreen(
                                    controller = controller,
                                    effectiveBackend = state.effectiveRuntimeBackend,
                                    onSelectBackend = viewModel::selectRuntimeBackend,
                                    onClose = viewModel::closeOverlay,
                                    modifier = Modifier.statusBarsPadding(),
                                )
                            }
                            OverlayPanel.STORAGE -> viewModel.runtimeSettings?.let { controller ->
                                StorageSettingsScreen(
                                    controller = controller,
                                    onClose = viewModel::closeOverlay,
                                    modifier = Modifier.statusBarsPadding(),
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
                // Native On-Device Document & Artifact Viewer Overlay (PDF, XLSX/CSV, DOCX/MD, PPTX, HTML/SVG)
                state.activeDocumentViewerPath?.let { viewerRelPath ->
                    DocumentViewerSheet(
                        workspaceRootPath = state.activeWorkspace?.rootPath.orEmpty(),
                        relativePath = viewerRelPath,
                        onClose = viewModel::closeDocumentViewer,
                        onOpenInCodeEditor = { path ->
                            viewModel.openFile(path)
                            viewModel.selectTab(PrimaryTab.CODE)
                        },
                        modifier = Modifier.fillMaxSize(),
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
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            LiquidGlassButton(
                onClick = onOpenOnboarding,
                style = GlassButtonStyle.Tinted,
                minHeight = 36.dp,
                contentPadding = PaddingValues(horizontal = 10.dp, vertical = 5.dp),
                modifier = Modifier.widthIn(max = 132.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.RocketLaunch,
                    contentDescription = null,
                    modifier = Modifier.size(13.dp),
                )
                Spacer(modifier = Modifier.width(4.dp))
                Text(
                    text = stringResource(R.string.drawer_onboarding),
                    style = MaterialTheme.typography.labelSmall,
                    maxLines = 1,
                    softWrap = false,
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
    onStartVoiceInput: () -> Unit,
    onOpenPluginViewer: (dev.androidcode.app.domain.model.BuiltinPluginItem) -> Unit,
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
            onOpenWorkspaceHub = viewModel::openWorkspaceHub,
            onOpenProviders = { viewModel.openOverlay(OverlayPanel.PROVIDERS) },
            onAnswerQuestion = viewModel::answerQuestion,
            onEditUserMessage = viewModel::editUserMessage,
            onComposerTextChanged = viewModel::updateComposerText,
            onSetPermissionMode = viewModel::setPermissionMode,
            onSetReasoningEffort = viewModel::setReasoningEffort,
            onSelectActiveModel = viewModel::selectActiveModel,
            onStartVoiceInput = onStartVoiceInput,
            onOpenPluginViewer = onOpenPluginViewer,
            onOpenDocumentViewer = viewModel::openDocumentViewer,
            onSelectSession = viewModel::selectSession,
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
            onCreateTab = { viewModel.createTerminalTab() },
            onSelectTab = viewModel::selectTerminalTab,
            onCloseTab = viewModel::closeTerminalTab,
            onSendSignal = viewModel::sendTerminalSignal,
            onOpenPreviewUrl = { url -> viewModel.openPreviewForUrl(url) },
            onFontSizeChanged = viewModel::setTerminalFontSizeSp,
        )
        PrimaryTab.PREVIEW -> PreviewScreen(
            state = state,
            onUpdateUrl = viewModel::updatePreviewUrl,
            onConsoleEvent = viewModel::recordPreviewConsoleEvent,
            onClearConsole = viewModel::clearPreviewConsole,
            onSendErrorToAgent = viewModel::sendPreviewErrorToAgent,
            onScreenshotCaptured = viewModel::submitPreviewScreenshotReply,
            onAttachVisionScreenshot = { bytes ->
                viewModel.attachPreviewScreenshotToAgent(bytes, "preview-vision.jpg")
            },
        )
    }
}

@Composable
private fun AdeTopBar(
    state: AdeUiState,
    isTablet: Boolean,
    isCompactPhone: Boolean,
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
    val modelPillMaxWidth = when {
        isTablet -> 168.dp
        isCompactPhone -> 82.dp
        else -> 108.dp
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
            horizontalArrangement = Arrangement.spacedBy(4.dp),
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
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = state.activeSession?.title ?: stringResource(R.string.drawer_sessions),
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.textMuted,
                        maxLines = 1,
                        softWrap = false,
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
                                .defaultMinSize(minHeight = 38.dp)
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            StatusDot(color = healthColor, size = 7.dp, glow = true)
                            Icon(
                                imageVector = Icons.Rounded.Memory,
                                contentDescription = null,
                                tint = colors.textMuted,
                                modifier = Modifier.size(13.dp),
                            )
                            Text(
                                text = state.activeModelLabel.ifBlank {
                                    stringResource(R.string.topbar_model_unselected)
                                },
                                style = AdeCodeTextStyles.TabularMetric,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.widthIn(max = modelPillMaxWidth),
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
                            modifier = Modifier.padding(horizontal = 2.dp),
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
                                softWrap = false,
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
    onOpenWorkspaceHub: () -> Unit,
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
                            modifier = Modifier.padding(horizontal = 2.dp),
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
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
                Spacer(modifier = Modifier.weight(1f))
                GlassHairlineDivider(modifier = Modifier.padding(horizontal = 6.dp))
                TactileIconButton(
                    icon = Icons.Rounded.DashboardCustomize,
                    contentDescription = stringResource(R.string.drawer_workspace_hub),
                    tint = colors.accent,
                    glassCircle = true,
                    onClick = onOpenWorkspaceHub,
                )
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
    onOpenWorkspaceHub: (WorkspaceHubTab) -> Unit,
    onSetLanguage: (String) -> Unit,
    onSetTheme: (AppThemeMode) -> Unit,
    webShellAvailable: Boolean,
    onSetUiShellMode: (UiShellMode) -> Unit,
    showRuntimeSettings: Boolean = false,
) {
    val colors = AdeTheme.colors

    ModalDrawerSheet(
        drawerContainerColor = colors.canvasElevated,
        drawerShape = RoundedCornerShape(topEnd = 26.dp, bottomEnd = 26.dp),
        modifier = Modifier.widthIn(max = 312.dp),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 14.dp, vertical = 14.dp),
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
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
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
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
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
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    CapabilityBadge(
                        label = stringResource(R.string.health_mem_mb, state.health.availableMemoryMb),
                        containerColor = colors.surface,
                        contentColor = colors.textSecondary,
                        style = AdeCodeTextStyles.TabularMetric,
                        icon = Icons.Rounded.Memory,
                    )
                }
            }

            GlassHairlineDivider()

            // Workspaces
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.drawer_workspaces),
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textSecondary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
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
                    minHeight = 44.dp,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.FileDownload,
                        contentDescription = null,
                        modifier = Modifier.size(15.dp),
                    )
                    Spacer(modifier = Modifier.width(5.dp))
                    Text(
                        text = stringResource(R.string.drawer_import_saf),
                        style = MaterialTheme.typography.labelMedium,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                LiquidGlassButton(
                    onClick = onExportSaf,
                    style = GlassButtonStyle.Glass,
                    shape = AdeRadii.InnerControl,
                    minHeight = 44.dp,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.FileUpload,
                        contentDescription = null,
                        modifier = Modifier.size(15.dp),
                    )
                    Spacer(modifier = Modifier.width(5.dp))
                    Text(
                        text = stringResource(R.string.drawer_export_saf),
                        style = MaterialTheme.typography.labelMedium,
                        maxLines = 1,
                        softWrap = false,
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
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.drawer_sessions),
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textSecondary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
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
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(horizontal = 4.dp),
            )
            HairlineCard(
                containerColor = colors.surface,
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            ) {
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_workspace_hub),
                    icon = Icons.Rounded.DashboardCustomize,
                    tileColor = colors.tileEmerald,
                    onClick = { onOpenWorkspaceHub(WorkspaceHubTab.FILES) },
                )
                GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                DrawerSettingsTileRow(
                    label = stringResource(R.string.drawer_providers),
                    icon = Icons.Rounded.Settings,
                    tileColor = colors.tileBlue,
                    onClick = { onOpenOverlay(OverlayPanel.PROVIDERS) },
                )
                GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                DrawerSettingsTileRow(
                    label = stringResource(R.string.hub_tab_runtime),
                    icon = Icons.Rounded.Inventory2,
                    tileColor = colors.tileEmerald,
                    onClick = { onOpenOverlay(OverlayPanel.PACKS) },
                )
                if (showRuntimeSettings) {
                    GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                    DrawerSettingsTileRow(
                        label = stringResource(R.string.settings_runtime_environments),
                        icon = Icons.Rounded.Memory,
                        tileColor = colors.tileTeal,
                        onClick = { onOpenOverlay(OverlayPanel.RUNTIME_ENVIRONMENTS) },
                    )
                    GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                    DrawerSettingsTileRow(
                        label = stringResource(R.string.settings_storage),
                        icon = Icons.Rounded.Storage,
                        tileColor = colors.tileAmber,
                        onClick = { onOpenOverlay(OverlayPanel.STORAGE) },
                    )
                }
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
                    label = stringResource(R.string.hub_tab_plugins),
                    icon = Icons.Rounded.ElectricalServices,
                    tileColor = colors.tileCoral,
                    onClick = { onOpenWorkspaceHub(WorkspaceHubTab.PLUGINS) },
                )
                GlassHairlineDivider(modifier = Modifier.padding(start = 52.dp))
                DrawerSettingsTileRow(
                    label = stringResource(R.string.hub_tab_subagents),
                    icon = Icons.Rounded.Groups,
                    tileColor = colors.tileBlue,
                    onClick = { onOpenWorkspaceHub(WorkspaceHubTab.SUBAGENTS) },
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
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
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
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(horizontal = 2.dp),
                )
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    LiquidGlassChip(
                        label = stringResource(R.string.language_en),
                        selected = state.languageTag.startsWith("en"),
                        leadingIcon = Icons.Rounded.Language,
                        compact = true,
                        onClick = { onSetLanguage("en") },
                    )
                    LiquidGlassChip(
                        label = stringResource(R.string.language_vi),
                        selected = state.languageTag.startsWith("vi"),
                        leadingIcon = Icons.Rounded.Translate,
                        compact = true,
                        onClick = { onSetLanguage("vi") },
                    )
                }

                Text(
                    text = stringResource(R.string.theme_title),
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.textMuted,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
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
                        leadingIcon = Icons.Rounded.DarkMode,
                        compact = true,
                        onClick = { onSetTheme(AppThemeMode.DARK) },
                    )
                    LiquidGlassChip(
                        label = stringResource(R.string.theme_light),
                        selected = state.themeMode == AppThemeMode.LIGHT,
                        leadingIcon = Icons.Rounded.LightMode,
                        compact = true,
                        onClick = { onSetTheme(AppThemeMode.LIGHT) },
                    )
                    LiquidGlassChip(
                        label = stringResource(R.string.theme_system),
                        selected = state.themeMode == AppThemeMode.SYSTEM,
                        leadingIcon = Icons.Rounded.BrightnessAuto,
                        compact = true,
                        onClick = { onSetTheme(AppThemeMode.SYSTEM) },
                    )
                }

                if (webShellAvailable) {
                    Text(
                        text = stringResource(R.string.shell_mode_title),
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.textMuted,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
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
                            label = stringResource(R.string.shell_mode_zcode_web),
                            selected = state.uiShellMode == UiShellMode.ZCODE_WEB,
                            leadingIcon = Icons.Rounded.Web,
                            compact = true,
                            onClick = { onSetUiShellMode(UiShellMode.ZCODE_WEB) },
                        )
                        LiquidGlassChip(
                            label = stringResource(R.string.shell_mode_classic),
                            selected = state.uiShellMode == UiShellMode.NATIVE_COMPOSE,
                            leadingIcon = Icons.Rounded.DashboardCustomize,
                            compact = true,
                            onClick = { onSetUiShellMode(UiShellMode.NATIVE_COMPOSE) },
                        )
                    }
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
            .defaultMinSize(minHeight = 44.dp)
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
            .padding(horizontal = 8.dp, vertical = 9.dp),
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
            softWrap = false,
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
            softWrap = false,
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
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                AppleIconTile(
                    icon = Icons.Rounded.CreateNewFolder,
                    tileColor = colors.tileEmerald,
                    size = 30.dp,
                    iconSize = 17.dp,
                )
                Text(
                    text = stringResource(R.string.drawer_new_workspace),
                    style = MaterialTheme.typography.titleLarge,
                    color = colors.textPrimary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            }
        },
        text = {
            LiquidGlassTextField(
                value = name,
                onValueChange = { name = it },
                placeholder = stringResource(R.string.workspace_name_placeholder),
                leadingIcon = {
                    Icon(
                        imageVector = Icons.Rounded.Folder,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
        },
        confirmButton = {
            LiquidGlassButton(
                onClick = { onCreate(name.trim()) },
                style = GlassButtonStyle.Primary,
                enabled = name.isNotBlank(),
                minHeight = 44.dp,
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Add,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(5.dp))
                Text(
                    text = stringResource(R.string.action_create),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        },
        dismissButton = {
            LiquidGlassButton(
                onClick = onDismiss,
                style = GlassButtonStyle.Glass,
                minHeight = 44.dp,
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Close,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(5.dp))
                Text(
                    text = stringResource(R.string.action_cancel),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        },
    )
}
