package dev.androidcode.app.presentation.chat

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.domain.model.ApprovalChoice
import dev.androidcode.app.domain.model.ApprovalPromptData
import dev.androidcode.app.domain.model.RiskTier

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ApprovalSheet(
    approval: ApprovalPromptData,
    onDecision: (ApprovalChoice) -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val (riskLabel, riskColor, riskBg) = when (approval.riskTier) {
        RiskTier.LOW -> Triple(
            stringResource(R.string.risk_low),
            AdeTheme.colors.emerald,
            AdeTheme.colors.emeraldContainer,
        )
        RiskTier.MEDIUM -> Triple(
            stringResource(R.string.risk_medium),
            AdeTheme.colors.amber,
            AdeTheme.colors.amberContainer,
        )
        RiskTier.HIGH -> Triple(
            stringResource(R.string.risk_high),
            AdeTheme.colors.coral,
            AdeTheme.colors.coralContainer,
        )
    }

    ModalBottomSheet(
        onDismissRequest = { onDecision(ApprovalChoice.DENY) },
        sheetState = sheetState,
        shape = AdeRadii.Sheet,
        containerColor = AdeTheme.colors.surface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp, vertical = 8.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = stringResource(R.string.approval_title),
                    style = MaterialTheme.typography.titleLarge,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                CapabilityBadge(
                    label = riskLabel,
                    containerColor = riskBg,
                    contentColor = riskColor,
                    borderColor = riskColor.copy(alpha = 0.45f),
                )
            }

            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(
                    text = stringResource(R.string.approval_tool_label),
                    style = MaterialTheme.typography.labelMedium,
                    color = AdeTheme.colors.textMuted,
                )
                Text(
                    text = approval.toolName,
                    style = AdeCodeTextStyles.InlineCode,
                    color = AdeTheme.colors.accentBlue,
                )
            }

            if (approval.cwd.isNotBlank()) {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        text = stringResource(R.string.approval_cwd_label),
                        style = MaterialTheme.typography.labelMedium,
                        color = AdeTheme.colors.textMuted,
                    )
                    Text(
                        text = approval.cwd,
                        style = AdeCodeTextStyles.TabularMetric,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(
                    text = stringResource(R.string.approval_command_label),
                    style = MaterialTheme.typography.labelMedium,
                    color = AdeTheme.colors.textMuted,
                )
                Text(
                    text = approval.summary,
                    style = AdeCodeTextStyles.CodeBlock,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(AdeRadii.CodeBlock)
                        .background(AdeTheme.colors.codeBackground)
                        .border(1.dp, AdeTheme.colors.hairlineBorder, AdeRadii.CodeBlock)
                        .padding(12.dp),
                )
            }

            Spacer(modifier = Modifier.height(4.dp))

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                OutlinedButton(
                    onClick = { onDecision(ApprovalChoice.DENY) },
                    shape = AdeRadii.InnerControl,
                    colors = ButtonDefaults.outlinedButtonColors(contentColor = AdeTheme.colors.coral),
                    modifier = Modifier.weight(1f),
                ) {
                    Text(stringResource(R.string.approval_deny))
                }
                OutlinedButton(
                    onClick = { onDecision(ApprovalChoice.ALLOW_SESSION) },
                    shape = AdeRadii.InnerControl,
                    modifier = Modifier.weight(1f),
                ) {
                    Text(stringResource(R.string.approval_allow_session))
                }
            }

            Button(
                onClick = { onDecision(ApprovalChoice.ALLOW_ONCE) },
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.approval_allow_once))
            }
        }
    }
}
