package dev.androidcode.app.presentation.chat

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.AlternateEmail
import androidx.compose.material.icons.rounded.Architecture
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.BugReport
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.ElectricalServices
import androidx.compose.material.icons.rounded.Explore
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Map
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.RateReview
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SignalCellularAlt
import androidx.compose.material.icons.rounded.SignalCellularAlt1Bar
import androidx.compose.material.icons.rounded.SignalCellularAlt2Bar
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.Web
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.AppleIconTile
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.GlassButtonStyle
import dev.androidcode.app.designsystem.GlassHairlineDivider
import dev.androidcode.app.designsystem.GlassThickness
import dev.androidcode.app.designsystem.GlassTone
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassChip
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.designsystem.LiquidGlassTextField
import dev.androidcode.app.designsystem.ProviderMonogramBadge
import dev.androidcode.app.designsystem.SectionHeader
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.catalog.BuiltinPluginsCatalog
import dev.androidcode.app.domain.model.BuiltinPluginItem
import dev.androidcode.app.domain.model.ReasoningEffortValues
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.domain.model.SlashCommandItem
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.app.presentation.panels.builtinPluginVisual
import dev.androidcode.app.presentation.panels.documentExtensionVisual

enum class CapabilitiesSheetTab {
    PLUGINS,
    CONTEXT,
    CAPABILITIES,
    SKILLS,
}

data class BuiltinAgentMentionSpec(
    val id: String,
    val titleRes: Int,
    val descRes: Int,
    val icon: ImageVector,
)

val BUILTIN_AGENT_MENTIONS: List<BuiltinAgentMentionSpec> = listOf(
    BuiltinAgentMentionSpec("explore", R.string.subagents_role_explore, R.string.subagents_role_explore_desc, Icons.Rounded.Explore),
    BuiltinAgentMentionSpec("plan", R.string.subagents_role_plan, R.string.subagents_role_plan_desc, Icons.Rounded.Architecture),
    BuiltinAgentMentionSpec("code", R.string.subagents_role_code, R.string.subagents_role_code_desc, Icons.Rounded.Build),
    BuiltinAgentMentionSpec("review", R.string.subagents_role_review, R.string.subagents_role_review_desc, Icons.Rounded.RateReview),
)

/**
 * ZCode-style `+` Unified Capabilities, Plugins, Files & Sessions Popup Sheet.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun UnifiedCapabilitiesSheet(
    state: AdeUiState,
    initialTab: CapabilitiesSheetTab = CapabilitiesSheetTab.PLUGINS,
    onDismiss: () -> Unit,
    onActivatePlugin: (BuiltinPluginItem) -> Unit,
    onOpenPluginViewer: (BuiltinPluginItem) -> Unit,
    onInsertToken: (String) -> Unit,
    onOpenDocumentViewer: (String) -> Unit,
    onSelectSession: (String) -> Unit,
    onPickImageAttachment: () -> Unit,
) {
    val colors = AdeTheme.colors
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var activeTab by rememberSaveable { mutableStateOf(initialTab) }
    var searchQuery by rememberSaveable { mutableStateOf("") }

    BackHandler(enabled = true) { onDismiss() }

    val q = searchQuery.trim().lowercase()
    val filteredPlugins = remember(state.officialPlugins, q) {
        val enabledFirst = state.officialPlugins.filter { it.enabled }
        if (q.isEmpty()) enabledFirst else enabledFirst.filter {
            it.name.lowercase().contains(q) ||
                it.id.lowercase().contains(q) ||
                it.description.lowercase().contains(q)
        }
    }
    val filteredFiles = remember(state.fileTree, q) {
        val files = state.fileTree.filter { !it.isDir }
        if (q.isEmpty()) files.take(24) else files.filter {
            it.relativePath.lowercase().contains(q) || it.name.lowercase().contains(q)
        }.take(24)
    }
    val filteredSessions = remember(state.sessions, q) {
        if (q.isEmpty()) state.sessions.take(8) else state.sessions.filter {
            it.title.lowercase().contains(q) || it.modelId.lowercase().contains(q)
        }.take(8)
    }
    val filteredCommands = remember(state.effectiveSlashCommands, q) {
        val all = state.effectiveSlashCommands
        if (q.isEmpty()) all else all.filter {
            it.name.lowercase().contains(q) || it.description.lowercase().contains(q)
        }
    }
    val filteredSkills = remember(state.effectiveSkills, q) {
        val all = state.effectiveSkills
        if (q.isEmpty()) all else all.filter {
            it.name.lowercase().contains(q) || it.description.lowercase().contains(q)
        }
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = AdeRadii.Sheet,
        containerColor = colors.canvasElevated,
        dragHandle = { BottomSheetDefaults.DragHandle(color = colors.hairlineBorder) },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .imePadding()
                .padding(horizontal = 14.dp)
                .padding(bottom = 14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            // Live search input
            LiquidGlassTextField(
                value = searchQuery,
                onValueChange = { searchQuery = it },
                placeholder = stringResource(R.string.composer_sheet_search_placeholder),
                leadingIcon = {
                    Icon(
                        imageVector = Icons.Rounded.Search,
                        contentDescription = null,
                        modifier = Modifier.size(17.dp),
                    )
                },
                trailingIcon = if (searchQuery.isNotEmpty()) {
                    {
                        TactileIconButton(
                            icon = Icons.Rounded.Close,
                            contentDescription = stringResource(R.string.nav_close),
                            tint = colors.textSecondary,
                            iconSize = 16.dp,
                            onClick = { searchQuery = "" },
                        )
                    }
                } else {
                    null
                },
                singleLine = true,
                shape = AdeRadii.Chip,
                contentPadding = if (searchQuery.isNotEmpty()) {
                    PaddingValues(start = 13.dp, end = 4.dp, top = 4.dp, bottom = 4.dp)
                } else {
                    PaddingValues(horizontal = 13.dp, vertical = 10.dp)
                },
                modifier = Modifier.fillMaxWidth(),
            )

            // Quick tab chips row (scrollable -> zero clipping on 360dp EN/VI)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                LiquidGlassChip(
                    label = stringResource(R.string.composer_sheet_tab_plugins),
                    selected = activeTab == CapabilitiesSheetTab.PLUGINS,
                    leadingIcon = Icons.Rounded.ElectricalServices,
                    compact = true,
                    onClick = { activeTab = CapabilitiesSheetTab.PLUGINS },
                )
                LiquidGlassChip(
                    label = stringResource(R.string.composer_sheet_tab_context),
                    selected = activeTab == CapabilitiesSheetTab.CONTEXT,
                    leadingIcon = Icons.Rounded.AlternateEmail,
                    compact = true,
                    onClick = { activeTab = CapabilitiesSheetTab.CONTEXT },
                )
                LiquidGlassChip(
                    label = stringResource(R.string.composer_sheet_tab_capabilities),
                    selected = activeTab == CapabilitiesSheetTab.CAPABILITIES,
                    leadingIcon = Icons.Rounded.Bolt,
                    compact = true,
                    onClick = { activeTab = CapabilitiesSheetTab.CAPABILITIES },
                )
                LiquidGlassChip(
                    label = stringResource(R.string.composer_sheet_tab_skills),
                    selected = activeTab == CapabilitiesSheetTab.SKILLS,
                    leadingIcon = Icons.Rounded.Extension,
                    compact = true,
                    onClick = { activeTab = CapabilitiesSheetTab.SKILLS },
                )
                LiquidGlassChip(
                    label = stringResource(R.string.composer_sheet_tab_image),
                    selected = false,
                    leadingIcon = Icons.Rounded.Image,
                    tone = GlassTone.Info,
                    compact = true,
                    onClick = {
                        onDismiss()
                        onPickImageAttachment()
                    },
                )
            }

            // Content body
            LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(min = 240.dp, max = 410.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                when (activeTab) {
                    CapabilitiesSheetTab.PLUGINS -> {
                        if (filteredPlugins.isEmpty() && (q.isEmpty() || (filteredFiles.isEmpty() && filteredSessions.isEmpty()))) {
                            item {
                                Text(
                                    text = stringResource(R.string.composer_sheet_empty_search),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = colors.textMuted,
                                    modifier = Modifier.padding(16.dp),
                                )
                            }
                        } else {
                            items(filteredPlugins, key = { it.id }) { plugin ->
                                val (icon, tileColor) = builtinPluginVisual(plugin.iconKey, colors)
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .defaultMinSize(minHeight = 48.dp)
                                        .clip(AdeRadii.InnerControl)
                                        .clickable {
                                            onActivatePlugin(plugin)
                                            onDismiss()
                                        }
                                        .padding(horizontal = 8.dp, vertical = 7.dp),
                                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    AppleIconTile(
                                        icon = icon,
                                        tileColor = tileColor,
                                        size = 30.dp,
                                        iconSize = 16.dp,
                                    )
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = plugin.name,
                                            style = MaterialTheme.typography.titleSmall,
                                            fontWeight = FontWeight.SemiBold,
                                            color = colors.textPrimary,
                                            maxLines = 1,
                                            softWrap = false,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        Text(
                                            text = plugin.description,
                                            style = MaterialTheme.typography.bodySmall,
                                            color = colors.textSecondary,
                                            maxLines = 1,
                                            softWrap = false,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                    if (plugin.supportsViewer) {
                                        TactileIconButton(
                                            icon = if (plugin.opensPreviewTab) Icons.Rounded.Web else Icons.Rounded.Visibility,
                                            contentDescription = stringResource(R.string.plugins_open_viewer_action),
                                            tint = tileColor,
                                            glassCircle = true,
                                            iconSize = 16.dp,
                                            onClick = {
                                                onDismiss()
                                                onOpenPluginViewer(plugin)
                                            },
                                        )
                                    }
                                }
                            }
                            if (q.isNotEmpty() && filteredFiles.isNotEmpty()) {
                                item {
                                    PickerSectionEyebrow(stringResource(R.string.composer_picker_files_header))
                                }
                                items(filteredFiles.take(6), key = { "search-file-${it.relativePath}" }) { file ->
                                    FileContextRow(
                                        relativePath = file.relativePath,
                                        onInsert = {
                                            onInsertToken("@${file.relativePath} ")
                                            onDismiss()
                                        },
                                        onView = if (BuiltinPluginsCatalog.isViewableDocumentPath(file.relativePath)) {
                                            {
                                                onDismiss()
                                                onOpenDocumentViewer(file.relativePath)
                                            }
                                        } else {
                                            null
                                        },
                                    )
                                }
                            }
                            if (q.isNotEmpty() && filteredSessions.isNotEmpty()) {
                                item {
                                    PickerSectionEyebrow(stringResource(R.string.composer_picker_sessions_header))
                                }
                                items(filteredSessions.take(4), key = { "search-sess-${it.id}" }) { session ->
                                    SessionQuickRow(
                                        title = session.title,
                                        modelId = session.modelId,
                                        active = session.id == state.activeSessionId,
                                        onClick = {
                                            onSelectSession(session.id)
                                            onDismiss()
                                        },
                                    )
                                }
                            }
                        }
                    }

                    CapabilitiesSheetTab.CONTEXT -> {
                        val specials = listOf(
                            Triple("repo", R.string.chat_mention_repo, Icons.Rounded.Map),
                            Triple("git", R.string.chat_mention_git, Icons.Rounded.AccountTree),
                            Triple("errors", R.string.chat_mention_errors, Icons.Rounded.BugReport),
                        ).filter { (k, _, _) -> q.isEmpty() || k.contains(q) }

                        items(specials, key = { "ctx-${it.first}" }) { (key, descRes, icon) ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .defaultMinSize(minHeight = 46.dp)
                                    .clip(AdeRadii.InnerControl)
                                    .clickable {
                                        onInsertToken("@$key ")
                                        onDismiss()
                                    }
                                    .padding(horizontal = 8.dp, vertical = 7.dp),
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                AppleIconTile(
                                    icon = icon,
                                    tileColor = colors.tileTeal,
                                    size = 28.dp,
                                    iconSize = 15.dp,
                                )
                                Text(
                                    text = "@$key",
                                    style = AdeCodeTextStyles.InlineCode,
                                    color = colors.accent,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                                Text(
                                    text = stringResource(descRes),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = colors.textSecondary,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                            }
                        }

                        if (filteredFiles.isNotEmpty()) {
                            item {
                                PickerSectionEyebrow(stringResource(R.string.composer_picker_files_header))
                            }
                            items(filteredFiles, key = { "file-${it.relativePath}" }) { file ->
                                FileContextRow(
                                    relativePath = file.relativePath,
                                    onInsert = {
                                        onInsertToken("@${file.relativePath} ")
                                        onDismiss()
                                    },
                                    onView = if (BuiltinPluginsCatalog.isViewableDocumentPath(file.relativePath)) {
                                        {
                                            onDismiss()
                                            onOpenDocumentViewer(file.relativePath)
                                        }
                                    } else {
                                        null
                                    },
                                )
                            }
                        }

                        if (filteredSessions.isNotEmpty()) {
                            item {
                                PickerSectionEyebrow(stringResource(R.string.composer_picker_sessions_header))
                            }
                            items(filteredSessions, key = { "sess-${it.id}" }) { session ->
                                SessionQuickRow(
                                    title = session.title,
                                    modelId = session.modelId,
                                    active = session.id == state.activeSessionId,
                                    onClick = {
                                        onSelectSession(session.id)
                                        onDismiss()
                                    },
                                )
                            }
                        }
                    }

                    CapabilitiesSheetTab.CAPABILITIES -> {
                        item {
                            PickerSectionEyebrow(stringResource(R.string.composer_picker_commands_header))
                        }
                        items(filteredCommands, key = { "cmd-${it.name}" }) { cmd ->
                            CommandQuickRow(
                                cmd = cmd,
                                onClick = {
                                    onInsertToken("${cmd.name} ")
                                    onDismiss()
                                },
                            )
                        }
                        item {
                            PickerSectionEyebrow(stringResource(R.string.composer_picker_agents_header))
                        }
                        items(BUILTIN_AGENT_MENTIONS, key = { "ag-${it.id}" }) { agent ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .defaultMinSize(minHeight = 46.dp)
                                    .clip(AdeRadii.InnerControl)
                                    .clickable {
                                        onInsertToken("@${agent.id} ")
                                        onDismiss()
                                    }
                                    .padding(horizontal = 8.dp, vertical = 7.dp),
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                AppleIconTile(
                                    icon = agent.icon,
                                    tileColor = colors.tileBlue,
                                    size = 28.dp,
                                    iconSize = 15.dp,
                                )
                                Text(
                                    text = "@${agent.id}",
                                    style = AdeCodeTextStyles.InlineCode,
                                    color = colors.accentBlue,
                                    maxLines = 1,
                                    softWrap = false,
                                )
                                Text(
                                    text = stringResource(agent.descRes),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = colors.textSecondary,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                            }
                        }
                    }

                    CapabilitiesSheetTab.SKILLS -> {
                        if (filteredSkills.isEmpty()) {
                            item {
                                Text(
                                    text = stringResource(R.string.skills_empty),
                                    style = MaterialTheme.typography.bodySmall,
                                    color = colors.textMuted,
                                    modifier = Modifier.padding(16.dp),
                                )
                            }
                        } else {
                            items(filteredSkills, key = { "skill-${it.name}" }) { skill ->
                                SkillQuickRow(
                                    skill = skill,
                                    onClick = {
                                        onInsertToken("/skill ${skill.name} ")
                                        onDismiss()
                                    },
                                )
                            }
                        }
                    }
                }
            }

            GlassHairlineDivider()

            // Footer quick-jump hints mirroring ZCode popup footer (scrollable -> zero clip on 360dp)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                FooterShortcutHint(
                    badge = "@",
                    label = stringResource(R.string.composer_sheet_footer_context),
                    onClick = { activeTab = CapabilitiesSheetTab.CONTEXT },
                )
                FooterShortcutHint(
                    badge = "/",
                    label = stringResource(R.string.composer_sheet_footer_capabilities),
                    onClick = { activeTab = CapabilitiesSheetTab.CAPABILITIES },
                )
                FooterShortcutHint(
                    badge = "$",
                    label = stringResource(R.string.composer_sheet_footer_skills),
                    onClick = { activeTab = CapabilitiesSheetTab.SKILLS },
                )
                Row(
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Info,
                        contentDescription = null,
                        tint = colors.textMuted,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = stringResource(R.string.composer_sheet_search_placeholder),
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.textMuted,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

/**
 * Inline Liquid Glass Bottom Sheet for picking active Model AND Reasoning Effort in 1 tap.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ModelEffortPickerSheet(
    state: AdeUiState,
    onDismiss: () -> Unit,
    onSelectModel: (profileId: String, modelId: String) -> Unit,
    onSelectReasoningEffort: (String) -> Unit,
    onOpenProviders: () -> Unit,
) {
    val colors = AdeTheme.colors
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    BackHandler(enabled = true) { onDismiss() }

    val effortChoices = listOf(
        Triple(ReasoningEffortValues.DEFAULT, R.string.settings_reasoning_default, Icons.Rounded.AutoAwesome),
        Triple(ReasoningEffortValues.OFF, R.string.settings_reasoning_disabled, Icons.Rounded.Block),
        Triple(ReasoningEffortValues.LOW, R.string.settings_reasoning_low, Icons.Rounded.SignalCellularAlt1Bar),
        Triple(ReasoningEffortValues.MEDIUM, R.string.settings_reasoning_medium, Icons.Rounded.SignalCellularAlt2Bar),
        Triple(ReasoningEffortValues.HIGH, R.string.settings_reasoning_high, Icons.Rounded.SignalCellularAlt),
        Triple(ReasoningEffortValues.EXTRA_HIGH, R.string.settings_reasoning_extra_high, Icons.Rounded.Bolt),
    )

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        shape = AdeRadii.Sheet,
        containerColor = colors.canvasElevated,
        dragHandle = { BottomSheetDefaults.DragHandle(color = colors.hairlineBorder) },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .imePadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp)
                .padding(bottom = 20.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                AppleIconTile(
                    icon = Icons.Rounded.Memory,
                    tileColor = colors.tileEmerald,
                    size = 32.dp,
                    iconSize = 18.dp,
                )
                Text(
                    text = stringResource(R.string.composer_model_effort_sheet_title),
                    style = MaterialTheme.typography.titleMedium,
                    color = colors.textPrimary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            }

            // Section 1: Reasoning Effort
            HairlineCard(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    SectionHeader(
                        title = stringResource(R.string.settings_reasoning_effort),
                        icon = Icons.Rounded.Psychology,
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        for ((wire, labelRes, icon) in effortChoices) {
                            LiquidGlassChip(
                                label = stringResource(labelRes),
                                selected = state.selectedReasoningEffort == wire,
                                leadingIcon = icon,
                                compact = true,
                                onClick = { onSelectReasoningEffort(wire) },
                            )
                        }
                    }
                }
            }

            // Section 2: Active Model List across configured providers
            val enabledProfiles = remember(state.providerProfiles) {
                state.providerProfiles.filter { it.enabled }
            }
            if (enabledProfiles.isEmpty()) {
                HairlineCard(modifier = Modifier.fillMaxWidth()) {
                    Text(
                        text = stringResource(R.string.composer_model_effort_no_providers),
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                        modifier = Modifier.padding(14.dp),
                    )
                }
            } else {
                for (profile in enabledProfiles) {
                    val models = profile.models.filter { it.enabled }.ifEmpty { profile.models }
                    HairlineCard(modifier = Modifier.fillMaxWidth()) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(12.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                ProviderMonogramBadge(name = profile.displayName, size = 26.dp)
                                Text(
                                    text = profile.displayName,
                                    style = MaterialTheme.typography.titleSmall,
                                    color = colors.textPrimary,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                                CapabilityBadge(
                                    label = "${models.size}",
                                    style = AdeCodeTextStyles.TabularCounter,
                                )
                            }
                            GlassHairlineDivider()
                            for (model in models.take(12)) {
                                val isCurrent = state.activeModelLabel.equals(model.id, ignoreCase = true) &&
                                    (state.activeProviderProfile?.id == profile.id || state.activeSession?.providerProfileId == profile.id)
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .defaultMinSize(minHeight = 44.dp)
                                        .clip(AdeRadii.InnerControl)
                                        .background(if (isCurrent) colors.accentSubtle else colors.surface)
                                        .clickable {
                                            onSelectModel(profile.id, model.id)
                                            onDismiss()
                                        }
                                        .padding(horizontal = 10.dp, vertical = 8.dp),
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Text(
                                        text = model.displayName.ifBlank { model.id },
                                        style = AdeCodeTextStyles.InlineCode,
                                        color = if (isCurrent) colors.accent else colors.textPrimary,
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.weight(1f),
                                    )
                                    CapabilityBadge(
                                        label = model.contextBadgeLabel(),
                                        style = AdeCodeTextStyles.TabularMetric,
                                    )
                                    if (isCurrent) {
                                        Icon(
                                            imageVector = Icons.Rounded.CheckCircle,
                                            contentDescription = null,
                                            tint = colors.accent,
                                            modifier = Modifier.size(16.dp),
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Manage Providers CTA
            LiquidGlassButton(
                onClick = {
                    onDismiss()
                    onOpenProviders()
                },
                style = GlassButtonStyle.Glass,
                shape = AdeRadii.Chip,
                minHeight = 44.dp,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Tune,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(6.dp))
                Text(
                    text = stringResource(R.string.composer_model_effort_manage_providers),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
internal fun PickerSectionEyebrow(title: String) {
    Text(
        text = title,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = FontWeight.SemiBold,
        color = AdeTheme.colors.textMuted,
        maxLines = 1,
        softWrap = false,
        overflow = TextOverflow.Ellipsis,
        modifier = Modifier.padding(start = 10.dp, end = 10.dp, top = 6.dp, bottom = 2.dp),
    )
}

@Composable
internal fun CommandQuickRow(
    cmd: SlashCommandItem,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 44.dp)
            .clip(AdeRadii.InnerControl)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            imageVector = slashCommandQuickIcon(cmd.name),
            contentDescription = null,
            tint = colors.accent,
            modifier = Modifier.size(16.dp),
        )
        Text(
            text = cmd.name,
            style = AdeCodeTextStyles.InlineCode,
            fontWeight = FontWeight.SemiBold,
            color = colors.textPrimary,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            text = cmd.description,
            style = MaterialTheme.typography.bodySmall,
            color = colors.textSecondary,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
internal fun SkillQuickRow(
    skill: SkillCatalogItem,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    val (icon, tileColor) = builtinPluginVisual(skill.name, colors)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 46.dp)
            .clip(AdeRadii.InnerControl)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 7.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AppleIconTile(
            icon = icon,
            tileColor = tileColor,
            size = 28.dp,
            iconSize = 15.dp,
        )
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = "$${skill.name}",
                style = AdeCodeTextStyles.InlineCode,
                fontWeight = FontWeight.SemiBold,
                color = colors.textPrimary,
                maxLines = 1,
                softWrap = false,
                overflow = TextOverflow.Ellipsis,
            )
            if (skill.description.isNotBlank()) {
                Text(
                    text = skill.description,
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.textSecondary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun FileContextRow(
    relativePath: String,
    onInsert: () -> Unit,
    onView: (() -> Unit)?,
) {
    val colors = AdeTheme.colors
    val ext = BuiltinPluginsCatalog.extensionOf(relativePath)
    val (icon, tileColor) = if (BuiltinPluginsCatalog.isViewableDocumentPath(relativePath)) {
        documentExtensionVisual(ext, colors)
    } else {
        Icons.Rounded.Description to colors.tileSlate
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 44.dp)
            .clip(AdeRadii.InnerControl)
            .clickable(onClick = onInsert)
            .padding(horizontal = 8.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AppleIconTile(icon = icon, tileColor = tileColor, size = 26.dp, iconSize = 14.dp)
        Text(
            text = "@$relativePath",
            style = AdeCodeTextStyles.InlineCode,
            color = colors.textPrimary,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (onView != null) {
            TactileIconButton(
                icon = Icons.Rounded.Visibility,
                contentDescription = stringResource(R.string.viewer_open_action),
                tint = colors.accentBlue,
                glassCircle = true,
                iconSize = 15.dp,
                onClick = onView,
            )
        }
    }
}

@Composable
private fun SessionQuickRow(
    title: String,
    modelId: String,
    active: Boolean,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 44.dp)
            .clip(AdeRadii.InnerControl)
            .background(if (active) colors.accentSubtle else colors.canvasElevated)
            .clickable(onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 7.dp),
        horizontalArrangement = Arrangement.spacedBy(9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AppleIconTile(
            icon = Icons.Rounded.Forum,
            tileColor = if (active) colors.tileEmerald else colors.tileSlate,
            size = 26.dp,
            iconSize = 14.dp,
        )
        Text(
            text = title,
            style = MaterialTheme.typography.titleSmall,
            color = colors.textPrimary,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (modelId.isNotBlank()) {
            CapabilityBadge(
                label = compactModelDisplayName(modelId),
                style = AdeCodeTextStyles.TabularMetric,
            )
        }
    }
}

@Composable
private fun FooterShortcutHint(
    badge: String,
    label: String,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    Row(
        modifier = Modifier
            .clip(AdeRadii.Chip)
            .clickable(onClick = onClick)
            .padding(horizontal = 4.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .clip(AdeRadii.InnerControl)
                .background(colors.elevated)
                .padding(horizontal = 6.dp, vertical = 2.dp),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = badge,
                style = AdeCodeTextStyles.TabularMetric,
                fontWeight = FontWeight.SemiBold,
                color = colors.textPrimary,
            )
        }
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall,
            color = colors.textSecondary,
            maxLines = 1,
            softWrap = false,
        )
    }
}

internal fun compactModelDisplayName(rawModelId: String): String {
    val trimmed = rawModelId.trim().substringAfterLast('/')
    if (trimmed.isEmpty()) return ""
    return trimmed
        .removePrefix("claude-")
        .replaceFirstChar { if (it.isLowerCase()) it.titlecase() else it.toString() }
}

internal fun slashCommandQuickIcon(commandName: String): ImageVector {
    val lower = commandName.lowercase()
    return when {
        "workflow" in lower -> Icons.Rounded.AccountTree
        "compact" in lower -> Icons.Rounded.Tune
        "plan" in lower -> Icons.Rounded.Architecture
        "explore" in lower -> Icons.Rounded.Explore
        "goal" in lower -> Icons.Rounded.AutoAwesome
        "skill" in lower -> Icons.Rounded.Extension
        "mcp" in lower -> Icons.Rounded.Psychology
        "plugin" in lower || "hook" in lower -> Icons.Rounded.ElectricalServices
        "side" in lower || "btw" in lower -> Icons.Rounded.Forum
        "model" in lower || "effort" in lower -> Icons.Rounded.Memory
        else -> Icons.Rounded.Bolt
    }
}
