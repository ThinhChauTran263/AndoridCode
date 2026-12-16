package dev.androidcode.avatars

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.sin

/**
 * 10 expressive eye moods retained for metadata/compatibility in [AvatarMotionController].
 */
enum class EyeMood(val slug: String, val displayNameVi: String) {
    NEUTRAL("neutral", "Trung tính"),
    HAPPY("happy", "Vui"),
    SURPRISED("surprised", "Ngạc nhiên"),
    SAD("sad", "Buồn"),
    SLEEPY("sleepy", "Buồn ngủ"),
    SQUINTED("squinted", "Nheo mắt"),
    CALM("calm", "Bình thản"),
    INSPECTING("inspecting", "Quan sát"),
    CONFUSED("confused", "Bối rối"),
    ANGRY("angry", "Bực"),
}

internal object LivingEyeGeometry {
    fun moodForExpression(expr: BotExpression): EyeMood = when (expr) {
        BotExpression.IDLE, BotExpression.WAITING, BotExpression.TURNTABLE -> EyeMood.NEUTRAL
        BotExpression.LISTENING, BotExpression.CONTROLLING, BotExpression.PROUD, BotExpression.SHY, BotExpression.LOGO -> EyeMood.CALM
        BotExpression.THINKING, BotExpression.FAILED, BotExpression.SAD -> EyeMood.SAD
        BotExpression.STREAMING, BotExpression.FINISHED, BotExpression.HAPPY, BotExpression.EXCITED,
        BotExpression.LAUGHING, BotExpression.PLAYFUL, BotExpression.CELEBRATE, BotExpression.APPROVING,
        BotExpression.HUMMING, BotExpression.SHOWCASE -> EyeMood.HAPPY
        BotExpression.SEARCHING, BotExpression.READING, BotExpression.COMPUTING, BotExpression.CURIOUS -> EyeMood.INSPECTING
        BotExpression.WORKING, BotExpression.CODING, BotExpression.RUNNING, BotExpression.SUSPICIOUS -> EyeMood.SQUINTED
        BotExpression.BLOCKED, BotExpression.CONFUSED -> EyeMood.CONFUSED
        BotExpression.SLEEPING, BotExpression.DROWSY, BotExpression.BORED, BotExpression.POWERING_DOWN -> EyeMood.SLEEPY
        BotExpression.WAKING, BotExpression.SURPRISED, BotExpression.SCARED, BotExpression.NOTIFYING, BotExpression.DRAGGING -> EyeMood.SURPRISED
        BotExpression.ANGRY, BotExpression.ALERTING -> EyeMood.ANGRY
        else -> EyeMood.NEUTRAL
    }
}

/**
 * Authentic physical pivot & dynamics mode per AndroidCode bot world (1:1 with `world_puppeteer_js.py`).
 * Preserves 100% of every set's original vector silhouette with zero cardboard horizontal flattening.
 */
enum class WorldPhysicsMode(val pivotFractionY: Float) {
    TABLETOP(0.82f), // Grounded pedestal squash-and-stretch (Đội Hình, Gốm Lam, Bếp, Voxel…)
    PENDULUM(0.15f), // Top-hook natural swing (Đèn Lồng, Thẻ Bài)
    KEYCAP(0.56f),   // Crisp Z-axis mechanical switch depression + rebound (Hội Phím Cơ, Phreaker)
    HOVER(0.50f),    // Buoyant zero-gravity float (Sứ Mệnh, Mecha, Mạch Sáng, Phốt Pho, Giấy Xếp)
    WATER(0.72f),    // Pond bobbing synced with expanding water ripples (Thủy Đình)
}

enum class WorldAtmosphere {
    STADIUM, STEAM, LANTERN, NEON, SPACE, BUBBLES, WATER, RGB, ORIGAMI, NATURE, INK, GOLD, MUSIC, TACTICAL,
}

data class WorldProfile(
    val physics: WorldPhysicsMode,
    val atmosphere: WorldAtmosphere,
    val fxColor: Color,
    val worldTitleVi: String,
)

object WorldProfileCatalog {
    fun resolve(skinId: String): WorldProfile = when (skinId) {
        "doi-hinh" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STADIUM, Color(0xFF22C55E), "Sân Bàn Bi-Lắc")
        "gom-lam" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STEAM, Color(0xFF3B82F6), "Gốm Men Lam Bát Tràng")
        "giay-xep" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.ORIGAMI, Color(0xFFFB923C), "Nghệ Thuật Gấp Giấy")
        "den-long" -> WorldProfile(WorldPhysicsMode.PENDULUM, WorldAtmosphere.LANTERN, Color(0xFFF59E0B), "Đêm Đèn Lồng Hội An")
        "mach-sang" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NEON, Color(0xFF22D3EE), "Mạch Phát Quang")
        "the-thao" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STADIUM, Color(0xFF0EA5E9), "Sân Vận Động")
        "thoi-tiet" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NATURE, Color(0xFF38BDF8), "Khí Tượng Trực Quan")
        "thi-nghiem" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.BUBBLES, Color(0xFFA855F7), "Phòng Giả Kim")
        "ban-ve" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.TACTICAL, Color(0xFF60A5FA), "Bản Vẽ Blueprint")
        "h-ascii" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NEON, Color(0xFF4ADE80), "Terminal Phốt Pho CRT")
        "son-mai" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.GOLD, Color(0xFFFACC15), "Sơn Mài Khảm Vàng")
        "khoi-voxel" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.TACTICAL, Color(0xFF4ADE80), "Thế Giới Khối Voxel")
        "tem-thu" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.ORIGAMI, Color(0xFFF59E0B), "Bộ Sưu Tập Tem Thư")
        "vu-tru" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.SPACE, Color(0xFF38BDF8), "Quỹ Đạo Sứ Mệnh")
        "vo-thuat" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.INK, Color(0xFF1E293B), "Võ Đường Thủy Mặc")
        "co" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.GOLD, Color(0xFFC084FC), "Bàn Cờ Tinh Thể")
        "tham-tu" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.TACTICAL, Color(0xFFF59E0B), "Văn Phòng Noir")
        "roi-nuoc" -> WorldProfile(WorldPhysicsMode.WATER, WorldAtmosphere.WATER, Color(0xFF14B8A6), "Thủy Đình Ao Sen")
        "xuc-xac" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.GOLD, Color(0xFFA855F7), "Hội Phiêu Lưu D20")
        "via-he" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STEAM, Color(0xFFFB923C), "Phố Ẩm Thực Đêm")
        "h-mask" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NEON, Color(0xFFF43F5E), "Mặt Nạ Cyber Neon")
        "h-keycap" -> WorldProfile(WorldPhysicsMode.KEYCAP, WorldAtmosphere.RGB, Color(0xFF38BDF8), "Bàn Phím Cơ Custom")
        "a-patch" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.TACTICAL, Color(0xFF84CC16), "Phù Hiệu Thêu Dã Chiến")
        "a-nvg" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.NEON, Color(0xFF4ADE80), "Tác Chiến Mắt Đêm")
        "len-soi" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.NATURE, Color(0xFFFDA4AF), "Đan Len Thủ Công")
        "dua-xe" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STADIUM, Color(0xFFEF4444), "Đường Đua Tốc Độ")
        "bep" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STEAM, Color(0xFFF97316), "Lữ Đoàn Bếp Trưởng")
        "dan-nhac", "phim" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.MUSIC, Color(0xFFFACC15), "Sân Khấu Nghệ Thuật")
        "tau-ngam" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.BUBBLES, Color(0xFF38BDF8), "Thám Hiểm Biển Sâu")
        "hang-khong", "mecha" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.SPACE, Color(0xFF3B82F6), "Phi Đội & Mecha")
        "tarot", "than-thoai" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.GOLD, Color(0xFFFDE047), "Huyền Thoại & Arcana")
        "vuon" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.NATURE, Color(0xFF22C55E), "Vườn Kính Terrarium")
        "h-glitch", "h-heist" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NEON, Color(0xFFC084FC), "Cyber & Glitch")
        "h-bbs" -> WorldProfile(WorldPhysicsMode.KEYCAP, WorldAtmosphere.NEON, Color(0xFFEC4899), "Phreaker Retro 1985")
        "a-dogtag" -> WorldProfile(WorldPhysicsMode.PENDULUM, WorldAtmosphere.TACTICAL, Color(0xFF94A3B8), "Thẻ Bài Kim Loại")
        else -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.TACTICAL, Color(0xFF2F6FD6), "AndroidCode Bot")
    }
}

/**
 * Production 60fps Authentic Multi-World Avatar Composable for AndroidCode.
 *
 * - Preserves 100% of every set's authentic original design:
 *   * `doi-hinh` renders via pure-vector [DoiHinhCanvas] (authentic faceless tabletop footballer!)
 *   * All 46 release skins render their real ringless artwork (`SkinDefinition.actorAssetPath`)
 * - Drives world-authentic spring physics (pendulum lantern, pressing keycap, pond-bobbing
 *   water puppet, hovering spacecraft, grounded athletic footballer) with ZERO cardboard
 *   horizontal flattening, plus world-native ambient atmosphere & 14 AndroidCode Compact HUD badges!
 */
@Composable
fun LivingBotAvatar(
    params: AvatarParams,
    expression: BotExpression = BotExpression.fromCoreState(params.effectiveState),
    sizeDp: Dp = 96.dp,
    modifier: Modifier = Modifier,
    darkTheme: Boolean = isSystemInDarkTheme(),
    accentColor: Color = AvatarTokens.stateColor(expression.coreState, darkTheme),
    reduceMotionOverride: Boolean? = null,
    gazeX: Float = 0f,
    gazeY: Float = 0f,
    pokeNonce: Int = 0,
    pokeKind: PokeKind = PokeKind.BOUNCE,
) {
    val context = LocalContext.current
    val reduceMotion = reduceMotionOverride ?: remember(context) { isSystemReduceMotionEnabled(context) }

    if (sizeDp <= 24.dp) {
        DoiHinhGlyph(
            params = params.copy(state = expression.coreState),
            sizeDp = sizeDp,
            darkTheme = darkTheme,
            modifier = modifier.semantics { contentDescription = "${params.contentDescription()} — ${expression.displayNameVi}" },
        )
        return
    }

    val world = remember(params.skinId) { WorldProfileCatalog.resolve(params.skinId) }
    val controller = remember { AvatarMotionController(expression, reduceMotion) }
    controller.reduceMotion = reduceMotion
    LaunchedEffect(expression) { controller.setExpression(expression) }
    LaunchedEffect(pokeNonce) { if (pokeNonce > 0) controller.poke(pokeKind) }
    LaunchedEffect(gazeX, gazeY) {
        if (abs(gazeX) > 0.001f || abs(gazeY) > 0.001f) controller.setGaze(gazeX, gazeY)
        else controller.clearGaze()
    }

    var frameTick by remember { mutableLongStateOf(0L) }
    LaunchedEffect(reduceMotion) {
        if (reduceMotion) return@LaunchedEffect
        var lastNs = 0L
        while (true) {
            withFrameNanos { nowNs ->
                if (lastNs != 0L) {
                    val dt = (nowNs - lastNs) / 1_000_000_000f
                    controller.advance(dt, autoTransition = false)
                }
                lastNs = nowNs
                frameTick = nowNs
            }
        }
    }

    @Suppress("UNUSED_VARIABLE")
    val tick = frameTick
    val frame = controller.snapshot(disabled = params.disabled)
    val skin = SkinRegistry.findReleaseSkin(params.skinId)
    val actorBitmap: Bitmap? = remember(context, skin?.id, params.figure, expression.coreState) {
        if (skin == null) null
        else runCatching {
            val st = if (expression == BotExpression.SLEEPING) BotState.SLEEPING else BotState.IDLE
            context.assets.open(skin.actorAssetPath(params.copy(state = st))).use { BitmapFactory.decodeStream(it) }
        }.getOrNull()
    }

    val grayFilter = remember(frame.grayscale) {
        if (frame.grayscale <= 0.06f) null
        else ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(1f - frame.grayscale * 0.92f) })
    }

    val morphShrink = 1f - 0.34f * frame.morphAmount
    val bottomMorph = frame.activeMorph in setOf(MorphIndicator.DOTS, MorphIndicator.DICTATING, MorphIndicator.WRITING)
    val pivotY = world.physics.pivotFractionY

    Box(
        modifier = modifier
            .size(sizeDp)
            .semantics { contentDescription = "${params.contentDescription()} — ${expression.displayNameVi}" },
        contentAlignment = Alignment.Center,
    ) {
        // 1. World-Native Studio Lighting, Dynamic Contact Shadow & Evolution Golden Aura
        Canvas(modifier = Modifier.fillMaxSize()) {
            drawWorldAtmosphere(
                s = min(size.width, size.height),
                frame = frame,
                world = world,
                evoLevel = params.evolution.level,
                darkTheme = darkTheme,
                disabled = params.disabled,
            )
        }

        // 2. Authentic Original Bot Artwork driven by World Physics (ZERO cardboard scaleX collapse!)
        val actorMod = Modifier
            .fillMaxSize()
            .graphicsLayer {
                val unit = size.width / DoiHinhPaths.VIEWBOX
                transformOrigin = TransformOrigin(0.5f, pivotY)
                translationX = frame.offsetX * unit
                translationY = (frame.offsetY + if (bottomMorph) -32f * frame.morphAmount else 0f) * unit
                scaleX = frame.scaleX.coerceIn(0.86f, 1.16f) * morphShrink
                scaleY = frame.scaleY.coerceIn(0.86f, 1.18f) * morphShrink
                rotationZ = frame.rotationDeg
                alpha = frame.alpha
            }

        if (actorBitmap != null) {
            Image(
                bitmap = actorBitmap.asImageBitmap(),
                contentDescription = null,
                colorFilter = grayFilter,
                modifier = actorMod,
            )
        } else {
            DoiHinhCanvas(
                params = params.copy(state = expression.coreState),
                sizeDp = sizeDp,
                darkTheme = darkTheme,
                motion = AvatarMotionFrame(displayState = expression.coreState, overallAlpha = frame.alpha),
                parallaxX = gazeX,
                parallaxY = gazeY,
                modifier = actorMod,
                articulated = frame,
                showStateRing = false,
            )
        }

        // 3. Foreground AndroidCode Compact Status HUD Badge (keeps real bot clearly visible!)
        if (frame.activeMorph != null && frame.morphAmount > 0.02f) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                drawCompactHudRing(
                    kind = frame.activeMorph,
                    t = frame.elapsedSec,
                    amount = frame.morphAmount,
                    color = if (frame.grayscale > 0.5f) Color(0xFF94A3B8) else accentColor,
                    s = min(size.width, size.height),
                )
            }
        }
    }
}

private fun DrawScope.drawWorldAtmosphere(
    s: Float,
    frame: ExpressiveMotionFrame,
    world: WorldProfile,
    evoLevel: Int,
    darkTheme: Boolean,
    disabled: Boolean,
) {
    val cx = size.width / 2f
    val cy = size.height / 2f
    val t = frame.elapsedSec
    val morphAmt = frame.morphAmount

    // Interactive studio spotlight shifting gently with cursor/tilt gaze!
    if (!disabled) {
        val lx = cx + frame.eyeGazeX * s * 0.14f
        val ly = s * 0.25f + frame.eyeGazeY * s * 0.10f
        drawRect(
            brush = Brush.radialGradient(
                0f to world.fxColor.copy(alpha = if (darkTheme) 0.15f else 0.10f),
                1f to Color.Transparent,
                center = Offset(lx, ly),
                radius = s * 0.56f,
            ),
        )
    }

    // Dynamic Ground Contact Shadow (shrinks on jump, shifts opposite light, skipped for hanging pendulums)
    if (morphAmt < 0.75f && world.physics != WorldPhysicsMode.PENDULUM) {
        val shW = s * (if (world.physics == WorldPhysicsMode.KEYCAP) 0.56f else 0.48f) * frame.shadowScale
        val shH = s * (if (world.physics == WorldPhysicsMode.KEYCAP) 0.16f else 0.10f) * frame.shadowScale
        val shX = cx + frame.offsetX * (s / DoiHinhPaths.VIEWBOX) * 0.5f - frame.eyeGazeX * s * 0.03f
        val shY = s * (if (world.physics == WorldPhysicsMode.KEYCAP) 0.72f else 0.855f)
        drawOval(
            color = (if (darkTheme) Color.Black else Color(0xFF0F172A)).copy(alpha = (if (darkTheme) 0.44f else 0.18f) * frame.alpha),
            topLeft = Offset(shX - shW / 2f, shY - shH / 2f),
            size = Size(shW, shH),
        )
    }

    if (disabled) return

    if (evoLevel >= 4) {
        val pulse = 0.72f + 0.28f * sin(t * 2.6f)
        drawCircle(
            brush = Brush.radialGradient(
                0f to AvatarTokens.Gold.copy(alpha = (if (evoLevel >= 5) 0.28f else 0.14f) * pulse),
                1f to Color.Transparent,
                center = Offset(cx, cy),
                radius = s * 0.47f,
            ),
            radius = s * 0.47f,
            center = Offset(cx, cy),
        )
    }

    val amp = (1f - morphAmt).coerceIn(0f, 1f)
    if (amp < 0.25f) return

    when (world.atmosphere) {
        WorldAtmosphere.STADIUM -> {
            drawOval(
                color = world.fxColor.copy(alpha = 0.22f * amp),
                topLeft = Offset(cx - s * 0.36f, s * 0.85f - s * 0.075f),
                size = Size(s * 0.72f, s * 0.15f),
                style = Stroke(width = s * 0.010f),
            )
        }
        WorldAtmosphere.SPACE -> {
            val fl = 0.8f + 0.35f * sin(t * 28f)
            val tx = cx + frame.offsetX * (s / DoiHinhPaths.VIEWBOX)
            val ty = s * 0.74f + frame.offsetY * (s / DoiHinhPaths.VIEWBOX)
            drawOval(
                brush = Brush.verticalGradient(
                    0f to Color(0xFF38BDF8).copy(alpha = 0.82f * amp),
                    0.5f to Color(0xFFF59E0B).copy(alpha = 0.70f * amp),
                    1f to Color.Transparent,
                    startY = ty,
                    endY = ty + s * 0.20f * fl,
                ),
                topLeft = Offset(tx - s * 0.06f, ty),
                size = Size(s * 0.12f, s * 0.20f * fl),
            )
        }
        WorldAtmosphere.RGB -> {
            drawOval(
                brush = Brush.radialGradient(
                    0f to world.fxColor.copy(alpha = 0.36f * amp),
                    1f to Color.Transparent,
                    center = Offset(cx, s * 0.68f),
                    radius = s * 0.38f,
                ),
                topLeft = Offset(cx - s * 0.38f, s * 0.68f - s * 0.18f),
                size = Size(s * 0.76f, s * 0.36f),
            )
        }
        WorldAtmosphere.WATER -> {
            for (i in 0 until 2) {
                val p = (t * 0.48f + i * 0.5f) % 1f
                drawOval(
                    color = world.fxColor.copy(alpha = (1f - p) * 0.55f * amp),
                    topLeft = Offset(cx - s * (0.20f + 0.20f * p), s * 0.77f - s * (0.045f + 0.035f * p)),
                    size = Size(s * (0.40f + 0.40f * p), s * (0.09f + 0.07f * p)),
                    style = Stroke(width = s * 0.015f),
                )
            }
        }
        WorldAtmosphere.LANTERN -> {
            val fl = 0.8f + 0.2f * sin(t * 8.5f)
            drawCircle(
                brush = Brush.radialGradient(
                    0f to world.fxColor.copy(alpha = 0.26f * fl * amp),
                    1f to Color.Transparent,
                    center = Offset(cx, cy),
                    radius = s * 0.44f,
                ),
                radius = s * 0.44f,
                center = Offset(cx, cy),
            )
        }
        WorldAtmosphere.BUBBLES, WorldAtmosphere.STEAM -> {
            for (i in 0 until 3) {
                val p = (t * 0.48f + i / 3f) % 1f
                val bx = cx + sin(p * 6f + i * 1.7f) * s * 0.22f
                val by = cy + s * 0.16f - p * s * 0.46f
                drawCircle(
                    color = world.fxColor.copy(alpha = sin(PI * p).toFloat() * 0.50f * amp),
                    radius = s * (0.018f + 0.016f * p),
                    center = Offset(bx, by),
                    style = if (world.atmosphere == WorldAtmosphere.BUBBLES) Stroke(s * 0.010f) else Stroke(s * 0.025f),
                )
            }
        }
        else -> {
            for (i in 0 until 3) {
                val p = (t * 0.45f + i / 3f) % 1f
                val a = i * (2f * PI.toFloat() / 3f) + t * 0.35f
                drawCircle(
                    color = world.fxColor.copy(alpha = sin(PI * p).toFloat() * 0.55f * amp),
                    radius = s * 0.016f,
                    center = Offset(cx + cos(a) * s * 0.36f, cy + sin(a) * s * 0.36f),
                )
            }
        }
    }
}

private fun DrawScope.drawCompactHudRing(
    kind: MorphIndicator,
    t: Float,
    amount: Float,
    color: Color,
    s: Float,
) {
    val cx = size.width / 2f
    val cy = size.height / 2f
    val r = s * 0.42f
    val sw = s * 0.032f
    val a = amount.coerceIn(0f, 1f)

    when (kind) {
        MorphIndicator.DOTS -> {
            val by = s * 0.82f
            val gap = s * 0.105f
            for (i in -1..1) {
                val ph = sin(t * 5.2f - i * 0.78f).coerceAtLeast(0f)
                drawCircle(color.copy(alpha = (0.45f + 0.55f * ph) * a), s * (0.028f + 0.011f * ph), Offset(cx + i * gap, by - ph * s * 0.055f))
            }
        }
        MorphIndicator.ORBIT -> {
            drawCircle(color.copy(alpha = 0.22f * a), r, Offset(cx, cy), style = Stroke(sw * 0.45f))
            for (i in 0 until 5) {
                val ang = t * 2.5f + i * (2f * PI.toFloat() / 5f)
                drawCircle(color.copy(alpha = (0.45f + 0.55f * (i / 4f)) * a), s * 0.026f, Offset(cx + cos(ang) * r, cy + sin(ang) * r))
            }
        }
        MorphIndicator.RADAR -> {
            for (i in 0 until 3) {
                val p = (t * 0.55f + i / 3f) % 1f
                drawCircle(color.copy(alpha = (1f - p) * 0.85f * a), s * (0.26f + 0.20f * p), Offset(cx, cy), style = Stroke(sw * (1f - 0.55f * p)))
            }
        }
        MorphIndicator.PROGRESS -> {
            val pct = (t % 2.5f) / 2.5f
            drawCircle(color.copy(alpha = 0.16f * a), r, Offset(cx, cy), style = Stroke(sw))
            drawArc(color.copy(alpha = a), -90f, 360f * pct, false, Offset(cx - r, cy - r), Size(r * 2f, r * 2f), style = Stroke(sw, cap = StrokeCap.Round))
        }
        MorphIndicator.DICTATING -> {
            val by = s * 0.82f
            val gap = s * 0.068f
            val bw = s * 0.036f
            for (i in -2..2) {
                val h = s * (0.042f + 0.088f * abs(sin(t * 6.8f + i * 1.1f)))
                drawRoundRect(color.copy(alpha = a), Offset(cx + i * gap - bw / 2f, by - h / 2f), Size(bw, h), CornerRadius(bw / 2f, bw / 2f))
            }
        }
        MorphIndicator.ALERTING -> {
            val pl = 0.5f + 0.5f * sin(t * 10f)
            drawCircle(Color(0xFFDC2626).copy(alpha = (0.4f + 0.6f * pl) * a), r, Offset(cx, cy), style = Stroke(sw))
        }
        else -> {
            val deg = (t * 210f) % 360f
            drawArc(color.copy(alpha = 0.90f * a), deg, 115f, false, Offset(cx - r, cy - r), Size(r * 2f, r * 2f), style = Stroke(sw, cap = StrokeCap.Round))
        }
    }
}
