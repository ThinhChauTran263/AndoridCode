package dev.androidcode.avatars

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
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

enum class MaterialFinish(val sheenColor: Color, val maxAlpha: Float) {
    CERAMIC(Color(0xFFBAE6FD), 0.34f),
    GOLD(Color(0xFFFDE047), 0.36f),
    VINYL(Color(0xFFFFFFFF), 0.24f),
    METAL(Color(0xFF7DD3FC), 0.34f),
    NEON(Color(0xFF38BDF8), 0.26f),
    KEYCAP(Color(0xFFBAE6FD), 0.28f),
    WOOD(Color(0xFFFDE68A), 0.24f),
    SILK(Color(0xFFFBBF24), 0.26f),
    PAPER(Color(0xFFFEF3C7), 0.14f),
    INK(Color(0xFFE5E7EB), 0.12f),
    YARN(Color(0xFFFED7AA), 0.14f),
}

data class WorldProfile(
    val physics: WorldPhysicsMode,
    val atmosphere: WorldAtmosphere,
    val fxColor: Color,
    val worldTitleVi: String,
    val material: MaterialFinish = MaterialFinish.VINYL,
)

object WorldProfileCatalog {
    fun resolve(skinId: String): WorldProfile = when (skinId) {
        "doi-hinh" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STADIUM, Color(0xFF22C55E), "Sân Bàn Bi-Lắc", MaterialFinish.VINYL)
        "gom-lam" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STEAM, Color(0xFF3B82F6), "Gốm Men Lam Bát Tràng", MaterialFinish.CERAMIC)
        "giay-xep" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.ORIGAMI, Color(0xFFFB923C), "Nghệ Thuật Gấp Giấy", MaterialFinish.PAPER)
        "den-long" -> WorldProfile(WorldPhysicsMode.PENDULUM, WorldAtmosphere.LANTERN, Color(0xFFF59E0B), "Đêm Đèn Lồng Hội An", MaterialFinish.SILK)
        "mach-sang" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NEON, Color(0xFF22D3EE), "Mạch Phát Quang", MaterialFinish.NEON)
        "the-thao" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STADIUM, Color(0xFF0EA5E9), "Sân Vận Động", MaterialFinish.VINYL)
        "thoi-tiet" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NATURE, Color(0xFF38BDF8), "Khí Tượng Trực Quan", MaterialFinish.CERAMIC)
        "thi-nghiem" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.BUBBLES, Color(0xFFA855F7), "Phòng Giả Kim", MaterialFinish.CERAMIC)
        "ban-ve" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.TACTICAL, Color(0xFF60A5FA), "Bản Vẽ Blueprint", MaterialFinish.PAPER)
        "h-ascii" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NEON, Color(0xFF4ADE80), "Terminal Phốt Pho CRT", MaterialFinish.NEON)
        "son-mai" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.GOLD, Color(0xFFFACC15), "Sơn Mài Khảm Vàng", MaterialFinish.GOLD)
        "khoi-voxel" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.TACTICAL, Color(0xFF4ADE80), "Thế Giới Khối Voxel", MaterialFinish.VINYL)
        "tem-thu" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.ORIGAMI, Color(0xFFF59E0B), "Bộ Sưu Tập Tem Thư", MaterialFinish.PAPER)
        "vu-tru" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.SPACE, Color(0xFF38BDF8), "Quỹ Đạo Sứ Mệnh", MaterialFinish.METAL)
        "vo-thuat" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.INK, Color(0xFF1E293B), "Võ Đường Thủy Mặc", MaterialFinish.INK)
        "co" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.GOLD, Color(0xFFC084FC), "Bàn Cờ Tinh Thể", MaterialFinish.CERAMIC)
        "tham-tu" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.TACTICAL, Color(0xFFF59E0B), "Văn Phòng Noir", MaterialFinish.INK)
        "roi-nuoc" -> WorldProfile(WorldPhysicsMode.WATER, WorldAtmosphere.WATER, Color(0xFF14B8A6), "Thủy Đình Ao Sen", MaterialFinish.WOOD)
        "xuc-xac" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.GOLD, Color(0xFFA855F7), "Hội Phiêu Lưu D20", MaterialFinish.GOLD)
        "via-he" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STEAM, Color(0xFFFB923C), "Phố Ẩm Thực Đêm", MaterialFinish.WOOD)
        "h-mask" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NEON, Color(0xFFF43F5E), "Mặt Nạ Cyber Neon", MaterialFinish.NEON)
        "h-keycap" -> WorldProfile(WorldPhysicsMode.KEYCAP, WorldAtmosphere.RGB, Color(0xFF38BDF8), "Bàn Phím Cơ Custom", MaterialFinish.KEYCAP)
        "a-patch" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.TACTICAL, Color(0xFF84CC16), "Phù Hiệu Thêu Dã Chiến", MaterialFinish.PAPER)
        "a-nvg" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.NEON, Color(0xFF4ADE80), "Tác Chiến Mắt Đêm", MaterialFinish.NEON)
        "len-soi" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.NATURE, Color(0xFFFDA4AF), "Đan Len Thủ Công", MaterialFinish.YARN)
        "dua-xe" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STADIUM, Color(0xFFEF4444), "Đường Đua Tốc Độ", MaterialFinish.METAL)
        "bep" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.STEAM, Color(0xFFF97316), "Lữ Đoàn Bếp Trưởng", MaterialFinish.WOOD)
        "dan-nhac", "phim" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.MUSIC, Color(0xFFFACC15), "Sân Khấu Nghệ Thuật", MaterialFinish.GOLD)
        "tau-ngam" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.BUBBLES, Color(0xFF38BDF8), "Thám Hiểm Biển Sâu", MaterialFinish.GOLD)
        "hang-khong", "mecha" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.SPACE, Color(0xFF3B82F6), "Phi Đội & Mecha", MaterialFinish.METAL)
        "tarot", "than-thoai" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.GOLD, Color(0xFFFDE047), "Huyền Thoại & Arcana", MaterialFinish.GOLD)
        "vuon" -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.NATURE, Color(0xFF22C55E), "Vườn Kính Terrarium", MaterialFinish.CERAMIC)
        "h-glitch", "h-heist" -> WorldProfile(WorldPhysicsMode.HOVER, WorldAtmosphere.NEON, Color(0xFFC084FC), "Cyber & Glitch", MaterialFinish.NEON)
        "h-bbs" -> WorldProfile(WorldPhysicsMode.KEYCAP, WorldAtmosphere.NEON, Color(0xFFEC4899), "Phreaker Retro 1985", MaterialFinish.KEYCAP)
        "a-dogtag" -> WorldProfile(WorldPhysicsMode.PENDULUM, WorldAtmosphere.TACTICAL, Color(0xFF94A3B8), "Thẻ Bài Kim Loại", MaterialFinish.METAL)
        else -> WorldProfile(WorldPhysicsMode.TABLETOP, WorldAtmosphere.TACTICAL, Color(0xFF2F6FD6), "AndroidCode Bot", MaterialFinish.VINYL)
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
    interactive: Boolean = true,
    onInteract: (() -> Unit)? = null,
) {
    val context = LocalContext.current
    val view = LocalView.current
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

    val touchMod = if (interactive && !reduceMotion && !params.disabled) {
        Modifier
            .pointerInput(world.physics) {
                detectTapGestures(
                    onPress = {
                        if (world.physics == WorldPhysicsMode.KEYCAP) {
                            AvatarHaptics.performTactileHaptic(view, TactileHaptic.KEYCAP_DOWN)
                            controller.startGrab(world.physics)
                            onInteract?.invoke()
                            tryAwaitRelease()
                            AvatarHaptics.performTactileHaptic(view, TactileHaptic.KEYCAP_UP)
                            controller.releaseGrab(0f, 0f, world.physics, wasTap = false)
                        } else {
                            if (tryAwaitRelease()) {
                                AvatarHaptics.performTactileHaptic(view, TactileHaptic.TAP_POKE)
                                controller.poke(PokeKind.BOUNCE)
                                onInteract?.invoke()
                            }
                        }
                    },
                )
            }
            .pointerInput(world.physics) {
                var accX = 0f
                var accY = 0f
                var lastDx = 0f
                var lastDy = 0f
                detectDragGestures(
                    onDragStart = {
                        accX = 0f; accY = 0f; lastDx = 0f; lastDy = 0f
                        AvatarHaptics.performTactileHaptic(
                            view,
                            if (world.physics == WorldPhysicsMode.KEYCAP) TactileHaptic.KEYCAP_DOWN else TactileHaptic.GRAB_START,
                        )
                        controller.startGrab(world.physics)
                        onInteract?.invoke()
                    },
                    onDragEnd = {
                        AvatarHaptics.performTactileHaptic(
                            view,
                            if (world.physics == WorldPhysicsMode.KEYCAP) TactileHaptic.KEYCAP_UP else TactileHaptic.FLING_RELEASE,
                        )
                        controller.releaseGrab(lastDx * 45f, lastDy * 45f, world.physics, wasTap = false)
                    },
                    onDragCancel = {
                        controller.releaseGrab(0f, 0f, world.physics, wasTap = false)
                    },
                    onDrag = { change, dragAmount ->
                        change.consume()
                        accX += dragAmount.x
                        accY += dragAmount.y
                        lastDx = dragAmount.x
                        lastDy = dragAmount.y
                        val norm = (min(size.width, size.height) * 0.34f).coerceAtLeast(48f)
                        controller.moveGrab(accX / norm, accY / norm)
                    },
                )
            }
    } else Modifier

    Box(
        modifier = modifier
            .size(sizeDp)
            .then(touchMod)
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

        // 3. Foreground Dynamic Gyroscope/Gaze Specular Sheen + World Craft FX (Water Wave / Steam Ribbons) + Compact HUD
        Canvas(modifier = Modifier.fillMaxSize()) {
            val s = min(size.width, size.height)
            if (!params.disabled) {
                drawMaterialSpecularAndForegroundFx(
                    s = s,
                    frame = frame,
                    world = world,
                    darkTheme = darkTheme,
                )
            }
            if (frame.activeMorph != null && frame.morphAmount > 0.02f) {
                drawCompactHudRing(
                    kind = frame.activeMorph,
                    t = frame.elapsedSec,
                    amount = frame.morphAmount,
                    color = if (frame.grayscale > 0.5f) Color(0xFF94A3B8) else accentColor,
                    s = s,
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
        WorldAtmosphere.STEAM -> {
            // Graceful organic S-curve rising Bezier steam ribbons!
            for (i in 0 until 3) {
                val p = (t * 0.44f + i / 3f) % 1f
                val bx = cx + (i - 1) * s * 0.085f
                val by = cy - s * 0.18f - p * s * 0.22f
                val h = s * (0.14f + 0.06f * p)
                val sway = sin(t * 3.0f + i * 1.9f) * s * 0.042f
                val steamPath = Path().apply {
                    moveTo(bx, by)
                    cubicTo(bx - sway, by - h * 0.35f, bx + sway * 1.2f, by - h * 0.70f, bx + sway * 0.4f, by - h)
                }
                drawPath(
                    path = steamPath,
                    color = (if (darkTheme) Color(0xFFF1F5F9) else Color(0xFF64748B)).copy(alpha = sin(PI * p).toFloat() * 0.40f * amp),
                    style = Stroke(width = s * (0.022f - 0.010f * p), cap = StrokeCap.Round),
                )
            }
        }
        WorldAtmosphere.BUBBLES -> {
            for (i in 0 until 3) {
                val p = (t * 0.48f + i / 3f) % 1f
                val bx = cx + sin(p * 6f + i * 1.7f) * s * 0.22f
                val by = cy + s * 0.16f - p * s * 0.46f
                drawCircle(
                    color = world.fxColor.copy(alpha = sin(PI * p).toFloat() * 0.55f * amp),
                    radius = s * (0.018f + 0.016f * p),
                    center = Offset(bx, by),
                    style = Stroke(s * 0.010f),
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

private fun DrawScope.drawMaterialSpecularAndForegroundFx(
    s: Float,
    frame: ExpressiveMotionFrame,
    world: WorldProfile,
    darkTheme: Boolean,
) {
    val cx = size.width / 2f
    val cy = size.height / 2f
    val t = frame.elapsedSec
    val amp = (1f - frame.morphAmount).coerceIn(0f, 1f)
    if (amp < 0.15f) return

    // 1. Live Gyroscope/Gaze Specular Sheen gliding across material surface!
    val autoSweep = if (world.material == MaterialFinish.GOLD || frame.expression == BotExpression.PROUD || frame.expression == BotExpression.CELEBRATE) {
        sin(t * 1.45f) * s * 0.22f
    } else {
        sin(t * 0.72f) * s * 0.08f
    }
    val shiftX = frame.eyeGazeX * s * 0.20f + frame.rotationDeg * s * 0.005f + autoSweep
    val shiftY = frame.eyeGazeY * s * 0.14f
    val sheenAlpha = world.material.maxAlpha * amp * (if (darkTheme) 1.0f else 0.75f)
    drawCircle(
        brush = Brush.linearGradient(
            0.22f to Color.Transparent,
            0.46f to world.material.sheenColor.copy(alpha = sheenAlpha * 0.45f),
            0.50f to Color.White.copy(alpha = sheenAlpha),
            0.54f to world.material.sheenColor.copy(alpha = sheenAlpha * 0.45f),
            0.78f to Color.Transparent,
            start = Offset(cx - s * 0.34f + shiftX, cy - s * 0.34f + shiftY),
            end = Offset(cx + s * 0.34f + shiftX, cy + s * 0.34f + shiftY),
        ),
        radius = s * 0.34f,
        center = Offset(cx + frame.offsetX * (s / DoiHinhPaths.VIEWBOX), cy + frame.offsetY * (s / DoiHinhPaths.VIEWBOX)),
        blendMode = BlendMode.Screen,
    )

    // 2. Real Translucent Foreground Lotus Pond Wave in front of Thủy Đình water puppets!
    if (world.atmosphere == WorldAtmosphere.WATER) {
        val wy = s * 0.74f
        val wave = Path().apply {
            moveTo(s * 0.16f, wy + s * 0.045f)
            var x = s * 0.16f
            val step = (s * 0.04f).coerceAtLeast(2f)
            while (x <= s * 0.84f) {
                val u = (x - s * 0.16f) / (s * 0.68f)
                val crest = sin(u * 2f * PI.toFloat() * 2.2f - t * 3.4f) * s * 0.014f * sin(PI.toFloat() * u)
                lineTo(x, wy + crest)
                x += step
            }
            quadraticTo(cx, wy + s * 0.11f, s * 0.16f, wy + s * 0.045f)
            close()
        }
        drawPath(
            path = wave,
            brush = Brush.verticalGradient(
                0f to Color(0xFF2DD4BF).copy(alpha = 0.44f * amp),
                0.6f to Color(0xFF0F766E).copy(alpha = 0.34f * amp),
                1f to Color.Transparent,
                startY = wy - s * 0.02f,
                endY = wy + s * 0.11f,
            ),
        )
        drawPath(
            path = wave,
            color = Color(0xFFCCFBF1).copy(alpha = 0.60f * amp),
            style = Stroke(width = s * 0.008f, cap = StrokeCap.Round),
        )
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

/**
 * Slot descriptor for [LiveBotSquadRow] representing one live AndroidCode workspace agent.
 */
data class SquadBotSlot(
    val params: AvatarParams,
    val expression: BotExpression,
    val roleLabel: String,
)

/**
 * Multi-Agent Live Squad Formation Composable ("Đội Hình Trực Chiến"):
 * Renders up to 4 active AndroidCode workspace agents side-by-side. When the user taps
 * or drags any bot, neighboring teammates turn their gaze toward it and give a subtle
 * sympathetic nod ripple!
 */
@Composable
fun LiveBotSquadRow(
    members: List<SquadBotSlot>,
    modifier: Modifier = Modifier,
    darkTheme: Boolean = isSystemInDarkTheme(),
    avatarSizeDp: Dp = 76.dp,
    reduceMotionOverride: Boolean? = null,
) {
    var activeIdx by remember { mutableIntStateOf(-1) }
    var waveNonce by remember { mutableIntStateOf(0) }

    LaunchedEffect(waveNonce) {
        if (activeIdx >= 0) {
            delay(1800L)
            activeIdx = -1
        }
    }

    val labelCol = if (darkTheme) AvatarTokens.TextPrimaryDark else AvatarTokens.TextPrimaryLight
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(vertical = 4.dp),
        horizontalArrangement = Arrangement.SpaceEvenly,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        members.take(4).forEachIndexed { idx, slot ->
            val neighborGazeX = when {
                activeIdx < 0 || activeIdx == idx -> 0f
                idx < activeIdx -> 0.72f
                else -> -0.72f
            }
            val sympatheticNonce = if (activeIdx >= 0 && activeIdx != idx) waveNonce else 0
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                LivingBotAvatar(
                    params = slot.params,
                    expression = slot.expression,
                    sizeDp = avatarSizeDp,
                    darkTheme = darkTheme,
                    reduceMotionOverride = reduceMotionOverride,
                    gazeX = neighborGazeX,
                    gazeY = 0f,
                    pokeNonce = sympatheticNonce,
                    pokeKind = PokeKind.NOD,
                    onInteract = {
                        activeIdx = idx
                        waveNonce++
                    },
                )
                Text(
                    text = slot.roleLabel,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = labelCol,
                )
            }
        }
    }
}
