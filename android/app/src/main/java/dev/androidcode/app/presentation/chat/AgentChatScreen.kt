package dev.androidcode.app.presentation.chat

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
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
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.AltRoute
import androidx.compose.material.icons.automirrored.rounded.ArrowForward
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.automirrored.rounded.PlaylistPlay
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.AccountTree
import androidx.compose.material.icons.rounded.AlternateEmail
import androidx.compose.material.icons.rounded.Architecture
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.BugReport
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Compress
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.DataUsage
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Difference
import androidx.compose.material.icons.rounded.EditNote
import androidx.compose.material.icons.rounded.ElectricalServices
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Explore
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Flag
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.Forum
import androidx.compose.material.icons.rounded.Groups
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Map
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Restore
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.SwapVert
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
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
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassChip
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.ApprovalChoice
import dev.androidcode.app.domain.model.BusySendAction
import dev.androidcode.app.domain.model.ChatMessageItem
import dev.androidcode.app.domain.model.CheckpointCardData
import dev.androidcode.app.domain.model.GoalProgressData
import dev.androidcode.app.domain.model.ToolExecutionCard
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.app.presentation.WorkspaceHubTab

@Composable
fun AgentChatScreen(
    state: AdeUiState,
    onSubmitPrompt: (String, BusySendAction) -> Unit,
    onCancelTurn: () -> Unit,
    onSelectMode: (AgentMode) -> Unit,
    onRespondApproval: (String, ApprovalChoice) -> Unit,
    onLoadCheckpointDiff: (String) -> Unit,
    onRollbackCheckpoint: (String) -> Unit,
    onOpenSideChat: (Boolean) -> Unit,
    onSubmitSideChat: (String) -> Unit,
    onClearSideChat: () -> Unit,
    onCompactSession: () -> Unit = {},
    onPickImageAttachment: () -> Unit = {},
    onRemoveAttachment: (String) -> Unit = {},
    onOpenWorkspaceHub: (WorkspaceHubTab) -> Unit = {},
    onOpenProviders: () -> Unit = {},
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    var draft by rememberSaveable { mutableStateOf("") }
    var undoConfirmCheckpointId by rememberSaveable { mutableStateOf<String?>(null) }
    val listState = rememberLazyListState()

    LaunchedEffect(state.messages.size) {
        if (state.messages.isNotEmpty()) {
            listState.animateScrollToItem(state.messages.lastIndex)
        }
    }

    val slashQuery by remember {
        derivedStateOf {
            val trimmed = draft.trimStart()
            if (trimmed.startsWith("/") && !trimmed.contains(' ')) trimmed else null
        }
    }
    val matchingSlashCommands = remember(slashQuery, state.slashCommands) {
        if (slashQuery == null) emptyList()
        else state.slashCommands.filter { it.name.startsWith(slashQuery!!, ignoreCase = true) }
    }

    val atQuery by remember {
        derivedStateOf {
            val lastAt = draft.lastIndexOf('@')
            if (lastAt >= 0 && (lastAt == 0 || draft[lastAt - 1].isWhitespace())) {
                val tail = draft.substring(lastAt + 1)
                if (!tail.contains(' ')) tail else null
            } else {
                null
            }
        }
    }
    val matchingFiles = remember(atQuery, state.fileTree) {
        if (atQuery == null) emptyList()
        else state.fileTree
            .filter { !it.isDir && it.relativePath.contains(atQuery!!, ignoreCase = true) }
            .take(8)
    }

    Column(
        modifier = modifier
            .fillMaxSize()
            .imePadding(),
    ) {
        // Goal loop progress frosted banner
        state.goalProgress?.let { goal ->
            GoalProgressBanner(goal = goal)
        }

        // Compact Context Window & TokenEconomizer HUD (zero overlap on 360dp EN/VI)
        state.activeSession?.let { session ->
            val usedTokens = session.contextUsed.takeIf { it > 0L } ?: (session.inputTokens + session.outputTokens)
            val limitTokens = session.contextLimit.coerceAtLeast(16_384L)
            val usageRatio = (usedTokens.toFloat() / limitTokens.toFloat()).coerceIn(0f, 1f)
            val usagePct = (usageRatio * 100f).toInt().coerceIn(0, 100)
            val showMetricsStrip = session.inputTokens > 0L || session.outputTokens > 0L ||
                session.savedTokens > 0L || state.queuedPrompts.isNotEmpty()
            val meterColor = when {
                usageRatio >= 0.88f -> colors.coral
                usageRatio >= 0.70f -> colors.amber
                else -> colors.emerald
            }
            val animatedRatio by animateFloatAsState(
                targetValue = usageRatio,
                animationSpec = AdeMotion.defaultSpatial(),
                label = "context_meter_ratio",
            )
            LiquidGlassSurface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 4.dp),
                shape = AdeRadii.InnerControl,
                thickness = GlassThickness.Thin,
                refractedSheen = false,
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 10.dp, vertical = 7.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    // Row 1: Context icon + concise "Context" label + Usage % + 1-tap Compact (zero truncation on 360dp/411dp)
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(
                            modifier = Modifier.weight(1f),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.DataUsage,
                                contentDescription = null,
                                tint = meterColor,
                                modifier = Modifier.size(15.dp),
                            )
                            Text(
                                text = stringResource(R.string.chat_context_label),
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.SemiBold,
                                color = colors.textPrimary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Text(
                            text = stringResource(
                                R.string.chat_context_meter,
                                formatCompactTokens(usedTokens),
                                formatCompactTokens(limitTokens),
                                usagePct,
                            ),
                            style = AdeCodeTextStyles.TabularMetric,
                            color = meterColor,
                            maxLines = 1,
                            softWrap = false,
                        )
                        LiquidGlassChip(
                            label = stringResource(R.string.chat_compact_action),
                            selected = false,
                            leadingIcon = Icons.Rounded.Compress,
                            tone = GlassTone.Info,
                            compact = true,
                            onClick = onCompactSession,
                        )
                    }

                    // Context progress rail
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(4.dp)
                            .clip(AdeRadii.Chip)
                            .background(colors.elevated),
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth(animatedRatio)
                                .fillMaxHeight()
                                .clip(AdeRadii.Chip)
                                .background(meterColor),
                        )
                    }

                    // Row 2: Horizontally scrollable TokenEconomizer & Queue stats (zero clipping on 360dp)
                    if (showMetricsStrip) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState()),
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            CapabilityBadge(
                                label = stringResource(
                                    R.string.chat_tokens_counter,
                                    formatCompactTokens(session.inputTokens),
                                    formatCompactTokens(session.outputTokens),
                                    formatCompactTokens(session.savedTokens),
                                ),
                                containerColor = colors.surface,
                                contentColor = colors.textSecondary,
                                style = AdeCodeTextStyles.TabularMetric,
                                icon = Icons.Rounded.SwapVert,
                            )
                            if (session.savedTokens > 0L) {
                                CapabilityBadge(
                                    label = stringResource(
                                        R.string.chat_tool_saved_tokens,
                                        formatCompactTokens(session.savedTokens),
                                    ),
                                    containerColor = colors.emeraldContainer,
                                    contentColor = colors.okText,
                                    borderColor = colors.emerald.copy(alpha = 0.32f),
                                    style = AdeCodeTextStyles.TabularMetric,
                                    icon = Icons.Rounded.Bolt,
                                )
                            }
                            if (state.queuedPrompts.isNotEmpty()) {
                                CapabilityBadge(
                                    label = stringResource(R.string.chat_queued_badge, state.queuedPrompts.size),
                                    containerColor = colors.amberContainer,
                                    contentColor = colors.warnText,
                                    borderColor = colors.amber.copy(alpha = 0.4f),
                                    style = AdeCodeTextStyles.TabularMetric,
                                    icon = Icons.AutoMirrored.Rounded.PlaylistPlay,
                                )
                            }
                        }
                    }
                }
            }
        }

        // Empty State Command Center OR Editorial Transcript
        if (state.messages.isEmpty()) {
            ChatEmptyCommandCenter(
                state = state,
                onPickStarterPrompt = { starterPrompt -> draft = starterPrompt },
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            )
        } else {
            val activeSession = state.activeSession
            val lastAssistantIndex = remember(state.messages) {
                state.messages.indexOfLast { it is ChatMessageItem.AssistantMessage }
            }
            LazyColumn(
                state = listState,
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 14.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                itemsIndexed(state.messages, key = { _, it -> it.id }) { index, item ->
                    when (item) {
                        is ChatMessageItem.UserMessage -> UserMessageCard(
                            msg = item,
                            onRetry = { prompt -> onSubmitPrompt(prompt, BusySendAction.STEER) },
                        )
                        is ChatMessageItem.AssistantMessage -> {
                            val precedingPrompt = remember(state.messages, index) {
                                (index - 1 downTo 0).firstNotNullOfOrNull { idx ->
                                    (state.messages[idx] as? ChatMessageItem.UserMessage)?.text
                                }
                            }
                            val tokenBadgeText = if (
                                index == lastAssistantIndex &&
                                activeSession != null &&
                                (activeSession.inputTokens > 0L || activeSession.outputTokens > 0L)
                            ) {
                                stringResource(
                                    R.string.chat_tokens_counter,
                                    formatCompactTokens(activeSession.inputTokens),
                                    formatCompactTokens(activeSession.outputTokens),
                                    formatCompactTokens(activeSession.savedTokens),
                                )
                            } else {
                                null
                            }
                            AssistantMessageBlock(
                                message = item,
                                tokenBadgeText = tokenBadgeText,
                                onRetry = precedingPrompt?.let { prompt ->
                                    { onSubmitPrompt(prompt, BusySendAction.STEER) }
                                },
                                onLoadCheckpointDiff = onLoadCheckpointDiff,
                                onRequestUndoCheckpoint = { cid -> undoConfirmCheckpointId = cid },
                            )
                        }
                    }
                }
            }
        }

        // Floating frosted `/` slash autocomplete popover above composer
        AnimatedVisibility(
            visible = matchingSlashCommands.isNotEmpty(),
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
            LiquidGlassSurface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 4.dp),
                shape = AdeRadii.Card,
                thickness = GlassThickness.UltraThick,
                shadowElevation = 10.dp,
            ) {
                Column(modifier = Modifier.padding(6.dp)) {
                    for (cmd in matchingSlashCommands.take(6)) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .defaultMinSize(minHeight = 44.dp)
                                .clip(AdeRadii.InnerControl)
                                .clickable { draft = "${cmd.name} " }
                                .padding(horizontal = 10.dp, vertical = 9.dp),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = slashCommandIcon(cmd.name),
                                contentDescription = null,
                                tint = colors.accent,
                                modifier = Modifier.size(16.dp),
                            )
                            Text(
                                text = cmd.name,
                                style = AdeCodeTextStyles.InlineCode,
                                color = colors.accent,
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
                                textAlign = TextAlign.End,
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
            }
        }

        val specialMentions = remember(atQuery) {
            if (atQuery == null) emptyList()
            else listOf(
                Triple("git", R.string.chat_mention_git, Icons.Rounded.AccountTree),
                Triple("errors", R.string.chat_mention_errors, Icons.Rounded.BugReport),
                Triple("repo", R.string.chat_mention_repo, Icons.Rounded.Map),
            ).filter { (key, _, _) -> key.contains(atQuery!!, ignoreCase = true) }
        }

        // Floating frosted `@` mention autocomplete popover above composer
        AnimatedVisibility(
            visible = specialMentions.isNotEmpty() || matchingFiles.isNotEmpty(),
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
            LiquidGlassSurface(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 4.dp),
                shape = AdeRadii.Card,
                thickness = GlassThickness.UltraThick,
                shadowElevation = 10.dp,
            ) {
                Column(modifier = Modifier.padding(6.dp)) {
                    for ((key, descRes, mentionIcon) in specialMentions) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .defaultMinSize(minHeight = 44.dp)
                                .clip(AdeRadii.InnerControl)
                                .clickable {
                                    val lastAt = draft.lastIndexOf('@')
                                    if (lastAt >= 0) {
                                        draft = draft.substring(0, lastAt) + "@$key "
                                    }
                                }
                                .padding(horizontal = 10.dp, vertical = 9.dp),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = mentionIcon,
                                contentDescription = null,
                                tint = colors.accent,
                                modifier = Modifier.size(16.dp),
                            )
                            Text(
                                text = "@$key",
                                style = AdeCodeTextStyles.InlineCode,
                                color = colors.accent,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = stringResource(descRes),
                                style = MaterialTheme.typography.bodySmall,
                                color = colors.textSecondary,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                                textAlign = TextAlign.End,
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                    for (file in matchingFiles) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .defaultMinSize(minHeight = 44.dp)
                                .clip(AdeRadii.InnerControl)
                                .clickable {
                                    val lastAt = draft.lastIndexOf('@')
                                    if (lastAt >= 0) {
                                        draft = draft.substring(0, lastAt) + "@${file.relativePath} "
                                    }
                                }
                                .padding(horizontal = 10.dp, vertical = 9.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Description,
                                contentDescription = null,
                                tint = colors.textMuted,
                                modifier = Modifier.size(15.dp),
                            )
                            Text(
                                text = "@${file.relativePath}",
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
        }

        // Scrollable Quick Tools / Slash Strip above composer (zero clipping on 360dp EN/VI)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = 12.dp, vertical = 3.dp),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            LiquidGlassChip(
                label = stringResource(R.string.chat_quick_commands),
                selected = slashQuery != null,
                leadingIcon = Icons.Rounded.Bolt,
                compact = true,
                onClick = { draft = if (draft.isBlank()) "/" else "${draft.trimEnd()} /" },
            )
            LiquidGlassChip(
                label = stringResource(R.string.chat_quick_files),
                selected = atQuery != null,
                leadingIcon = Icons.Rounded.AlternateEmail,
                compact = true,
                onClick = { draft = if (draft.isBlank()) "@" else "${draft.trimEnd()} @" },
            )
            LiquidGlassChip(
                label = stringResource(R.string.chat_quick_skills),
                selected = false,
                leadingIcon = Icons.Rounded.Extension,
                compact = true,
                onClick = { onOpenWorkspaceHub(WorkspaceHubTab.SKILLS) },
            )
            LiquidGlassChip(
                label = stringResource(R.string.chat_quick_mcp),
                selected = false,
                leadingIcon = Icons.Rounded.Hub,
                compact = true,
                onClick = { onOpenWorkspaceHub(WorkspaceHubTab.MCP) },
            )
            LiquidGlassChip(
                label = stringResource(R.string.chat_quick_plugins),
                selected = false,
                leadingIcon = Icons.Rounded.ElectricalServices,
                compact = true,
                onClick = { onOpenWorkspaceHub(WorkspaceHubTab.PLUGINS) },
            )
            LiquidGlassChip(
                label = stringResource(R.string.chat_quick_subagents),
                selected = false,
                leadingIcon = Icons.Rounded.Groups,
                compact = true,
                onClick = { onOpenWorkspaceHub(WorkspaceHubTab.SUBAGENTS) },
            )
            LiquidGlassChip(
                label = stringResource(R.string.chat_compact_action),
                selected = false,
                leadingIcon = Icons.Rounded.Compress,
                tone = GlassTone.Info,
                compact = true,
                onClick = onCompactSession,
            )
            LiquidGlassChip(
                label = stringResource(R.string.chat_quick_checkpoints),
                selected = false,
                leadingIcon = Icons.Rounded.History,
                compact = true,
                onClick = { onOpenWorkspaceHub(WorkspaceHubTab.CHECKPOINTS) },
            )
        }

        // Floating Liquid Glass Composer Dock
        LiquidGlassSurface(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 12.dp, end = 12.dp, top = 2.dp, bottom = 6.dp),
            shape = AdeRadii.Composer,
            thickness = GlassThickness.Thick,
            shadowElevation = 10.dp,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                // 1. Scrollable icon-rich Code Mode Switcher + /side toggle
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    for (mode in AgentMode.entries) {
                        val label = when (mode) {
                            AgentMode.BUILD -> stringResource(R.string.mode_build)
                            AgentMode.PLAN -> stringResource(R.string.mode_plan)
                            AgentMode.EXPLORE -> stringResource(R.string.mode_explore)
                            AgentMode.GOAL -> stringResource(R.string.mode_goal)
                        }
                        LiquidGlassChip(
                            label = label,
                            selected = state.agentMode == mode,
                            leadingIcon = agentModeIcon(mode),
                            compact = true,
                            onClick = { onSelectMode(mode) },
                        )
                    }
                    LiquidGlassChip(
                        label = "/side",
                        selected = state.sideChatOpen,
                        leadingIcon = Icons.Rounded.Forum,
                        tone = if (state.sideChatOpen) GlassTone.Info else GlassTone.Neutral,
                        compact = true,
                        onClick = { onOpenSideChat(!state.sideChatOpen) },
                    )
                }

                // 2. Attached Vision image chips (if any)
                if (state.pendingAttachments.isNotEmpty()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        for (att in state.pendingAttachments) {
                            LiquidGlassSurface(
                                shape = AdeRadii.Chip,
                                thickness = GlassThickness.Thin,
                                tone = GlassTone.Info,
                                refractedSheen = false,
                            ) {
                                Row(
                                    modifier = Modifier.padding(
                                        start = 9.dp,
                                        end = 4.dp,
                                        top = 4.dp,
                                        bottom = 4.dp,
                                    ),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.Image,
                                        contentDescription = null,
                                        tint = colors.accentBlue,
                                        modifier = Modifier.size(14.dp),
                                    )
                                    Text(
                                        text = "${att.label} (${(att.jpegBytes.size / 1024).coerceAtLeast(1)} KB)",
                                        style = AdeCodeTextStyles.TabularMetric,
                                        color = colors.textPrimary,
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                        modifier = Modifier.widthIn(max = 180.dp),
                                    )
                                    Box(
                                        modifier = Modifier
                                            .size(28.dp)
                                            .clip(CircleShape)
                                            .clickable { onRemoveAttachment(att.id) },
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.Close,
                                            contentDescription = stringResource(R.string.chat_remove_attachment),
                                            tint = colors.textSecondary,
                                            modifier = Modifier.size(14.dp),
                                        )
                                    }
                                }
                            }
                        }
                    }
                }

                // 3. Borderless BasicTextField
                BasicTextField(
                    value = draft,
                    onValueChange = { draft = it },
                    minLines = 1,
                    maxLines = 4,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = colors.textPrimary),
                    cursorBrush = SolidColor(colors.accent),
                    modifier = Modifier
                        .fillMaxWidth()
                        .defaultMinSize(minHeight = 40.dp),
                    decorationBox = { innerTextField ->
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 6.dp, vertical = 4.dp),
                            contentAlignment = Alignment.CenterStart,
                        ) {
                            if (draft.isEmpty()) {
                                Text(
                                    text = stringResource(R.string.chat_composer_placeholder),
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = colors.textMuted,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            innerTextField()
                        }
                    },
                )

                // Busy Steer / Queue controls while streaming (crisp icons, 44dp touch targets, zero clipping)
                if (state.sessionStatus.isBusy) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        LiquidGlassButton(
                            onClick = {
                                if (draft.isNotBlank()) {
                                    onSubmitPrompt(draft, BusySendAction.STEER)
                                    draft = ""
                                }
                            },
                            style = GlassButtonStyle.Tinted,
                            enabled = draft.isNotBlank(),
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.AltRoute,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(
                                text = stringResource(R.string.chat_steer),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        LiquidGlassButton(
                            onClick = {
                                if (draft.isNotBlank()) {
                                    onSubmitPrompt(draft, BusySendAction.QUEUE)
                                    draft = ""
                                }
                            },
                            style = GlassButtonStyle.Glass,
                            enabled = draft.isNotBlank(),
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.PlaylistAdd,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(
                                text = stringResource(R.string.chat_queue),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }

                // 4. Bottom integrated action bar
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .horizontalScroll(rememberScrollState()),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        TactileIconButton(
                            icon = Icons.Rounded.Image,
                            contentDescription = stringResource(R.string.chat_attach_image),
                            tint = if (state.pendingAttachments.isNotEmpty()) colors.accent else colors.textSecondary,
                            glassCircle = state.pendingAttachments.isNotEmpty(),
                            iconSize = 19.dp,
                            onClick = onPickImageAttachment,
                        )
                        TactileIconButton(
                            icon = Icons.Rounded.Bolt,
                            contentDescription = stringResource(R.string.chat_quick_commands),
                            tint = if (slashQuery != null) colors.accent else colors.textSecondary,
                            glassCircle = true,
                            iconSize = 19.dp,
                            onClick = {
                                draft = if (draft.isBlank()) "/" else "${draft.trimEnd()} /"
                            },
                        )
                        TactileIconButton(
                            icon = Icons.Rounded.AlternateEmail,
                            contentDescription = stringResource(R.string.chat_mention_action),
                            tint = if (atQuery != null) colors.accent else colors.textSecondary,
                            glassCircle = true,
                            iconSize = 19.dp,
                            onClick = {
                                draft = if (draft.isBlank()) "@" else "${draft.trimEnd()} @"
                            },
                        )
                    }

                    if (state.sessionStatus.isBusy) {
                        LiquidGlassButton(
                            onClick = onCancelTurn,
                            style = GlassButtonStyle.Danger,
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Stop,
                                contentDescription = stringResource(R.string.chat_stop),
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(modifier = Modifier.width(5.dp))
                            Text(
                                text = stringResource(R.string.chat_stop),
                                style = MaterialTheme.typography.labelLarge,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    } else {
                        val sendDesc = stringResource(R.string.chat_send)
                        val canSend = draft.isNotBlank() || state.pendingAttachments.isNotEmpty()
                        LiquidGlassButton(
                            onClick = {
                                onSubmitPrompt(draft, BusySendAction.STEER)
                                draft = ""
                            },
                            style = GlassButtonStyle.Primary,
                            shape = CircleShape,
                            enabled = canSend,
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(0.dp),
                            modifier = Modifier
                                .size(44.dp)
                                .semantics { contentDescription = sendDesc },
                        ) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.Send,
                                contentDescription = null,
                                modifier = Modifier.size(18.dp),
                            )
                        }
                    }
                }
            }
        }
    }

    // Approval Bottom Sheet
    state.pendingApproval?.let { pending ->
        ApprovalSheet(
            approval = pending,
            onDecision = { choice -> onRespondApproval(pending.requestId, choice) },
        )
    }

    // Ephemeral /side Chat Sheet
    if (state.sideChatOpen) {
        SideChatSheet(
            messages = state.sideChatMessages,
            onSend = onSubmitSideChat,
            onClear = onClearSideChat,
            onDismiss = { onOpenSideChat(false) },
        )
    }

    // Undo Checkpoint Confirmation Dialog
    undoConfirmCheckpointId?.let { checkpointId ->
        AlertDialog(
            onDismissRequest = { undoConfirmCheckpointId = null },
            shape = AdeRadii.Dialog,
            containerColor = colors.canvasElevated,
            title = {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.Restore,
                        tileColor = colors.tileAmber,
                        size = 30.dp,
                        iconSize = 17.dp,
                    )
                    Text(
                        text = stringResource(R.string.checkpoint_undo_confirm_title),
                        style = MaterialTheme.typography.titleLarge,
                        color = colors.textPrimary,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f),
                    )
                }
            },
            text = {
                Text(
                    text = stringResource(R.string.checkpoint_undo_confirm_body),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                )
            },
            confirmButton = {
                LiquidGlassButton(
                    onClick = {
                        onRollbackCheckpoint(checkpointId)
                        undoConfirmCheckpointId = null
                    },
                    style = GlassButtonStyle.Primary,
                    minHeight = 44.dp,
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Restore,
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(modifier = Modifier.width(5.dp))
                    Text(
                        text = stringResource(R.string.checkpoint_undo_confirm_action),
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            },
            dismissButton = {
                LiquidGlassButton(
                    onClick = { undoConfirmCheckpointId = null },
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
}

@Composable
private fun ChatEmptyCommandCenter(
    state: AdeUiState,
    onPickStarterPrompt: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    val workspaceName = state.activeWorkspace?.name ?: stringResource(R.string.app_name)
    val modelLabel = state.activeModelLabel.ifBlank { stringResource(R.string.topbar_model_unselected) }
    val statusColor = when {
        state.health.degradedModeActive -> colors.amber
        state.health.coreConnected -> colors.emerald
        else -> colors.textMuted
    }

    val explorePrompt = stringResource(R.string.chat_starter_explore_prompt)
    val buildPrompt = stringResource(R.string.chat_starter_build_prompt)
    val fixPrompt = stringResource(R.string.chat_starter_fix_prompt)

    Box(
        modifier = modifier,
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier
                .widthIn(max = 540.dp)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            // Luminous concentric glass brand emblem
            LiquidGlassSurface(
                modifier = Modifier.size(64.dp),
                shape = CircleShape,
                thickness = GlassThickness.Regular,
                tone = GlassTone.Accent,
                shadowElevation = 10.dp,
                contentAlignment = Alignment.Center,
            ) {
                AppleIconTile(
                    icon = Icons.Rounded.AutoAwesome,
                    tileColor = colors.tileEmerald,
                    size = 38.dp,
                    iconSize = 22.dp,
                )
            }

            // Editorial Title & Subtitle
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = stringResource(R.string.chat_empty_title),
                    style = MaterialTheme.typography.headlineMedium,
                    color = colors.textPrimary,
                    textAlign = TextAlign.Center,
                )
                Text(
                    text = stringResource(R.string.chat_empty_subtitle),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                    textAlign = TextAlign.Center,
                )
            }

            // Live workspace / model status pill strip (scrollable so never clips on 360dp)
            LiquidGlassSurface(
                shape = AdeRadii.Chip,
                thickness = GlassThickness.UltraThin,
                refractedSheen = false,
            ) {
                Row(
                    modifier = Modifier
                        .horizontalScroll(rememberScrollState())
                        .padding(horizontal = 12.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    StatusDot(color = statusColor, size = 6.5.dp, glow = true)
                    Icon(
                        imageVector = Icons.Rounded.Folder,
                        contentDescription = null,
                        tint = colors.textMuted,
                        modifier = Modifier.size(13.dp),
                    )
                    Text(
                        text = workspaceName,
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.textPrimary,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.widthIn(max = 132.dp),
                    )
                    Text(
                        text = "·",
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.textMuted,
                    )
                    Icon(
                        imageVector = Icons.Rounded.Memory,
                        contentDescription = null,
                        tint = colors.accent,
                        modifier = Modifier.size(13.dp),
                    )
                    Text(
                        text = modelLabel,
                        style = AdeCodeTextStyles.TabularMetric,
                        color = colors.textSecondary,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.widthIn(max = 132.dp),
                    )
                }
            }

            // 3 Tactile Quick-Starter Glass Cards
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                QuickStarterGlassCard(
                    title = stringResource(R.string.chat_starter_explore_title),
                    promptPreview = explorePrompt,
                    icon = Icons.Rounded.Explore,
                    tileColor = colors.tileTeal,
                    onClick = { onPickStarterPrompt(explorePrompt) },
                )
                QuickStarterGlassCard(
                    title = stringResource(R.string.chat_starter_build_title),
                    promptPreview = buildPrompt,
                    icon = Icons.Rounded.Build,
                    tileColor = colors.tileEmerald,
                    onClick = { onPickStarterPrompt(buildPrompt) },
                )
                QuickStarterGlassCard(
                    title = stringResource(R.string.chat_starter_fix_title),
                    promptPreview = fixPrompt,
                    icon = Icons.Rounded.BugReport,
                    tileColor = colors.tileAmber,
                    onClick = { onPickStarterPrompt(fixPrompt) },
                )
            }
        }
    }
}

@Composable
private fun QuickStarterGlassCard(
    title: String,
    promptPreview: String,
    icon: ImageVector,
    tileColor: Color,
    onClick: () -> Unit,
) {
    val colors = AdeTheme.colors
    LiquidGlassSurface(
        modifier = Modifier.fillMaxWidth(),
        shape = AdeRadii.Card,
        thickness = GlassThickness.Thin,
        shadowElevation = 2.dp,
        onClick = onClick,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            AppleIconTile(
                icon = icon,
                tileColor = tileColor,
                size = 32.dp,
                iconSize = 17.dp,
            )
            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = promptPreview,
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.textMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.ArrowForward,
                contentDescription = null,
                tint = colors.textMuted,
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

@Composable
private fun GoalProgressBanner(goal: GoalProgressData) {
    val colors = AdeTheme.colors
    val progress = if (goal.maxIterations > 0) {
        (goal.iteration.toFloat() / goal.maxIterations.toFloat()).coerceIn(0f, 1f)
    } else {
        0f
    }
    val animatedProgress by animateFloatAsState(
        targetValue = progress,
        animationSpec = AdeMotion.defaultSpatial(),
        label = "goal_progress",
    )

    LiquidGlassSurface(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp, vertical = 4.dp),
        shape = AdeRadii.Card,
        thickness = GlassThickness.Regular,
        tone = GlassTone.Info,
        shadowElevation = 4.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 9.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Flag,
                    contentDescription = null,
                    tint = colors.accentBlue,
                    modifier = Modifier.size(15.dp),
                )
                Text(
                    text = stringResource(R.string.goal_banner_title, goal.iteration, goal.maxIterations),
                    style = AdeCodeTextStyles.TabularCounter,
                    color = colors.accentBlue,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                CapabilityBadge(
                    label = goal.status,
                    containerColor = colors.surface,
                    contentColor = colors.textPrimary,
                )
            }
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(4.dp)
                    .clip(AdeRadii.Chip)
                    .background(colors.elevated),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth(animatedProgress)
                        .fillMaxHeight()
                        .clip(AdeRadii.Chip)
                        .background(colors.accentBlue),
                )
            }
            if (goal.verificationSummary.isNotBlank()) {
                Text(
                    text = goal.verificationSummary,
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.textSecondary,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun UserMessageCard(
    msg: ChatMessageItem.UserMessage,
    onRetry: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.End,
    ) {
        HairlineCard(
            containerColor = if (colors.isDark) colors.elevated else colors.surface,
            borderColor = colors.accent.copy(alpha = if (colors.isDark) 0.30f else 0.24f),
            shape = AdeRadii.Card,
            modifier = Modifier
                .widthIn(max = 520.dp)
                .fillMaxWidth(0.88f),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(colors.accentSubtle.copy(alpha = if (colors.isDark) 0.45f else 0.35f))
                    .padding(start = 13.dp, end = 6.dp, top = 8.dp, bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CapabilityBadge(
                        label = when (msg.agentMode) {
                            AgentMode.BUILD -> stringResource(R.string.mode_build)
                            AgentMode.PLAN -> stringResource(R.string.mode_plan)
                            AgentMode.EXPLORE -> stringResource(R.string.mode_explore)
                            AgentMode.GOAL -> stringResource(R.string.mode_goal)
                        },
                        containerColor = colors.accentSubtle,
                        contentColor = colors.accent,
                        borderColor = colors.accent.copy(alpha = 0.32f),
                        icon = agentModeIcon(msg.agentMode),
                    )
                    TactileIconButton(
                        icon = Icons.Rounded.Replay,
                        contentDescription = stringResource(R.string.chat_retry_prompt),
                        tint = colors.textSecondary,
                        iconSize = 16.dp,
                        onClick = { onRetry(msg.text) },
                    )
                }
                Text(
                    text = msg.text,
                    style = MaterialTheme.typography.bodyLarge,
                    color = colors.textPrimary,
                    modifier = Modifier.padding(end = 8.dp),
                )
            }
        }
    }
}

@Composable
private fun AssistantMessageBlock(
    message: ChatMessageItem.AssistantMessage,
    tokenBadgeText: String?,
    onRetry: (() -> Unit)?,
    onLoadCheckpointDiff: (String) -> Unit,
    onRequestUndoCheckpoint: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    val clipboard = LocalClipboardManager.current

    // Editorial prose directly on the canvas (zero heavy outer grey box)
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 2.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (message.reasoning.isNotBlank()) {
            ReasoningCollapsibleBlock(
                reasoning = message.reasoning,
                isStreaming = message.isStreaming && message.text.isBlank(),
            )
        }

        if (message.toolCalls.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for (tool in message.toolCalls) {
                    TurnToolBlock(tool = tool)
                }
            }
        }

        if (message.text.isNotBlank()) {
            StreamingMarkdownBody(markdown = message.text)
            if (!message.isStreaming) {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    GlassHairlineDivider()
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(2.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            TactileIconButton(
                                icon = Icons.Rounded.ContentCopy,
                                contentDescription = stringResource(R.string.chat_copy_message),
                                tint = colors.textMuted,
                                iconSize = 16.dp,
                                onClick = { clipboard.setText(AnnotatedString(message.text)) },
                            )
                            if (onRetry != null) {
                                TactileIconButton(
                                    icon = Icons.Rounded.Replay,
                                    contentDescription = stringResource(R.string.chat_retry_prompt),
                                    tint = colors.textMuted,
                                    iconSize = 16.dp,
                                    onClick = onRetry,
                                )
                            }
                        }
                        Spacer(modifier = Modifier.weight(1f))
                        if (!tokenBadgeText.isNullOrBlank()) {
                            CapabilityBadge(
                                label = tokenBadgeText,
                                containerColor = colors.elevated,
                                contentColor = colors.textMuted,
                                style = AdeCodeTextStyles.TabularMetric,
                                icon = Icons.Rounded.Bolt,
                                modifier = Modifier.weight(1f, fill = false),
                            )
                        }
                    }
                }
            }
        }

        if (message.subagents.isNotEmpty()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                for (sub in message.subagents) {
                    CapabilityBadge(
                        label = stringResource(R.string.chat_subagent_badge, sub.role, sub.status),
                        containerColor = colors.accentBlueContainer,
                        contentColor = colors.accentBlue,
                        borderColor = colors.accentBlue.copy(alpha = 0.35f),
                        icon = Icons.Rounded.Groups,
                    )
                }
            }
        }

        message.compaction?.let { comp ->
            CapabilityBadge(
                label = stringResource(
                    R.string.chat_compaction_badge,
                    formatCompactTokens(comp.tokensBefore),
                    formatCompactTokens(comp.tokensAfter),
                ),
                containerColor = colors.amberContainer,
                contentColor = colors.warnText,
                borderColor = colors.amber.copy(alpha = 0.38f),
                style = AdeCodeTextStyles.TabularMetric,
                icon = Icons.Rounded.Compress,
            )
        }

        message.checkpoint?.let { cp ->
            CheckpointDiffCard(
                checkpoint = cp,
                onRequestDiff = { onLoadCheckpointDiff(cp.checkpointId) },
                onRequestUndo = { onRequestUndoCheckpoint(cp.checkpointId) },
            )
        }

        if (message.errorMessage != null) {
            LiquidGlassSurface(
                modifier = Modifier.fillMaxWidth(),
                shape = AdeRadii.InnerControl,
                thickness = GlassThickness.Thin,
                tone = GlassTone.Danger,
                refractedSheen = false,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(12.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.ErrorOutline,
                        contentDescription = null,
                        tint = colors.coral,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(
                        text = message.errorMessage,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.dangerText,
                    )
                }
            }
        }
    }
}

@Composable
private fun ReasoningCollapsibleBlock(
    reasoning: String,
    isStreaming: Boolean,
) {
    val colors = AdeTheme.colors
    var expanded by rememberSaveable { mutableStateOf(false) }

    LiquidGlassSurface(
        modifier = Modifier.fillMaxWidth(),
        shape = AdeRadii.InnerControl,
        thickness = GlassThickness.UltraThin,
        tone = GlassTone.Info,
        refractedSheen = false,
    ) {
        Column(modifier = Modifier.fillMaxWidth()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .defaultMinSize(minHeight = 44.dp)
                    .clickable { expanded = !expanded }
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Psychology,
                        contentDescription = null,
                        tint = colors.accentBlue,
                        modifier = Modifier.size(17.dp),
                    )
                    Text(
                        text = if (isStreaming) {
                            stringResource(R.string.chat_reasoning_streaming)
                        } else {
                            stringResource(R.string.chat_reasoning_title)
                        },
                        style = MaterialTheme.typography.labelLarge,
                        color = colors.textSecondary,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Icon(
                    imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                    contentDescription = null,
                    tint = colors.textMuted,
                    modifier = Modifier.size(18.dp),
                )
            }
            AnimatedVisibility(
                visible = expanded,
                enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
                exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
            ) {
                Column(modifier = Modifier.fillMaxWidth()) {
                    GlassHairlineDivider()
                    Text(
                        text = reasoning,
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 10.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun TurnToolBlock(tool: ToolExecutionCard) {
    val colors = AdeTheme.colors
    val clipboard = LocalClipboardManager.current
    var expanded by rememberSaveable(tool.callId) { mutableStateOf(false) }
    val succeeded = tool.completed && (tool.exitCode ?: 0) == 0
    val statusDotColor = when {
        !tool.completed -> colors.amber
        succeeded -> colors.emerald
        else -> colors.coral
    }
    val (toolIcon, toolTileColor) = toolIconAndColor(tool.toolName, colors)

    HairlineCard(
        containerColor = colors.surface,
        borderColor = colors.hairlineBorder,
        shape = AdeRadii.InnerControl,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.fillMaxWidth()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .defaultMinSize(minHeight = 48.dp)
                    .clickable { expanded = !expanded }
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                AppleIconTile(
                    icon = toolIcon,
                    tileColor = toolTileColor,
                    size = 28.dp,
                    iconSize = 15.dp,
                )
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = tool.toolName,
                        style = AdeCodeTextStyles.InlineCode,
                        color = colors.textPrimary,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (tool.argumentsSummary.isNotBlank()) {
                        Text(
                            text = tool.argumentsSummary,
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.textMuted,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }

                Row(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    StatusDot(color = statusDotColor, size = 7.dp, glow = true)
                    if (!tool.completed) {
                        CapabilityBadge(
                            label = stringResource(R.string.chat_tool_running),
                            containerColor = colors.amberContainer,
                            contentColor = colors.warnText,
                            borderColor = colors.amber.copy(alpha = 0.35f),
                        )
                    } else {
                        CapabilityBadge(
                            label = stringResource(R.string.chat_tool_exit_code, tool.exitCode ?: 0),
                            containerColor = if (succeeded) colors.emeraldContainer else colors.coralContainer,
                            contentColor = if (succeeded) colors.okText else colors.dangerText,
                            borderColor = (if (succeeded) colors.emerald else colors.coral).copy(alpha = 0.32f),
                            style = AdeCodeTextStyles.TabularMetric,
                        )
                    }
                    Icon(
                        imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                        contentDescription = null,
                        tint = colors.textMuted,
                        modifier = Modifier.size(18.dp),
                    )
                }
            }

            // Secondary metadata strip for economizer savings (never crushes tool name on 360dp!)
            if (tool.tokensSavedByEconomizer > 0L) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState())
                        .padding(start = 46.dp, end = 10.dp, bottom = 7.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CapabilityBadge(
                        label = stringResource(
                            R.string.chat_tool_saved_tokens,
                            formatCompactTokens(tool.tokensSavedByEconomizer),
                        ),
                        containerColor = colors.emeraldContainer,
                        contentColor = colors.okText,
                        borderColor = colors.emerald.copy(alpha = 0.32f),
                        style = AdeCodeTextStyles.TabularMetric,
                        icon = Icons.Rounded.Bolt,
                    )
                }
            }
        }

        AnimatedVisibility(
            visible = expanded,
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(colors.codeBackground),
            ) {
                GlassHairlineDivider()
                val body = tool.outputText.ifBlank { tool.outputSummary }
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 12.dp, end = 6.dp, top = 6.dp, bottom = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    if (body.isNotBlank()) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = tool.toolName,
                                style = AdeCodeTextStyles.TabularMetric,
                                color = colors.textMuted,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            TactileIconButton(
                                icon = Icons.Rounded.ContentCopy,
                                contentDescription = stringResource(R.string.chat_copy_output),
                                tint = colors.textSecondary,
                                iconSize = 15.dp,
                                onClick = { clipboard.setText(AnnotatedString(body)) },
                            )
                        }
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(max = 220.dp)
                                .verticalScroll(rememberScrollState())
                                .horizontalScroll(rememberScrollState()),
                        ) {
                            Text(
                                text = body,
                                style = AdeCodeTextStyles.CodeBlock,
                                color = colors.textPrimary,
                            )
                        }
                    }
                    if (tool.truncated) {
                        Text(
                            text = stringResource(R.string.chat_tool_truncated),
                            style = MaterialTheme.typography.labelSmall,
                            color = colors.warnText,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun CheckpointDiffCard(
    checkpoint: CheckpointCardData,
    onRequestDiff: () -> Unit,
    onRequestUndo: () -> Unit,
) {
    val colors = AdeTheme.colors
    var diffExpanded by rememberSaveable(checkpoint.checkpointId) { mutableStateOf(false) }

    HairlineCard(
        containerColor = colors.surface,
        borderColor = colors.hairlineBorder,
        shape = AdeRadii.Card,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    modifier = Modifier.weight(1f),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.History,
                        tileColor = colors.tileBlue,
                        size = 28.dp,
                        iconSize = 16.dp,
                    )
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = stringResource(R.string.checkpoint_title),
                            style = MaterialTheme.typography.titleSmall,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = stringResource(R.string.checkpoint_files_changed, checkpoint.filesChanged),
                            style = MaterialTheme.typography.bodySmall,
                            color = colors.textMuted,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }

                Row(horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    CapabilityBadge(
                        label = "+${checkpoint.linesAdded}",
                        containerColor = colors.emeraldContainer,
                        contentColor = colors.okText,
                        borderColor = colors.emerald.copy(alpha = 0.32f),
                        style = AdeCodeTextStyles.TabularMetric,
                    )
                    CapabilityBadge(
                        label = "-${checkpoint.linesRemoved}",
                        containerColor = colors.coralContainer,
                        contentColor = colors.dangerText,
                        borderColor = colors.coral.copy(alpha = 0.32f),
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
                        diffExpanded = !diffExpanded
                        if (diffExpanded && checkpoint.unifiedDiff == null) {
                            onRequestDiff()
                        }
                    },
                    style = GlassButtonStyle.Glass,
                    shape = AdeRadii.InnerControl,
                    minHeight = 44.dp,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = if (diffExpanded) Icons.Rounded.VisibilityOff else Icons.Rounded.Difference,
                        contentDescription = null,
                        modifier = Modifier.size(15.dp),
                    )
                    Spacer(modifier = Modifier.width(5.dp))
                    Text(
                        text = if (diffExpanded) {
                            stringResource(R.string.checkpoint_hide_diff)
                        } else {
                            stringResource(R.string.checkpoint_view_diff)
                        },
                        style = MaterialTheme.typography.labelMedium,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                LiquidGlassButton(
                    onClick = onRequestUndo,
                    style = if (checkpoint.rolledBack) GlassButtonStyle.Glass else GlassButtonStyle.Tinted,
                    enabled = !checkpoint.rolledBack,
                    shape = AdeRadii.InnerControl,
                    minHeight = 44.dp,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(
                        imageVector = if (checkpoint.rolledBack) Icons.Rounded.CheckCircle else Icons.Rounded.Restore,
                        contentDescription = null,
                        modifier = Modifier.size(15.dp),
                    )
                    Spacer(modifier = Modifier.width(5.dp))
                    Text(
                        text = if (checkpoint.rolledBack) {
                            stringResource(R.string.checkpoint_undone)
                        } else {
                            stringResource(R.string.checkpoint_undo)
                        },
                        style = MaterialTheme.typography.labelMedium,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            AnimatedVisibility(
                visible = diffExpanded,
                enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
                exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
            ) {
                DoubleBezelCard(
                    innerColor = colors.codeBackground,
                    shadowElevation = 2.dp,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(10.dp),
                    ) {
                        val diffLines = (checkpoint.unifiedDiff ?: checkpoint.files.joinToString("\n") {
                            "${it.status} ${it.relativePath} (+${it.linesAdded}/-${it.linesRemoved})"
                        }).lines()
                        for (line in diffLines.take(160)) {
                            val lineBg = when {
                                line.startsWith("+") && !line.startsWith("+++") -> colors.diffAddedBg
                                line.startsWith("-") && !line.startsWith("---") -> colors.diffRemovedBg
                                else -> Color.Transparent
                            }
                            val lineColor = when {
                                line.startsWith("+") && !line.startsWith("+++") -> colors.okText
                                line.startsWith("-") && !line.startsWith("---") -> colors.dangerText
                                line.startsWith("@@") -> colors.accentBlue
                                else -> colors.textPrimary
                            }
                            Text(
                                text = line,
                                style = AdeCodeTextStyles.CodeBlock,
                                color = lineColor,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(lineBg)
                                    .padding(horizontal = 4.dp),
                            )
                        }
                    }
                }
            }
        }
    }
}

private fun agentModeIcon(mode: AgentMode): ImageVector = when (mode) {
    AgentMode.BUILD -> Icons.Rounded.Build
    AgentMode.PLAN -> Icons.Rounded.Architecture
    AgentMode.EXPLORE -> Icons.Rounded.Explore
    AgentMode.GOAL -> Icons.Rounded.Flag
}

private fun slashCommandIcon(commandName: String): ImageVector {
    val lower = commandName.lowercase()
    return when {
        "compact" in lower -> Icons.Rounded.Compress
        "plan" in lower -> Icons.Rounded.Architecture
        "explore" in lower -> Icons.Rounded.Explore
        "goal" in lower -> Icons.Rounded.Flag
        "skill" in lower -> Icons.Rounded.Extension
        "mcp" in lower -> Icons.Rounded.Hub
        "plugin" in lower || "hook" in lower -> Icons.Rounded.ElectricalServices
        "side" in lower || "btw" in lower -> Icons.Rounded.Forum
        "undo" in lower || "rewind" in lower -> Icons.Rounded.Restore
        "review" in lower -> Icons.Rounded.Difference
        "model" in lower || "effort" in lower -> Icons.Rounded.Memory
        else -> Icons.Rounded.Bolt
    }
}

private fun toolIconAndColor(
    toolName: String,
    colors: dev.androidcode.app.designsystem.AdeSemanticColors,
): Pair<ImageVector, Color> {
    val lower = toolName.lowercase()
    return when {
        "shell" in lower || "bash" in lower || "exec" in lower -> Icons.Rounded.Terminal to colors.tileSlate
        "read" in lower || "cat" in lower -> Icons.Rounded.Description to colors.tileBlue
        "write" in lower || "edit" in lower || "patch" in lower -> Icons.Rounded.EditNote to colors.tileEmerald
        "grep" in lower || "glob" in lower || "search" in lower || "repo" in lower -> Icons.Rounded.Search to colors.tileTeal
        lower.startsWith("mcp__") || "mcp" in lower -> Icons.Rounded.Hub to colors.tileIndigo
        "subagent" in lower || "explore" in lower || "agent" in lower -> Icons.Rounded.Groups to colors.tileBlue
        "skill" in lower -> Icons.Rounded.Extension to colors.tileIndigo
        "git" in lower -> Icons.Rounded.AccountTree to colors.tileAmber
        else -> Icons.Rounded.Build to colors.tileSlate
    }
}

private fun formatCompactTokens(count: Long): String = when {
    count >= 1_000_000L -> String.format("%.1fM", count / 1_000_000.0)
    count >= 1_000L -> String.format("%.1fK", count / 1_000.0)
    else -> count.toString()
}
