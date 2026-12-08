package dev.androidcode.app.presentation.chat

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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Compress
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeMotion
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.ApprovalChoice
import dev.androidcode.app.domain.model.BusySendAction
import dev.androidcode.app.domain.model.ChatMessageItem
import dev.androidcode.app.domain.model.CheckpointCardData
import dev.androidcode.app.domain.model.GoalProgressData
import dev.androidcode.app.domain.model.ToolExecutionCard
import dev.androidcode.app.presentation.AdeUiState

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
    modifier: Modifier = Modifier,
) {
    var draft by rememberSaveable { mutableStateOf("") }
    var undoConfirmCheckpointId by rememberSaveable { mutableStateOf<String?>(null) }
    val listState = rememberLazyListState()

    LaunchedEffect(state.messages.size) {
        if (state.messages.isNotEmpty()) {
            listState.animateScrollToItem(state.messages.lastIndex)
        }
    }

    val slashQuery = remember(draft) {
        val trimmed = draft.trimStart()
        if (trimmed.startsWith("/") && !trimmed.contains(' ')) trimmed else null
    }
    val matchingSlashCommands = remember(slashQuery, state.slashCommands) {
        if (slashQuery == null) emptyList()
        else state.slashCommands.filter { it.name.startsWith(slashQuery, ignoreCase = true) }
    }

    val atQuery = remember(draft) {
        val lastAt = draft.lastIndexOf('@')
        if (lastAt >= 0 && (lastAt == 0 || draft[lastAt - 1].isWhitespace())) {
            val tail = draft.substring(lastAt + 1)
            if (!tail.contains(' ')) tail else null
        } else {
            null
        }
    }
    val matchingFiles = remember(atQuery, state.fileTree) {
        if (atQuery == null) emptyList()
        else state.fileTree
            .filter { !it.isDir && it.relativePath.contains(atQuery, ignoreCase = true) }
            .take(8)
    }

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(AdeTheme.colors.canvas)
            .imePadding(),
    ) {
        state.goalProgress?.let { goal ->
            GoalProgressBanner(goal = goal)
        }

        state.activeSession?.let { session ->
            val usedTokens = session.contextUsed.takeIf { it > 0L } ?: (session.inputTokens + session.outputTokens)
            val limitTokens = session.contextLimit.coerceAtLeast(16_384L)
            val usageRatio = (usedTokens.toFloat() / limitTokens.toFloat()).coerceIn(0f, 1f)
            val usagePct = (usageRatio * 100f).toInt().coerceIn(0, 100)
            if (session.inputTokens > 0L || session.outputTokens > 0L || session.savedTokens > 0L || state.queuedPrompts.isNotEmpty()) {
                val meterColor = when {
                    usageRatio >= 0.88f -> AdeTheme.colors.coral
                    usageRatio >= 0.70f -> AdeTheme.colors.amber
                    else -> AdeTheme.colors.emerald
                }
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(AdeTheme.colors.surface)
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = stringResource(
                                R.string.chat_tokens_counter,
                                formatCompactTokens(session.inputTokens),
                                formatCompactTokens(session.outputTokens),
                                formatCompactTokens(session.savedTokens),
                            ),
                            style = AdeCodeTextStyles.TabularMetric,
                            color = AdeTheme.colors.textMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = stringResource(
                                    R.string.chat_context_meter,
                                    formatCompactTokens(usedTokens),
                                    formatCompactTokens(limitTokens),
                                    usagePct,
                                ),
                                style = AdeCodeTextStyles.TabularMetric,
                                color = meterColor,
                            )
                            if (state.queuedPrompts.isNotEmpty()) {
                                CapabilityBadge(
                                    label = stringResource(R.string.chat_queued_badge, state.queuedPrompts.size),
                                    containerColor = AdeTheme.colors.amberContainer,
                                    contentColor = AdeTheme.colors.amber,
                                    borderColor = AdeTheme.colors.amber.copy(alpha = 0.4f),
                                    style = AdeCodeTextStyles.TabularMetric,
                                )
                            }
                            Row(
                                modifier = Modifier
                                    .clip(AdeRadii.Chip)
                                    .background(AdeTheme.colors.elevated)
                                    .border(1.dp, AdeTheme.colors.hairlineBorder, AdeRadii.Chip)
                                    .clickable(onClick = onCompactSession)
                                    .padding(horizontal = 8.dp, vertical = 3.dp),
                                horizontalArrangement = Arrangement.spacedBy(4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Compress,
                                    contentDescription = stringResource(R.string.chat_compact_action),
                                    tint = AdeTheme.colors.accentBlue,
                                    modifier = Modifier.size(13.dp),
                                )
                                Text(
                                    text = stringResource(R.string.chat_compact_action),
                                    style = MaterialTheme.typography.labelSmall,
                                    color = AdeTheme.colors.accentBlue,
                                )
                            }
                        }
                    }
                    LinearProgressIndicator(
                        progress = { usageRatio },
                        color = meterColor,
                        trackColor = AdeTheme.colors.elevated,
                        modifier = Modifier.fillMaxWidth().heightIn(min = 3.dp, max = 3.dp),
                    )
                }
                HorizontalDivider(color = AdeTheme.colors.subtleBorder)
            }
        }

        if (state.messages.isEmpty()) {
            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .padding(24.dp),
                contentAlignment = Alignment.Center,
            ) {
                HairlineCard(
                    containerColor = AdeTheme.colors.surface,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(
                        modifier = Modifier.padding(20.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.chat_empty_title),
                            style = MaterialTheme.typography.headlineSmall,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            text = stringResource(R.string.chat_empty_subtitle),
                            style = MaterialTheme.typography.bodyMedium,
                            color = AdeTheme.colors.textMuted,
                        )
                    }
                }
            }
        } else {
            LazyColumn(
                state = listState,
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                items(state.messages, key = { it.id }) { item ->
                    when (item) {
                        is ChatMessageItem.UserMessage -> UserMessageCard(
                            msg = item,
                            onRetry = { prompt -> onSubmitPrompt(prompt, BusySendAction.STEER) },
                        )
                        is ChatMessageItem.AssistantMessage -> AssistantMessageCard(
                            message = item,
                            onLoadCheckpointDiff = onLoadCheckpointDiff,
                            onRequestUndoCheckpoint = { cid -> undoConfirmCheckpointId = cid },
                        )
                    }
                }
            }
        }

        // Autocomplete popups above composer
        AnimatedVisibility(
            visible = matchingSlashCommands.isNotEmpty(),
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
            HairlineCard(
                containerColor = AdeTheme.colors.elevated,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 4.dp),
            ) {
                Column(modifier = Modifier.padding(6.dp)) {
                    for (cmd in matchingSlashCommands.take(6)) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(AdeRadii.InnerControl)
                                .clickable {
                                    draft = "${cmd.name} "
                                }
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = cmd.name,
                                style = AdeCodeTextStyles.InlineCode,
                                color = AdeTheme.colors.accentBlue,
                            )
                            Text(
                                text = cmd.description,
                                style = MaterialTheme.typography.bodySmall,
                                color = AdeTheme.colors.textMuted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.padding(start = 12.dp),
                            )
                        }
                    }
                }
            }
        }

        val specialMentions = remember(atQuery) {
            if (atQuery == null) emptyList()
            else listOf(
                "git" to R.string.chat_mention_git,
                "errors" to R.string.chat_mention_errors,
                "repo" to R.string.chat_mention_repo,
            ).filter { (key, _) -> key.contains(atQuery, ignoreCase = true) }
        }

        AnimatedVisibility(
            visible = specialMentions.isNotEmpty() || matchingFiles.isNotEmpty(),
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
            HairlineCard(
                containerColor = AdeTheme.colors.elevated,
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 12.dp, vertical = 4.dp),
            ) {
                Column(modifier = Modifier.padding(6.dp)) {
                    for ((key, descRes) in specialMentions) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(AdeRadii.InnerControl)
                                .clickable {
                                    val lastAt = draft.lastIndexOf('@')
                                    if (lastAt >= 0) {
                                        draft = draft.substring(0, lastAt) + "@$key "
                                    }
                                }
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = "@$key",
                                style = AdeCodeTextStyles.InlineCode,
                                color = AdeTheme.colors.accentBlue,
                            )
                            Text(
                                text = stringResource(descRes),
                                style = MaterialTheme.typography.bodySmall,
                                color = AdeTheme.colors.textMuted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.padding(start = 10.dp),
                            )
                        }
                    }
                    for (file in matchingFiles) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(AdeRadii.InnerControl)
                                .clickable {
                                    val lastAt = draft.lastIndexOf('@')
                                    if (lastAt >= 0) {
                                        draft = draft.substring(0, lastAt) + "@${file.relativePath} "
                                    }
                                }
                                .padding(horizontal = 10.dp, vertical = 8.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = "@${file.relativePath}",
                                style = AdeCodeTextStyles.InlineCode,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
        }

        // Composer Dock
        Surface(
            color = AdeTheme.colors.surface,
            tonalElevation = 0.dp,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .border(width = 1.dp, color = AdeTheme.colors.subtleBorder)
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                // Mode selector row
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
                        FilterChip(
                            selected = state.agentMode == mode,
                            onClick = { onSelectMode(mode) },
                            label = { Text(label, style = MaterialTheme.typography.labelMedium) },
                        )
                    }
                }

                // Busy-Send controls while streaming
                if (state.sessionStatus.isBusy) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        OutlinedButton(
                            onClick = {
                                if (draft.isNotBlank()) {
                                    onSubmitPrompt(draft, BusySendAction.STEER)
                                    draft = ""
                                }
                            },
                            enabled = draft.isNotBlank(),
                            shape = AdeRadii.InnerControl,
                            modifier = Modifier.weight(1f),
                        ) {
                            Text(stringResource(R.string.chat_steer))
                        }
                        OutlinedButton(
                            onClick = {
                                if (draft.isNotBlank()) {
                                    onSubmitPrompt(draft, BusySendAction.QUEUE)
                                    draft = ""
                                }
                            },
                            enabled = draft.isNotBlank(),
                            shape = AdeRadii.InnerControl,
                            modifier = Modifier.weight(1f),
                        ) {
                            Text(stringResource(R.string.chat_queue))
                        }
                        Button(
                            onClick = onCancelTurn,
                            colors = ButtonDefaults.buttonColors(
                                containerColor = AdeTheme.colors.coral,
                                contentColor = MaterialTheme.colorScheme.onError,
                            ),
                            shape = AdeRadii.InnerControl,
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Stop,
                                contentDescription = stringResource(R.string.chat_stop),
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(modifier = Modifier.size(4.dp))
                            Text(stringResource(R.string.chat_stop))
                        }
                    }
                }

                // Pending Vision image attachments preview strip
                if (state.pendingAttachments.isNotEmpty()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        for (att in state.pendingAttachments) {
                            Row(
                                modifier = Modifier
                                    .clip(AdeRadii.Chip)
                                    .background(AdeTheme.colors.accentBlueContainer)
                                    .border(1.dp, AdeTheme.colors.accentBlue.copy(alpha = 0.4f), AdeRadii.Chip)
                                    .padding(start = 8.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Image,
                                    contentDescription = null,
                                    tint = AdeTheme.colors.accentBlue,
                                    modifier = Modifier.size(14.dp),
                                )
                                Text(
                                    text = "${att.label} (${(att.jpegBytes.size / 1024).coerceAtLeast(1)} KB)",
                                    style = AdeCodeTextStyles.TabularMetric,
                                    color = AdeTheme.colors.accentBlue,
                                    maxLines = 1,
                                )
                                Box(
                                    modifier = Modifier
                                        .size(22.dp)
                                        .clip(AdeRadii.Chip)
                                        .clickable { onRemoveAttachment(att.id) },
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.Close,
                                        contentDescription = stringResource(R.string.chat_remove_attachment),
                                        tint = AdeTheme.colors.accentBlue,
                                        modifier = Modifier.size(13.dp),
                                    )
                                }
                            }
                        }
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.Bottom,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    TactileIconButton(
                        icon = Icons.Rounded.Image,
                        contentDescription = stringResource(R.string.chat_attach_image),
                        tint = if (state.pendingAttachments.isNotEmpty()) AdeTheme.colors.accentBlue else AdeTheme.colors.textMuted,
                        onClick = onPickImageAttachment,
                    )
                    OutlinedTextField(
                        value = draft,
                        onValueChange = { draft = it },
                        placeholder = {
                            Text(
                                text = stringResource(R.string.chat_composer_placeholder),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        },
                        maxLines = 4,
                        shape = AdeRadii.Card,
                        modifier = Modifier.weight(1f),
                    )
                    TactileIconButton(
                        icon = Icons.AutoMirrored.Rounded.Send,
                        contentDescription = stringResource(R.string.chat_send),
                        tint = AdeTheme.colors.accentBlue,
                        enabled = draft.isNotBlank() || state.pendingAttachments.isNotEmpty(),
                        onClick = {
                            onSubmitPrompt(draft, BusySendAction.STEER)
                            draft = ""
                        },
                    )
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
            containerColor = AdeTheme.colors.surface,
            title = { Text(stringResource(R.string.checkpoint_undo_confirm_title)) },
            text = { Text(stringResource(R.string.checkpoint_undo_confirm_body)) },
            confirmButton = {
                Button(
                    onClick = {
                        onRollbackCheckpoint(checkpointId)
                        undoConfirmCheckpointId = null
                    },
                    shape = AdeRadii.InnerControl,
                ) {
                    Text(stringResource(R.string.checkpoint_undo_confirm_action))
                }
            },
            dismissButton = {
                TextButton(onClick = { undoConfirmCheckpointId = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }
}

@Composable
private fun GoalProgressBanner(goal: GoalProgressData) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(AdeTheme.colors.accentBlueContainer)
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = stringResource(R.string.goal_banner_title, goal.iteration, goal.maxIterations),
                style = AdeCodeTextStyles.TabularCounter,
                color = AdeTheme.colors.accentBlue,
            )
            Text(
                text = goal.status,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurface,
            )
        }
        val progress = if (goal.maxIterations > 0) {
            (goal.iteration.toFloat() / goal.maxIterations.toFloat()).coerceIn(0f, 1f)
        } else {
            0f
        }
        LinearProgressIndicator(
            progress = { progress },
            modifier = Modifier.fillMaxWidth(),
        )
        if (goal.verificationSummary.isNotBlank()) {
            Text(
                text = goal.verificationSummary,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun UserMessageCard(
    msg: ChatMessageItem.UserMessage,
    onRetry: (String) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.End,
    ) {
        HairlineCard(
            containerColor = AdeTheme.colors.accentBlueContainer,
            borderColor = AdeTheme.colors.accentBlue.copy(alpha = 0.35f),
            modifier = Modifier.fillMaxWidth(0.9f),
        ) {
            Column(
                modifier = Modifier.padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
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
                        containerColor = AdeTheme.colors.surface,
                        contentColor = AdeTheme.colors.accentBlue,
                    )
                    TactileIconButton(
                        icon = Icons.Rounded.Replay,
                        contentDescription = stringResource(R.string.chat_retry_prompt),
                        tint = AdeTheme.colors.accentBlue,
                        onClick = { onRetry(msg.text) },
                    )
                }
                Text(
                    text = msg.text,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
        }
    }
}

@Composable
private fun AssistantMessageCard(
    message: ChatMessageItem.AssistantMessage,
    onLoadCheckpointDiff: (String) -> Unit,
    onRequestUndoCheckpoint: (String) -> Unit,
) {
    val clipboard = LocalClipboardManager.current
    HairlineCard(
        containerColor = AdeTheme.colors.surface,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.padding(12.dp),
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
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.End,
                    ) {
                        TactileIconButton(
                            icon = Icons.Rounded.ContentCopy,
                            contentDescription = stringResource(R.string.chat_copy_message),
                            tint = AdeTheme.colors.textMuted,
                            onClick = { clipboard.setText(AnnotatedString(message.text)) },
                        )
                    }
                }
            }

            if (message.subagents.isNotEmpty()) {
                Row(
                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    for (sub in message.subagents) {
                        CapabilityBadge(
                            label = stringResource(R.string.chat_subagent_badge, sub.role, sub.status),
                            containerColor = AdeTheme.colors.elevated,
                            contentColor = AdeTheme.colors.accentBlue,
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
                    containerColor = AdeTheme.colors.amberContainer,
                    contentColor = AdeTheme.colors.amber,
                    style = AdeCodeTextStyles.TabularMetric,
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
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(AdeRadii.InnerControl)
                        .background(AdeTheme.colors.coralContainer)
                        .padding(10.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.ErrorOutline,
                        contentDescription = null,
                        tint = AdeTheme.colors.coral,
                    )
                    Text(
                        text = message.errorMessage,
                        style = MaterialTheme.typography.bodySmall,
                        color = AdeTheme.colors.coral,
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
    var expanded by rememberSaveable { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(AdeRadii.InnerControl)
            .background(AdeTheme.colors.elevated)
            .border(1.dp, AdeTheme.colors.subtleBorder, AdeRadii.InnerControl),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .defaultMinSize(minHeight = 48.dp)
                .clickable { expanded = !expanded }
                .padding(horizontal = 10.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    imageVector = Icons.Rounded.Psychology,
                    contentDescription = null,
                    tint = AdeTheme.colors.textMuted,
                    modifier = Modifier.size(18.dp),
                )
                Text(
                    text = if (isStreaming) {
                        stringResource(R.string.chat_reasoning_streaming)
                    } else {
                        stringResource(R.string.chat_reasoning_title)
                    },
                    style = MaterialTheme.typography.labelLarge,
                    color = AdeTheme.colors.textMuted,
                )
            }
            Icon(
                imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                contentDescription = null,
                tint = AdeTheme.colors.textMuted,
            )
        }
        AnimatedVisibility(
            visible = expanded,
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
            Text(
                text = reasoning,
                style = MaterialTheme.typography.bodySmall,
                color = AdeTheme.colors.textMuted,
                modifier = Modifier.padding(start = 12.dp, end = 12.dp, bottom = 10.dp),
            )
        }
    }
}

@Composable
private fun TurnToolBlock(tool: ToolExecutionCard) {
    var expanded by rememberSaveable(tool.callId) { mutableStateOf(false) }
    val succeeded = tool.completed && (tool.exitCode ?: 0) == 0

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(AdeRadii.InnerControl)
            .background(AdeTheme.colors.elevated)
            .border(1.dp, AdeTheme.colors.hairlineBorder, AdeRadii.InnerControl),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .defaultMinSize(minHeight = 48.dp)
                .clickable { expanded = !expanded }
                .padding(horizontal = 10.dp, vertical = 8.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                modifier = Modifier.weight(1f),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    imageVector = when {
                        !tool.completed -> Icons.Rounded.Terminal
                        succeeded -> Icons.Rounded.CheckCircle
                        else -> Icons.Rounded.ErrorOutline
                    },
                    contentDescription = null,
                    tint = when {
                        !tool.completed -> AdeTheme.colors.accentBlue
                        succeeded -> AdeTheme.colors.emerald
                        else -> AdeTheme.colors.coral
                    },
                    modifier = Modifier.size(18.dp),
                )
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = tool.toolName,
                        style = AdeCodeTextStyles.InlineCode,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (tool.argumentsSummary.isNotBlank()) {
                        Text(
                            text = tool.argumentsSummary,
                            style = MaterialTheme.typography.bodySmall,
                            color = AdeTheme.colors.textMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }

            Row(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (tool.tokensSavedByEconomizer > 0L) {
                    CapabilityBadge(
                        label = stringResource(
                            R.string.chat_tool_saved_tokens,
                            formatCompactTokens(tool.tokensSavedByEconomizer),
                        ),
                        containerColor = AdeTheme.colors.emeraldContainer,
                        contentColor = AdeTheme.colors.emerald,
                        style = AdeCodeTextStyles.TabularMetric,
                    )
                }
                if (!tool.completed) {
                    CapabilityBadge(
                        label = stringResource(R.string.chat_tool_running),
                        containerColor = AdeTheme.colors.accentBlueContainer,
                        contentColor = AdeTheme.colors.accentBlue,
                    )
                } else {
                    CapabilityBadge(
                        label = stringResource(R.string.chat_tool_exit_code, tool.exitCode ?: 0),
                        containerColor = if (succeeded) AdeTheme.colors.emeraldContainer else AdeTheme.colors.coralContainer,
                        contentColor = if (succeeded) AdeTheme.colors.emerald else AdeTheme.colors.coral,
                        style = AdeCodeTextStyles.TabularMetric,
                    )
                }
                Icon(
                    imageVector = if (expanded) Icons.Rounded.ExpandLess else Icons.Rounded.ExpandMore,
                    contentDescription = null,
                    tint = AdeTheme.colors.textMuted,
                )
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
                    .background(AdeTheme.colors.codeBackground)
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                val body = tool.outputText.ifBlank { tool.outputSummary }
                if (body.isNotBlank()) {
                    Text(
                        text = body,
                        style = AdeCodeTextStyles.CodeBlock,
                        color = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(max = 220.dp)
                            .horizontalScroll(rememberScrollState()),
                    )
                }
                if (tool.truncated) {
                    Text(
                        text = stringResource(R.string.chat_tool_truncated),
                        style = MaterialTheme.typography.labelSmall,
                        color = AdeTheme.colors.amber,
                    )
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
    var diffExpanded by rememberSaveable(checkpoint.checkpointId) { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(AdeRadii.InnerControl)
            .background(AdeTheme.colors.elevated)
            .border(1.dp, AdeTheme.colors.hairlineBorder, AdeRadii.InnerControl)
            .padding(10.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    imageVector = Icons.Rounded.History,
                    contentDescription = null,
                    tint = AdeTheme.colors.accentBlue,
                    modifier = Modifier.size(18.dp),
                )
                Column {
                    Text(
                        text = stringResource(R.string.checkpoint_title),
                        style = MaterialTheme.typography.labelLarge,
                    )
                    Text(
                        text = stringResource(R.string.checkpoint_files_changed, checkpoint.filesChanged),
                        style = MaterialTheme.typography.bodySmall,
                        color = AdeTheme.colors.textMuted,
                    )
                }
            }

            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                CapabilityBadge(
                    label = "+${checkpoint.linesAdded}",
                    containerColor = AdeTheme.colors.emeraldContainer,
                    contentColor = AdeTheme.colors.emerald,
                    style = AdeCodeTextStyles.TabularMetric,
                )
                CapabilityBadge(
                    label = "-${checkpoint.linesRemoved}",
                    containerColor = AdeTheme.colors.coralContainer,
                    contentColor = AdeTheme.colors.coral,
                    style = AdeCodeTextStyles.TabularMetric,
                )
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedButton(
                onClick = {
                    diffExpanded = !diffExpanded
                    if (diffExpanded && checkpoint.unifiedDiff == null) {
                        onRequestDiff()
                    }
                },
                shape = AdeRadii.InnerControl,
                modifier = Modifier.weight(1f),
            ) {
                Text(
                    if (diffExpanded) stringResource(R.string.checkpoint_hide_diff)
                    else stringResource(R.string.checkpoint_view_diff),
                )
            }

            Button(
                onClick = onRequestUndo,
                enabled = !checkpoint.rolledBack,
                shape = AdeRadii.InnerControl,
                modifier = Modifier.weight(1f),
            ) {
                Text(
                    if (checkpoint.rolledBack) stringResource(R.string.checkpoint_undone)
                    else stringResource(R.string.checkpoint_undo),
                )
            }
        }

        AnimatedVisibility(
            visible = diffExpanded,
            enter = expandVertically(AdeMotion.fastSpatial()) + fadeIn(AdeMotion.effects()),
            exit = shrinkVertically(AdeMotion.fastSpatial()) + fadeOut(AdeMotion.effects()),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(AdeRadii.CodeBlock)
                    .background(AdeTheme.colors.codeBackground)
                    .padding(8.dp),
            ) {
                val diffLines = (checkpoint.unifiedDiff ?: checkpoint.files.joinToString("\n") {
                    "${it.status} ${it.relativePath} (+${it.linesAdded}/-${it.linesRemoved})"
                }).lines()
                for (line in diffLines.take(160)) {
                    val lineBg = when {
                        line.startsWith("+") && !line.startsWith("+++") -> AdeTheme.colors.diffAddedBg
                        line.startsWith("-") && !line.startsWith("---") -> AdeTheme.colors.diffRemovedBg
                        else -> AdeTheme.colors.codeBackground
                    }
                    val lineColor = when {
                        line.startsWith("+") && !line.startsWith("+++") -> AdeTheme.colors.emerald
                        line.startsWith("-") && !line.startsWith("---") -> AdeTheme.colors.coral
                        line.startsWith("@@") -> AdeTheme.colors.accentBlue
                        else -> MaterialTheme.colorScheme.onSurface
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

private fun formatCompactTokens(count: Long): String = when {
    count >= 1_000_000L -> String.format("%.1fM", count / 1_000_000.0)
    count >= 1_000L -> String.format("%.1fK", count / 1_000.0)
    else -> count.toString()
}
