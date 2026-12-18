package dev.androidcode.app.presentation.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeSemanticColors
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.GlassButtonStyle
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.domain.runtime.RuntimeBackendInfo
import dev.androidcode.app.domain.runtime.RuntimeBanner
import dev.androidcode.app.domain.runtime.RuntimeBannerKind
import dev.androidcode.app.domain.runtime.RuntimeEnvironmentsModel
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTag
import dev.androidcode.app.domain.runtime.RuntimeState
import dev.androidcode.app.domain.runtime.StorageGroupUsage
import dev.androidcode.app.flavor.FlavorCapabilities

/**
 * Settings -> Runtime Environments. Rows come only from the daemon status filtered by the flavor's
 * VISIBLE_RUNTIME_KINDS (play: no PRoot / LocalPack / Termux), and the state shown is the daemon's.
 */
@Composable
fun RuntimeEnvironmentsScreen(
    controller: RuntimeSettingsController,
    effectiveBackend: String,
    onSelectBackend: (String) -> Unit,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by controller.state.collectAsState()
    LaunchedEffect(controller) { controller.refresh() }
    val colors = AdeTheme.colors
    val visible = FlavorCapabilities.VISIBLE_RUNTIME_KINDS
    val rows = RuntimeEnvironmentsModel.rows(state.status, visible)
    val banners = RuntimeEnvironmentsModel.banners(
        snapshot = state.status,
        storage = state.storage,
        preferredKind = FlavorCapabilities.PREFERENCE_KIND_MAP[effectiveBackend].orEmpty(),
        externalKillSuspected = (state.status?.externalKillCount ?: 0L) > 0L,
        visibleKinds = visible,
    )
    Column(
        modifier = modifier
            .fillMaxSize()
            .background(colors.canvas)
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        SettingsHeader(
            title = stringResource(R.string.settings_runtime_environments),
            onClose = onClose,
            onRefresh = controller::refresh,
        )
        Text(
            text = stringResource(R.string.runtime_settings_subtitle),
            color = colors.textSecondary,
            fontSize = 13.sp,
        )
        if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
            val androidUserId = dev.androidcode.app.core.AndroidUserId.fromUid(android.os.Process.myUid())
            if (dev.androidcode.app.core.AndroidUserId.isSecondary(androidUserId)) {
                HairlineCard(
                    modifier = Modifier.fillMaxWidth().semantics { testTag = "runtime_secondary_user_warning" },
                ) {
                    Text(
                        text = stringResource(R.string.packs_secondary_user_warning, androidUserId),
                        color = colors.dangerText,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier.padding(12.dp),
                    )
                }
            }
        }
        banners.forEach { banner -> BannerCard(banner, onSelectBackend) }
        state.statusError?.let {
            Text(stringResource(R.string.runtime_settings_status_unavailable, it), color = colors.dangerText)
        }
        if (state.loading && state.status == null) {
            Text(stringResource(R.string.runtime_settings_loading), color = colors.textMuted)
        }
        if (state.status != null && rows.isEmpty()) {
            Text(stringResource(R.string.runtime_settings_no_backends), color = colors.textMuted)
        }
        rows.forEach { info ->
            val labelRes = FlavorCapabilities.runtimeKindLabel(info.kind)
            if (labelRes != null) BackendRow(stringResource(labelRes), info, colors)
        }
    }
}

/** Settings -> Storage. Sizes are measured by the daemon from real folders; only clearable groups get a button. */
@Composable
fun StorageSettingsScreen(
    controller: RuntimeSettingsController,
    onClose: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val state by controller.state.collectAsState()
    LaunchedEffect(controller) { controller.refresh() }
    val colors = AdeTheme.colors
    val groups = RuntimeEnvironmentsModel.storageRows(state.storage, FlavorCapabilities.VISIBLE_STORAGE_GROUPS)
    val lowBanners = RuntimeEnvironmentsModel.banners(
        snapshot = null,
        storage = state.storage,
        preferredKind = "",
        externalKillSuspected = false,
        visibleKinds = FlavorCapabilities.VISIBLE_RUNTIME_KINDS,
    ).filter { it.kind == RuntimeBannerKind.STORAGE_LOW }
    Column(
        modifier = modifier
            .fillMaxSize()
            .background(colors.canvas)
            .navigationBarsPadding()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        SettingsHeader(
            title = stringResource(R.string.settings_storage),
            onClose = onClose,
            onRefresh = controller::refresh,
        )
        Text(
            text = stringResource(R.string.storage_settings_subtitle),
            color = colors.textSecondary,
            fontSize = 13.sp,
        )
        lowBanners.forEach { banner -> BannerCard(banner) {} }
        state.storage?.let { usage ->
            Text(
                text = if (usage.freeKnown) {
                    stringResource(
                        R.string.storage_free_of,
                        RuntimeEnvironmentsModel.formatBytes(usage.freeBytes),
                        RuntimeEnvironmentsModel.formatBytes(usage.totalBytes),
                    )
                } else {
                    stringResource(R.string.storage_free_unknown)
                },
                color = colors.textPrimary,
                fontWeight = FontWeight.SemiBold,
            )
        }
        state.storageError?.let {
            Text(stringResource(R.string.storage_read_failed, it), color = colors.dangerText)
        }
        if (state.loading && state.storage == null) {
            Text(stringResource(R.string.runtime_settings_loading), color = colors.textMuted)
        }
        groups.forEach { group ->
            val labelRes = FlavorCapabilities.storageGroupLabel(group.groupId)
            if (labelRes != null) {
                StorageRow(stringResource(labelRes), group, !state.clearing) { controller.requestClear(group.groupId) }
            }
        }
        if (state.clearing) Text(stringResource(R.string.storage_clearing), color = colors.textMuted)
        state.clearError?.let {
            Text(stringResource(R.string.storage_clear_failed, it), color = colors.dangerText)
        }
        state.lastCleared?.let { id ->
            FlavorCapabilities.storageGroupLabel(id)?.let {
                Text(stringResource(R.string.storage_cleared, stringResource(it)), color = colors.okText)
            }
        }
    }
    val pending = state.pendingClearGroup
    val pendingLabel = pending?.let { FlavorCapabilities.storageGroupLabel(it) }
    if (pendingLabel != null) {
        val name = stringResource(pendingLabel)
        AlertDialog(
            onDismissRequest = controller::cancelClear,
            title = { Text(stringResource(R.string.storage_clear_confirm_title, name)) },
            text = { Text(stringResource(R.string.storage_clear_confirm_body)) },
            confirmButton = {
                TextButton(onClick = controller::confirmClear) {
                    Text(stringResource(R.string.storage_clear_confirm_yes))
                }
            },
            dismissButton = {
                TextButton(onClick = controller::cancelClear) {
                    Text(stringResource(R.string.storage_clear_confirm_no))
                }
            },
        )
    }
}

@Composable
private fun SettingsHeader(title: String, onClose: () -> Unit, onRefresh: () -> Unit) {
    val colors = AdeTheme.colors
    Row(modifier = Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onClose) {
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.ArrowBack,
                contentDescription = stringResource(R.string.runtime_settings_back),
                tint = colors.textPrimary,
            )
        }
        Text(
            text = title,
            color = colors.textPrimary,
            fontSize = 20.sp,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.weight(1f),
        )
        TextButton(onClick = onRefresh) { Text(stringResource(R.string.runtime_settings_refresh)) }
    }
}

@Composable
private fun BannerCard(banner: RuntimeBanner, onSwitch: (String) -> Unit) {
    val colors = AdeTheme.colors
    val suggested = banner.suggestedKind
    val suggestedLabelRes = suggested?.let { FlavorCapabilities.runtimeKindLabel(it) }
    if (banner.kind == RuntimeBannerKind.SUGGEST_TIER_SWITCH && suggestedLabelRes == null) return
    val suggestedName = suggestedLabelRes?.let { stringResource(it) }.orEmpty()
    val title = when (banner.kind) {
        RuntimeBannerKind.PHANTOM_KILLER -> stringResource(R.string.runtime_banner_phantom_title)
        RuntimeBannerKind.STORAGE_LOW -> stringResource(R.string.runtime_banner_storage_low_title)
        RuntimeBannerKind.SUGGEST_TIER_SWITCH -> stringResource(R.string.runtime_banner_switch_title)
    }
    val body = when (banner.kind) {
        RuntimeBannerKind.PHANTOM_KILLER -> stringResource(R.string.runtime_banner_phantom_body)
        RuntimeBannerKind.STORAGE_LOW -> stringResource(R.string.runtime_banner_storage_low_body)
        RuntimeBannerKind.SUGGEST_TIER_SWITCH -> stringResource(R.string.runtime_banner_switch_body, suggestedName)
    }
    val preferenceId = FlavorCapabilities.PREFERENCE_KIND_MAP.entries.firstOrNull { it.value == suggested }?.key
    HairlineCard(containerColor = colors.amberContainer, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(title, color = colors.warnText, fontWeight = FontWeight.SemiBold)
            Text(body, color = colors.textPrimary, fontSize = 13.sp)
            if (banner.kind == RuntimeBannerKind.SUGGEST_TIER_SWITCH && preferenceId != null) {
                LiquidGlassButton(
                    onClick = { onSwitch(preferenceId) },
                    style = GlassButtonStyle.Tinted,
                    minHeight = 36.dp,
                ) { Text(stringResource(R.string.runtime_banner_switch_action, suggestedName)) }
            }
        }
    }
}

@Composable
private fun BackendRow(label: String, info: RuntimeBackendInfo, colors: AdeSemanticColors) {
    val stateRes = when (info.state) {
        RuntimeState.READY -> R.string.runtime_state_ready
        RuntimeState.NEEDS_SETUP -> R.string.runtime_state_needs_setup
        RuntimeState.INSTALLING -> R.string.runtime_state_installing
        RuntimeState.DEGRADED -> R.string.runtime_state_degraded
        RuntimeState.UNAVAILABLE -> R.string.runtime_state_unavailable
        RuntimeState.ERROR -> R.string.runtime_state_error
        RuntimeState.UNKNOWN -> R.string.runtime_state_unknown
    }
    val stateColor = when (info.state) {
        RuntimeState.READY -> colors.okText
        RuntimeState.NEEDS_SETUP, RuntimeState.INSTALLING, RuntimeState.DEGRADED -> colors.warnText
        RuntimeState.UNAVAILABLE, RuntimeState.ERROR -> colors.dangerText
        RuntimeState.UNKNOWN -> colors.textMuted
    }
    HairlineCard(
        modifier = Modifier
            .fillMaxWidth()
            .semantics(mergeDescendants = true) { testTag = "runtime_row_${info.kind}" },
    ) {
        Column(Modifier.fillMaxWidth().padding(14.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(label, color = colors.textPrimary, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f))
                Text(stringResource(stateRes), color = stateColor, fontSize = 13.sp)
            }
            if (info.state == RuntimeState.INSTALLING) {
                Text(info.stage.plus(' ').plus((info.progress * 100).toInt()).plus('%'), color = colors.textSecondary, fontSize = 12.sp)
            }
            if (info.detail.isNotBlank() && info.steps.isEmpty()) {
                Text(info.detail, color = colors.textSecondary, fontSize = 12.sp)
            }
            info.steps.forEach { Text(it, color = colors.textSecondary, fontSize = 12.sp) }
        }
    }
}

@Composable
private fun StorageRow(label: String, group: StorageGroupUsage, canClear: Boolean, onClear: () -> Unit) {
    val colors = AdeTheme.colors
    HairlineCard(modifier = Modifier.fillMaxWidth()) {
        Row(
            Modifier.fillMaxWidth().padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Column(Modifier.weight(1f)) {
                Text(label, color = colors.textPrimary, fontWeight = FontWeight.SemiBold)
                Text(
                    text = if (group.exists) {
                        RuntimeEnvironmentsModel.formatBytes(group.bytes)
                    } else {
                        stringResource(R.string.storage_group_missing)
                    },
                    color = colors.textSecondary,
                    fontSize = 13.sp,
                )
            }
            if (group.clearable) {
                LiquidGlassButton(
                    onClick = onClear,
                    style = GlassButtonStyle.Tinted,
                    enabled = canClear && group.exists,
                    minHeight = 36.dp,
                ) { Text(stringResource(R.string.storage_clear_action)) }
            }
        }
    }
}
