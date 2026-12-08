package dev.androidcode.app.presentation.panels

import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import dev.androidcode.app.R
import dev.androidcode.app.designsystem.AdeCodeTextStyles
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.CapabilityBadge
import dev.androidcode.app.designsystem.HairlineCard
import dev.androidcode.app.designsystem.TactileIconButton
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.RuntimePackItem
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.flavor.FlavorCapabilities

@Composable
private fun PanelShell(
    title: String,
    onClose: () -> Unit,
    trailing: (@Composable () -> Unit)? = null,
    content: @Composable () -> Unit,
) {
    Surface(
        color = AdeTheme.colors.canvas,
        modifier = Modifier.fillMaxSize(),
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(AdeTheme.colors.surface)
                    .padding(horizontal = 8.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.weight(1f),
                ) {
                    TactileIconButton(
                        icon = Icons.AutoMirrored.Rounded.ArrowBack,
                        contentDescription = stringResource(R.string.nav_back),
                        onClick = onClose,
                    )
                    Text(
                        text = title,
                        style = MaterialTheme.typography.titleLarge,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                trailing?.invoke()
            }
            HorizontalDivider(color = AdeTheme.colors.hairlineBorder)
            content()
        }
    }
}

@Composable
fun OnboardingOverlay(
    onOpenProviders: () -> Unit,
    onOpenPacks: () -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    PanelShell(
        title = stringResource(R.string.onboarding_title),
        onClose = onDismiss,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = stringResource(R.string.onboarding_subtitle),
                style = MaterialTheme.typography.bodyMedium,
                color = AdeTheme.colors.textMuted,
            )

            HairlineCard(containerColor = AdeTheme.colors.surface) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = stringResource(R.string.onboarding_step1_title),
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Text(
                        text = stringResource(R.string.onboarding_step1_body),
                        style = MaterialTheme.typography.bodySmall,
                        color = AdeTheme.colors.textMuted,
                    )
                    OutlinedButton(
                        onClick = onOpenProviders,
                        shape = AdeRadii.InnerControl,
                    ) {
                        Text(stringResource(R.string.onboarding_step1_action))
                    }
                }
            }

            if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                HairlineCard(containerColor = AdeTheme.colors.surface) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.onboarding_step2_title),
                            style = MaterialTheme.typography.titleMedium,
                        )
                        Text(
                            text = stringResource(R.string.onboarding_step2_body),
                            style = MaterialTheme.typography.bodySmall,
                            color = AdeTheme.colors.textMuted,
                        )
                        OutlinedButton(
                            onClick = onOpenPacks,
                            shape = AdeRadii.InnerControl,
                        ) {
                            Text(stringResource(R.string.onboarding_step2_action))
                        }
                    }
                }
            }

            HairlineCard(containerColor = AdeTheme.colors.surface) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = stringResource(R.string.onboarding_step3_title),
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Text(
                        text = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                            stringResource(R.string.onboarding_step3_api33_body)
                        } else {
                            stringResource(R.string.onboarding_step3_api32_body)
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = AdeTheme.colors.textMuted,
                    )
                    Text(
                        text = stringResource(FlavorCapabilities.oemBatteryTipStringRes()),
                        style = MaterialTheme.typography.bodySmall,
                        color = AdeTheme.colors.amber,
                    )
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        OutlinedButton(
                            onClick = {
                                runCatching {
                                    context.startActivity(
                                        Intent(Settings.ACTION_APPLICATION_DEVELOPMENT_SETTINGS).addFlags(
                                            Intent.FLAG_ACTIVITY_NEW_TASK,
                                        ),
                                    )
                                }
                            },
                            shape = AdeRadii.InnerControl,
                        ) {
                            Text(stringResource(R.string.terminal_phantom_open_settings))
                        }
                    }
                }
            }

            Button(
                onClick = onDismiss,
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(stringResource(R.string.onboarding_dismiss))
            }
        }
    }
}

@Composable
fun RuntimePacksOverlay(
    packs: List<RuntimePackItem>,
    onInstallPack: (String) -> Unit,
    onClose: () -> Unit,
) {
    PanelShell(
        title = stringResource(R.string.packs_title),
        onClose = onClose,
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                Text(
                    text = if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                        stringResource(R.string.packs_subtitle)
                    } else {
                        stringResource(R.string.packs_play_notice)
                    },
                    style = MaterialTheme.typography.bodyMedium,
                    color = AdeTheme.colors.textMuted,
                )
            }

            items(packs, key = { it.packName }) { pack ->
                val desc = when (pack.packName) {
                    "base" -> stringResource(R.string.packs_desc_base)
                    "node" -> stringResource(R.string.packs_desc_node)
                    "python" -> stringResource(R.string.packs_desc_python)
                    else -> pack.packName
                }
                val isInstalled = pack.installState == "installed"
                val isInstalling = pack.installState == "installing"

                HairlineCard(containerColor = AdeTheme.colors.surface) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = "${pack.packName} · v${pack.version}",
                                    style = AdeCodeTextStyles.InlineCode,
                                    color = MaterialTheme.colorScheme.onSurface,
                                )
                                Text(
                                    text = pack.abi,
                                    style = AdeCodeTextStyles.TabularMetric,
                                    color = AdeTheme.colors.textMuted,
                                )
                            }
                            if (pack.signatureVerified) {
                                Row(
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    Icon(
                                        imageVector = Icons.Rounded.VerifiedUser,
                                        contentDescription = null,
                                        tint = AdeTheme.colors.emerald,
                                        modifier = Modifier.size(16.dp),
                                    )
                                    CapabilityBadge(
                                        label = stringResource(R.string.packs_verified_badge),
                                        containerColor = AdeTheme.colors.emeraldContainer,
                                        contentColor = AdeTheme.colors.emerald,
                                    )
                                }
                            } else {
                                CapabilityBadge(
                                    label = if (isInstalled) {
                                        stringResource(R.string.packs_installed)
                                    } else {
                                        stringResource(R.string.packs_not_installed)
                                    },
                                )
                            }
                        }

                        Text(
                            text = desc,
                            style = MaterialTheme.typography.bodySmall,
                            color = AdeTheme.colors.textMuted,
                        )

                        if (isInstalling) {
                            val progress = if (pack.bytesTotal > 0L) {
                                (pack.bytesDone.toFloat() / pack.bytesTotal.toFloat()).coerceIn(0f, 1f)
                            } else {
                                0f
                            }
                            LinearProgressIndicator(
                                progress = { progress },
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Text(
                                text = "${pack.stage} · ${pack.bytesDone / 1024} / ${pack.bytesTotal / 1024} KB",
                                style = AdeCodeTextStyles.TabularMetric,
                                color = AdeTheme.colors.accentBlue,
                            )
                        }

                        if (pack.errorMessage.isNotBlank()) {
                            Text(
                                text = pack.errorMessage,
                                style = MaterialTheme.typography.bodySmall,
                                color = AdeTheme.colors.coral,
                            )
                        }

                        if (FlavorCapabilities.SUPPORTS_LOCAL_RUNTIME_PACKS) {
                            Button(
                                onClick = { onInstallPack(pack.packName) },
                                enabled = !isInstalling,
                                shape = AdeRadii.InnerControl,
                            ) {
                                Text(
                                    if (isInstalled) stringResource(R.string.packs_reinstall)
                                    else stringResource(R.string.packs_install),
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
fun SkillsOverlay(
    skills: List<SkillCatalogItem>,
    onClose: () -> Unit,
) {
    PanelShell(
        title = stringResource(R.string.skills_title),
        onClose = onClose,
    ) {
        if (skills.isEmpty()) {
            Column(modifier = Modifier.padding(20.dp)) {
                Text(
                    text = stringResource(R.string.skills_empty),
                    style = MaterialTheme.typography.bodyMedium,
                    color = AdeTheme.colors.textMuted,
                )
            }
        } else {
            LazyColumn(
                contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(skills, key = { it.path.ifBlank { it.name } }) { skill ->
                    HairlineCard(containerColor = AdeTheme.colors.surface) {
                        Column(
                            modifier = Modifier.padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = skill.name,
                                    style = MaterialTheme.typography.titleMedium,
                                )
                                CapabilityBadge(
                                    label = if (skill.active) {
                                        stringResource(R.string.skills_active)
                                    } else {
                                        stringResource(R.string.skills_inactive)
                                    },
                                    containerColor = if (skill.active) AdeTheme.colors.emeraldContainer else AdeTheme.colors.elevated,
                                    contentColor = if (skill.active) AdeTheme.colors.emerald else AdeTheme.colors.textMuted,
                                )
                            }
                            Text(
                                text = skill.description,
                                style = MaterialTheme.typography.bodySmall,
                                color = AdeTheme.colors.textMuted,
                            )
                            Text(
                                text = skill.path,
                                style = AdeCodeTextStyles.TabularMetric,
                                color = AdeTheme.colors.accentBlue,
                            )
                        }
                    }
                }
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
    var showAddDialog by rememberSaveable { mutableStateOf(false) }

    PanelShell(
        title = stringResource(R.string.mcp_title),
        onClose = onClose,
        trailing = {
            Button(
                onClick = { showAddDialog = true },
                shape = AdeRadii.InnerControl,
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
            ) {
                Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(modifier = Modifier.width(4.dp))
                Text(stringResource(R.string.mcp_add_server))
            }
        },
    ) {
        if (servers.isEmpty()) {
            Column(modifier = Modifier.padding(20.dp)) {
                Text(
                    text = stringResource(R.string.mcp_empty),
                    style = MaterialTheme.typography.bodyMedium,
                    color = AdeTheme.colors.textMuted,
                )
            }
        } else {
            LazyColumn(
                contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(servers, key = { it.id }) { srv ->
                    HairlineCard(containerColor = AdeTheme.colors.surface) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(14.dp),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(
                                modifier = Modifier.weight(1f),
                                verticalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                Text(srv.name, style = MaterialTheme.typography.titleMedium)
                                Text(
                                    text = srv.commandOrUrl,
                                    style = AdeCodeTextStyles.InlineCode,
                                    color = AdeTheme.colors.textMuted,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                    CapabilityBadge(label = srv.transport)
                                    if (srv.status.isNotBlank()) {
                                        CapabilityBadge(label = srv.status)
                                    }
                                }
                            }
                            Switch(
                                checked = srv.enabled,
                                onCheckedChange = { checked ->
                                    onSaveServer(srv.copy(enabled = checked))
                                },
                            )
                        }
                    }
                }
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
    var name by remember { mutableStateOf("") }
    var transport by remember { mutableStateOf("stdio") }
    var commandOrUrl by remember { mutableStateOf("") }
    var argsText by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        shape = AdeRadii.Dialog,
        containerColor = AdeTheme.colors.surface,
        title = { Text(stringResource(R.string.mcp_add_server)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it },
                    label = { Text(stringResource(R.string.mcp_name_label)) },
                    singleLine = true,
                    shape = AdeRadii.Card,
                    modifier = Modifier.fillMaxWidth(),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(
                        selected = transport == "stdio",
                        onClick = { transport = "stdio" },
                        label = { Text(stringResource(R.string.mcp_transport_stdio)) },
                    )
                    FilterChip(
                        selected = transport == "streamable_http",
                        onClick = { transport = "streamable_http" },
                        label = { Text(stringResource(R.string.mcp_transport_http)) },
                    )
                }
                OutlinedTextField(
                    value = commandOrUrl,
                    onValueChange = { commandOrUrl = it },
                    label = { Text(stringResource(R.string.mcp_command_label)) },
                    singleLine = true,
                    shape = AdeRadii.Card,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = argsText,
                    onValueChange = { argsText = it },
                    label = { Text(stringResource(R.string.mcp_args_label)) },
                    singleLine = true,
                    shape = AdeRadii.Card,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            Button(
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
                shape = AdeRadii.InnerControl,
            ) {
                Text(stringResource(R.string.action_save))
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
fun MemoryBrowserOverlay(
    notes: List<MemoryNoteItem>,
    onSearch: (String) -> Unit,
    onSaveNote: (category: String, title: String, content: String) -> Unit,
    onClose: () -> Unit,
) {
    var query by rememberSaveable { mutableStateOf("") }
    var showAddDialog by rememberSaveable { mutableStateOf(false) }

    PanelShell(
        title = stringResource(R.string.memory_title),
        onClose = onClose,
        trailing = {
            Button(
                onClick = { showAddDialog = true },
                shape = AdeRadii.InnerControl,
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
            ) {
                Icon(Icons.Rounded.Add, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(modifier = Modifier.width(4.dp))
                Text(stringResource(R.string.memory_add))
            }
        },
    ) {
        Column(
            modifier = Modifier.fillMaxSize().padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            OutlinedTextField(
                value = query,
                onValueChange = {
                    query = it
                    onSearch(it)
                },
                placeholder = { Text(stringResource(R.string.memory_search_placeholder)) },
                singleLine = true,
                shape = AdeRadii.Card,
                modifier = Modifier.fillMaxWidth(),
            )
            if (notes.isEmpty()) {
                Text(
                    text = stringResource(R.string.memory_empty),
                    style = MaterialTheme.typography.bodyMedium,
                    color = AdeTheme.colors.textMuted,
                )
            } else {
                LazyColumn(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    items(notes, key = { it.id }) { note ->
                        HairlineCard(containerColor = AdeTheme.colors.surface) {
                            Column(
                                modifier = Modifier.padding(14.dp),
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Row(
                                    modifier = Modifier.fillMaxWidth(),
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                ) {
                                    Text(note.title, style = MaterialTheme.typography.titleSmall)
                                    CapabilityBadge(label = note.category)
                                }
                                Text(
                                    text = note.content,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = AdeTheme.colors.textMuted,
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
    var category by remember { mutableStateOf("lesson") }
    var title by remember { mutableStateOf("") }
    var content by remember { mutableStateOf("") }
    val categories = listOf(
        "lesson" to R.string.memory_category_lesson,
        "fact" to R.string.memory_category_fact,
        "preference" to R.string.memory_category_preference,
        "pitfall" to R.string.memory_category_pitfall,
    )

    AlertDialog(
        onDismissRequest = onDismiss,
        shape = AdeRadii.Dialog,
        containerColor = AdeTheme.colors.surface,
        title = { Text(stringResource(R.string.memory_add)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    for ((key, resId) in categories) {
                        FilterChip(
                            selected = category == key,
                            onClick = { category = key },
                            label = { Text(stringResource(resId), style = MaterialTheme.typography.labelSmall) },
                        )
                    }
                }
                OutlinedTextField(
                    value = title,
                    onValueChange = { title = it },
                    label = { Text(stringResource(R.string.memory_title_label)) },
                    singleLine = true,
                    shape = AdeRadii.Card,
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedTextField(
                    value = content,
                    onValueChange = { content = it },
                    label = { Text(stringResource(R.string.memory_content_label)) },
                    minLines = 3,
                    shape = AdeRadii.Card,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            Button(
                onClick = { onSave(category, title, content) },
                enabled = title.isNotBlank() && content.isNotBlank(),
                shape = AdeRadii.InnerControl,
            ) {
                Text(stringResource(R.string.action_save))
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
fun LicensesOverlay(onClose: () -> Unit) {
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
    ) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            item {
                Text(
                    text = stringResource(R.string.licenses_intro),
                    style = MaterialTheme.typography.bodyMedium,
                    color = AdeTheme.colors.textMuted,
                )
            }
            items(entries) { resId ->
                HairlineCard(containerColor = AdeTheme.colors.surface) {
                    Text(
                        text = stringResource(resId),
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.padding(14.dp),
                    )
                }
            }
        }
    }
}
