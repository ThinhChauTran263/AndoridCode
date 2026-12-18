package dev.androidcode.app.presentation.panels

import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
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
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Architecture
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Cloud
import androidx.compose.material.icons.rounded.CloudQueue
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.DashboardCustomize
import androidx.compose.material.icons.rounded.DataObject
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.DeveloperBoard
import androidx.compose.material.icons.rounded.Difference
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.rounded.ElectricalServices
import androidx.compose.material.icons.rounded.Explore
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.FileDownload
import androidx.compose.material.icons.rounded.FileUpload
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Gavel
import androidx.compose.material.icons.rounded.Groups
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Inventory2
import androidx.compose.material.icons.rounded.Lightbulb
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.RateReview
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Restore
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Security
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Verified
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material.icons.rounded.Web
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchColors
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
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
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.LiquidGlassBackdrop
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassChip
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.designsystem.LiquidGlassTextField
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.catalog.BuiltinPluginsCatalog
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.BuiltinPluginItem
import dev.androidcode.app.domain.model.CheckpointCardData
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitStatusData
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.RuntimePackItem
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.domain.model.SubagentStatusItem
import dev.androidcode.app.flavor.FlavorCapabilities
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.app.presentation.WorkspaceHubTab
import dev.androidcode.app.presentation.onboarding.OnboardingStep
import dev.androidcode.app.presentation.onboarding.OnboardingSteps

private data class WorkspaceHubTabSpec(
    val tab: WorkspaceHubTab,
    val labelRes: Int,
    val icon: ImageVector,
)

private val WORKSPACE_HUB_TABS = listOf(
    WorkspaceHubTabSpec(WorkspaceHubTab.FILES, R.string.hub_tab_files, Icons.Rounded.Folder),
    WorkspaceHubTabSpec(WorkspaceHubTab.GIT, R.string.hub_tab_git, Icons.Rounded.AccountTree),
    WorkspaceHubTabSpec(WorkspaceHubTab.CHECKPOINTS, R.string.hub_tab_checkpoints, Icons.Rounded.History),
    WorkspaceHubTabSpec(WorkspaceHubTab.SKILLS, R.string.hub_tab_skills, Icons.Rounded.Extension),
    WorkspaceHubTabSpec(WorkspaceHubTab.MCP, R.string.hub_tab_mcp, Icons.Rounded.Hub),
    WorkspaceHubTabSpec(WorkspaceHubTab.PLUGINS, R.string.hub_tab_plugins, Icons.Rounded.ElectricalServices),
    WorkspaceHubTabSpec(WorkspaceHubTab.SUBAGENTS, R.string.hub_tab_subagents, Icons.Rounded.Groups),
    WorkspaceHubTabSpec(WorkspaceHubTab.MEMORY, R.string.hub_tab_memory, Icons.Rounded.Psychology),
    WorkspaceHubTabSpec(WorkspaceHubTab.RUNTIME, R.string.hub_tab_runtime, Icons.Rounded.DeveloperBoard),
)

/**
 * Unified 9-Tab Mobile/Tablet Workspace Hub with horizontally scrollable icon+label tabs
 * (Files, Git, Checkpoints, Skills, MCP, Plugins & Hooks, Subagents, Memory, Runtime / Kiri)
 * ensuring zero awkward wrapping or clipping down to 360dp in English and Vietnamese.
 */
@Composable
fun WorkspaceHubOverlay(
    state: AdeUiState,
    activeTab: WorkspaceHubTab,
    onSelectTab: (WorkspaceHubTab) -> Unit,
    onClose: () -> Unit,
    onOpenFile: (String) -> Unit,
    onOpenDocumentViewer: (String) -> Unit = {},
    onToggleBuiltinPlugin: (String, Boolean) -> Unit = { _, _ -> },
    onActivateBuiltinPlugin: (BuiltinPluginItem) -> Unit = {},
    onOpenPluginViewer: (BuiltinPluginItem) -> Unit = {},
    onRefreshFiles: () -> Unit,
    onImportSaf: () -> Unit,
    onExportSaf: () -> Unit,
    onLoadGitDiff: (String) -> Unit,
    onCommitGit: (String) -> Unit,
    onLoadCheckpointDiff: (String) -> Unit,
    onRollbackCheckpoint: (String) -> Unit,
    onInvokeSkill: (String) -> Unit,
    onSaveMcpServer: (McpServerItem) -> Unit,
    onRunAgentCommand: (String) -> Unit,
    onSelectAgentMode: (AgentMode) -> Unit,
    onSearchMemory: (String) -> Unit,
    onSaveMemoryNote: (category: String, title: String, content: String) -> Unit,
    onSelectRuntimeBackend: (String) -> Unit,
    onInstallRuntimePack: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    var showAddMcpDialog by rememberSaveable { mutableStateOf(false) }
    var showAddMemoryDialog by rememberSaveable { mutableStateOf(false) }

    BackHandler(enabled = true) {
        when {
            showAddMcpDialog -> showAddMcpDialog = false
            showAddMemoryDialog -> showAddMemoryDialog = false
            else -> onClose()
        }
    }

    val (headerTitle, headerIcon, headerTileColor) = when (activeTab) {
        WorkspaceHubTab.FILES -> Triple(stringResource(R.string.hub_tab_files), Icons.Rounded.Folder, colors.tileBlue)
        WorkspaceHubTab.GIT -> Triple(stringResource(R.string.git_sheet_title), Icons.Rounded.AccountTree, colors.tileEmerald)
        WorkspaceHubTab.CHECKPOINTS -> Triple(stringResource(R.string.hub_tab_checkpoints), Icons.Rounded.History, colors.tileBlue)
        WorkspaceHubTab.SKILLS -> Triple(stringResource(R.string.skills_title), Icons.Rounded.Extension, colors.tileIndigo)
        WorkspaceHubTab.MCP -> Triple(stringResource(R.string.mcp_title), Icons.Rounded.Hub, colors.tileTeal)
        WorkspaceHubTab.PLUGINS -> Triple(stringResource(R.string.plugins_title), Icons.Rounded.ElectricalServices, colors.tileCoral)
        WorkspaceHubTab.SUBAGENTS -> Triple(stringResource(R.string.subagents_title), Icons.Rounded.Groups, colors.tileBlue)
        WorkspaceHubTab.MEMORY -> Triple(stringResource(R.string.memory_title), Icons.Rounded.Psychology, colors.tileAmber)
        WorkspaceHubTab.RUNTIME -> Triple(stringResource(R.string.hub_tab_runtime), Icons.Rounded.DeveloperBoard, colors.tileEmerald)
    }

    val headerTrailing: (@Composable () -> Unit)? = when (activeTab) {
        WorkspaceHubTab.MCP -> {
            {
                LiquidGlassButton(
                    onClick = { showAddMcpDialog = true },
                    style = GlassButtonStyle.Primary,
                    shape = AdeRadii.Chip,
                    minHeight = 40.dp,
                    contentPadding = PaddingValues(horizontal = 11.dp, vertical = 6.dp),
                    modifier = Modifier.widthIn(max = 148.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Add,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = stringResource(R.string.action_create),
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
        WorkspaceHubTab.MEMORY -> {
            {
                LiquidGlassButton(
                    onClick = { showAddMemoryDialog = true },
                    style = GlassButtonStyle.Primary,
                    shape = AdeRadii.Chip,
                    minHeight = 40.dp,
                    contentPadding = PaddingValues(horizontal = 11.dp, vertical = 6.dp),
                    modifier = Modifier.widthIn(max = 148.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Add,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(4.dp))
                    Text(
                        text = stringResource(R.string.memory_add),
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
        WorkspaceHubTab.FILES -> {
            {
                TactileIconButton(
                    icon = Icons.Rounded.Refresh,
                    contentDescription = stringResource(R.string.editor_refresh_tree),
                    glassCircle = true,
                    onClick = onRefreshFiles,
                )
            }
        }
        else -> null
    }

    PanelShell(
        title = headerTitle,
        onClose = onClose,
        sectionIcon = headerIcon,
        sectionTileColor = headerTileColor,
        trailing = headerTrailing,
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            // Horizontally scrollable icon+label 9-tab strip (zero wrap/clip on 360dp EN/VI)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 12.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                for (spec in WORKSPACE_HUB_TABS) {
                    LiquidGlassChip(
                        label = stringResource(spec.labelRes),
                        selected = activeTab == spec.tab,
                        leadingIcon = spec.icon,
                        compact = true,
                        onClick = { onSelectTab(spec.tab) },
                    )
                }
            }

            GlassHairlineDivider(modifier = Modifier.padding(top = 4.dp))

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                when (activeTab) {
                    WorkspaceHubTab.FILES -> WorkspaceFilesTabContent(
                        files = state.fileTree,
                        activeFilePath = state.activeFilePath,
                        onOpenFile = onOpenFile,
                        onOpenDocumentViewer = onOpenDocumentViewer,
                        onImportSaf = onImportSaf,
                        onExportSaf = onExportSaf,
                    )
                    WorkspaceHubTab.GIT -> WorkspaceGitTabContent(
                        gitStatus = state.gitStatus,
                        activeDiff = state.activeGitDiff,
                        onLoadDiff = onLoadGitDiff,
                        onCommit = onCommitGit,
                    )
                    WorkspaceHubTab.CHECKPOINTS -> WorkspaceCheckpointsTabContent(
                        checkpoints = state.checkpoints,
                        onLoadDiff = onLoadCheckpointDiff,
                        onRollback = onRollbackCheckpoint,
                    )
                    WorkspaceHubTab.SKILLS -> WorkspaceSkillsTabContent(
                        skills = state.effectiveSkills,
                        onInvokeSkill = onInvokeSkill,
                    )
                    WorkspaceHubTab.MCP -> WorkspaceMcpTabContent(
                        servers = state.mcpServers,
                        onSaveServer = onSaveMcpServer,
                        onAddServerClick = { showAddMcpDialog = true },
                    )
                    WorkspaceHubTab.PLUGINS -> WorkspacePluginsTabContent(
                        builtinPlugins = state.builtinPlugins,
                        pluginFiles = state.discoveredPluginFiles,
                        onTogglePlugin = onToggleBuiltinPlugin,
                        onActivatePlugin = onActivateBuiltinPlugin,
                        onOpenPluginViewer = onOpenPluginViewer,
                        onInspectHooks = { onRunAgentCommand("/hooks") },
                        onOpenFile = onOpenFile,
                    )
                    WorkspaceHubTab.SUBAGENTS -> WorkspaceSubagentsTabContent(
                        subagentRuns = state.subagentRuns,
                        customAgentFiles = state.discoveredSubagentFiles,
                        onSelectMode = onSelectAgentMode,
                        onOpenFile = onOpenFile,
                    )
                    WorkspaceHubTab.MEMORY -> WorkspaceMemoryTabContent(
                        notes = state.memoryNotes,
                        onSearch = onSearchMemory,
                        onAddNoteClick = { showAddMemoryDialog = true },
                    )
                    WorkspaceHubTab.RUNTIME -> WorkspaceRuntimeKiriTabContent(
                        activeBackend = state.effectiveRuntimeBackend,
                        packs = state.runtimePacks,
                        onSelectBackend = onSelectRuntimeBackend,
                        onInstallPack = onInstallRuntimePack,
                    )
                }
            }
        }
    }

    if (showAddMcpDialog) {
        AddMcpServerDialog(
            onDismiss = { showAddMcpDialog = false },
            onSave = { server ->
                onSaveMcpServer(server)
                showAddMcpDialog = false
            },
        )
    }

    if (showAddMemoryDialog) {
        AddMemoryDialog(
            onDismiss = { showAddMemoryDialog = false },
            onSave = { category, title, content ->
                onSaveMemoryNote(category, title, content)
                showAddMemoryDialog = false
            },
        )
    }
}

@Composable
private fun WorkspaceFilesTabContent(
    files: List<FileNodeItem>,
    activeFilePath: String?,
    onOpenFile: (String) -> Unit,
    onOpenDocumentViewer: (String) -> Unit,
    onImportSaf: () -> Unit,
    onExportSaf: () -> Unit,
) {
    val colors = AdeTheme.colors
    var query by rememberSaveable { mutableStateOf("") }
    val filtered = remember(files, query) {
        val q = query.trim().lowercase()
        if (q.isEmpty()) files else files.filter {
            it.relativePath.lowercase().contains(q) || it.name.lowercase().contains(q)
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .imePadding()
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LiquidGlassTextField(
                value = query,
                onValueChange = { query = it },
                placeholder = stringResource(R.string.hub_files_search_placeholder),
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
                label = stringResource(R.string.hub_files_count, filtered.size),
                containerColor = colors.elevated,
                contentColor = colors.textSecondary,
                style = AdeCodeTextStyles.TabularMetric,
            )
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

        if (filtered.isEmpty()) {
            PanelEmptyStateCard(
                icon = Icons.Rounded.Folder,
                tileColor = colors.tileBlue,
                message = stringResource(R.string.hub_files_empty),
                modifier = Modifier.weight(1f),
            )
        } else {
            LazyColumn(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(6.dp),
                contentPadding = PaddingValues(bottom = 10.dp),
            ) {
                items(filtered, key = { it.relativePath }) { node ->
                    val selected = node.relativePath == activeFilePath
                    val isViewable = !node.isDir && BuiltinPluginsCatalog.isViewableDocumentPath(node.relativePath)
                    val isBinaryDoc = !node.isDir && BuiltinPluginsCatalog.isBinaryDocumentPath(node.relativePath)
                    val ext = BuiltinPluginsCatalog.extensionOf(node.relativePath)
                    val (docIcon, docTint) = if (isViewable) {
                        documentExtensionVisual(ext, colors)
                    } else if (node.isDir) {
                        Icons.Rounded.Folder to colors.amber
                    } else {
                        Icons.Rounded.Description to colors.accentBlue
                    }
                    HairlineCard(
                        containerColor = if (selected) colors.accentSubtle else colors.surface,
                        borderColor = if (selected) colors.accent.copy(alpha = 0.35f) else colors.hairlineBorder,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable(enabled = !node.isDir) {
                                if (isBinaryDoc) {
                                    onOpenDocumentViewer(node.relativePath)
                                } else {
                                    onOpenFile(node.relativePath)
                                }
                            },
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .defaultMinSize(minHeight = 46.dp)
                                .padding(horizontal = 12.dp, vertical = 9.dp),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = docIcon,
                                contentDescription = null,
                                tint = docTint,
                                modifier = Modifier.size(18.dp),
                            )
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = node.name,
                                    style = MaterialTheme.typography.titleSmall,
                                    color = colors.textPrimary,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = node.relativePath,
                                    style = AdeCodeTextStyles.TabularMetric,
                                    color = colors.textMuted,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            if (node.gitStatus.isNotBlank()) {
                                CapabilityBadge(
                                    label = node.gitStatus,
                                    containerColor = colors.amberContainer,
                                    contentColor = colors.warnText,
                                    style = AdeCodeTextStyles.TabularMetric,
                                )
                            }
                            if (isViewable) {
                                LiquidGlassChip(
                                    label = stringResource(R.string.viewer_open_action),
                                    selected = false,
                                    leadingIcon = Icons.Rounded.Visibility,
                                    tone = GlassTone.Info,
                                    compact = true,
                                    onClick = { onOpenDocumentViewer(node.relativePath) },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceGitTabContent(
    gitStatus: GitStatusData,
    activeDiff: String,
    onLoadDiff: (String) -> Unit,
    onCommit: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    var commitMessage by rememberSaveable { mutableStateOf("") }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .imePadding(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            DoubleBezelCard(
                tone = GlassTone.Accent,
                shadowElevation = 4.dp,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.AccountTree,
                        tileColor = colors.tileEmerald,
                        size = 34.dp,
                        iconSize = 18.dp,
                    )
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = stringResource(R.string.git_branch_label, gitStatus.branch.ifBlank { "main" }),
                            style = MaterialTheme.typography.titleMedium,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = if (!gitStatus.isGitRepo) {
                                stringResource(R.string.git_not_repo)
                            } else if (gitStatus.changes.isEmpty()) {
                                stringResource(R.string.git_clean_tree)
                            } else {
                                stringResource(R.string.checkpoint_files_changed, gitStatus.changes.size)
                            },
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.textSecondary,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        if (gitStatus.isGitRepo && gitStatus.changes.isNotEmpty()) {
            items(gitStatus.changes, key = { it.relativePath }) { change ->
                val statusCode = "${change.indexStatus}${change.worktreeStatus}".trim().ifBlank { "M" }
                val statusFg = when {
                    "D" in statusCode -> colors.dangerText
                    "A" in statusCode || "?" in statusCode -> colors.okText
                    else -> colors.warnText
                }
                val statusBg = when {
                    "D" in statusCode -> colors.coralContainer
                    "A" in statusCode || "?" in statusCode -> colors.emeraldContainer
                    else -> colors.amberContainer
                }
                HairlineCard(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onLoadDiff(change.relativePath) },
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .defaultMinSize(minHeight = 46.dp)
                            .padding(horizontal = 12.dp, vertical = 9.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Difference,
                            contentDescription = null,
                            tint = statusFg,
                            modifier = Modifier.size(16.dp),
                        )
                        Text(
                            text = change.relativePath,
                            style = AdeCodeTextStyles.InlineCode,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        CapabilityBadge(
                            label = statusCode,
                            containerColor = statusBg,
                            contentColor = statusFg,
                            style = AdeCodeTextStyles.TabularMetric,
                        )
                    }
                }
            }
        }

        if (activeDiff.isNotBlank()) {
            item {
                DoubleBezelCard(
                    innerColor = colors.codeBackground,
                    shadowElevation = 4.dp,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    val diffLines = remember(activeDiff) { activeDiff.take(3500).lines() }
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 200.dp)
                            .verticalScroll(rememberScrollState())
                            .horizontalScroll(rememberScrollState())
                            .padding(vertical = 8.dp),
                    ) {
                        for (line in diffLines) {
                            val (lineBg, lineFg) = when {
                                line.startsWith("+") && !line.startsWith("+++") -> colors.diffAddedBg to colors.okText
                                line.startsWith("-") && !line.startsWith("---") -> colors.diffRemovedBg to colors.dangerText
                                line.startsWith("@@") -> colors.accentBlueContainer.copy(alpha = 0.5f) to colors.accentBlue
                                else -> Color.Transparent to colors.textSecondary
                            }
                            Text(
                                text = line.ifEmpty { " " },
                                style = AdeCodeTextStyles.CodeBlock,
                                color = lineFg,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(lineBg)
                                    .padding(horizontal = 10.dp, vertical = 1.dp),
                            )
                        }
                    }
                }
            }
        }

        if (gitStatus.isGitRepo) {
            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    LiquidGlassTextField(
                        value = commitMessage,
                        onValueChange = { commitMessage = it },
                        placeholder = stringResource(R.string.git_commit_placeholder),
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.EditNote,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    LiquidGlassButton(
                        onClick = {
                            onCommit(commitMessage)
                            commitMessage = ""
                        },
                        enabled = commitMessage.isNotBlank(),
                        style = GlassButtonStyle.Primary,
                        minHeight = 44.dp,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Check,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(5.dp))
                        Text(
                            text = stringResource(R.string.git_commit_action),
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceCheckpointsTabContent(
    checkpoints: List<CheckpointCardData>,
    onLoadDiff: (String) -> Unit,
    onRollback: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    if (checkpoints.isEmpty()) {
        PanelEmptyStateCard(
            icon = Icons.Rounded.History,
            tileColor = colors.tileBlue,
            message = stringResource(R.string.hub_checkpoints_empty),
        )
        return
    }
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        items(checkpoints, key = { it.checkpointId }) { cp ->
            var expanded by rememberSaveable(cp.checkpointId) { mutableStateOf(false) }
            HairlineCard(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.History,
                            tileColor = if (cp.rolledBack) colors.tileSlate else colors.tileBlue,
                            size = 32.dp,
                            iconSize = 17.dp,
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = cp.checkpointId.take(16),
                                style = AdeCodeTextStyles.InlineCode,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = stringResource(R.string.checkpoint_files_changed, cp.filesChanged),
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.textMuted,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                            CapabilityBadge(
                                label = "+${cp.linesAdded}",
                                containerColor = colors.emeraldContainer,
                                contentColor = colors.okText,
                                style = AdeCodeTextStyles.TabularMetric,
                            )
                            CapabilityBadge(
                                label = "-${cp.linesRemoved}",
                                containerColor = colors.coralContainer,
                                contentColor = colors.dangerText,
                                style = AdeCodeTextStyles.TabularMetric,
                            )
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        LiquidGlassButton(
                            onClick = {
                                expanded = !expanded
                                if (expanded && cp.unifiedDiff == null) onLoadDiff(cp.checkpointId)
                            },
                            style = GlassButtonStyle.Glass,
                            shape = AdeRadii.InnerControl,
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(
                                imageVector = if (expanded) Icons.Rounded.VisibilityOff else Icons.Rounded.Difference,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(5.dp))
                            Text(
                                text = stringResource(if (expanded) R.string.checkpoint_hide_diff else R.string.checkpoint_view_diff),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        LiquidGlassButton(
                            onClick = { onRollback(cp.checkpointId) },
                            enabled = !cp.rolledBack,
                            style = if (cp.rolledBack) GlassButtonStyle.Glass else GlassButtonStyle.Tinted,
                            shape = AdeRadii.InnerControl,
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(
                                imageVector = if (cp.rolledBack) Icons.Rounded.CheckCircle else Icons.Rounded.Restore,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(5.dp))
                            Text(
                                text = stringResource(if (cp.rolledBack) R.string.checkpoint_undone else R.string.checkpoint_undo),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }

                    AnimatedVisibility(
                        visible = expanded && !cp.unifiedDiff.isNullOrBlank(),
                        enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
                        exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
                    ) {
                        DoubleBezelCard(
                            innerColor = colors.codeBackground,
                            shadowElevation = 2.dp,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(
                                text = cp.unifiedDiff.orEmpty().take(3000),
                                style = AdeCodeTextStyles.CodeBlock,
                                color = colors.textPrimary,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .horizontalScroll(rememberScrollState())
                                    .padding(10.dp),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceSkillsTabContent(
    skills: List<SkillCatalogItem>,
    onInvokeSkill: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    if (skills.isEmpty()) {
        PanelEmptyStateCard(
            icon = Icons.Rounded.AutoAwesome,
            tileColor = colors.tileIndigo,
            message = stringResource(R.string.skills_empty),
        )
        return
    }
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        items(skills, key = { it.path.ifBlank { it.name } }) { skill ->
            HairlineCard(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.Extension,
                            tileColor = if (skill.active) colors.tileEmerald else colors.tileSlate,
                            size = 32.dp,
                            iconSize = 17.dp,
                        )
                        Text(
                            text = skill.name,
                            style = MaterialTheme.typography.titleMedium,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        StatusDot(
                            color = if (skill.active) colors.emerald else colors.textMuted,
                            size = 7.dp,
                            glow = skill.active,
                        )
                        CapabilityBadge(
                            label = if (skill.active) {
                                stringResource(R.string.skills_active)
                            } else {
                                stringResource(R.string.skills_inactive)
                            },
                            containerColor = if (skill.active) colors.emeraldContainer else colors.elevated,
                            contentColor = if (skill.active) colors.okText else colors.textSecondary,
                        )
                    }
                    if (skill.description.isNotBlank()) {
                        Text(
                            text = skill.description,
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.textSecondary,
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (skill.path.isNotBlank()) {
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .clip(AdeRadii.InnerControl)
                                    .background(colors.codeBackground)
                                    .border(0.75.dp, colors.subtleBorder, AdeRadii.InnerControl)
                                    .padding(horizontal = 10.dp, vertical = 6.dp),
                            ) {
                                Text(
                                    text = skill.path,
                                    style = AdeCodeTextStyles.TabularMetric,
                                    color = colors.accentBlue,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        } else {
                            Spacer(modifier = Modifier.weight(1f))
                        }
                        LiquidGlassButton(
                            onClick = { onInvokeSkill(skill.name) },
                            style = GlassButtonStyle.Tinted,
                            shape = AdeRadii.Chip,
                            minHeight = 38.dp,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.PlayArrow,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = stringResource(R.string.skills_run_action),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceMcpTabContent(
    servers: List<McpServerItem>,
    onSaveServer: (McpServerItem) -> Unit,
    onAddServerClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    if (servers.isEmpty()) {
        PanelEmptyStateCard(
            icon = Icons.Rounded.Hub,
            tileColor = colors.tileTeal,
            message = stringResource(R.string.mcp_empty),
            actionLabel = stringResource(R.string.mcp_add_server),
            onAction = onAddServerClick,
        )
        return
    }
    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        items(servers, key = { it.id }) { srv ->
            val isStdio = srv.transport == "stdio"
            HairlineCard(modifier = Modifier.fillMaxWidth()) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    AppleIconTile(
                        icon = if (isStdio) Icons.Rounded.Terminal else Icons.Rounded.Cloud,
                        tileColor = if (srv.enabled) colors.tileTeal else colors.tileSlate,
                        size = 34.dp,
                        iconSize = 18.dp,
                    )
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(7.dp),
                        ) {
                            Text(
                                text = srv.name,
                                style = MaterialTheme.typography.titleMedium,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                            StatusDot(
                                color = if (srv.enabled) colors.emerald else colors.textMuted,
                                size = 7.dp,
                                glow = srv.enabled,
                            )
                        }
                        Text(
                            text = srv.commandOrUrl,
                            style = AdeCodeTextStyles.InlineCode,
                            color = colors.textSecondary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Row(
                            modifier = Modifier.horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            CapabilityBadge(
                                label = srv.transport,
                                style = AdeCodeTextStyles.TabularMetric,
                                containerColor = colors.accentBlueContainer,
                                contentColor = colors.accentBlue,
                                borderColor = colors.accentBlue.copy(alpha = 0.28f),
                                icon = if (isStdio) Icons.Rounded.Terminal else Icons.Rounded.Cloud,
                            )
                            if (srv.status.isNotBlank()) {
                                CapabilityBadge(
                                    label = srv.status,
                                    containerColor = colors.elevated,
                                    contentColor = colors.textSecondary,
                                )
                            }
                        }
                    }
                    Switch(
                        checked = srv.enabled,
                        onCheckedChange = { checked -> onSaveServer(srv.copy(enabled = checked)) },
                        colors = panelSwitchColors(),
                    )
                }
            }
        }
    }
}

@Composable
private fun WorkspacePluginsTabContent(
    builtinPlugins: List<BuiltinPluginItem>,
    pluginFiles: List<FileNodeItem>,
    onTogglePlugin: (String, Boolean) -> Unit,
    onActivatePlugin: (BuiltinPluginItem) -> Unit,
    onOpenPluginViewer: (BuiltinPluginItem) -> Unit,
    onInspectHooks: () -> Unit,
    onOpenFile: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    val builtinHooks = listOf(
        Triple(
            R.string.plugins_hook_credential_gate,
            R.string.plugins_hook_credential_gate_desc,
            Triple(Icons.Rounded.Security, colors.tileCoral, "PreToolUse"),
        ),
        Triple(
            R.string.plugins_hook_bash_policy,
            R.string.plugins_hook_bash_policy_desc,
            Triple(Icons.Rounded.Terminal, colors.tileAmber, "PreToolUse"),
        ),
        Triple(
            R.string.plugins_hook_secret_redact,
            R.string.plugins_hook_secret_redact_desc,
            Triple(Icons.Rounded.VisibilityOff, colors.tileEmerald, "PostToolUse"),
        ),
    )

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            DoubleBezelCard(
                tone = GlassTone.Info,
                shadowElevation = 4.dp,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = stringResource(R.string.plugins_subtitle),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                    )
                    LiquidGlassButton(
                        onClick = onInspectHooks,
                        style = GlassButtonStyle.Tinted,
                        shape = AdeRadii.Chip,
                        minHeight = 40.dp,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Bolt,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text(
                            text = stringResource(R.string.plugins_inspect_cmd),
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }

        // All 12 Built-in Official On-Device Plugins (11 Official + Safety Core)
        item {
            Text(
                text = stringResource(R.string.plugins_official_section_title, builtinPlugins.size),
                style = MaterialTheme.typography.titleSmall,
                color = colors.textSecondary,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
        }

        items(builtinPlugins, key = { it.id }) { plugin ->
            val (pIcon, pTileColor) = builtinPluginVisual(plugin.iconKey, colors)
            HairlineCard(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(9.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(
                            icon = pIcon,
                            tileColor = if (plugin.enabled) pTileColor else colors.tileSlate,
                            size = 34.dp,
                            iconSize = 18.dp,
                        )
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = plugin.name,
                                style = MaterialTheme.typography.titleSmall,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = plugin.description,
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.textSecondary,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        if (plugin.isSafetyCore) {
                            CapabilityBadge(
                                label = stringResource(R.string.plugins_safety_locked_badge),
                                containerColor = colors.emeraldContainer,
                                contentColor = colors.okText,
                                icon = Icons.Rounded.VerifiedUser,
                            )
                        } else {
                            Switch(
                                checked = plugin.enabled,
                                onCheckedChange = { checked -> onTogglePlugin(plugin.id, checked) },
                                colors = panelSwitchColors(),
                            )
                        }
                    }

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        LiquidGlassButton(
                            onClick = { onActivatePlugin(plugin) },
                            enabled = plugin.enabled,
                            style = GlassButtonStyle.Tinted,
                            shape = AdeRadii.Chip,
                            minHeight = 38.dp,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.PlayArrow,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(
                                text = stringResource(R.string.plugins_activate_action),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                        if (plugin.supportsViewer) {
                            LiquidGlassButton(
                                onClick = { onOpenPluginViewer(plugin) },
                                enabled = plugin.enabled,
                                style = GlassButtonStyle.Glass,
                                shape = AdeRadii.Chip,
                                minHeight = 38.dp,
                                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                            ) {
                                Icon(
                                    imageVector = if (plugin.opensPreviewTab) Icons.Rounded.Web else Icons.Rounded.Visibility,
                                    contentDescription = null,
                                    modifier = Modifier.size(15.dp),
                                )
                                Spacer(modifier = Modifier.width(4.dp))
                                Text(
                                    text = stringResource(R.string.plugins_open_viewer_action),
                                    style = MaterialTheme.typography.labelMedium,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }
                    }
                }
            }
        }

        item {
            Text(
                text = stringResource(R.string.plugins_builtin_hooks_title),
                style = MaterialTheme.typography.titleSmall,
                color = colors.textSecondary,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
        }

        items(builtinHooks) { (titleRes, descRes, meta) ->
            val (icon, tileColor, stage) = meta
            HairlineCard(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(icon = icon, tileColor = tileColor, size = 32.dp, iconSize = 17.dp)
                        Text(
                            text = stringResource(titleRes),
                            style = MaterialTheme.typography.titleSmall,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        CapabilityBadge(
                            label = stage,
                            containerColor = colors.emeraldContainer,
                            contentColor = colors.okText,
                            style = AdeCodeTextStyles.TabularMetric,
                        )
                    }
                    Text(
                        text = stringResource(descRes),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                    )
                }
            }
        }

        item {
            Text(
                text = stringResource(R.string.plugins_discovered_title),
                style = MaterialTheme.typography.titleSmall,
                color = colors.textSecondary,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(top = 4.dp),
            )
        }

        if (pluginFiles.isEmpty()) {
            item {
                HairlineCard(modifier = Modifier.fillMaxWidth()) {
                    Text(
                        text = stringResource(R.string.plugins_empty_custom),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textMuted,
                        modifier = Modifier.padding(14.dp),
                    )
                }
            }
        } else {
            items(pluginFiles, key = { it.relativePath }) { file ->
                HairlineCard(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onOpenFile(file.relativePath) },
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .defaultMinSize(minHeight = 46.dp)
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.ElectricalServices,
                            tileColor = colors.tileCoral,
                            size = 28.dp,
                            iconSize = 15.dp,
                        )
                        Text(
                            text = file.relativePath,
                            style = AdeCodeTextStyles.InlineCode,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                            contentDescription = null,
                            tint = colors.textMuted,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceSubagentsTabContent(
    subagentRuns: List<SubagentStatusItem>,
    customAgentFiles: List<FileNodeItem>,
    onSelectMode: (AgentMode) -> Unit,
    onOpenFile: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    data class RoleCardSpec(
        val titleRes: Int,
        val descRes: Int,
        val icon: ImageVector,
        val tileColor: Color,
        val readOnly: Boolean,
        val mode: AgentMode,
    )
    val builtInRoles = listOf(
        RoleCardSpec(R.string.subagents_role_explore, R.string.subagents_role_explore_desc, Icons.Rounded.Explore, colors.tileTeal, true, AgentMode.EXPLORE),
        RoleCardSpec(R.string.subagents_role_plan, R.string.subagents_role_plan_desc, Icons.Rounded.Architecture, colors.tileIndigo, true, AgentMode.PLAN),
        RoleCardSpec(R.string.subagents_role_code, R.string.subagents_role_code_desc, Icons.Rounded.Build, colors.tileEmerald, false, AgentMode.BUILD),
        RoleCardSpec(R.string.subagents_role_review, R.string.subagents_role_review_desc, Icons.Rounded.RateReview, colors.tileAmber, true, AgentMode.EXPLORE),
    )

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        item {
            LiquidGlassSurface(
                shape = AdeRadii.Card,
                thickness = GlassThickness.UltraThin,
                refractedSheen = false,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    text = stringResource(R.string.subagents_subtitle),
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.textSecondary,
                    modifier = Modifier.padding(12.dp),
                )
            }
        }

        item {
            Text(
                text = stringResource(R.string.subagents_builtin_title),
                style = MaterialTheme.typography.titleSmall,
                color = colors.textSecondary,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
        }

        items(builtInRoles) { spec ->
            HairlineCard(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(icon = spec.icon, tileColor = spec.tileColor, size = 32.dp, iconSize = 17.dp)
                        Text(
                            text = stringResource(spec.titleRes),
                            style = MaterialTheme.typography.titleSmall,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        CapabilityBadge(
                            label = stringResource(
                                if (spec.readOnly) R.string.subagents_badge_readonly else R.string.subagents_badge_readwrite,
                            ),
                            containerColor = if (spec.readOnly) colors.accentBlueContainer else colors.emeraldContainer,
                            contentColor = if (spec.readOnly) colors.accentBlue else colors.okText,
                        )
                    }
                    Text(
                        text = stringResource(spec.descRes),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                    )
                    LiquidGlassButton(
                        onClick = { onSelectMode(spec.mode) },
                        style = GlassButtonStyle.Glass,
                        shape = AdeRadii.Chip,
                        minHeight = 38.dp,
                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.PlayArrow,
                            contentDescription = null,
                            modifier = Modifier.size(15.dp),
                        )
                        Spacer(modifier = Modifier.width(5.dp))
                        Text(
                            text = stringResource(R.string.subagents_launch_action),
                            style = MaterialTheme.typography.labelMedium,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }

        if (customAgentFiles.isNotEmpty()) {
            items(customAgentFiles, key = { it.relativePath }) { file ->
                HairlineCard(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onOpenFile(file.relativePath) },
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .defaultMinSize(minHeight = 46.dp)
                            .padding(horizontal = 12.dp, vertical = 9.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(icon = Icons.Rounded.Groups, tileColor = colors.tileBlue, size = 28.dp, iconSize = 15.dp)
                        Text(
                            text = file.relativePath,
                            style = AdeCodeTextStyles.InlineCode,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }

        item {
            Text(
                text = stringResource(R.string.subagents_active_runs_title),
                style = MaterialTheme.typography.titleSmall,
                color = colors.textSecondary,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(top = 4.dp),
            )
        }

        if (subagentRuns.isEmpty()) {
            item {
                HairlineCard(modifier = Modifier.fillMaxWidth()) {
                    Text(
                        text = stringResource(R.string.subagents_empty_runs),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textMuted,
                        modifier = Modifier.padding(14.dp),
                    )
                }
            }
        } else {
            items(subagentRuns, key = { it.subagentId }) { run ->
                HairlineCard(modifier = Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Groups,
                                contentDescription = null,
                                tint = colors.accentBlue,
                                modifier = Modifier.size(16.dp),
                            )
                            Text(
                                text = run.role,
                                style = MaterialTheme.typography.titleSmall,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            CapabilityBadge(
                                label = run.status,
                                containerColor = colors.accentBlueContainer,
                                contentColor = colors.accentBlue,
                            )
                        }
                        if (run.summary.isNotBlank()) {
                            Text(
                                text = run.summary,
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.textSecondary,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceMemoryTabContent(
    notes: List<MemoryNoteItem>,
    onSearch: (String) -> Unit,
    onAddNoteClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    var query by rememberSaveable { mutableStateOf("") }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .imePadding()
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        LiquidGlassTextField(
            value = query,
            onValueChange = {
                query = it
                onSearch(it)
            },
            placeholder = stringResource(R.string.memory_search_placeholder),
            leadingIcon = {
                Icon(
                    imageVector = Icons.Rounded.Search,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
            },
            trailingIcon = if (query.isNotEmpty()) {
                {
                    TactileIconButton(
                        icon = Icons.Rounded.Close,
                        contentDescription = stringResource(R.string.nav_close),
                        onClick = {
                            query = ""
                            onSearch("")
                        },
                        tint = colors.textSecondary,
                        iconSize = 16.dp,
                    )
                }
            } else {
                null
            },
            singleLine = true,
            shape = AdeRadii.Chip,
            contentPadding = if (query.isNotEmpty()) {
                PaddingValues(start = 13.dp, end = 4.dp, top = 4.dp, bottom = 4.dp)
            } else {
                PaddingValues(horizontal = 13.dp, vertical = 10.dp)
            },
            modifier = Modifier.fillMaxWidth(),
        )

        if (notes.isEmpty()) {
            PanelEmptyStateCard(
                icon = Icons.Rounded.Psychology,
                tileColor = colors.tileAmber,
                message = stringResource(R.string.memory_empty),
                actionLabel = stringResource(R.string.memory_add),
                onAction = onAddNoteClick,
                modifier = Modifier.weight(1f),
            )
        } else {
            LazyColumn(
                modifier = Modifier.weight(1f),
                contentPadding = PaddingValues(bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(notes, key = { it.id }) { note ->
                    val (catIcon, catTileColor, badgeBg, badgeFg) = when (note.category.lowercase()) {
                        "lesson" -> Quad(Icons.Rounded.Lightbulb, colors.tileEmerald, colors.emeraldContainer, colors.okText)
                        "fact" -> Quad(Icons.Rounded.Info, colors.tileBlue, colors.accentBlueContainer, colors.accentBlue)
                        "preference" -> Quad(Icons.Rounded.Tune, colors.tileIndigo, colors.elevated, colors.textSecondary)
                        "pitfall" -> Quad(Icons.Rounded.WarningAmber, colors.tileCoral, colors.coralContainer, colors.dangerText)
                        else -> Quad(Icons.Rounded.Psychology, colors.tileAmber, colors.amberContainer, colors.warnText)
                    }
                    HairlineCard(modifier = Modifier.fillMaxWidth()) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                AppleIconTile(
                                    icon = catIcon,
                                    tileColor = catTileColor,
                                    size = 30.dp,
                                    iconSize = 16.dp,
                                )
                                Text(
                                    text = note.title,
                                    style = MaterialTheme.typography.titleSmall,
                                    color = colors.textPrimary,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                                CapabilityBadge(
                                    label = note.category,
                                    containerColor = badgeBg,
                                    contentColor = badgeFg,
                                    icon = catIcon,
                                )
                            }
                            Text(
                                text = note.content,
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.textSecondary,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun WorkspaceRuntimeKiriTabContent(
    activeBackend: String,
    packs: List<RuntimePackItem>,
    onSelectBackend: (String) -> Unit,
    onInstallPack: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    data class BackendCardSpec(
        val id: String,
        val titleRes: Int,
        val descRes: Int,
        val icon: ImageVector,
        val tileColor: Color,
        val ready: Boolean,
    )
    val backends = listOf(
        BackendCardSpec(
            id = "local_pack",
            titleRes = R.string.runtime_local_pack_title,
            descRes = R.string.runtime_local_pack_desc,
            icon = Icons.Rounded.Inventory2,
            tileColor = colors.tileEmerald,
            ready = FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS,
        ),
        BackendCardSpec(
            id = "avf_kiri",
            titleRes = R.string.runtime_avf_kiri_title,
            descRes = R.string.runtime_avf_kiri_desc,
            icon = Icons.Rounded.DeveloperBoard,
            tileColor = colors.tileBlue,
            ready = Build.VERSION.SDK_INT >= 34,
        ),
        BackendCardSpec(
            id = "external_termux",
            titleRes = R.string.runtime_termux_title,
            descRes = R.string.runtime_termux_desc,
            icon = Icons.Rounded.Terminal,
            tileColor = colors.tileSlate,
            ready = true,
        ),
        BackendCardSpec(
            id = "remote_ssh_kiri",
            titleRes = R.string.runtime_ssh_kiri_title,
            descRes = R.string.runtime_ssh_kiri_desc,
            icon = Icons.Rounded.CloudQueue,
            tileColor = colors.tileIndigo,
            ready = true,
        ),
    ).filter { spec ->
        // P2-09: ban play AN HOAN TOAN muc LocalPack/Termux (khong chi disable).
        FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS ||
            (spec.id != "local_pack" && spec.id != "external_termux")
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(
                    text = stringResource(R.string.runtime_backends_title),
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.textPrimary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = stringResource(R.string.runtime_backends_subtitle),
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.textSecondary,
                )
            }
        }

        items(backends, key = { it.id }) { backend ->
            val isSelected = activeBackend.equals(backend.id, ignoreCase = true)
            DoubleBezelCard(
                tone = if (isSelected) GlassTone.Accent else GlassTone.Neutral,
                shadowElevation = if (isSelected) 6.dp else 3.dp,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(9.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        AppleIconTile(
                            icon = backend.icon,
                            tileColor = backend.tileColor,
                            size = 34.dp,
                            iconSize = 18.dp,
                        )
                        Text(
                            text = stringResource(backend.titleRes),
                            style = MaterialTheme.typography.titleSmall,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        StatusDot(
                            color = if (backend.ready) colors.emerald else colors.amber,
                            size = 7.dp,
                            glow = isSelected,
                        )
                        CapabilityBadge(
                            label = stringResource(
                                if (isSelected) {
                                    R.string.runtime_backend_active
                                } else if (backend.ready) {
                                    R.string.runtime_backend_ready
                                } else {
                                    R.string.runtime_backend_setup
                                },
                            ),
                            containerColor = when {
                                isSelected -> colors.emeraldContainer
                                backend.ready -> colors.accentBlueContainer
                                else -> colors.amberContainer
                            },
                            contentColor = when {
                                isSelected -> colors.okText
                                backend.ready -> colors.accentBlue
                                else -> colors.warnText
                            },
                        )
                    }
                    Text(
                        text = stringResource(backend.descRes),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                    )
                    LiquidGlassButton(
                        onClick = { onSelectBackend(backend.id) },
                        enabled = !isSelected,
                        style = if (isSelected) GlassButtonStyle.Tinted else GlassButtonStyle.Glass,
                        shape = AdeRadii.Chip,
                        minHeight = 44.dp,
                    ) {
                        Icon(
                            imageVector = if (isSelected) Icons.Rounded.CheckCircle else Icons.Rounded.SwapHoriz,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(6.dp))
                        Text(
                            text = stringResource(
                                if (isSelected) R.string.runtime_backend_active else R.string.runtime_backend_select,
                            ),
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        if (packs.isNotEmpty() && FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
            item {
                Text(
                    text = stringResource(R.string.runtime_packs_section_title),
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textSecondary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 6.dp),
                )
            }
            items(packs, key = { it.packName }) { pack ->
                RuntimePackCard(pack = pack, onInstallPack = onInstallPack)
            }
        }
        item { Spacer(modifier = Modifier.height(8.dp)) }
    }
}

@Composable
private fun RuntimePackCard(
    pack: RuntimePackItem,
    onInstallPack: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    val desc = when (pack.packName) {
        "base" -> stringResource(R.string.packs_desc_base)
        "node" -> stringResource(R.string.packs_desc_node)
        "python" -> stringResource(R.string.packs_desc_python)
        else -> pack.packName
    }
    val (packIcon, packTileColor) = when (pack.packName) {
        "base" -> Icons.Rounded.Terminal to colors.tileSlate
        "node" -> Icons.Rounded.DataObject to colors.tileEmerald
        "python" -> Icons.Rounded.Code to colors.tileBlue
        else -> Icons.Rounded.Inventory2 to colors.tileIndigo
    }
    val isInstalled = pack.installState == "installed"
    val isInstalling = pack.installState == "installing"

    DoubleBezelCard(
        tone = if (pack.signatureVerified || isInstalled) GlassTone.Accent else GlassTone.Neutral,
        shadowElevation = 4.dp,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                AppleIconTile(
                    icon = packIcon,
                    tileColor = packTileColor,
                    size = 36.dp,
                    iconSize = 19.dp,
                )
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Text(
                        text = "${pack.packName} · v${pack.version}",
                        style = AdeCodeTextStyles.InlineCode,
                        color = colors.textPrimary,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = pack.abi,
                        style = AdeCodeTextStyles.TabularMetric,
                        color = colors.textMuted,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                if (pack.signatureVerified) {
                    CapabilityBadge(
                        label = stringResource(R.string.packs_verified_badge),
                        containerColor = colors.emeraldContainer,
                        contentColor = colors.okText,
                        borderColor = colors.emerald.copy(alpha = 0.32f),
                        icon = Icons.Rounded.VerifiedUser,
                    )
                } else {
                    CapabilityBadge(
                        label = if (isInstalled) {
                            stringResource(R.string.packs_installed)
                        } else {
                            stringResource(R.string.packs_not_installed)
                        },
                        containerColor = if (isInstalled) colors.emeraldContainer else colors.elevated,
                        contentColor = if (isInstalled) colors.okText else colors.textSecondary,
                    )
                }
            }

            Text(
                text = desc,
                style = MaterialTheme.typography.bodySmall,
                color = colors.textSecondary,
            )

            if (isInstalling) {
                val rawProgress = if (pack.bytesTotal > 0L) {
                    (pack.bytesDone.toFloat() / pack.bytesTotal.toFloat()).coerceIn(0f, 1f)
                } else {
                    0f
                }
                val animatedProgress by animateFloatAsState(
                    targetValue = rawProgress,
                    animationSpec = AdeMotion.effects(),
                    label = "pack_install_progress",
                )
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(7.dp)
                            .clip(AdeRadii.Chip)
                            .background(colors.elevated)
                            .border(0.75.dp, colors.hairlineBorder, AdeRadii.Chip),
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth(animatedProgress.coerceAtLeast(0.03f))
                                .fillMaxHeight()
                                .clip(AdeRadii.Chip)
                                .background(
                                    Brush.horizontalGradient(
                                        listOf(colors.accent, colors.accentBlue),
                                    ),
                                ),
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = pack.stage,
                            style = AdeCodeTextStyles.TabularMetric,
                            color = colors.accentBlue,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        val percentSuffix = if (pack.bytesTotal > 0L) " · ${(rawProgress * 100).toInt()}%" else ""
                        Text(
                            text = "${pack.bytesDone / 1024} / ${pack.bytesTotal / 1024} KB$percentSuffix",
                            style = AdeCodeTextStyles.TabularMetric,
                            color = colors.textSecondary,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }

            if (pack.errorMessage.isNotBlank()) {
                LiquidGlassSurface(
                    shape = AdeRadii.InnerControl,
                    thickness = GlassThickness.Thin,
                    tone = GlassTone.Danger,
                    refractedSheen = false,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = pack.errorMessage,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.dangerText,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                    )
                }
            }

            if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                LiquidGlassButton(
                    onClick = { onInstallPack(pack.packName) },
                    enabled = !isInstalling,
                    style = if (isInstalled) GlassButtonStyle.Glass else GlassButtonStyle.Primary,
                    shape = AdeRadii.Chip,
                    minHeight = 44.dp,
                ) {
                    Icon(
                        imageVector = if (isInstalled) Icons.Rounded.Refresh else Icons.Rounded.Download,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(
                        text = if (isInstalled) {
                            stringResource(R.string.packs_reinstall)
                        } else {
                            stringResource(R.string.packs_install)
                        },
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

@Composable
private fun PanelShell(
    title: String,
    onClose: () -> Unit,
    sectionIcon: ImageVector? = null,
    sectionTileColor: Color = AdeTheme.colors.tileBlue,
    trailing: (@Composable () -> Unit)? = null,
    content: @Composable () -> Unit,
) {
    val colors = AdeTheme.colors
    LiquidGlassBackdrop(modifier = Modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .navigationBarsPadding(),
        ) {
            // Floating Liquid Glass Header Bar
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
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            TactileIconButton(
                                icon = Icons.AutoMirrored.Rounded.ArrowBack,
                                contentDescription = stringResource(R.string.nav_back),
                                glassCircle = true,
                                onClick = onClose,
                            )
                            if (sectionIcon != null) {
                                AppleIconTile(
                                    icon = sectionIcon,
                                    tileColor = sectionTileColor,
                                    size = 30.dp,
                                    iconSize = 17.dp,
                                )
                            }
                            Text(
                                text = title,
                                style = MaterialTheme.typography.titleLarge,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                        }
                        if (trailing != null) {
                            Spacer(modifier = Modifier.width(8.dp))
                            trailing()
                        }
                    }
                }
            }

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                content()
            }
        }
    }
}

@Composable
fun OnboardingOverlay(
    onOpenProviders: () -> Unit,
    onOpenPacks: () -> Unit,
    onDismiss: () -> Unit,
) {
    val colors = AdeTheme.colors
    val context = LocalContext.current
    // BUG-15: number only the steps this flavor shows (play hides Runtime Packs), never hardcoded in strings.
    val stepNumbers = OnboardingSteps.visible(FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS)
        .associate { it.step to it.number }
    PanelShell(
        title = stringResource(R.string.onboarding_title),
        onClose = onDismiss,
        sectionIcon = Icons.Rounded.RocketLaunch,
        sectionTileColor = colors.tileEmerald,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            LiquidGlassSurface(
                shape = AdeRadii.Card,
                thickness = GlassThickness.UltraThin,
                refractedSheen = false,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(
                    text = stringResource(R.string.onboarding_subtitle),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                )
            }

            // Step 1: Connect Provider
            DoubleBezelCard(
                tone = GlassTone.Accent,
                shadowElevation = 4.dp,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.Tune,
                            tileColor = colors.tileEmerald,
                            size = 34.dp,
                            iconSize = 18.dp,
                        )
                        Text(
                            text = stringResource(
                                R.string.onboarding_step_title_format,
                                stepNumbers.getValue(OnboardingStep.PROVIDER),
                                stringResource(R.string.onboarding_step1_title),
                            ),
                            style = MaterialTheme.typography.titleMedium,
                            color = colors.textPrimary,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    Text(
                        text = stringResource(R.string.onboarding_step1_body),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                    )
                    LiquidGlassButton(
                        onClick = onOpenProviders,
                        style = GlassButtonStyle.Tinted,
                        shape = AdeRadii.Chip,
                        minHeight = 40.dp,
                    ) {
                        Text(
                            text = stringResource(R.string.onboarding_step1_action),
                            style = MaterialTheme.typography.labelLarge,
                        )
                        Spacer(modifier = Modifier.width(4.dp))
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            }

            // Step 2: Runtime Packs (Sideload only)
            if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                HairlineCard(modifier = Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            AppleIconTile(
                                icon = Icons.Rounded.Inventory2,
                                tileColor = colors.tileBlue,
                                size = 34.dp,
                                iconSize = 18.dp,
                            )
                            Text(
                                text = stringResource(
                                    R.string.onboarding_step_title_format,
                                    stepNumbers.getValue(OnboardingStep.RUNTIME_PACKS),
                                    stringResource(R.string.onboarding_step2_title),
                                ),
                                style = MaterialTheme.typography.titleMedium,
                                color = colors.textPrimary,
                                modifier = Modifier.weight(1f),
                            )
                        }
                        Text(
                            text = stringResource(R.string.onboarding_step2_body),
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.textSecondary,
                        )
                        LiquidGlassButton(
                            onClick = onOpenPacks,
                            style = GlassButtonStyle.Glass,
                            shape = AdeRadii.Chip,
                            minHeight = 40.dp,
                        ) {
                            Text(
                                text = stringResource(R.string.onboarding_step2_action),
                                style = MaterialTheme.typography.labelLarge,
                            )
                            Spacer(modifier = Modifier.width(4.dp))
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                }
            }

            // Step 3: Prevent Process Kills + OEM Battery Guidance
            HairlineCard(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.Shield,
                            tileColor = colors.tileAmber,
                            size = 34.dp,
                            iconSize = 18.dp,
                        )
                        Text(
                            text = stringResource(
                                R.string.onboarding_step_title_format,
                                stepNumbers.getValue(OnboardingStep.PROCESS_KILLS),
                                stringResource(R.string.onboarding_step3_title),
                            ),
                            style = MaterialTheme.typography.titleMedium,
                            color = colors.textPrimary,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    Text(
                        text = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                            stringResource(R.string.onboarding_step3_api33_body)
                        } else {
                            stringResource(R.string.onboarding_step3_api32_body)
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                    )

                    LiquidGlassSurface(
                        shape = AdeRadii.InnerControl,
                        thickness = GlassThickness.UltraThin,
                        tone = GlassTone.Warn,
                        refractedSheen = false,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 12.dp, vertical = 9.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.Top,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.WarningAmber,
                                contentDescription = null,
                                tint = colors.warnText,
                                modifier = Modifier
                                    .padding(top = 1.dp)
                                    .size(15.dp),
                            )
                            Text(
                                text = stringResource(FlavorCapabilities.oemBatteryTipStringRes()),
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.warnText,
                            )
                        }
                    }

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
                            style = GlassButtonStyle.Glass,
                            shape = AdeRadii.Chip,
                            minHeight = 40.dp,
                        ) {
                            Text(
                                text = stringResource(R.string.terminal_phantom_open_settings),
                                style = MaterialTheme.typography.labelLarge,
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.OpenInNew,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                        }
                    }
                }
            }

            LiquidGlassButton(
                onClick = onDismiss,
                style = GlassButtonStyle.Primary,
                shape = AdeRadii.FloatingDock,
                minHeight = 48.dp,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(
                    imageVector = Icons.Rounded.RocketLaunch,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(modifier = Modifier.width(8.dp))
                Text(
                    text = stringResource(R.string.onboarding_dismiss),
                    style = MaterialTheme.typography.titleSmall,
                    maxLines = 1,
                    softWrap = false,
                )
            }

            Spacer(modifier = Modifier.height(8.dp))
        }
    }
}

@Composable
fun RuntimePacksOverlay(
    packs: List<RuntimePackItem>,
    onInstallPack: (String) -> Unit,
    onClose: () -> Unit,
) {
    val colors = AdeTheme.colors
    PanelShell(
        title = stringResource(R.string.packs_title),
        onClose = onClose,
        sectionIcon = Icons.Rounded.Inventory2,
        sectionTileColor = colors.tileBlue,
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                LiquidGlassSurface(
                    shape = AdeRadii.Card,
                    thickness = GlassThickness.UltraThin,
                    tone = if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) GlassTone.Info else GlassTone.Warn,
                    refractedSheen = false,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp, vertical = 12.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        Icon(
                            imageVector = if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                                Icons.Rounded.VerifiedUser
                            } else {
                                Icons.Rounded.Cloud
                            },
                            contentDescription = null,
                            tint = if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                                colors.accentBlue
                            } else {
                                colors.warnText
                            },
                            modifier = Modifier
                                .padding(top = 2.dp)
                                .size(17.dp),
                        )
                        Text(
                            text = if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                                stringResource(R.string.packs_subtitle)
                            } else {
                                stringResource(R.string.packs_play_notice)
                            },
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.textSecondary,
                        )
                    }
                }
            }

            // C14 / P4-01: packs are installed for Android user 0 only; warn on a secondary user / work profile.
            val androidUserId = dev.androidcode.app.core.AndroidUserId.fromUid(android.os.Process.myUid())
            if (dev.androidcode.app.core.AndroidUserId.isSecondary(androidUserId)) {
                item(key = "secondary_user_warning") {
                    LiquidGlassSurface(
                        shape = AdeRadii.Card,
                        thickness = GlassThickness.UltraThin,
                        tone = GlassTone.Warn,
                        refractedSheen = false,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = stringResource(R.string.packs_secondary_user_warning, androidUserId),
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.warnText,
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                        )
                    }
                }
            }

            items(packs, key = { it.packName }) { pack ->
                val desc = when (pack.packName) {
                    "base" -> stringResource(R.string.packs_desc_base)
                    "node" -> stringResource(R.string.packs_desc_node)
                    "python" -> stringResource(R.string.packs_desc_python)
                    else -> pack.packName
                }
                val (packIcon, packTileColor) = when (pack.packName) {
                    "base" -> Icons.Rounded.Terminal to colors.tileSlate
                    "node" -> Icons.Rounded.DataObject to colors.tileEmerald
                    "python" -> Icons.Rounded.Code to colors.tileBlue
                    else -> Icons.Rounded.Inventory2 to colors.tileIndigo
                }
                val isInstalled = pack.installState == "installed"
                val isInstalling = pack.installState == "installing"

                DoubleBezelCard(
                    tone = if (pack.signatureVerified || isInstalled) GlassTone.Accent else GlassTone.Neutral,
                    shadowElevation = 4.dp,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            AppleIconTile(
                                icon = packIcon,
                                tileColor = packTileColor,
                                size = 36.dp,
                                iconSize = 19.dp,
                            )
                            Column(
                                modifier = Modifier.weight(1f),
                                verticalArrangement = Arrangement.spacedBy(2.dp),
                            ) {
                                Text(
                                    text = "${pack.packName} · v${pack.version}",
                                    style = AdeCodeTextStyles.InlineCode,
                                    color = colors.textPrimary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = pack.abi,
                                    style = AdeCodeTextStyles.TabularMetric,
                                    color = colors.textMuted,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }

                            if (pack.signatureVerified) {
                                LiquidGlassSurface(
                                    shape = AdeRadii.Chip,
                                    thickness = GlassThickness.UltraThin,
                                    tone = GlassTone.Accent,
                                    refractedSheen = false,
                                ) {
                                    Row(
                                        modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp),
                                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.VerifiedUser,
                                            contentDescription = null,
                                            tint = colors.okText,
                                            modifier = Modifier.size(13.dp),
                                        )
                                        Text(
                                            text = stringResource(R.string.packs_verified_badge),
                                            style = MaterialTheme.typography.labelSmall,
                                            color = colors.okText,
                                        )
                                    }
                                }
                            } else {
                                CapabilityBadge(
                                    label = if (isInstalled) {
                                        stringResource(R.string.packs_installed)
                                    } else {
                                        stringResource(R.string.packs_not_installed)
                                    },
                                    containerColor = if (isInstalled) colors.emeraldContainer else colors.elevated,
                                    contentColor = if (isInstalled) colors.okText else colors.textSecondary,
                                )
                            }
                        }

                        Text(
                            text = desc,
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.textSecondary,
                        )

                        if (isInstalling) {
                            val rawProgress = if (pack.bytesTotal > 0L) {
                                (pack.bytesDone.toFloat() / pack.bytesTotal.toFloat()).coerceIn(0f, 1f)
                            } else {
                                0f
                            }
                            val animatedProgress by animateFloatAsState(
                                targetValue = rawProgress,
                                animationSpec = AdeMotion.effects(),
                                label = "pack_install_progress",
                            )
                            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(7.dp)
                                        .clip(AdeRadii.Chip)
                                        .background(colors.elevated)
                                        .border(0.75.dp, colors.hairlineBorder, AdeRadii.Chip),
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth(animatedProgress.coerceAtLeast(0.03f))
                                            .fillMaxHeight()
                                            .clip(AdeRadii.Chip)
                                            .background(
                                                Brush.horizontalGradient(
                                                    listOf(colors.accent, colors.accentBlue),
                                                ),
                                            ),
                                    )
                                }
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        text = pack.stage,
                                        style = AdeCodeTextStyles.TabularMetric,
                                        color = colors.accentBlue,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f),
                                    )
                                    Spacer(modifier = Modifier.width(8.dp))
                                    val percentSuffix = if (pack.bytesTotal > 0L) {
                                        " · ${(rawProgress * 100).toInt()}%"
                                    } else {
                                        ""
                                    }
                                    Text(
                                        text = "${pack.bytesDone / 1024} / ${pack.bytesTotal / 1024} KB$percentSuffix",
                                        style = AdeCodeTextStyles.TabularMetric,
                                        color = colors.textSecondary,
                                    )
                                }
                            }
                        }

                        if (pack.errorMessage.isNotBlank()) {
                            LiquidGlassSurface(
                                shape = AdeRadii.InnerControl,
                                thickness = GlassThickness.Thin,
                                tone = GlassTone.Danger,
                                refractedSheen = false,
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Text(
                                    text = pack.errorMessage,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = colors.dangerText,
                                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                                )
                            }
                        }

                        if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                            LiquidGlassButton(
                                onClick = { onInstallPack(pack.packName) },
                                enabled = !isInstalling,
                                style = if (isInstalled) GlassButtonStyle.Glass else GlassButtonStyle.Primary,
                                shape = AdeRadii.Chip,
                                minHeight = 44.dp,
                            ) {
                                Icon(
                                    imageVector = if (isInstalled) Icons.Rounded.Refresh else Icons.Rounded.Download,
                                    contentDescription = null,
                                    modifier = Modifier.size(16.dp),
                                )
                                Spacer(modifier = Modifier.width(6.dp))
                                Text(
                                    text = if (isInstalled) {
                                        stringResource(R.string.packs_reinstall)
                                    } else {
                                        stringResource(R.string.packs_install)
                                    },
                                    style = MaterialTheme.typography.labelLarge,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                            }
                        }
                    }
                }
            }

            item { Spacer(modifier = Modifier.height(8.dp)) }
        }
    }
}

@Composable
fun SkillsOverlay(
    skills: List<SkillCatalogItem>,
    onClose: () -> Unit,
) {
    val colors = AdeTheme.colors
    PanelShell(
        title = stringResource(R.string.skills_title),
        onClose = onClose,
        sectionIcon = Icons.Rounded.AutoAwesome,
        sectionTileColor = colors.tileIndigo,
    ) {
        if (skills.isEmpty()) {
            PanelEmptyStateCard(
                icon = Icons.Rounded.AutoAwesome,
                tileColor = colors.tileIndigo,
                message = stringResource(R.string.skills_empty),
            )
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(skills, key = { it.path.ifBlank { it.name } }) { skill ->
                    HairlineCard(modifier = Modifier.fillMaxWidth()) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                AppleIconTile(
                                    icon = Icons.Rounded.Extension,
                                    tileColor = if (skill.active) colors.tileEmerald else colors.tileSlate,
                                    size = 32.dp,
                                    iconSize = 17.dp,
                                )
                                Text(
                                    text = skill.name,
                                    style = MaterialTheme.typography.titleMedium,
                                    color = colors.textPrimary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    StatusDot(
                                        color = if (skill.active) colors.emerald else colors.textMuted,
                                        size = 7.dp,
                                        glow = skill.active,
                                    )
                                    CapabilityBadge(
                                        label = if (skill.active) {
                                            stringResource(R.string.skills_active)
                                        } else {
                                            stringResource(R.string.skills_inactive)
                                        },
                                        containerColor = if (skill.active) colors.emeraldContainer else colors.elevated,
                                        contentColor = if (skill.active) colors.okText else colors.textSecondary,
                                    )
                                }
                            }

                            if (skill.description.isNotBlank()) {
                                Text(
                                    text = skill.description,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = colors.textSecondary,
                                )
                            }

                            if (skill.path.isNotBlank()) {
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(AdeRadii.InnerControl)
                                        .background(colors.codeBackground)
                                        .border(0.75.dp, colors.subtleBorder, AdeRadii.InnerControl)
                                        .padding(horizontal = 10.dp, vertical = 6.dp),
                                ) {
                                    Text(
                                        text = skill.path,
                                        style = AdeCodeTextStyles.TabularMetric,
                                        color = colors.accentBlue,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }
                    }
                }
                item { Spacer(modifier = Modifier.height(8.dp)) }
            }
        }
    }
}

@Composable
fun McpServersOverlay(
    servers: List<McpServerItem>,
    onSaveServer: (McpServerItem) -> Unit,
    onClose: () -> Unit,
) {
    val colors = AdeTheme.colors
    var showAddDialog by rememberSaveable { mutableStateOf(false) }

    PanelShell(
        title = stringResource(R.string.mcp_title),
        onClose = onClose,
        sectionIcon = Icons.Rounded.Hub,
        sectionTileColor = colors.tileTeal,
        trailing = {
            LiquidGlassButton(
                onClick = { showAddDialog = true },
                style = GlassButtonStyle.Primary,
                shape = AdeRadii.Chip,
                minHeight = 40.dp,
                contentPadding = PaddingValues(horizontal = 11.dp, vertical = 6.dp),
                modifier = Modifier.widthIn(max = 148.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Add,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(4.dp))
                Text(
                    text = stringResource(R.string.mcp_add_server),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        },
    ) {
        if (servers.isEmpty()) {
            PanelEmptyStateCard(
                icon = Icons.Rounded.Hub,
                tileColor = colors.tileTeal,
                message = stringResource(R.string.mcp_empty),
                actionLabel = stringResource(R.string.mcp_add_server),
                onAction = { showAddDialog = true },
            )
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(servers, key = { it.id }) { srv ->
                    val isStdio = srv.transport == "stdio"
                    HairlineCard(modifier = Modifier.fillMaxWidth()) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(14.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            AppleIconTile(
                                icon = if (isStdio) Icons.Rounded.Terminal else Icons.Rounded.Cloud,
                                tileColor = if (srv.enabled) colors.tileTeal else colors.tileSlate,
                                size = 34.dp,
                                iconSize = 18.dp,
                            )

                            Column(
                                modifier = Modifier.weight(1f),
                                verticalArrangement = Arrangement.spacedBy(5.dp),
                            ) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                                ) {
                                    Text(
                                        text = srv.name,
                                        style = MaterialTheme.typography.titleMedium,
                                        color = colors.textPrimary,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f, fill = false),
                                    )
                                    StatusDot(
                                        color = if (srv.enabled) colors.emerald else colors.textMuted,
                                        size = 7.dp,
                                        glow = srv.enabled,
                                    )
                                }
                                Text(
                                    text = srv.commandOrUrl,
                                    style = AdeCodeTextStyles.InlineCode,
                                    color = colors.textSecondary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    CapabilityBadge(
                                        label = srv.transport,
                                        style = AdeCodeTextStyles.TabularMetric,
                                        containerColor = colors.accentBlueContainer,
                                        contentColor = colors.accentBlue,
                                        borderColor = colors.accentBlue.copy(alpha = 0.28f),
                                    )
                                    if (srv.status.isNotBlank()) {
                                        CapabilityBadge(
                                            label = srv.status,
                                            containerColor = colors.elevated,
                                            contentColor = colors.textSecondary,
                                        )
                                    }
                                }
                            }

                            Switch(
                                checked = srv.enabled,
                                onCheckedChange = { checked ->
                                    onSaveServer(srv.copy(enabled = checked))
                                },
                                colors = panelSwitchColors(),
                            )
                        }
                    }
                }
                item { Spacer(modifier = Modifier.height(8.dp)) }
            }
        }
    }

    if (showAddDialog) {
        AddMcpServerDialog(
            onDismiss = { showAddDialog = false },
            onSave = { server ->
                onSaveServer(server)
                showAddDialog = false
            },
        )
    }
}

@Composable
private fun AddMcpServerDialog(
    onDismiss: () -> Unit,
    onSave: (McpServerItem) -> Unit,
) {
    val colors = AdeTheme.colors
    var name by remember { mutableStateOf("") }
    var transport by remember { mutableStateOf("stdio") }
    var commandOrUrl by remember { mutableStateOf("") }
    var argsText by remember { mutableStateOf("") }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        LiquidGlassSurface(
            shape = AdeRadii.Dialog,
            thickness = GlassThickness.UltraThick,
            shadowElevation = 16.dp,
            modifier = Modifier
                .fillMaxWidth(0.92f)
                .widthIn(max = 480.dp),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.Hub,
                            tileColor = colors.tileTeal,
                            size = 30.dp,
                            iconSize = 17.dp,
                        )
                        Text(
                            text = stringResource(R.string.mcp_add_server),
                            style = MaterialTheme.typography.titleLarge,
                            color = colors.textPrimary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    TactileIconButton(
                        icon = Icons.Rounded.Close,
                        contentDescription = stringResource(R.string.nav_close),
                        glassCircle = true,
                        onClick = onDismiss,
                    )
                }

                GlassHairlineDivider()

                LiquidGlassTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = stringResource(R.string.mcp_name_label),
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = stringResource(R.string.mcp_transport_label),
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.textSecondary,
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        LiquidGlassChip(
                            label = stringResource(R.string.mcp_transport_stdio),
                            selected = transport == "stdio",
                            leadingIcon = Icons.Rounded.Terminal,
                            compact = true,
                            onClick = { transport = "stdio" },
                        )
                        LiquidGlassChip(
                            label = stringResource(R.string.mcp_transport_http),
                            selected = transport == "streamable_http",
                            leadingIcon = Icons.Rounded.Cloud,
                            compact = true,
                            onClick = { transport = "streamable_http" },
                        )
                    }
                }

                LiquidGlassTextField(
                    value = commandOrUrl,
                    onValueChange = { commandOrUrl = it },
                    label = stringResource(R.string.mcp_command_label),
                    textStyle = AdeCodeTextStyles.InlineCode,
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                LiquidGlassTextField(
                    value = argsText,
                    onValueChange = { argsText = it },
                    label = stringResource(R.string.mcp_args_label),
                    textStyle = AdeCodeTextStyles.InlineCode,
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    LiquidGlassButton(
                        onClick = onDismiss,
                        style = GlassButtonStyle.Glass,
                        shape = AdeRadii.Chip,
                        minHeight = 44.dp,
                        modifier = Modifier.weight(1f),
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
                        )
                    }
                    LiquidGlassButton(
                        onClick = {
                            onSave(
                                McpServerItem(
                                    id = "",
                                    name = name.trim(),
                                    transport = transport,
                                    commandOrUrl = commandOrUrl.trim(),
                                    args = argsText.trim().split(Regex("\\s+")).filter { it.isNotBlank() },
                                    enabled = true,
                                    status = "configured",
                                ),
                            )
                        },
                        enabled = name.isNotBlank() && commandOrUrl.isNotBlank(),
                        style = GlassButtonStyle.Primary,
                        shape = AdeRadii.Chip,
                        minHeight = 44.dp,
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Check,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(5.dp))
                        Text(
                            text = stringResource(R.string.action_save),
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun MemoryBrowserOverlay(
    notes: List<MemoryNoteItem>,
    onSearch: (String) -> Unit,
    onSaveNote: (category: String, title: String, content: String) -> Unit,
    onClose: () -> Unit,
) {
    val colors = AdeTheme.colors
    var query by rememberSaveable { mutableStateOf("") }
    var showAddDialog by rememberSaveable { mutableStateOf(false) }

    PanelShell(
        title = stringResource(R.string.memory_title),
        onClose = onClose,
        sectionIcon = Icons.Rounded.Psychology,
        sectionTileColor = colors.tileAmber,
        trailing = {
            LiquidGlassButton(
                onClick = { showAddDialog = true },
                style = GlassButtonStyle.Primary,
                shape = AdeRadii.Chip,
                minHeight = 36.dp,
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Add,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(4.dp))
                Text(
                    text = stringResource(R.string.memory_add),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                )
            }
        },
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .imePadding()
                .padding(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            LiquidGlassTextField(
                value = query,
                onValueChange = {
                    query = it
                    onSearch(it)
                },
                placeholder = stringResource(R.string.memory_search_placeholder),
                leadingIcon = {
                    Icon(
                        imageVector = Icons.Rounded.Search,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                },
                trailingIcon = if (query.isNotEmpty()) {
                    {
                        TactileIconButton(
                            icon = Icons.Rounded.Close,
                            contentDescription = stringResource(R.string.nav_close),
                            onClick = {
                                query = ""
                                onSearch("")
                            },
                            tint = colors.textSecondary,
                            iconSize = 16.dp,
                        )
                    }
                } else {
                    null
                },
                singleLine = true,
                shape = AdeRadii.Chip,
                contentPadding = if (query.isNotEmpty()) {
                    PaddingValues(start = 13.dp, end = 4.dp, top = 4.dp, bottom = 4.dp)
                } else {
                    PaddingValues(horizontal = 13.dp, vertical = 10.dp)
                },
                modifier = Modifier.fillMaxWidth(),
            )

            if (notes.isEmpty()) {
                PanelEmptyStateCard(
                    icon = Icons.Rounded.Psychology,
                    tileColor = colors.tileAmber,
                    message = stringResource(R.string.memory_empty),
                    actionLabel = stringResource(R.string.memory_add),
                    onAction = { showAddDialog = true },
                    modifier = Modifier.weight(1f),
                )
            } else {
                LazyColumn(
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(bottom = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    items(notes, key = { it.id }) { note ->
                        val (catIcon, catTileColor, badgeBg, badgeFg) = when (note.category.lowercase()) {
                            "lesson" -> Quad(Icons.Rounded.Lightbulb, colors.tileEmerald, colors.emeraldContainer, colors.okText)
                            "fact" -> Quad(Icons.Rounded.Info, colors.tileBlue, colors.accentBlueContainer, colors.accentBlue)
                            "preference" -> Quad(Icons.Rounded.Tune, colors.tileIndigo, colors.elevated, colors.textSecondary)
                            "pitfall" -> Quad(Icons.Rounded.WarningAmber, colors.tileCoral, colors.coralContainer, colors.dangerText)
                            else -> Quad(Icons.Rounded.Psychology, colors.tileAmber, colors.amberContainer, colors.warnText)
                        }

                        HairlineCard(modifier = Modifier.fillMaxWidth()) {
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(14.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    AppleIconTile(
                                        icon = catIcon,
                                        tileColor = catTileColor,
                                        size = 30.dp,
                                        iconSize = 16.dp,
                                    )
                                    Text(
                                        text = note.title,
                                        style = MaterialTheme.typography.titleSmall,
                                        color = colors.textPrimary,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f),
                                    )
                                    CapabilityBadge(
                                        label = note.category,
                                        containerColor = badgeBg,
                                        contentColor = badgeFg,
                                    )
                                }
                                Text(
                                    text = note.content,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = colors.textSecondary,
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    if (showAddDialog) {
        AddMemoryDialog(
            onDismiss = { showAddDialog = false },
            onSave = { category, title, content ->
                onSaveNote(category, title, content)
                showAddDialog = false
            },
        )
    }
}

@Composable
private fun AddMemoryDialog(
    onDismiss: () -> Unit,
    onSave: (String, String, String) -> Unit,
) {
    val colors = AdeTheme.colors
    var category by remember { mutableStateOf("lesson") }
    var title by remember { mutableStateOf("") }
    var content by remember { mutableStateOf("") }
    val categories = listOf(
        Triple("lesson", R.string.memory_category_lesson, Icons.Rounded.Lightbulb),
        Triple("fact", R.string.memory_category_fact, Icons.Rounded.Info),
        Triple("preference", R.string.memory_category_preference, Icons.Rounded.Tune),
        Triple("pitfall", R.string.memory_category_pitfall, Icons.Rounded.WarningAmber),
    )

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        LiquidGlassSurface(
            shape = AdeRadii.Dialog,
            thickness = GlassThickness.UltraThick,
            shadowElevation = 16.dp,
            modifier = Modifier
                .fillMaxWidth(0.92f)
                .widthIn(max = 480.dp),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .verticalScroll(rememberScrollState())
                    .padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        modifier = Modifier.weight(1f),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.Psychology,
                            tileColor = colors.tileAmber,
                            size = 30.dp,
                            iconSize = 17.dp,
                        )
                        Text(
                            text = stringResource(R.string.memory_add),
                            style = MaterialTheme.typography.titleLarge,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                    }
                    TactileIconButton(
                        icon = Icons.Rounded.Close,
                        contentDescription = stringResource(R.string.nav_close),
                        glassCircle = true,
                        onClick = onDismiss,
                    )
                }

                GlassHairlineDivider()

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    for ((key, resId, catIcon) in categories) {
                        LiquidGlassChip(
                            label = stringResource(resId),
                            selected = category == key,
                            leadingIcon = catIcon,
                            compact = true,
                            onClick = { category = key },
                        )
                    }
                }

                LiquidGlassTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = stringResource(R.string.memory_title_label),
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                LiquidGlassTextField(
                    value = content,
                    onValueChange = { content = it },
                    label = stringResource(R.string.memory_content_label),
                    singleLine = false,
                    minLines = 3,
                    maxLines = 6,
                    modifier = Modifier.fillMaxWidth(),
                )

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    LiquidGlassButton(
                        onClick = onDismiss,
                        style = GlassButtonStyle.Glass,
                        shape = AdeRadii.Chip,
                        minHeight = 44.dp,
                        modifier = Modifier.weight(1f),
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
                        )
                    }
                    LiquidGlassButton(
                        onClick = { onSave(category, title.trim(), content.trim()) },
                        enabled = title.isNotBlank() && content.isNotBlank(),
                        style = GlassButtonStyle.Primary,
                        shape = AdeRadii.Chip,
                        minHeight = 44.dp,
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Check,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(5.dp))
                        Text(
                            text = stringResource(R.string.action_save),
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                            softWrap = false,
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun LicensesOverlay(onClose: () -> Unit) {
    val colors = AdeTheme.colors
    val entries = listOf(
        R.string.license_item_androidcode,
        R.string.license_item_sora,
        R.string.license_item_wire,
        R.string.license_item_zcode,
        R.string.license_item_termux,
        R.string.license_item_androidx,
    )
    PanelShell(
        title = stringResource(R.string.licenses_title),
        onClose = onClose,
        sectionIcon = Icons.Rounded.Gavel,
        sectionTileColor = colors.tileSlate,
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item {
                DoubleBezelCard(
                    shadowElevation = 4.dp,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(14.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.Top,
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.Gavel,
                            tileColor = colors.tileSlate,
                            size = 34.dp,
                            iconSize = 18.dp,
                        )
                        Text(
                            text = stringResource(R.string.licenses_intro),
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.textSecondary,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }

            items(entries) { resId ->
                HairlineCard(modifier = Modifier.fillMaxWidth()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 14.dp, vertical = 13.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Verified,
                            contentDescription = null,
                            tint = colors.accent,
                            modifier = Modifier.size(17.dp),
                        )
                        Text(
                            text = stringResource(resId),
                            style = MaterialTheme.typography.bodyMedium,
                            color = colors.textPrimary,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }

            item { Spacer(modifier = Modifier.height(8.dp)) }
        }
    }
}

@Composable
private fun PanelEmptyStateCard(
    icon: ImageVector,
    tileColor: Color,
    message: String,
    modifier: Modifier = Modifier,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    val colors = AdeTheme.colors
    Box(
        modifier = modifier
            .fillMaxSize()
            .padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        DoubleBezelCard(
            shadowElevation = 6.dp,
            modifier = Modifier
                .fillMaxWidth()
                .widthIn(max = 420.dp),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                AppleIconTile(
                    icon = icon,
                    tileColor = tileColor,
                    size = 44.dp,
                    iconSize = 23.dp,
                )
                Text(
                    text = message,
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                    textAlign = TextAlign.Center,
                )
                if (actionLabel != null && onAction != null) {
                    LiquidGlassButton(
                        onClick = onAction,
                        style = GlassButtonStyle.Tinted,
                        shape = AdeRadii.Chip,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Add,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(5.dp))
                        Text(
                            text = actionLabel,
                            style = MaterialTheme.typography.labelLarge,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun panelSwitchColors(): SwitchColors {
    val colors = AdeTheme.colors
    return SwitchDefaults.colors(
        checkedThumbColor = Color.White,
        checkedTrackColor = colors.accent,
        checkedBorderColor = colors.accent,
        uncheckedThumbColor = colors.textMuted,
        uncheckedTrackColor = colors.elevated,
        uncheckedBorderColor = colors.hairlineBorder,
    )
}

private data class Quad<A, B, C, D>(
    val first: A,
    val second: B,
    val third: C,
    val fourth: D,
)
