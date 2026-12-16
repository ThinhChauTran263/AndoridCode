package dev.androidcode.avatars

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

/**
 * Interactive production Compose screen demonstrating live 60fps animated AndroidCode avatars:
 * - All 6 states (`idle`, `thinking`, `working`, `success`, `error`, `sleeping`) + `disabled`
 * - Evolution Levels 0..5 + Dust 0..2 + 3 live Medals
 * - Live gyroscope parallax ([rememberGyroParallax]) + Haptic feedback ([AvatarHapticEffect])
 * - Multi-size preview (16dp / 24dp / 32dp / 48dp / 96dp / 192dp)
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AvatarShowcaseScreen(
    modifier: Modifier = Modifier,
    darkTheme: Boolean = isSystemInDarkTheme(),
) {
    var selectedRole by remember { mutableStateOf("deployer") }
    var selectedState by remember { mutableStateOf(BotState.WORKING) }
    var disabled by remember { mutableStateOf(false) }
    var reduceMotion by remember { mutableStateOf(false) }
    var level by remember { mutableIntStateOf(3) }
    var dustDays by remember { mutableIntStateOf(0) }
    var progress by remember { mutableFloatStateOf(0.68f) }

    val now = 1_765_800_000_000L
    val stats = remember(level, dustDays) {
        val xp = when (level) {
            5 -> 9000; 4 -> 3500; 3 -> 1500; 2 -> 500; 1 -> 150; else -> 0
        }
        BotStats(
            xp = xp,
            tasksDone = if (level >= 1) 10 else 0,
            testsPassed = if (level >= 2) 25 else 0,
            bugsFixed = if (level >= 3) 12 else 0,
            releases = if (level >= 3) 6 else 0,
            reviews = if (level >= 3) 22 else 0,
            streakDays = when {
                level >= 5 -> 35; level >= 4 -> 10; else -> 0
            },
            lastActiveAt = now - dustDays * EvolutionEngine.DAY_MILLIS,
        )
    }

    val params = remember(selectedRole, selectedState, disabled, stats, progress) {
        AvatarGenerator.generateAvatar(
            bot = BotConfig(
                botId = "showcase-$selectedRole",
                name = "AndroidCode Bot",
                role = selectedRole,
                repoId = "androidcode",
                state = selectedState,
                progress = progress,
                disabled = disabled,
                stats = stats,
            ),
            nowMillis = now,
        )
    }

    val gyro = rememberGyroParallax(sizeDp = 192.dp, active = true, reduceMotionOverride = reduceMotion)
    AvatarHapticEffect(state = selectedState, evolutionLevel = params.evolution.level)

    val bg = if (darkTheme) AvatarTokens.BgAppDark else AvatarTokens.BgAppLight
    val surface = if (darkTheme) AvatarTokens.BgSurfaceDark else AvatarTokens.BgSurfaceLight
    val textCol = if (darkTheme) AvatarTokens.TextPrimaryDark else AvatarTokens.TextPrimaryLight

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(bg)
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(
            text = "AndroidCode Live Avatar Studio",
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Bold,
            color = textCol,
        )

        Surface(
            color = surface,
            shape = RoundedCornerShape(20.dp),
            modifier = Modifier.fillMaxWidth(),
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                BotAvatar(
                    params = params,
                    sizeDp = 192.dp,
                    darkTheme = darkTheme,
                    reduceMotionOverride = reduceMotion,
                    parallaxOffsetX = gyro.x,
                    parallaxOffsetY = gyro.y,
                )
                Spacer(Modifier.height(8.dp))
                Text(
                    text = "${params.figure.displayNameVi} · Lv.${params.evolution.level} (${params.evolution.levelNameVi})",
                    color = textCol,
                    fontWeight = FontWeight.SemiBold,
                )
                Spacer(Modifier.height(12.dp))
                Row(
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    listOf(16.dp, 24.dp, 32.dp, 48.dp, 96.dp).forEach { sz ->
                        BotAvatar(
                            params = params,
                            sizeDp = sz,
                            darkTheme = darkTheme,
                            reduceMotionOverride = reduceMotion,
                        )
                    }
                }
            }
        }

        // State selector
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            BotState.entries.forEach { st ->
                FilterChip(
                    selected = !disabled && selectedState == st,
                    onClick = { disabled = false; selectedState = st },
                    label = { Text(st.displayNameVi) },
                )
            }
            FilterChip(
                selected = disabled,
                onClick = { disabled = !disabled },
                label = { Text("Disabled 40%") },
            )
        }

        // Role selector
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("security", "qa", "planner", "frontend", "deployer", "lead", "subagent", "reviewer", "pm").forEach { role ->
                FilterChip(
                    selected = selectedRole == role,
                    onClick = { selectedRole = role },
                    label = { Text(role) },
                )
            }
        }

        // Evolution level slider
        Text("Evolution Level: $level", color = textCol)
        Slider(value = level.toFloat(), onValueChange = { level = it.toInt() }, valueRange = 0f..5f, steps = 4)

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(12.dp))
                .clickable { reduceMotion = !reduceMotion }
                .padding(horizontal = 8.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text("Reduce Motion (ANIMATOR_DURATION_SCALE = 0)", color = textCol)
            Switch(checked = reduceMotion, onCheckedChange = { reduceMotion = it })
        }
    }
}
