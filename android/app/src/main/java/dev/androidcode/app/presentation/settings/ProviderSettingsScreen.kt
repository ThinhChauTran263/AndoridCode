package dev.androidcode.app.presentation.settings

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Api
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Badge
import androidx.compose.material.icons.rounded.Block
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.DoneAll
import androidx.compose.material.icons.rounded.ExpandLess
import androidx.compose.material.icons.rounded.ExpandMore
import androidx.compose.material.icons.rounded.Key
import androidx.compose.material.icons.rounded.Link
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.NetworkCheck
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.RemoveDone
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.SignalCellularAlt
import androidx.compose.material.icons.rounded.SignalCellularAlt1Bar
import androidx.compose.material.icons.rounded.SignalCellularAlt2Bar
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material.icons.rounded.WarningAmber
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuAnchorType
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchColors
import androidx.compose.material3.SwitchDefaults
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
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
import dev.androidcode.app.designsystem.ProviderMonogramBadge
import dev.androidcode.app.designsystem.SectionHeader
import dev.androidcode.app.designsystem.StatusDot
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.model.ApiFormatOption
import dev.androidcode.app.domain.model.ModelSpec
import dev.androidcode.app.domain.model.ProviderGroup
import dev.androidcode.app.domain.model.ProviderHealthDot
import dev.androidcode.app.domain.model.ProviderPresetItem
import dev.androidcode.app.domain.model.ProviderProfileItem
import dev.androidcode.app.domain.model.ProviderTestOutcome
import dev.androidcode.app.domain.model.ReasoningEffortValues
import dev.androidcode.app.presentation.AdeUiState

@Composable
fun ProviderSettingsScreen(
    state: AdeUiState,
    onClose: () -> Unit,
    onSelectProvider: (String?) -> Unit,
    onAddFromPreset: (ProviderPresetItem) -> Unit,
    onAddCustomProvider: (String) -> Unit,
    onSaveProfile: (ProviderProfileItem, CharArray?) -> Unit,
    onDeleteProfile: (ProviderProfileItem) -> Unit,
    onTestConnection: (ProviderProfileItem, CharArray?) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    var showAddPresetModal by rememberSaveable { mutableStateOf(false) }
    var mobileShowingDetail by rememberSaveable { mutableStateOf(false) }

    val selectedProfile = remember(state.providerProfiles, state.selectedProviderId) {
        state.providerProfiles.firstOrNull { it.id == state.selectedProviderId }
            ?: state.providerProfiles.firstOrNull()
    }
    val matchingPreset = remember(selectedProfile, state.providerPresets) {
        state.providerPresets.firstOrNull { it.presetId == selectedProfile?.presetId }
    }

    LiquidGlassBackdrop(modifier = modifier.fillMaxSize()) {
        BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
            val isNarrowPhone = maxWidth < 400.dp
            val isWide = maxWidth >= 600.dp
            val isExpandedTablet = maxWidth >= 840.dp

            BackHandler(enabled = true) {
                when {
                    showAddPresetModal -> showAddPresetModal = false
                    !isWide && mobileShowingDetail -> mobileShowingDetail = false
                    else -> onClose()
                }
            }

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
                                horizontalArrangement = Arrangement.spacedBy(if (isNarrowPhone) 6.dp else 8.dp),
                                modifier = Modifier.weight(1f),
                            ) {
                                TactileIconButton(
                                    icon = Icons.AutoMirrored.Rounded.ArrowBack,
                                    contentDescription = stringResource(R.string.nav_back),
                                    glassCircle = true,
                                    onClick = {
                                        if (!isWide && mobileShowingDetail) {
                                            mobileShowingDetail = false
                                        } else {
                                            onClose()
                                        }
                                    },
                                )
                                if (!isNarrowPhone) {
                                    AppleIconTile(
                                        icon = Icons.Rounded.Tune,
                                        tileColor = colors.tileEmerald,
                                        size = 30.dp,
                                        iconSize = 17.dp,
                                    )
                                }
                                Text(
                                    text = stringResource(R.string.settings_providers_title),
                                    style = if (isNarrowPhone) {
                                        MaterialTheme.typography.titleMedium
                                    } else {
                                        MaterialTheme.typography.titleLarge
                                    },
                                    color = colors.textPrimary,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                            }

                            Spacer(modifier = Modifier.width(6.dp))

                            LiquidGlassButton(
                                onClick = { showAddPresetModal = true },
                                style = GlassButtonStyle.Primary,
                                shape = AdeRadii.Chip,
                                minHeight = 44.dp,
                                contentPadding = PaddingValues(
                                    horizontal = if (isNarrowPhone) 10.dp else 12.dp,
                                    vertical = 8.dp,
                                ),
                                modifier = Modifier.widthIn(max = 164.dp),
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Add,
                                    contentDescription = null,
                                    modifier = Modifier.size(16.dp),
                                )
                                Spacer(modifier = Modifier.width(4.dp))
                                Text(
                                    text = stringResource(R.string.settings_add_provider),
                                    style = MaterialTheme.typography.labelLarge,
                                    maxLines = 1,
                                    softWrap = false,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }

                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                ) {
                    if (isWide) {
                    Row(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(start = 12.dp, end = 12.dp, bottom = 10.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        LiquidGlassSurface(
                            shape = AdeRadii.FloatingRail,
                            thickness = GlassThickness.Thin,
                            shadowElevation = 4.dp,
                            refractedSheen = false,
                            modifier = (if (isExpandedTablet) Modifier.width(300.dp) else Modifier.weight(0.36f))
                                .fillMaxHeight(),
                        ) {
                            ProviderListPane(
                                profiles = state.providerProfiles,
                                selectedId = selectedProfile?.id,
                                isWide = true,
                                onSelect = { id -> onSelectProvider(id) },
                                onAddProvider = { showAddPresetModal = true },
                                modifier = Modifier.fillMaxSize(),
                            )
                        }

                        val detailWeight = if (isExpandedTablet) 1f else 0.64f
                        if (selectedProfile != null) {
                            ProviderDetailPane(
                                profile = selectedProfile,
                                docsUrl = matchingPreset?.docsUrl.orEmpty(),
                                isTesting = state.testingProviderId == selectedProfile.id,
                                testOutcome = state.providerTestOutcomes[selectedProfile.id],
                                onSave = onSaveProfile,
                                onDelete = onDeleteProfile,
                                onTest = onTestConnection,
                                modifier = Modifier
                                    .weight(detailWeight)
                                    .fillMaxHeight(),
                            )
                        } else {
                            EmptyProviderPlaceholder(
                                onAddProvider = { showAddPresetModal = true },
                                modifier = Modifier
                                    .weight(detailWeight)
                                    .fillMaxHeight(),
                            )
                        }
                    }
                } else {
                    val showDetail = mobileShowingDetail && selectedProfile != null
                    AnimatedContent(
                        targetState = showDetail,
                        transitionSpec = {
                            fadeIn(animationSpec = tween(160)) togetherWith
                                fadeOut(animationSpec = tween(110))
                        },
                        label = "provider_pane_transition",
                        modifier = Modifier.fillMaxSize(),
                    ) { showingDetail ->
                        if (showingDetail && selectedProfile != null) {
                            ProviderDetailPane(
                                profile = selectedProfile,
                                docsUrl = matchingPreset?.docsUrl.orEmpty(),
                                isTesting = state.testingProviderId == selectedProfile.id,
                                testOutcome = state.providerTestOutcomes[selectedProfile.id],
                                onSave = onSaveProfile,
                                onDelete = { profile ->
                                    onDeleteProfile(profile)
                                    mobileShowingDetail = false
                                },
                                onTest = onTestConnection,
                                modifier = Modifier.fillMaxSize(),
                            )
                        } else {
                            ProviderListPane(
                                profiles = state.providerProfiles,
                                selectedId = selectedProfile?.id,
                                isWide = false,
                                onSelect = { id ->
                                    onSelectProvider(id)
                                    mobileShowingDetail = true
                                },
                                onAddProvider = { showAddPresetModal = true },
                                modifier = Modifier.fillMaxSize(),
                            )
                        }
                    }
                }
            }
        }
        }
    }

    if (showAddPresetModal) {
        AddProviderCatalogDialog(
            presets = state.providerPresets,
            onDismiss = { showAddPresetModal = false },
            onSelectPreset = { preset ->
                onAddFromPreset(preset)
                showAddPresetModal = false
                mobileShowingDetail = true
            },
            onCreateCustom = { customName ->
                onAddCustomProvider(customName)
                showAddPresetModal = false
                mobileShowingDetail = true
            },
        )
    }
}

@Composable
private fun ProviderListPane(
    profiles: List<ProviderProfileItem>,
    selectedId: String?,
    isWide: Boolean,
    onSelect: (String) -> Unit,
    onAddProvider: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    if (profiles.isEmpty()) {
        EmptyProviderPlaceholder(
            onAddProvider = onAddProvider,
            modifier = modifier,
        )
        return
    }
    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(if (isWide) 10.dp else 14.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(profiles, key = { it.id }) { profile ->
            val isSelected = profile.id == selectedId
            val highlightSelection = isSelected && isWide
            val dotColor = when (profile.statusDot) {
                ProviderHealthDot.READY -> colors.emerald
                ProviderHealthDot.MISSING_KEY -> colors.amber
                ProviderHealthDot.DISABLED -> colors.textMuted
            }
            val enabledCount = remember(profile.models) { profile.models.count { it.enabled } }
            val hostSubtitle = remember(profile.baseUrl, profile.selectedModelId) {
                extractHostSubtitle(profile.baseUrl).ifBlank { profile.selectedModelId }
            }

            LiquidGlassSurface(
                modifier = Modifier.fillMaxWidth(),
                shape = AdeRadii.Card,
                thickness = when {
                    highlightSelection -> GlassThickness.Regular
                    isWide -> GlassThickness.UltraThin
                    else -> GlassThickness.Regular
                },
                tone = if (highlightSelection) GlassTone.Accent else GlassTone.Neutral,
                refractedSheen = highlightSelection,
                shadowElevation = if (!isWide && !colors.isDark) 2.dp else 0.dp,
                onClick = { onSelect(profile.id) },
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .defaultMinSize(minHeight = 60.dp)
                        .padding(
                            start = if (highlightSelection) 8.dp else 12.dp,
                            end = 12.dp,
                            top = 10.dp,
                            bottom = 10.dp,
                        ),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (highlightSelection) {
                        Box(
                            modifier = Modifier
                                .width(2.5.dp)
                                .height(30.dp)
                                .clip(AdeRadii.Chip)
                                .background(colors.accent),
                        )
                    }

                    ProviderMonogramBadge(
                        name = profile.displayName,
                        size = 36.dp,
                    )

                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        Text(
                            text = profile.displayName,
                            style = MaterialTheme.typography.titleSmall,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (hostSubtitle.isNotBlank()) {
                            Text(
                                text = hostSubtitle,
                                style = AdeCodeTextStyles.TabularMetric,
                                color = colors.textMuted,
                                maxLines = 1,
                                softWrap = false,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }

                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (profile.models.isNotEmpty()) {
                            CapabilityBadge(
                                label = "$enabledCount/${profile.models.size}",
                                style = AdeCodeTextStyles.TabularCounter,
                                containerColor = if (highlightSelection) colors.accentSubtle else colors.elevated,
                                contentColor = if (highlightSelection) colors.accent else colors.textSecondary,
                                borderColor = if (highlightSelection) colors.accent.copy(alpha = 0.35f) else colors.hairlineBorder,
                            )
                        }
                        StatusDot(
                            color = dotColor,
                            size = 8.5.dp,
                            glow = profile.statusDot != ProviderHealthDot.DISABLED,
                        )
                        if (!isWide) {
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
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ProviderDetailPane(
    profile: ProviderProfileItem,
    docsUrl: String,
    isTesting: Boolean,
    testOutcome: ProviderTestOutcome?,
    onSave: (ProviderProfileItem, CharArray?) -> Unit,
    onDelete: (ProviderProfileItem) -> Unit,
    onTest: (ProviderProfileItem, CharArray?) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    val context = LocalContext.current
    var name by remember(profile.id) { mutableStateOf(profile.displayName) }
    var enabled by remember(profile.id) { mutableStateOf(profile.enabled) }
    var baseUrl by remember(profile.id) { mutableStateOf(profile.baseUrl) }
    var apiFormat by remember(profile.id) { mutableStateOf(profile.apiFormat) }
    var apiKeyDraft by remember(profile.id) { mutableStateOf("") }
    var showApiKey by remember(profile.id) { mutableStateOf(false) }
    var models by remember(profile.id) { mutableStateOf(profile.models) }
    var selectedModelId by remember(profile.id) { mutableStateOf(profile.selectedModelId) }
    var modelSearch by remember(profile.id) { mutableStateOf("") }
    var reasoningEffort by remember(profile.id) {
        mutableStateOf(
            ReasoningEffortValues.normalize(profile.extraHeaders[ReasoningEffortValues.HEADER_KEY]),
        )
    }
    var formatDropdownExpanded by remember { mutableStateOf(false) }
    var showAddModelDialog by remember { mutableStateOf(false) }
    var showDeleteConfirm by remember { mutableStateOf(false) }
    var savedBanner by remember(profile.id) { mutableStateOf(false) }

    LaunchedEffect(profile) {
        name = profile.displayName
        enabled = profile.enabled
        baseUrl = profile.baseUrl
        apiFormat = profile.apiFormat
        models = profile.models
        selectedModelId = profile.selectedModelId
        reasoningEffort = ReasoningEffortValues.normalize(profile.extraHeaders[ReasoningEffortValues.HEADER_KEY])
    }

    fun resolveActiveModelId(currentSelected: String, candidateModels: List<ModelSpec>): String {
        val enabledList = candidateModels.filter { it.enabled }
        return currentSelected.takeIf { sel ->
            sel.isNotBlank() && (enabledList.isEmpty() || enabledList.any { it.id == sel })
        } ?: enabledList.firstOrNull()?.id
            ?: candidateModels.firstOrNull()?.id.orEmpty()
    }

    fun buildEditedProfile(
        overrideModels: List<ModelSpec> = models,
        overrideSelected: String = selectedModelId,
    ): ProviderProfileItem {
        val nextHeaders = profile.extraHeaders.toMutableMap()
        val normalizedEffort = ReasoningEffortValues.normalize(reasoningEffort)
        if (normalizedEffort == ReasoningEffortValues.DEFAULT) {
            nextHeaders.remove(ReasoningEffortValues.HEADER_KEY)
        } else {
            nextHeaders[ReasoningEffortValues.HEADER_KEY] = normalizedEffort
        }
        val resolvedModel = resolveActiveModelId(overrideSelected, overrideModels)
        return profile.copy(
            displayName = name.trim().ifBlank { profile.displayName },
            enabled = enabled,
            baseUrl = baseUrl.trim(),
            apiFormat = apiFormat,
            models = overrideModels,
            selectedModelId = resolvedModel,
            extraHeaders = nextHeaders,
        )
    }

    val statusDotColor = when {
        !enabled -> colors.textMuted
        profile.hasSecretStored -> colors.emerald
        else -> colors.amber
    }

    Column(
        modifier = modifier
            .verticalScroll(rememberScrollState())
            .imePadding()
            .padding(horizontal = 14.dp, vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        // 1. Hero Provider Identity Card (2-row layout -> zero cramping on 360dp EN/VI!)
        DoubleBezelCard(
            tone = when {
                !enabled -> GlassTone.Neutral
                profile.hasSecretStored -> GlassTone.Accent
                else -> GlassTone.Warn
            },
            shadowElevation = 4.dp,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ProviderMonogramBadge(
                        name = name.ifBlank { profile.displayName },
                        size = 40.dp,
                    )
                    Row(
                        modifier = Modifier.weight(1f),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(7.dp),
                    ) {
                        Text(
                            text = name.ifBlank { profile.displayName },
                            style = MaterialTheme.typography.titleLarge,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        StatusDot(
                            color = statusDotColor,
                            size = 8.dp,
                            glow = enabled,
                        )
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.settings_provider_enabled),
                            style = MaterialTheme.typography.labelMedium,
                            color = colors.textSecondary,
                            maxLines = 1,
                            softWrap = false,
                        )
                        Switch(
                            checked = enabled,
                            onCheckedChange = { enabled = it },
                            colors = glassSwitchColors(),
                        )
                    }
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    CapabilityBadge(
                        label = apiFormatLabel(apiFormat),
                        containerColor = colors.elevated,
                        contentColor = colors.textSecondary,
                        icon = Icons.Rounded.Api,
                    )
                }
            }
        }

        // 2. Configuration Section Card (Name, Base URL, API Format, API Key)
        HairlineCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                LiquidGlassTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = stringResource(R.string.settings_provider_name),
                    leadingIcon = {
                        Icon(
                            imageVector = Icons.Rounded.Badge,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                    },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                LiquidGlassTextField(
                    value = baseUrl,
                    onValueChange = { baseUrl = it },
                    label = stringResource(R.string.settings_provider_base_url),
                    textStyle = AdeCodeTextStyles.InlineCode,
                    leadingIcon = {
                        Icon(
                            imageVector = Icons.Rounded.Link,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                    },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                // 5 API Formats Frosted Dropdown
                Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                    Text(
                        text = stringResource(R.string.settings_provider_api_format),
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.textSecondary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    ExposedDropdownMenuBox(
                        expanded = formatDropdownExpanded,
                        onExpandedChange = { formatDropdownExpanded = !formatDropdownExpanded },
                    ) {
                        LiquidGlassSurface(
                            modifier = Modifier
                                .menuAnchor(MenuAnchorType.PrimaryNotEditable)
                                .fillMaxWidth()
                                .defaultMinSize(minHeight = 46.dp),
                            shape = AdeRadii.InnerControl,
                            thickness = GlassThickness.Thin,
                            tone = if (formatDropdownExpanded) GlassTone.Accent else GlassTone.Neutral,
                            refractedSheen = false,
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 13.dp, vertical = 12.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Icon(
                                    imageVector = Icons.Rounded.Api,
                                    contentDescription = null,
                                    tint = colors.textMuted,
                                    modifier = Modifier.size(16.dp),
                                )
                                Text(
                                    text = apiFormatLabel(apiFormat),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = colors.textPrimary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                                Icon(
                                    imageVector = if (formatDropdownExpanded) {
                                        Icons.Rounded.ExpandLess
                                    } else {
                                        Icons.Rounded.ExpandMore
                                    },
                                    contentDescription = null,
                                    tint = colors.textSecondary,
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                        }

                        ExposedDropdownMenu(
                            expanded = formatDropdownExpanded,
                            onDismissRequest = { formatDropdownExpanded = false },
                            shape = AdeRadii.Card,
                            containerColor = colors.surface,
                        ) {
                            for (option in ApiFormatOption.entries) {
                                val selectedOption = option == apiFormat
                                DropdownMenuItem(
                                    text = {
                                        Row(
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                                        ) {
                                            if (selectedOption) {
                                                Icon(
                                                    imageVector = Icons.Rounded.Check,
                                                    contentDescription = null,
                                                    tint = colors.accent,
                                                    modifier = Modifier.size(16.dp),
                                                )
                                            }
                                            Text(
                                                text = apiFormatLabel(option),
                                                style = MaterialTheme.typography.bodyMedium,
                                                fontWeight = if (selectedOption) FontWeight.SemiBold else FontWeight.Normal,
                                                color = if (selectedOption) colors.accent else colors.textPrimary,
                                            )
                                        }
                                    },
                                    onClick = {
                                        apiFormat = option
                                        formatDropdownExpanded = false
                                    },
                                )
                            }
                        }
                    }
                }

                GlassHairlineDivider()

                // API Key Status Pill + External "Get key" Pill + Input Field (zero clipping on 360dp EN/VI)
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            modifier = Modifier.weight(1f),
                            contentAlignment = Alignment.CenterStart,
                        ) {
                            LiquidGlassSurface(
                                shape = AdeRadii.Chip,
                                thickness = GlassThickness.UltraThin,
                                tone = if (profile.hasSecretStored) GlassTone.Accent else GlassTone.Warn,
                                refractedSheen = false,
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                                ) {
                                    Icon(
                                        imageVector = if (profile.hasSecretStored) {
                                            Icons.Rounded.Lock
                                        } else {
                                            Icons.Rounded.WarningAmber
                                        },
                                        contentDescription = null,
                                        tint = if (profile.hasSecretStored) colors.okText else colors.warnText,
                                        modifier = Modifier.size(13.dp),
                                    )
                                    Text(
                                        text = if (profile.hasSecretStored) {
                                            stringResource(R.string.settings_provider_key_stored)
                                        } else {
                                            stringResource(R.string.settings_provider_key_missing)
                                        },
                                        style = MaterialTheme.typography.labelMedium,
                                        color = if (profile.hasSecretStored) colors.okText else colors.warnText,
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }

                        if (docsUrl.isNotBlank()) {
                            LiquidGlassSurface(
                                modifier = Modifier.defaultMinSize(minHeight = 36.dp),
                                shape = AdeRadii.Chip,
                                thickness = GlassThickness.UltraThin,
                                tone = GlassTone.Info,
                                refractedSheen = false,
                                onClick = {
                                    runCatching {
                                        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(docsUrl)))
                                    }
                                },
                                contentAlignment = Alignment.Center,
                            ) {
                                Row(
                                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                ) {
                                    Text(
                                        text = stringResource(R.string.settings_provider_get_key),
                                        style = MaterialTheme.typography.labelMedium,
                                        color = colors.accentBlue,
                                        maxLines = 1,
                                        softWrap = false,
                                    )
                                    Icon(
                                        imageVector = Icons.AutoMirrored.Rounded.OpenInNew,
                                        contentDescription = null,
                                        tint = colors.accentBlue,
                                        modifier = Modifier.size(13.dp),
                                    )
                                }
                            }
                        }
                    }

                    LiquidGlassTextField(
                        value = apiKeyDraft,
                        onValueChange = { apiKeyDraft = it },
                        label = stringResource(R.string.settings_provider_api_key),
                        placeholder = stringResource(R.string.settings_provider_api_key_placeholder),
                        textStyle = AdeCodeTextStyles.InlineCode,
                        singleLine = true,
                        visualTransformation = if (showApiKey) {
                            VisualTransformation.None
                        } else {
                            PasswordVisualTransformation()
                        },
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.Key,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                        trailingIcon = {
                            TactileIconButton(
                                icon = if (showApiKey) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                                contentDescription = stringResource(R.string.settings_provider_toggle_key_visibility),
                                onClick = { showApiKey = !showApiKey },
                                tint = colors.textSecondary,
                                iconSize = 18.dp,
                            )
                        },
                        contentPadding = PaddingValues(start = 13.dp, end = 4.dp, top = 4.dp, bottom = 4.dp),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }

        // 3. Action Bar (Test Connection + Save Profile) & Status Banners — placed directly below API Key above the fold!
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            LiquidGlassButton(
                onClick = {
                    val edited = buildEditedProfile()
                    val keyChars = apiKeyDraft.trim().takeIf { it.isNotEmpty() }?.toCharArray()
                    if (keyChars != null) {
                        apiKeyDraft = ""
                    }
                    onTest(edited, keyChars)
                },
                enabled = !isTesting,
                style = GlassButtonStyle.Glass,
                shape = AdeRadii.Chip,
                minHeight = 44.dp,
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 10.dp),
                modifier = Modifier.weight(1.15f),
            ) {
                Icon(
                    imageVector = Icons.Rounded.NetworkCheck,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(5.dp))
                Text(
                    text = if (isTesting) {
                        stringResource(R.string.settings_provider_testing)
                    } else {
                        stringResource(R.string.settings_provider_test_connection)
                    },
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            LiquidGlassButton(
                onClick = {
                    val keyChars = apiKeyDraft.trim().takeIf { it.isNotEmpty() }?.toCharArray()
                    onSave(buildEditedProfile(), keyChars)
                    apiKeyDraft = ""
                    savedBanner = true
                },
                style = GlassButtonStyle.Primary,
                shape = AdeRadii.Chip,
                minHeight = 44.dp,
                contentPadding = PaddingValues(horizontal = 8.dp, vertical = 10.dp),
                modifier = Modifier.weight(0.85f),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Check,
                    contentDescription = null,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(modifier = Modifier.width(5.dp))
                Text(
                    text = stringResource(R.string.settings_provider_save),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        if (savedBanner) {
            LiquidGlassSurface(
                shape = AdeRadii.InnerControl,
                thickness = GlassThickness.Thin,
                tone = GlassTone.Accent,
                refractedSheen = false,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 9.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.CheckCircle,
                        contentDescription = null,
                        tint = colors.okText,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = stringResource(R.string.settings_provider_saved),
                        style = MaterialTheme.typography.labelMedium,
                        color = colors.okText,
                    )
                }
            }
        }

        testOutcome?.let { outcome ->
            val ok = outcome.ok
            LiquidGlassSurface(
                shape = AdeRadii.InnerControl,
                thickness = GlassThickness.Thin,
                tone = if (ok) GlassTone.Accent else GlassTone.Danger,
                refractedSheen = false,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    StatusDot(
                        color = if (ok) colors.emerald else colors.coral,
                        size = 8.dp,
                    )
                    Text(
                        text = if (ok) {
                            stringResource(
                                R.string.settings_provider_test_ok,
                                outcome.latencyMs,
                                outcome.resolvedModel,
                            )
                        } else {
                            stringResource(
                                R.string.settings_provider_test_fail,
                                outcome.latencyMs,
                                outcome.errorMessage,
                            )
                        },
                        style = AdeCodeTextStyles.TabularMetric,
                        color = if (ok) colors.okText else colors.dangerText,
                    )
                }
            }
        }

        // 4. Reasoning Effort Section Card (Directly in scrollable Column for performScrollTo)
        HairlineCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 12.dp),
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
                    val effortOptions = listOf(
                        Triple(ReasoningEffortValues.DEFAULT, R.string.settings_reasoning_default, Icons.Rounded.AutoAwesome),
                        Triple(ReasoningEffortValues.OFF, R.string.settings_reasoning_disabled, Icons.Rounded.Block),
                        Triple(ReasoningEffortValues.LOW, R.string.settings_reasoning_low, Icons.Rounded.SignalCellularAlt1Bar),
                        Triple(ReasoningEffortValues.MEDIUM, R.string.settings_reasoning_medium, Icons.Rounded.SignalCellularAlt2Bar),
                        Triple(ReasoningEffortValues.HIGH, R.string.settings_reasoning_high, Icons.Rounded.SignalCellularAlt),
                        Triple(ReasoningEffortValues.EXTRA_HIGH, R.string.settings_reasoning_extra_high, Icons.Rounded.Bolt),
                    )
                    for ((value, labelRes, effortIcon) in effortOptions) {
                        LiquidGlassChip(
                            label = stringResource(labelRes),
                            selected = reasoningEffort == value,
                            leadingIcon = effortIcon,
                            compact = true,
                            onClick = {
                                reasoningEffort = value
                                onSave(buildEditedProfile(), null)
                            },
                        )
                    }
                }
            }
        }

        // 5. Models Section Card
        val enabledModelsCount = remember(models) { models.count { it.enabled } }
        val visibleModels = remember(models, modelSearch) {
            val q = modelSearch.trim().lowercase()
            if (q.isEmpty()) models else models.filter {
                it.id.lowercase().contains(q) || it.displayName.lowercase().contains(q)
            }
        }

        HairlineCard(modifier = Modifier.fillMaxWidth()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(16.dp),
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
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.settings_provider_models),
                            style = MaterialTheme.typography.titleSmall,
                            color = colors.textPrimary,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        CapabilityBadge(
                            label = "$enabledModelsCount/${models.size}",
                            style = AdeCodeTextStyles.TabularCounter,
                            containerColor = colors.accentSubtle,
                            contentColor = colors.accent,
                            borderColor = colors.accent.copy(alpha = 0.28f),
                        )
                    }

                    LiquidGlassChip(
                        label = stringResource(R.string.settings_provider_add_model),
                        selected = true,
                        leadingIcon = Icons.Rounded.Add,
                        tone = GlassTone.Accent,
                        compact = true,
                        onClick = { showAddModelDialog = true },
                    )
                }

                if (models.size >= 5) {
                    LiquidGlassTextField(
                        value = modelSearch,
                        onValueChange = { modelSearch = it },
                        placeholder = stringResource(R.string.settings_models_search),
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.Search,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                        },
                        trailingIcon = if (modelSearch.isNotEmpty()) {
                            {
                                TactileIconButton(
                                    icon = Icons.Rounded.Close,
                                    contentDescription = stringResource(R.string.nav_close),
                                    onClick = { modelSearch = "" },
                                    tint = colors.textSecondary,
                                    iconSize = 16.dp,
                                )
                            }
                        } else {
                            null
                        },
                        singleLine = true,
                        shape = AdeRadii.Chip,
                        contentPadding = if (modelSearch.isNotEmpty()) {
                            PaddingValues(start = 13.dp, end = 4.dp, top = 4.dp, bottom = 4.dp)
                        } else {
                            PaddingValues(horizontal = 13.dp, vertical = 10.dp)
                        },
                        modifier = Modifier.fillMaxWidth(),
                    )
                }

                if (models.size > 1) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        LiquidGlassChip(
                            label = stringResource(R.string.settings_models_enable_all),
                            selected = false,
                            leadingIcon = Icons.Rounded.DoneAll,
                            compact = true,
                            onClick = {
                                val next = models.map { it.copy(enabled = true) }
                                models = next
                                onSave(buildEditedProfile().copy(models = next), null)
                            },
                        )
                        LiquidGlassChip(
                            label = stringResource(R.string.settings_models_disable_all),
                            selected = false,
                            leadingIcon = Icons.Rounded.RemoveDone,
                            compact = true,
                            onClick = {
                                val next = models.map { it.copy(enabled = false) }
                                models = next
                                onSave(buildEditedProfile().copy(models = next), null)
                            },
                        )
                    }
                }

                Column(modifier = Modifier.fillMaxWidth()) {
                    visibleModels.forEachIndexed { index, model ->
                        if (index > 0) {
                            GlassHairlineDivider(modifier = Modifier.padding(vertical = 4.dp))
                        }
                        val isCurrent = model.id == selectedModelId
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(AdeRadii.InnerCore)
                                .background(
                                    if (isCurrent) colors.accentSubtle else Color.Transparent,
                                    AdeRadii.InnerCore,
                                )
                                .border(
                                    width = if (isCurrent) 1.dp else 0.dp,
                                    color = if (isCurrent) colors.accent.copy(alpha = 0.35f) else Color.Transparent,
                                    shape = AdeRadii.InnerCore,
                                )
                                .clickable {
                                    val nextModels = if (model.enabled) {
                                        models
                                    } else {
                                        models.map { m -> if (m.id == model.id) m.copy(enabled = true) else m }
                                    }
                                    models = nextModels
                                    selectedModelId = model.id
                                    onSave(buildEditedProfile(overrideModels = nextModels, overrideSelected = model.id), null)
                                }
                                .padding(horizontal = 10.dp, vertical = 10.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(
                                modifier = Modifier
                                    .weight(1f)
                                    .padding(end = 10.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                ) {
                                    if (isCurrent) {
                                        Icon(
                                            imageVector = Icons.Rounded.CheckCircle,
                                            contentDescription = null,
                                            tint = colors.accent,
                                            modifier = Modifier.size(15.dp),
                                        )
                                    }
                                    Text(
                                        text = model.id,
                                        style = AdeCodeTextStyles.InlineCode,
                                        color = colors.textPrimary,
                                        maxLines = 1,
                                        softWrap = false,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }

                                Row(
                                    modifier = Modifier.horizontalScroll(rememberScrollState()),
                                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    CapabilityBadge(
                                        label = model.contextBadgeLabel(),
                                        style = AdeCodeTextStyles.TabularMetric,
                                        containerColor = colors.elevated,
                                        contentColor = colors.textSecondary,
                                        icon = Icons.Rounded.Memory,
                                    )
                                    if (model.supportsVision) {
                                        CapabilityBadge(
                                            label = stringResource(R.string.settings_provider_model_vision),
                                            containerColor = colors.tileTeal.copy(alpha = if (colors.isDark) 0.18f else 0.12f),
                                            contentColor = if (colors.isDark) colors.accentBlue else colors.tileTeal,
                                            borderColor = colors.tileTeal.copy(alpha = 0.32f),
                                            icon = Icons.Rounded.Visibility,
                                        )
                                    }
                                    if (model.supportsTools) {
                                        CapabilityBadge(
                                            label = stringResource(R.string.settings_provider_model_tools),
                                            containerColor = colors.tileEmerald.copy(alpha = if (colors.isDark) 0.18f else 0.12f),
                                            contentColor = colors.okText,
                                            borderColor = colors.tileEmerald.copy(alpha = 0.32f),
                                            icon = Icons.Rounded.Build,
                                        )
                                    }
                                }
                            }

                            Switch(
                                checked = model.enabled,
                                onCheckedChange = { checked ->
                                    val nextModels = models.map { m ->
                                        if (m.id == model.id) m.copy(enabled = checked) else m
                                    }
                                    val nextSelected = resolveActiveModelId(selectedModelId, nextModels)
                                    models = nextModels
                                    selectedModelId = nextSelected
                                    onSave(buildEditedProfile(overrideModels = nextModels, overrideSelected = nextSelected), null)
                                },
                                colors = glassSwitchColors(),
                            )
                        }
                    }
                }
            }
        }

        // 6. Delete Action
        LiquidGlassButton(
            onClick = { showDeleteConfirm = true },
            style = GlassButtonStyle.Danger,
            shape = AdeRadii.Chip,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Icon(
                imageVector = Icons.Rounded.DeleteOutline,
                contentDescription = null,
                modifier = Modifier.size(17.dp),
            )
            Spacer(modifier = Modifier.width(6.dp))
            Text(
                text = stringResource(R.string.settings_provider_delete),
                style = MaterialTheme.typography.labelLarge,
            )
        }

        Spacer(modifier = Modifier.height(12.dp))
    }

    if (showAddModelDialog) {
        AddModelDialog(
            onDismiss = { showAddModelDialog = false },
            onAdd = { spec ->
                val nextModels = models + spec
                models = nextModels
                selectedModelId = spec.id
                onSave(buildEditedProfile().copy(models = nextModels, selectedModelId = spec.id), null)
                showAddModelDialog = false
            },
        )
    }

    if (showDeleteConfirm) {
        DeleteProviderConfirmDialog(
            onDismiss = { showDeleteConfirm = false },
            onConfirm = {
                showDeleteConfirm = false
                onDelete(profile)
            },
        )
    }
}

@Composable
private fun AddProviderCatalogDialog(
    presets: List<ProviderPresetItem>,
    onDismiss: () -> Unit,
    onSelectPreset: (ProviderPresetItem) -> Unit,
    onCreateCustom: (String) -> Unit,
) {
    val colors = AdeTheme.colors
    var search by rememberSaveable { mutableStateOf("") }
    val filtered = remember(search, presets) {
        val q = search.trim().lowercase()
        if (q.isEmpty()) presets
        else presets.filter {
            it.displayName.lowercase().contains(q) ||
                it.presetId.lowercase().contains(q) ||
                it.defaultBaseUrl.lowercase().contains(q)
        }
    }
    val grouped = remember(filtered) {
        ProviderGroup.entries.mapNotNull { group ->
            val items = filtered.filter { it.group == group }
            if (items.isEmpty()) null else group to items
        }
    }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            dismissOnBackPress = true,
            usePlatformDefaultWidth = false,
        ),
    ) {
        LiquidGlassSurface(
            shape = AdeRadii.Dialog,
            thickness = GlassThickness.UltraThick,
            shadowElevation = 18.dp,
            refractedSheen = true,
            modifier = Modifier
                .fillMaxWidth(0.94f)
                .widthIn(max = 720.dp)
                .fillMaxHeight(0.86f),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .background(colors.canvasElevated.copy(alpha = if (colors.isDark) 0.94f else 0.96f)),
            ) {
                // Modal Header
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(start = 16.dp, end = 10.dp, top = 12.dp, bottom = 10.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        AppleIconTile(
                            icon = Icons.Rounded.AutoAwesome,
                            tileColor = colors.tileEmerald,
                            size = 30.dp,
                            iconSize = 17.dp,
                        )
                        Text(
                            text = stringResource(R.string.settings_add_provider),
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

                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    // Live preset search (placeholder matches MainActivitySmokeTest hook)
                    LiquidGlassTextField(
                        value = search,
                        onValueChange = { search = it },
                        placeholder = stringResource(R.string.settings_search_presets),
                        leadingIcon = {
                            Icon(
                                imageVector = Icons.Rounded.Search,
                                contentDescription = null,
                                modifier = Modifier.size(18.dp),
                            )
                        },
                        trailingIcon = if (search.isNotEmpty()) {
                            {
                                TactileIconButton(
                                    icon = Icons.Rounded.Close,
                                    contentDescription = stringResource(R.string.nav_close),
                                    onClick = { search = "" },
                                    tint = colors.textSecondary,
                                    iconSize = 16.dp,
                                )
                            }
                        } else {
                            null
                        },
                        singleLine = true,
                        shape = AdeRadii.Chip,
                        contentPadding = if (search.isNotEmpty()) {
                            PaddingValues(start = 13.dp, end = 4.dp, top = 4.dp, bottom = 4.dp)
                        } else {
                            PaddingValues(horizontal = 13.dp, vertical = 10.dp)
                        },
                        modifier = Modifier.fillMaxWidth(),
                    )

                    // Create Custom Provider Tinted Glass Card
                    LiquidGlassSurface(
                        shape = AdeRadii.Card,
                        thickness = GlassThickness.Thin,
                        tone = GlassTone.Accent,
                        onClick = { onCreateCustom(search.trim()) },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            AppleIconTile(
                                icon = Icons.Rounded.Add,
                                tileColor = colors.tileEmerald,
                                size = 30.dp,
                                iconSize = 17.dp,
                            )
                            Text(
                                text = stringResource(R.string.settings_create_custom_provider),
                                style = MaterialTheme.typography.titleSmall,
                                color = colors.textPrimary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                                contentDescription = null,
                                tint = colors.accent,
                                modifier = Modifier.size(18.dp),
                            )
                        }
                    }

                    // Grouped 37-Preset Catalog (2-column grid on tablet, stacked cards on phone)
                    BoxWithConstraints(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxWidth(),
                    ) {
                        val useTwoColumns = maxWidth >= 520.dp
                        LazyColumn(
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(bottom = 8.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            for ((group, groupItems) in grouped) {
                                item(key = "header_${group.key}") {
                                    Row(
                                        modifier = Modifier
                                            .fillMaxWidth()
                                            .padding(top = 6.dp, bottom = 2.dp),
                                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        Text(
                                            text = providerGroupLabel(group),
                                            style = MaterialTheme.typography.titleSmall,
                                            color = colors.accent,
                                            maxLines = 1,
                                            softWrap = false,
                                            overflow = TextOverflow.Ellipsis,
                                            modifier = Modifier.weight(1f),
                                        )
                                        CapabilityBadge(
                                            label = groupItems.size.toString(),
                                            style = AdeCodeTextStyles.TabularCounter,
                                            containerColor = colors.elevated,
                                            contentColor = colors.textMuted,
                                        )
                                    }
                                }

                                if (useTwoColumns) {
                                    val chunked = groupItems.chunked(2)
                                    items(
                                        items = chunked,
                                        key = { row -> row.joinToString("_") { it.presetId } },
                                    ) { row ->
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                                        ) {
                                            PresetCatalogCard(
                                                preset = row[0],
                                                onClick = { onSelectPreset(row[0]) },
                                                modifier = Modifier.weight(1f),
                                            )
                                            if (row.size > 1) {
                                                PresetCatalogCard(
                                                    preset = row[1],
                                                    onClick = { onSelectPreset(row[1]) },
                                                    modifier = Modifier.weight(1f),
                                                )
                                            } else {
                                                Spacer(modifier = Modifier.weight(1f))
                                            }
                                        }
                                    }
                                } else {
                                    items(groupItems, key = { it.presetId }) { preset ->
                                        PresetCatalogCard(
                                            preset = preset,
                                            onClick = { onSelectPreset(preset) },
                                            modifier = Modifier.fillMaxWidth(),
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun PresetCatalogCard(
    preset: ProviderPresetItem,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    LiquidGlassSurface(
        modifier = modifier,
        shape = AdeRadii.Card,
        thickness = GlassThickness.Regular,
        refractedSheen = false,
        onClick = onClick,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ProviderMonogramBadge(
                name = preset.displayName,
                size = 36.dp,
            )
            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                Text(
                    text = preset.displayName,
                    style = MaterialTheme.typography.titleSmall,
                    color = colors.textPrimary,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = preset.defaultBaseUrl,
                    style = AdeCodeTextStyles.TabularMetric,
                    color = colors.textMuted,
                    maxLines = 1,
                    softWrap = false,
                    overflow = TextOverflow.Ellipsis,
                )
                CapabilityBadge(
                    label = apiFormatLabel(preset.apiFormat),
                    containerColor = colors.elevated,
                    contentColor = colors.textSecondary,
                    icon = Icons.Rounded.Api,
                )
            }
            Icon(
                imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                contentDescription = null,
                tint = colors.textMuted,
                modifier = Modifier.size(18.dp),
            )
        }
    }
}

@Composable
private fun AddModelDialog(
    onDismiss: () -> Unit,
    onAdd: (ModelSpec) -> Unit,
) {
    val colors = AdeTheme.colors
    var modelId by remember { mutableStateOf("") }
    var contextText by remember { mutableStateOf("200000") }
    var vision by remember { mutableStateOf(true) }
    var tools by remember { mutableStateOf(true) }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            dismissOnBackPress = true,
            usePlatformDefaultWidth = false,
        ),
    ) {
        LiquidGlassSurface(
            shape = AdeRadii.Dialog,
            thickness = GlassThickness.UltraThick,
            shadowElevation = 16.dp,
            modifier = Modifier
                .fillMaxWidth(0.92f)
                .widthIn(max = 460.dp),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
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
                            icon = Icons.Rounded.Memory,
                            tileColor = colors.tileIndigo,
                            size = 30.dp,
                            iconSize = 17.dp,
                        )
                        Text(
                            text = stringResource(R.string.settings_provider_add_model),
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

                LiquidGlassTextField(
                    value = modelId,
                    onValueChange = { modelId = it },
                    label = stringResource(R.string.settings_provider_model_id),
                    textStyle = AdeCodeTextStyles.InlineCode,
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                LiquidGlassTextField(
                    value = contextText,
                    onValueChange = { contextText = it.filter(Char::isDigit) },
                    label = stringResource(R.string.settings_provider_model_context),
                    textStyle = AdeCodeTextStyles.TabularMetric,
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth(),
                )

                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    LiquidGlassChip(
                        label = stringResource(R.string.settings_provider_model_vision),
                        selected = vision,
                        leadingIcon = Icons.Rounded.Visibility,
                        tone = if (vision) GlassTone.Info else GlassTone.Neutral,
                        onClick = { vision = !vision },
                    )
                    LiquidGlassChip(
                        label = stringResource(R.string.settings_provider_model_tools),
                        selected = tools,
                        leadingIcon = Icons.Rounded.Build,
                        tone = if (tools) GlassTone.Accent else GlassTone.Neutral,
                        onClick = { tools = !tools },
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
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
                            val id = modelId.trim()
                            if (id.isNotEmpty()) {
                                onAdd(
                                    ModelSpec(
                                        id = id,
                                        displayName = id,
                                        contextWindow = contextText.toLongOrNull()?.coerceAtLeast(4096L) ?: 200_000L,
                                        supportsVision = vision,
                                        supportsTools = tools,
                                    ),
                                )
                            }
                        },
                        enabled = modelId.isNotBlank(),
                        style = GlassButtonStyle.Primary,
                        shape = AdeRadii.Chip,
                        minHeight = 44.dp,
                        modifier = Modifier.weight(1f),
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
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun DeleteProviderConfirmDialog(
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    val colors = AdeTheme.colors
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(
            dismissOnBackPress = true,
            usePlatformDefaultWidth = false,
        ),
    ) {
        LiquidGlassSurface(
            shape = AdeRadii.Dialog,
            thickness = GlassThickness.UltraThick,
            tone = GlassTone.Danger,
            shadowElevation = 16.dp,
            modifier = Modifier
                .fillMaxWidth(0.90f)
                .widthIn(max = 420.dp),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.DeleteOutline,
                        tileColor = colors.tileCoral,
                        size = 32.dp,
                        iconSize = 18.dp,
                    )
                    Text(
                        text = stringResource(R.string.settings_provider_delete_confirm_title),
                        style = MaterialTheme.typography.titleMedium,
                        color = colors.textPrimary,
                    )
                }

                Text(
                    text = stringResource(R.string.settings_provider_delete_confirm_body),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                )

                Row(
                    modifier = Modifier.fillMaxWidth(),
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
                        onClick = onConfirm,
                        style = GlassButtonStyle.Danger,
                        shape = AdeRadii.Chip,
                        minHeight = 44.dp,
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.DeleteOutline,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(5.dp))
                        Text(
                            text = stringResource(R.string.settings_provider_delete),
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
private fun EmptyProviderPlaceholder(
    onAddProvider: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    Box(
        modifier = modifier.padding(24.dp),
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
                    icon = Icons.Rounded.AutoAwesome,
                    tileColor = colors.tileEmerald,
                    size = 44.dp,
                    iconSize = 24.dp,
                )
                Text(
                    text = stringResource(R.string.settings_provider_empty),
                    style = MaterialTheme.typography.bodyMedium,
                    color = colors.textSecondary,
                    textAlign = TextAlign.Center,
                )
                LiquidGlassButton(
                    onClick = onAddProvider,
                    style = GlassButtonStyle.Primary,
                    shape = AdeRadii.Chip,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Add,
                        contentDescription = null,
                        modifier = Modifier.size(17.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(
                        text = stringResource(R.string.settings_add_provider),
                        style = MaterialTheme.typography.labelLarge,
                    )
                }
            }
        }
    }
}

@Composable
private fun glassSwitchColors(): SwitchColors {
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

private fun extractHostSubtitle(baseUrl: String): String {
    val trimmed = baseUrl.trim()
    if (trimmed.isEmpty()) return ""
    val host = runCatching { Uri.parse(trimmed).host }.getOrNull()
    return if (!host.isNullOrBlank()) host else trimmed
}

@Composable
private fun apiFormatLabel(format: ApiFormatOption): String = when (format) {
    ApiFormatOption.ANTHROPIC_MESSAGES -> stringResource(R.string.api_format_anthropic_messages)
    ApiFormatOption.OPENAI_CHAT_COMPLETIONS -> stringResource(R.string.api_format_openai_chat)
    ApiFormatOption.OPENAI_RESPONSES -> stringResource(R.string.api_format_openai_responses)
    ApiFormatOption.GOOGLE_GENERATIVE_AI -> stringResource(R.string.api_format_google_genai)
    ApiFormatOption.GOOGLE_INTERACTIONS -> stringResource(R.string.api_format_google_interactions)
}

@Composable
private fun providerGroupLabel(group: ProviderGroup): String = when (group) {
    ProviderGroup.ZHIPU -> stringResource(R.string.settings_group_zhipu)
    ProviderGroup.GLOBAL -> stringResource(R.string.settings_group_global)
    ProviderGroup.OPENCODE -> stringResource(R.string.settings_group_opencode)
    ProviderGroup.OTHER -> stringResource(R.string.settings_group_other)
}
