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
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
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
 * Interactive production Compose screen demonstrating ALL 54 [BotExpression]s,
 * 14 [MorphIndicator]s, 4 interactive [PokeKind]s, Evolution Levels 0..5,
 * live Gyroscope Parallax ([rememberGyroParallax]), Haptic feedback ([AvatarHapticEffect]),
 * and skin switching across Core Đội Hình + all 46 public skins.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AvatarShowcaseScreen(
    modifier: Modifier = Modifier,
    darkTheme: Boolean = isSystemInDarkTheme(),
) {
    var selectedSkinId by remember { mutableStateOf("doi-hinh") }
    var selectedRole by remember { mutableStateOf("deployer") }
    var selectedGroup by remember { mutableStateOf(ExpressionGroup.WORK) }
    var selectedExpression by remember { mutableStateOf(BotExpression.WORKING) }
    var disabled by remember { mutableStateOf(false) }
    var reduceMotion by remember { mutableStateOf(false) }
    var level by remember { mutableIntStateOf(3) }
    var pokeNonce by remember { mutableIntStateOf(0) }
    var pokeKind by remember { mutableStateOf(PokeKind.BOUNCE) }

    val now = 1_765_800_000_000L
    val stats = remember(level) {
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
            lastActiveAt = now,
        )
    }

    val params = remember(selectedSkinId, selectedRole, selectedExpression, disabled, stats) {
        AvatarGenerator.generateAvatar(
            bot = BotConfig(
                botId = "showcase-$selectedRole",
                name = "AndroidCode Bot",
                role = selectedRole,
                repoId = "androidcode",
                skinId = selectedSkinId,
                state = selectedExpression.coreState,
                disabled = disabled,
                stats = stats,
            ),
            nowMillis = now,
        )
    }

    val gyro = rememberGyroParallax(sizeDp = 192.dp, active = true, reduceMotionOverride = reduceMotion)
    AvatarHapticEffect(state = selectedExpression.coreState, evolutionLevel = params.evolution.level)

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
            text = "AndroidCode 54-Expression Avatar Studio",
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
                LivingBotAvatar(
                    params = params,
                    expression = selectedExpression,
                    sizeDp = 192.dp,
                    darkTheme = darkTheme,
                    reduceMotionOverride = reduceMotion,
                    gazeX = gyro.x,
                    gazeY = gyro.y,
                    pokeNonce = pokeNonce,
                    pokeKind = pokeKind,
                )
                Spacer(Modifier.height(8.dp))
                Text(
                    text = "${selectedExpression.displayNameVi} (${selectedExpression.slug}) · Lv.${params.evolution.level}",
                    color = textCol,
                    fontWeight = FontWeight.SemiBold,
                )
                Spacer(Modifier.height(8.dp))
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { pokeKind = PokeKind.SPIN; pokeNonce++ }) { Text("↻ Xoay") }
                    Button(onClick = { pokeKind = PokeKind.BOUNCE; pokeNonce++ }) { Text("⤴ Nảy") }
                    Button(onClick = { pokeKind = PokeKind.NOD; pokeNonce++ }) { Text("✓ Gật") }
                    Button(onClick = { pokeKind = PokeKind.BLINK; pokeNonce++ }) { Text("👁 Chớp") }
                }
                Spacer(Modifier.height(10.dp))
                val squad = remember(selectedSkinId, stats) {
                    val configs = listOf(
                        Triple("squad-plan", "planner", BotExpression.THINKING),
                        Triple("squad-code", "coder", BotExpression.CODING),
                        Triple("squad-test", "tester", BotExpression.RUNNING),
                        Triple("squad-rev", "reviewer", BotExpression.APPROVING),
                    )
                    val labels = listOf("Planner", "Coder", "Tester", "Reviewer")
                    val generated = AvatarGenerator.generateWorkspaceAvatars(
                        configs.map { (id, role, expr) ->
                            BotConfig(botId = id, role = role, repoId = "androidcode", skinId = selectedSkinId, state = expr.coreState, stats = stats)
                        },
                        nowMillis = now,
                    )
                    generated.mapIndexed { idx, p ->
                        SquadBotSlot(params = p, expression = configs[idx].third, roleLabel = labels[idx])
                    }
                }
                LiveBotSquadRow(
                    members = squad,
                    darkTheme = darkTheme,
                    reduceMotionOverride = reduceMotion,
                )
                Spacer(Modifier.height(6.dp))
                Row(
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    listOf(16.dp, 24.dp, 32.dp, 48.dp, 72.dp).forEach { sz ->
                        LivingBotAvatar(
                            params = params,
                            expression = selectedExpression,
                            sizeDp = sz,
                            darkTheme = darkTheme,
                            reduceMotionOverride = reduceMotion,
                        )
                    }
                }
            }
        }

        // Expression group tabs
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ExpressionGroup.entries.forEach { grp ->
                FilterChip(
                    selected = selectedGroup == grp,
                    onClick = { selectedGroup = grp },
                    label = { Text(grp.titleVi) },
                )
            }
        }

        // Expressions in selected group
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            BotExpression.entries.filter { it.group == selectedGroup }.forEach { expr ->
                FilterChip(
                    selected = !disabled && selectedExpression == expr,
                    onClick = { disabled = false; selectedExpression = expr },
                    label = { Text(expr.displayNameVi) },
                )
            }
            FilterChip(
                selected = disabled,
                onClick = { disabled = !disabled },
                label = { Text("Disabled 40%") },
            )
        }

        // Featured skin switcher
        FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            listOf("doi-hinh", "gom-lam", "giay-xep", "son-mai", "roi-nuoc", "vu-tru", "mecha", "h-mask").forEach { sk ->
                FilterChip(
                    selected = selectedSkinId == sk,
                    onClick = { selectedSkinId = sk },
                    label = { Text(sk) },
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
