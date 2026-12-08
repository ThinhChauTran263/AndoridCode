package dev.androidcode.app.presentation.settings

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.NetworkCheck
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuAnchorType
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.HairlineCard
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
    onTestConnection: (ProviderProfileItem) -> Unit,
    modifier: Modifier = Modifier,
) {
    var showAddPresetModal by rememberSaveable { mutableStateOf(false) }
    var mobileShowingDetail by rememberSaveable { mutableStateOf(false) }

    BackHandler(enabled = mobileShowingDetail) {
        mobileShowingDetail = false
    }

    val selectedProfile = remember(state.providerProfiles, state.selectedProviderId) {
        state.providerProfiles.firstOrNull { it.id == state.selectedProviderId }
            ?: state.providerProfiles.firstOrNull()
    }
    val matchingPreset = remember(selectedProfile, state.providerPresets) {
        state.providerPresets.firstOrNull { it.presetId == selectedProfile?.presetId }
    }

    Surface(
        color = AdeTheme.colors.canvas,
        modifier = modifier.fillMaxSize(),
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            // Top bar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(AdeTheme.colors.surface)
                    .padding(horizontal = 8.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    TactileIconButton(
                        icon = Icons.AutoMirrored.Rounded.ArrowBack,
                        contentDescription = stringResource(R.string.nav_back),
                        onClick = {
                            if (mobileShowingDetail) {
                                mobileShowingDetail = false
                            } else {
                                onClose()
                            }
                        },
                    )
                    Text(
                        text = stringResource(R.string.settings_providers_title),
                        style = MaterialTheme.typography.titleLarge,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }

                Button(
                    onClick = { showAddPresetModal = true },
                    shape = AdeRadii.InnerControl,
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Add,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(stringResource(R.string.settings_add_provider))
                }
            }
            HorizontalDivider(color = AdeTheme.colors.hairlineBorder)

            BoxWithConstraints(modifier = Modifier.weight(1f).fillMaxWidth()) {
                val isWide = maxWidth >= 600.dp
                if (isWide) {
                    Row(modifier = Modifier.fillMaxSize()) {
                        ProviderListPane(
                            profiles = state.providerProfiles,
                            selectedId = selectedProfile?.id,
                            onSelect = { id -> onSelectProvider(id) },
                            onAddProvider = { showAddPresetModal = true },
                            modifier = Modifier
                                .width(260.dp)
                                .fillMaxHeight()
                                .background(AdeTheme.colors.surface),
                        )
                        Box(
                            modifier = Modifier
                                .width(1.dp)
                                .fillMaxHeight()
                                .background(AdeTheme.colors.hairlineBorder),
                        )
                        if (selectedProfile != null) {
                            ProviderDetailPane(
                                profile = selectedProfile,
                                docsUrl = matchingPreset?.docsUrl.orEmpty(),
                                isTesting = state.testingProviderId == selectedProfile.id,
                                testOutcome = state.providerTestOutcomes[selectedProfile.id],
                                onSave = onSaveProfile,
                                onDelete = onDeleteProfile,
                                onTest = onTestConnection,
                                modifier = Modifier.weight(1f).fillMaxHeight(),
                            )
                        } else {
                            EmptyProviderPlaceholder(
                                onAddProvider = { showAddPresetModal = true },
                                modifier = Modifier.weight(1f).fillMaxHeight(),
                            )
                        }
                    }
                } else {
                    if (mobileShowingDetail && selectedProfile != null) {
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
    onSelect: (String) -> Unit,
    onAddProvider: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (profiles.isEmpty()) {
        EmptyProviderPlaceholder(
            onAddProvider = onAddProvider,
            modifier = modifier,
        )
        return
    }
    LazyColumn(
        modifier = modifier,
        contentPadding = PaddingValues(12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(profiles, key = { it.id }) { profile ->
            val isSelected = profile.id == selectedId
            val dotColor = when (profile.statusDot) {
                ProviderHealthDot.READY -> AdeTheme.colors.emerald
                ProviderHealthDot.MISSING_KEY -> AdeTheme.colors.amber
                ProviderHealthDot.DISABLED -> AdeTheme.colors.textMuted
            }
            val border = if (isSelected) AdeTheme.colors.accentBlue else AdeTheme.colors.hairlineBorder
            val bg = if (isSelected) AdeTheme.colors.accentBlueContainer.copy(alpha = 0.45f) else AdeTheme.colors.surface

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .defaultMinSize(minHeight = 56.dp)
                    .clip(AdeRadii.Card)
                    .background(bg)
                    .border(1.dp, border, AdeRadii.Card)
                    .clickable { onSelect(profile.id) }
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ProviderMonogramBadge(name = profile.displayName, presetId = profile.presetId)
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = profile.displayName,
                        style = MaterialTheme.typography.titleSmall,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = profile.selectedModelId.ifBlank { profile.baseUrl },
                        style = AdeCodeTextStyles.TabularMetric,
                        color = AdeTheme.colors.textMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                StatusDot(color = dotColor, size = 10.dp)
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
    onTest: (ProviderProfileItem) -> Unit,
    modifier: Modifier = Modifier,
) {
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
        mutableStateOf(profile.extraHeaders[REASONING_EFFORT_HEADER].orEmpty())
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
        reasoningEffort = profile.extraHeaders[REASONING_EFFORT_HEADER].orEmpty()
    }

    fun buildEditedProfile(): ProviderProfileItem {
        val nextHeaders = profile.extraHeaders.toMutableMap()
        if (reasoningEffort.isBlank()) {
            nextHeaders.remove(REASONING_EFFORT_HEADER)
        } else {
            nextHeaders[REASONING_EFFORT_HEADER] = reasoningEffort
        }
        return profile.copy(
            displayName = name.trim().ifBlank { profile.displayName },
            enabled = enabled,
            baseUrl = baseUrl.trim(),
            apiFormat = apiFormat,
            models = models,
            selectedModelId = selectedModelId.ifBlank { models.firstOrNull { it.enabled }?.id.orEmpty() },
            extraHeaders = nextHeaders,
        )
    }

    Column(
        modifier = modifier
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        // Header + Enabled Switch
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.weight(1f),
            ) {
                val dot = when (profile.statusDot) {
                    ProviderHealthDot.READY -> AdeTheme.colors.emerald
                    ProviderHealthDot.MISSING_KEY -> AdeTheme.colors.amber
                    ProviderHealthDot.DISABLED -> AdeTheme.colors.textMuted
                }
                StatusDot(color = dot, size = 10.dp)
                Text(
                    text = name,
                    style = MaterialTheme.typography.titleLarge,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = stringResource(R.string.settings_provider_enabled),
                    style = MaterialTheme.typography.labelLarge,
                    color = AdeTheme.colors.textMuted,
                )
                Switch(
                    checked = enabled,
                    onCheckedChange = { enabled = it },
                )
            }
        }

        // Provider Name
        OutlinedTextField(
            value = name,
            onValueChange = { name = it },
            label = { Text(stringResource(R.string.settings_provider_name)) },
            singleLine = true,
            shape = AdeRadii.Card,
            modifier = Modifier.fillMaxWidth(),
        )

        // Base URL
        OutlinedTextField(
            value = baseUrl,
            onValueChange = { baseUrl = it },
            label = { Text(stringResource(R.string.settings_provider_base_url)) },
            textStyle = AdeCodeTextStyles.InlineCode,
            singleLine = true,
            shape = AdeRadii.Card,
            modifier = Modifier.fillMaxWidth(),
        )

        // 5 API Formats Dropdown
        ExposedDropdownMenuBox(
            expanded = formatDropdownExpanded,
            onExpandedChange = { formatDropdownExpanded = !formatDropdownExpanded },
        ) {
            OutlinedTextField(
                value = apiFormatLabel(apiFormat),
                onValueChange = {},
                readOnly = true,
                label = { Text(stringResource(R.string.settings_provider_api_format)) },
                trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = formatDropdownExpanded) },
                shape = AdeRadii.Card,
                modifier = Modifier
                    .menuAnchor(MenuAnchorType.PrimaryNotEditable)
                    .fillMaxWidth(),
            )
            ExposedDropdownMenu(
                expanded = formatDropdownExpanded,
                onDismissRequest = { formatDropdownExpanded = false },
            ) {
                for (option in ApiFormatOption.entries) {
                    DropdownMenuItem(
                        text = { Text(apiFormatLabel(option)) },
                        onClick = {
                            apiFormat = option
                            formatDropdownExpanded = false
                        },
                    )
                }
            }
        }

        // API Key (masked + visibility toggle + Get API key browser link)
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CapabilityBadge(
                    label = if (profile.hasSecretStored) {
                        stringResource(R.string.settings_provider_key_stored)
                    } else {
                        stringResource(R.string.settings_provider_key_missing)
                    },
                    containerColor = if (profile.hasSecretStored) AdeTheme.colors.emeraldContainer else AdeTheme.colors.amberContainer,
                    contentColor = if (profile.hasSecretStored) AdeTheme.colors.emerald else AdeTheme.colors.amber,
                )

                if (docsUrl.isNotBlank()) {
                    TextButton(
                        onClick = {
                            runCatching {
                                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(docsUrl)))
                            }
                        },
                    ) {
                        Text(stringResource(R.string.settings_provider_get_key))
                        Spacer(modifier = Modifier.width(4.dp))
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.OpenInNew,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            }

            OutlinedTextField(
                value = apiKeyDraft,
                onValueChange = { apiKeyDraft = it },
                label = { Text(stringResource(R.string.settings_provider_api_key)) },
                placeholder = { Text(stringResource(R.string.settings_provider_api_key_placeholder)) },
                singleLine = true,
                visualTransformation = if (showApiKey) VisualTransformation.None else PasswordVisualTransformation(),
                trailingIcon = {
                    TactileIconButton(
                        icon = if (showApiKey) Icons.Rounded.VisibilityOff else Icons.Rounded.Visibility,
                        contentDescription = stringResource(R.string.settings_provider_toggle_key_visibility),
                        onClick = { showApiKey = !showApiKey },
                    )
                },
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        // Reasoning Effort Selector
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(
                text = stringResource(R.string.settings_reasoning_effort),
                style = MaterialTheme.typography.labelLarge,
                color = AdeTheme.colors.textMuted,
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                val effortOptions = listOf(
                    "" to R.string.settings_reasoning_default,
                    "disabled" to R.string.settings_reasoning_disabled,
                    "low" to R.string.settings_reasoning_low,
                    "medium" to R.string.settings_reasoning_medium,
                    "high" to R.string.settings_reasoning_high,
                    "max" to R.string.settings_reasoning_max,
                )
                for ((value, labelRes) in effortOptions) {
                    FilterChip(
                        selected = reasoningEffort == value,
                        onClick = {
                            reasoningEffort = value
                            onSave(buildEditedProfile(), null)
                        },
                        label = { Text(stringResource(labelRes), style = MaterialTheme.typography.labelMedium) },
                    )
                }
            }
        }

        // Action Buttons: Save, Test Connection, Delete
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Button(
                onClick = {
                    val keyChars = apiKeyDraft.trim().takeIf { it.isNotEmpty() }?.toCharArray()
                    onSave(buildEditedProfile(), keyChars)
                    apiKeyDraft = ""
                    savedBanner = true
                },
                shape = AdeRadii.InnerControl,
                modifier = Modifier.weight(1f),
            ) {
                Text(stringResource(R.string.settings_provider_save))
            }

            OutlinedButton(
                onClick = {
                    val edited = buildEditedProfile()
                    val keyChars = apiKeyDraft.trim().takeIf { it.isNotEmpty() }?.toCharArray()
                    if (keyChars != null) {
                        onSave(edited, keyChars)
                        apiKeyDraft = ""
                    }
                    onTest(edited)
                },
                enabled = !isTesting,
                shape = AdeRadii.InnerControl,
                modifier = Modifier.weight(1f),
            ) {
                Icon(
                    imageVector = Icons.Rounded.NetworkCheck,
                    contentDescription = null,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(modifier = Modifier.width(6.dp))
                Text(
                    if (isTesting) stringResource(R.string.settings_provider_testing)
                    else stringResource(R.string.settings_provider_test_connection),
                )
            }
        }

        if (savedBanner) {
            Text(
                text = stringResource(R.string.settings_provider_saved),
                style = MaterialTheme.typography.labelMedium,
                color = AdeTheme.colors.emerald,
            )
        }

        testOutcome?.let { outcome ->
            val ok = outcome.ok
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(AdeRadii.InnerControl)
                    .background(if (ok) AdeTheme.colors.emeraldContainer else AdeTheme.colors.coralContainer)
                    .padding(10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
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
                    color = if (ok) AdeTheme.colors.emerald else AdeTheme.colors.coral,
                )
            }
        }

        HorizontalDivider(color = AdeTheme.colors.subtleBorder)

        // Models section
        SectionHeader(
            title = stringResource(R.string.settings_provider_models),
            trailing = {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (models.size > 1) {
                        TextButton(
                            onClick = {
                                val next = models.map { it.copy(enabled = true) }
                                models = next
                                onSave(buildEditedProfile().copy(models = next), null)
                            },
                            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 2.dp),
                        ) {
                            Text(stringResource(R.string.settings_models_enable_all), style = MaterialTheme.typography.labelSmall)
                        }
                        TextButton(
                            onClick = {
                                val next = models.map { it.copy(enabled = false) }
                                models = next
                                onSave(buildEditedProfile().copy(models = next), null)
                            },
                            contentPadding = PaddingValues(horizontal = 6.dp, vertical = 2.dp),
                        ) {
                            Text(stringResource(R.string.settings_models_disable_all), style = MaterialTheme.typography.labelSmall)
                        }
                    }
                    TextButton(onClick = { showAddModelDialog = true }) {
                        Icon(
                            imageVector = Icons.Rounded.Add,
                            contentDescription = null,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(modifier = Modifier.width(4.dp))
                        Text(stringResource(R.string.settings_provider_add_model))
                    }
                }
            },
        )

        if (models.size >= 5) {
            OutlinedTextField(
                value = modelSearch,
                onValueChange = { modelSearch = it },
                placeholder = { Text(stringResource(R.string.settings_models_search)) },
                singleLine = true,
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            )
        }

        val visibleModels = remember(models, modelSearch) {
            val q = modelSearch.trim().lowercase()
            if (q.isEmpty()) models else models.filter {
                it.id.lowercase().contains(q) || it.displayName.lowercase().contains(q)
            }
        }

        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (model in visibleModels) {
                val isCurrent = model.id == selectedModelId
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(AdeRadii.Card)
                        .background(if (isCurrent) AdeTheme.colors.accentBlueContainer.copy(alpha = 0.35f) else AdeTheme.colors.surface)
                        .border(
                            1.dp,
                            if (isCurrent) AdeTheme.colors.accentBlue else AdeTheme.colors.hairlineBorder,
                            AdeRadii.Card,
                        )
                        .clickable {
                            selectedModelId = model.id
                            onSave(buildEditedProfile().copy(selectedModelId = model.id), null)
                        }
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            if (isCurrent) {
                                Icon(
                                    imageVector = Icons.Rounded.CheckCircle,
                                    contentDescription = null,
                                    tint = AdeTheme.colors.accentBlue,
                                    modifier = Modifier.size(16.dp),
                                )
                            }
                            Text(
                                text = model.id,
                                style = AdeCodeTextStyles.InlineCode,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }

                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            CapabilityBadge(
                                label = model.contextBadgeLabel(),
                                style = AdeCodeTextStyles.TabularMetric,
                            )
                            if (model.supportsVision) {
                                CapabilityBadge(
                                    label = stringResource(R.string.settings_provider_model_vision),
                                    containerColor = AdeTheme.colors.accentBlueContainer,
                                    contentColor = AdeTheme.colors.accentBlue,
                                )
                            }
                            if (model.supportsTools) {
                                CapabilityBadge(
                                    label = stringResource(R.string.settings_provider_model_tools),
                                    containerColor = AdeTheme.colors.emeraldContainer,
                                    contentColor = AdeTheme.colors.emerald,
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
                            models = nextModels
                            onSave(buildEditedProfile().copy(models = nextModels), null)
                        },
                    )
                }
            }
        }

        // Delete button
        OutlinedButton(
            onClick = { showDeleteConfirm = true },
            shape = AdeRadii.InnerControl,
            colors = ButtonDefaults.outlinedButtonColors(contentColor = AdeTheme.colors.coral),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Icon(
                imageVector = Icons.Rounded.DeleteOutline,
                contentDescription = null,
                modifier = Modifier.size(18.dp),
            )
            Spacer(modifier = Modifier.width(6.dp))
            Text(stringResource(R.string.settings_provider_delete))
        }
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
        AlertDialog(
            onDismissRequest = { showDeleteConfirm = false },
            shape = AdeRadii.Dialog,
            containerColor = AdeTheme.colors.surface,
            title = { Text(stringResource(R.string.settings_provider_delete_confirm_title)) },
            text = { Text(stringResource(R.string.settings_provider_delete_confirm_body)) },
            confirmButton = {
                Button(
                    onClick = {
                        showDeleteConfirm = false
                        onDelete(profile)
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = AdeTheme.colors.coral),
                    shape = AdeRadii.InnerControl,
                ) {
                    Text(stringResource(R.string.settings_provider_delete))
                }
            },
            dismissButton = {
                TextButton(onClick = { showDeleteConfirm = false }) {
                    Text(stringResource(R.string.action_cancel))
                }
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

    AlertDialog(
        onDismissRequest = onDismiss,
        shape = AdeRadii.Dialog,
        containerColor = AdeTheme.colors.surface,
        title = {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(stringResource(R.string.settings_add_provider))
                TactileIconButton(
                    icon = Icons.Rounded.Close,
                    contentDescription = stringResource(R.string.nav_close),
                    onClick = onDismiss,
                )
            }
        },
        text = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 460.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                OutlinedTextField(
                    value = search,
                    onValueChange = { search = it },
                    placeholder = { Text(stringResource(R.string.settings_search_presets)) },
                    singleLine = true,
                    shape = AdeRadii.Card,
                    modifier = Modifier.fillMaxWidth(),
                )

                OutlinedButton(
                    onClick = { onCreateCustom(search.trim()) },
                    shape = AdeRadii.InnerControl,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Add,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(stringResource(R.string.settings_create_custom_provider))
                }

                LazyColumn(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    for ((group, items) in grouped) {
                        item(key = "header_${group.key}") {
                            Text(
                                text = providerGroupLabel(group),
                                style = MaterialTheme.typography.labelLarge,
                                color = AdeTheme.colors.accentBlue,
                                modifier = Modifier.padding(top = 6.dp),
                            )
                        }
                        items(items, key = { it.presetId }) { preset ->
                            HairlineCard(
                                containerColor = AdeTheme.colors.elevated,
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable { onSelectPreset(preset) },
                            ) {
                                Row(
                                    modifier = Modifier.padding(10.dp),
                                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    ProviderMonogramBadge(name = preset.displayName, presetId = preset.presetId)
                                    Column(
                                        modifier = Modifier.weight(1f),
                                        verticalArrangement = Arrangement.spacedBy(4.dp),
                                    ) {
                                        Text(
                                            text = preset.displayName,
                                            style = MaterialTheme.typography.titleSmall,
                                            color = MaterialTheme.colorScheme.onSurface,
                                        )
                                        Text(
                                            text = preset.defaultBaseUrl,
                                            style = AdeCodeTextStyles.TabularMetric,
                                            color = AdeTheme.colors.textMuted,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        CapabilityBadge(
                                            label = apiFormatLabel(preset.apiFormat),
                                            containerColor = AdeTheme.colors.surface,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {},
    )
}

@Composable
private fun AddModelDialog(
    onDismiss: () -> Unit,
    onAdd: (ModelSpec) -> Unit,
) {
    var modelId by remember { mutableStateOf("") }
    var contextText by remember { mutableStateOf("200000") }
    var vision by remember { mutableStateOf(true) }
    var tools by remember { mutableStateOf(true) }

    AlertDialog(
        onDismissRequest = onDismiss,
        shape = AdeRadii.Dialog,
        containerColor = AdeTheme.colors.surface,
        title = { Text(stringResource(R.string.settings_provider_add_model)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = modelId,
                    onValueChange = { modelId = it },
                    label = { Text(stringResource(R.string.settings_provider_model_id)) },
                    singleLine = true,
                    shape = AdeRadii.Card,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = contextText,
                    onValueChange = { contextText = it.filter(Char::isDigit) },
                    label = { Text(stringResource(R.string.settings_provider_model_context)) },
                    singleLine = true,
                    shape = AdeRadii.Card,
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = vision, onCheckedChange = { vision = it })
                    Text(stringResource(R.string.settings_provider_model_vision))
                    Spacer(modifier = Modifier.width(12.dp))
                    Checkbox(checked = tools, onCheckedChange = { tools = it })
                    Text(stringResource(R.string.settings_provider_model_tools))
                }
            }
        },
        confirmButton = {
            Button(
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
                shape = AdeRadii.InnerControl,
            ) {
                Text(stringResource(R.string.action_create))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}

@Composable
private fun EmptyProviderPlaceholder(
    onAddProvider: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier.padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        HairlineCard(
            containerColor = AdeTheme.colors.surface,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier.padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(
                    text = stringResource(R.string.settings_provider_empty),
                    style = MaterialTheme.typography.bodyMedium,
                    color = AdeTheme.colors.textMuted,
                )
                Button(
                    onClick = onAddProvider,
                    shape = AdeRadii.InnerControl,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Add,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(stringResource(R.string.settings_add_provider))
                }
            }
        }
    }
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
private fun ProviderMonogramBadge(
    name: String,
    presetId: String,
) {
    val label = remember(name, presetId) {
        val lower = presetId.lowercase()
        when {
            lower.contains("anthropic") -> "A\\"
            lower.contains("openai") -> "OA"
            lower.contains("gemini") || lower.contains("google") -> "G"
            lower.contains("zcode") || lower.contains("zai") || lower.contains("bigmodel") -> "Z"
            lower.contains("deepseek") -> "DS"
            lower.contains("kimi") -> "K"
            lower.contains("minimax") -> "MM"
            lower.contains("openrouter") -> "OR"
            lower.contains("xai") -> "xA"
            else -> name.trim().take(2).uppercase().ifBlank { "AI" }
        }
    }
    Box(
        modifier = Modifier
            .size(34.dp)
            .clip(AdeRadii.InnerControl)
            .background(AdeTheme.colors.accentBlueContainer)
            .border(1.dp, AdeTheme.colors.accentBlue.copy(alpha = 0.35f), AdeRadii.InnerControl),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            style = AdeCodeTextStyles.TabularCounter,
            color = AdeTheme.colors.accentBlue,
            maxLines = 1,
        )
    }
}

private const val REASONING_EFFORT_HEADER: String = "x-androidcode-reasoning-effort"

@Composable
private fun providerGroupLabel(group: ProviderGroup): String = when (group) {
    ProviderGroup.ZHIPU -> stringResource(R.string.settings_group_zhipu)
    ProviderGroup.GLOBAL -> stringResource(R.string.settings_group_global)
    ProviderGroup.OPENCODE -> stringResource(R.string.settings_group_opencode)
    ProviderGroup.OTHER -> stringResource(R.string.settings_group_other)
}
