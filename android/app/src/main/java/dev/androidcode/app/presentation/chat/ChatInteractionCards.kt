package dev.androidcode.app.presentation.chat

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.automirrored.rounded.HelpOutline
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.GlassButtonStyle
import dev.androidcode.app.designsystem.GlassThickness
import dev.androidcode.app.designsystem.GlassTone
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassChip
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.designsystem.LiquidGlassTextField
import dev.androidcode.app.domain.model.QuestionFormData
import kotlinx.coroutines.delay

private const val CARET_BLINK_MS = 530L

/**
 * Inline form for an agent `ask_user` call: one block per question with option chips (single or
 * multi select) plus a free-text answer. Collapses to a one-line summary once answered.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun QuestionFormCard(
    form: QuestionFormData,
    onSubmit: (requestId: String, answers: List<List<String>>) -> Unit,
    onSkip: (requestId: String) -> Unit,
) {
    val colors = AdeTheme.colors
    if (form.answered) {
        val summary = if (form.answerSummary.isBlank()) {
            stringResource(R.string.chat_question_skipped)
        } else {
            stringResource(R.string.chat_question_answered, form.answerSummary)
        }
        CapabilityBadge(
            label = summary,
            containerColor = colors.accentSubtle,
            contentColor = colors.accent,
            borderColor = colors.accent.copy(alpha = 0.3f),
            icon = Icons.Rounded.CheckCircle,
        )
        return
    }

    // Selections and typed answers survive rotation; keyed by request so a new form starts empty.
    var selections by rememberSaveable(form.requestId) { mutableStateOf(List(form.questions.size) { emptyList<String>() }) }
    var typed by rememberSaveable(form.requestId) { mutableStateOf(List(form.questions.size) { "" }) }

    LiquidGlassSurface(
        modifier = Modifier
            .fillMaxWidth()
            .semantics { liveRegion = LiveRegionMode.Polite },
        shape = AdeRadii.Card,
        thickness = GlassThickness.Regular,
        tone = GlassTone.Accent,
        refractedSheen = false,
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.HelpOutline,
                    contentDescription = null,
                    tint = colors.accent,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = stringResource(R.string.chat_question_title),
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textPrimary,
                )
            }
            form.questions.forEachIndexed { qi, q ->
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (q.header.isNotBlank()) {
                        CapabilityBadge(label = q.header, contentColor = colors.accent)
                    }
                    Text(text = q.question, style = MaterialTheme.typography.bodyMedium, color = colors.textPrimary)
                    if (q.options.isNotEmpty()) {
                        FlowRow(
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            q.options.forEach { option ->
                                val chosen = option in selections[qi]
                                LiquidGlassChip(
                                    label = option,
                                    selected = chosen,
                                    onClick = {
                                        val current = selections[qi]
                                        val next = when {
                                            chosen -> current - option
                                            q.multiple -> current + option
                                            else -> listOf(option)
                                        }
                                        selections = selections.toMutableList().also { it[qi] = next }
                                    },
                                )
                            }
                        }
                    }
                    LiquidGlassTextField(
                        value = typed[qi],
                        onValueChange = { v -> typed = typed.toMutableList().also { it[qi] = v } },
                        placeholder = stringResource(R.string.chat_question_custom_hint),
                        singleLine = false,
                        maxLines = 4,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
            val answers = form.questions.indices.map { qi ->
                selections[qi] + listOfNotNull(typed[qi].trim().takeIf { it.isNotEmpty() })
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
            ) {
                LiquidGlassButton(onClick = { onSkip(form.requestId) }, style = GlassButtonStyle.Glass) {
                    Text(stringResource(R.string.chat_question_skip))
                }
                LiquidGlassButton(
                    onClick = { onSubmit(form.requestId, answers) },
                    enabled = answers.any { it.isNotEmpty() },
                ) {
                    Text(stringResource(R.string.chat_question_submit))
                }
            }
        }
    }
}

/** In-place editor for a sent prompt; saving cuts the conversation back to it and reruns it. */
@Composable
internal fun UserPromptEditor(
    initialText: String,
    onSave: (String) -> Unit,
    onCancel: () -> Unit,
) {
    val colors = AdeTheme.colors
    var text by rememberSaveable { mutableStateOf(initialText) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        LiquidGlassTextField(
            value = text,
            onValueChange = { text = it },
            singleLine = false,
            maxLines = 10,
            modifier = Modifier.fillMaxWidth(),
        )
        Text(
            text = stringResource(R.string.chat_edit_hint),
            style = MaterialTheme.typography.labelSmall,
            color = colors.textMuted,
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        ) {
            LiquidGlassButton(onClick = onCancel, style = GlassButtonStyle.Glass) {
                Text(stringResource(R.string.chat_edit_cancel))
            }
            LiquidGlassButton(
                onClick = { onSave(text) },
                enabled = text.isNotBlank() && text.trim() != initialText.trim(),
            ) {
                Text(stringResource(R.string.chat_edit_save))
            }
        }
    }
}

/** Three pulsing dots shown while the agent works before its first visible output. */
@Composable
internal fun ThinkingIndicator(modifier: Modifier = Modifier) {
    val colors = AdeTheme.colors
    val transition = rememberInfiniteTransition(label = "thinking")
    Row(
        modifier = modifier
            .padding(horizontal = 4.dp, vertical = 2.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
        horizontalArrangement = Arrangement.spacedBy(5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        repeat(3) { i ->
            val alpha by transition.animateFloat(
                initialValue = 0.25f,
                targetValue = 1f,
                animationSpec = infiniteRepeatable(
                    animation = tween(durationMillis = 600, delayMillis = i * 160),
                    repeatMode = RepeatMode.Reverse,
                ),
                label = "dot$i",
            )
            Spacer(
                Modifier
                    .size(7.dp)
                    .alpha(alpha)
                    .clip(CircleShape)
                    .background(colors.accent),
            )
        }
        Spacer(Modifier.width(4.dp))
        Text(
            text = stringResource(R.string.chat_thinking),
            style = MaterialTheme.typography.bodySmall,
            color = colors.textMuted,
        )
    }
}

/** Blinking caret suffix appended to streaming text; empty when not streaming. */
@Composable
internal fun rememberStreamingCaret(streaming: Boolean): String {
    var visible by remember { mutableStateOf(true) }
    LaunchedEffect(streaming) {
        visible = true
        while (streaming) {
            delay(CARET_BLINK_MS)
            visible = !visible
        }
    }
    return if (streaming && visible) " ▍" else ""
}
