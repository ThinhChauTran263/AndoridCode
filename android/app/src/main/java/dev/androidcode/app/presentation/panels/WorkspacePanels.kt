package dev.androidcode.app.presentation.panels

import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Cloud
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.DataObject
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Gavel
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Inventory2
import androidx.compose.material.icons.rounded.Lightbulb
import androidx.compose.material.icons.rounded.Psychology
import androidx.compose.material.icons.rounded.RocketLaunch
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Terminal
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Verified
import androidx.compose.material.icons.rounded.VerifiedUser
import androidx.compose.material.icons.rounded.WarningAmber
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
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.RuntimePackItem
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.flavor.FlavorCapabilities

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
                                overflow = TextOverflow.Ellipsis,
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
                            text = stringResource(R.string.onboarding_step1_title),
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
                                text = stringResource(R.string.onboarding_step2_title),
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
                            text = stringResource(R.string.onboarding_step3_title),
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
                Text(
                    text = stringResource(R.string.onboarding_dismiss),
                    style = MaterialTheme.typography.titleSmall,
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
                                minHeight = 40.dp,
                            ) {
                                Text(
                                    text = if (isInstalled) {
                                        stringResource(R.string.packs_reinstall)
                                    } else {
                                        stringResource(R.string.packs_install)
                                    },
                                    style = MaterialTheme.typography.labelLarge,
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
                    text = stringResource(R.string.mcp_add_server),
                    style = MaterialTheme.typography.labelLarge,
                    maxLines = 1,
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
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(
                            text = stringResource(R.string.action_cancel),
                            style = MaterialTheme.typography.labelLarge,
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
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(
                            text = stringResource(R.string.action_save),
                            style = MaterialTheme.typography.labelLarge,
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
        "lesson" to R.string.memory_category_lesson,
        "fact" to R.string.memory_category_fact,
        "preference" to R.string.memory_category_preference,
        "pitfall" to R.string.memory_category_pitfall,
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
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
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
                    for ((key, resId) in categories) {
                        LiquidGlassChip(
                            label = stringResource(resId),
                            selected = category == key,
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
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(
                            text = stringResource(R.string.action_cancel),
                            style = MaterialTheme.typography.labelLarge,
                        )
                    }
                    LiquidGlassButton(
                        onClick = { onSave(category, title.trim(), content.trim()) },
                        enabled = title.isNotBlank() && content.isNotBlank(),
                        style = GlassButtonStyle.Primary,
                        shape = AdeRadii.Chip,
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(
                            text = stringResource(R.string.action_save),
                            style = MaterialTheme.typography.labelLarge,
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
