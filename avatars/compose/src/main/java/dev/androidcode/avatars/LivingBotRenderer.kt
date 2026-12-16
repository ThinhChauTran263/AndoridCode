package dev.androidcode.avatars

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/**
 * 10 smoothly morphing 3D spherical eye moods (1:1 parity with `living_engine_js.py`).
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

internal data class EyeShapeSpec(
    val w: Float,
    val h: Float,
    val curve: Float,
    val tiltDeg: Float,
    val oy: Float,
    val angry: Float,
)

internal object LivingEyeGeometry {
    private fun pair(s: EyeShapeSpec) = s to s

    val DEFS: Map<EyeMood, Pair<EyeShapeSpec, EyeShapeSpec>> = mapOf(
        EyeMood.NEUTRAL to pair(EyeShapeSpec(0.105f, 0.215f, 0f, 0f, 0f, 0f)),
        EyeMood.HAPPY to pair(EyeShapeSpec(0.155f, 0.090f, 1f, 0f, -0.02f, 0f)),
        EyeMood.SURPRISED to pair(EyeShapeSpec(0.145f, 0.285f, 0f, 0f, -0.03f, 0f)),
        EyeMood.SAD to (
            EyeShapeSpec(0.105f, 0.175f, -0.15f, -25f, 0.04f, 0f) to
                EyeShapeSpec(0.105f, 0.175f, -0.15f, 25f, 0.04f, 0f)
            ),
        EyeMood.SLEEPY to pair(EyeShapeSpec(0.150f, 0.055f, -0.90f, 0f, 0.04f, 0f)),
        EyeMood.SQUINTED to pair(EyeShapeSpec(0.165f, 0.070f, 0f, 0f, 0.01f, 0f)),
        EyeMood.CALM to pair(EyeShapeSpec(0.145f, 0.135f, 0.12f, 0f, 0f, 0f)),
        EyeMood.INSPECTING to (
            EyeShapeSpec(0.155f, 0.235f, 0f, 0f, -0.02f, 0f) to
                EyeShapeSpec(0.125f, 0.110f, 0f, 0f, 0.02f, 0f)
            ),
        EyeMood.CONFUSED to (
            EyeShapeSpec(0.135f, 0.210f, 0.30f, -13f, -0.05f, 0f) to
                EyeShapeSpec(0.130f, 0.120f, -0.30f, 14f, 0.05f, 0f)
            ),
        EyeMood.ANGRY to (
            EyeShapeSpec(0.135f, 0.175f, 0f, 20f, 0.02f, 1f) to
                EyeShapeSpec(0.135f, 0.175f, 0f, -20f, 0.02f, 1f)
            ),
    )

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

    fun lerpSpec(a: EyeShapeSpec, b: EyeShapeSpec, t: Float): EyeShapeSpec {
        val u = t.coerceIn(0f, 1f).let { it * it * (3f - 2f * it) }
        return EyeShapeSpec(
            w = a.w + (b.w - a.w) * u,
            h = a.h + (b.h - a.h) * u,
            curve = a.curve + (b.curve - a.curve) * u,
            tiltDeg = a.tiltDeg + (b.tiltDeg - a.tiltDeg) * u,
            oy = a.oy + (b.oy - a.oy) * u,
            angry = a.angry + (b.angry - a.angry) * u,
        )
    }
}

enum class LivingArchetype {
    FOOTBALLER, TEAPOT, ORIGAMI, LANTERN, CYBERPET, CLOUD, FLASK, GHOST,
    ASTRONAUT, MECHA, PUPPET, KEYCAP, GEM, SHIELD, CLASSIC_ORB,
}

data class LivingSkinTheme(
    val archetype: LivingArchetype,
    val primary: Color,
    val shade: Color,
    val accent: Color,
    val eyeColor: Color,
    val shiny: Float = 0.88f,
    val isVisor: Boolean = false,
)

object LivingThemeCatalog {
    fun resolve(skinId: String, palette: AvatarPalette): LivingSkinTheme = when (skinId) {
        "doi-hinh" -> LivingSkinTheme(LivingArchetype.FOOTBALLER, palette.primary, palette.primary.copy(alpha = 0.85f), palette.secondary, Color(0xFF1E293B), 0.92f)
        "gom-lam" -> LivingSkinTheme(LivingArchetype.TEAPOT, Color(0xFFFFFFFF), Color(0xFFDCE7F5), Color(0xFF1E4B9A), Color(0xFF1E3A8A), 0.95f)
        "giay-xep" -> LivingSkinTheme(LivingArchetype.ORIGAMI, Color(0xFFFFF7ED), Color(0xFFFDBA74), Color(0xFFEA580C), Color(0xFF111827), 0.35f)
        "den-long" -> LivingSkinTheme(LivingArchetype.LANTERN, Color(0xFFFB7185), Color(0xFFB91C1C), Color(0xFFFACC15), Color(0xFFFEF08A), 0.78f)
        "mach-sang" -> LivingSkinTheme(LivingArchetype.CYBERPET, Color(0xFF1E293B), Color(0xFF090D16), Color(0xFF22D3EE), Color(0xFF67E8F9), 0.88f, true)
        "thoi-tiet" -> LivingSkinTheme(LivingArchetype.CLOUD, Color(0xFFFFFFFF), Color(0xFFBAE6FD), Color(0xFFFBBF24), Color(0xFF111827), 0.72f)
        "thi-nghiem" -> LivingSkinTheme(LivingArchetype.FLASK, Color(0xFFE0F2FE), Color(0xFF7DD3FC), Color(0xFFA855F7), Color(0xFFFFFFFF), 0.96f)
        "h-ascii" -> LivingSkinTheme(LivingArchetype.GHOST, Color(0xFF14532D), Color(0xFF052E16), Color(0xFF4ADE80), Color(0xFF86EFAC), 0.80f, true)
        "vu-tru", "dua-xe" -> LivingSkinTheme(LivingArchetype.ASTRONAUT, Color(0xFFF8FAFC), Color(0xFFCBD5E1), Color(0xFFF59E0B), Color(0xFF67E8F9), 0.95f, true)
        "mecha" -> LivingSkinTheme(LivingArchetype.MECHA, Color(0xFFF8FAFC), Color(0xFF94A3B8), Color(0xFF2563EB), Color(0xFF67E8F9), 0.95f, true)
        "roi-nuoc" -> LivingSkinTheme(LivingArchetype.PUPPET, Color(0xFFFDE68A), Color(0xFFD97706), Color(0xFFDC2626), Color(0xFF111827), 0.88f)
        "h-keycap", "khoi-voxel", "h-bbs" -> LivingSkinTheme(LivingArchetype.KEYCAP, Color(0xFFF1F5F9), Color(0xFF94A3B8), Color(0xFF38BDF8), Color(0xFF111827), 0.85f)
        "xuc-xac", "tarot", "h-glitch" -> LivingSkinTheme(LivingArchetype.GEM, Color(0xFFC084FC), Color(0xFF6D28D9), Color(0xFFFDE047), Color(0xFFFFFFFF), 0.96f)
        "a-patch", "a-poster", "a-dogtag" -> LivingSkinTheme(LivingArchetype.SHIELD, Color(0xFF3F6212), Color(0xFF1A2E05), Color(0xFFFACC15), Color(0xFFFEF08A), 0.60f)
        else -> LivingSkinTheme(LivingArchetype.CLASSIC_ORB, palette.primary, palette.secondary, Color(0xFFFACC15), Color(0xFFFFFFFF), 0.88f)
    }
}

/**
 * Production 60fps 3D-Shaded Living Bot Composable for AndroidCode.
 *
 * Renders resolution-independent procedural 3D studio shading, 10 smoothly morphing spherical
 * eye moods with natural blinking + gaze tracking, secondary spring props, and 14 seamless
 * body-to-3D-orb morph indicators across Core Đội Hình and all 46 public skins.
 */
@Composable
fun LivingBotAvatar(
    params: AvatarParams,
    expression: BotExpression = BotExpression.fromCoreState(params.effectiveState),
    sizeDp: Dp = 96.dp,
    modifier: Modifier = Modifier,
    darkTheme: Boolean = isSystemInDarkTheme(),
    accentColor: Color = AvatarTokens.stateColor(expression.coreState, darkTheme),
    holdEyeMood: EyeMood? = null,
    facelessCore: Boolean = false,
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

    val controller = remember { AvatarMotionController(expression, reduceMotion) }
    controller.reduceMotion = reduceMotion
    LaunchedEffect(expression, holdEyeMood) { controller.setExpression(expression, holdEyeMood) }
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
    val palette = AvatarTokens.PALETTES[params.paletteIndex.coerceIn(0, AvatarTokens.PALETTES.lastIndex)]
    val theme = remember(params.skinId, palette) { LivingThemeCatalog.resolve(params.skinId, palette) }

    Canvas(
        modifier = modifier
            .size(sizeDp)
            .semantics { contentDescription = "${params.contentDescription()} — ${expression.displayNameVi}" },
    ) {
        val s = min(size.width, size.height)
        val cx = size.width / 2f
        val cy = size.height / 2f
        val unit = s / 512f

        // 1. Soft studio ambient contact shadow on floor
        if (frame.morphAmount < 0.85f) {
            val shR = s * 0.24f * frame.shadowScale
            drawOval(
                color = Color.Black.copy(alpha = (if (darkTheme) 0.42f else 0.16f) * frame.alpha * (1f - frame.morphAmount)),
                topLeft = Offset(cx + frame.offsetX * unit * 0.5f - shR, s * 0.84f - shR * 0.24f),
                size = Size(shR * 2f, shR * 0.48f),
            )
        }

        // 2. Evolution Lv.4/5 Golden Aura
        if (params.evolution.level >= 4 && !params.disabled) {
            val pulse = 0.72f + 0.28f * sin(frame.elapsedSec * 2.8f)
            drawCircle(
                brush = Brush.radialGradient(
                    0f to AvatarTokens.Gold.copy(alpha = (if (params.evolution.level >= 5) 0.34f else 0.18f) * pulse),
                    1f to Color.Transparent,
                    center = Offset(cx, cy),
                    radius = s * 0.45f,
                ),
                radius = s * 0.45f,
                center = Offset(cx, cy),
            )
        }

        // 3. Articulated 3D-Shaded Body & Live Spherical Eyes (smoothly folds into Morph Core!)
        val bodyVis = (1f - frame.morphAmount * 1.15f).coerceIn(0f, 1f)
        if (bodyVis > 0.01f) {
            val bodyScale = 1f - 0.52f * frame.morphAmount
            val baseY = cy + s * 0.26f
            translate(left = cx + frame.offsetX * unit, top = baseY + frame.offsetY * unit) {
                rotate(degrees = frame.rotationDeg, pivot = Offset.Zero) {
                    scale(scaleX = frame.scaleX * bodyScale, scaleY = frame.scaleY * bodyScale, pivot = Offset.Zero) {
                        translate(top = -s * 0.26f) {
                            drawLiving3DBody(
                                s = s,
                                f = frame,
                                theme = theme,
                                darkTheme = darkTheme,
                                alpha = frame.alpha * bodyVis,
                                faceless = facelessCore && params.skinId == "doi-hinh",
                            )
                        }
                    }
                }
            }
        }

        // 4. Seamless 3D Morph Core & Vector Indicator
        if (frame.activeMorph != null && frame.morphAmount > 0.02f) {
            drawSeamless3DMorph(
                kind = frame.activeMorph,
                t = frame.elapsedSec,
                m = frame.morphAmount,
                s = s,
                col = if (frame.grayscale > 0.5f) Color(0xFF94A3B8) else accentColor,
            )
        }

        // 5. Spark Poke Halo
        if (frame.sparkAmount > 0.02f) {
            drawCircle(
                color = accentColor.copy(alpha = 0.65f * frame.sparkAmount),
                radius = s * (0.30f + 0.15f * frame.sparkAmount),
                center = Offset(cx, cy),
                style = Stroke(width = s * 0.028f),
            )
        }
    }
}

private fun DrawScope.drawLiving3DBody(
    s: Float,
    f: ExpressiveMotionFrame,
    theme: LivingSkinTheme,
    darkTheme: Boolean,
    alpha: Float,
    faceless: Boolean,
) {
    val r = s * 0.275f
    val yawNorm = (((f.yawDeg % 360f) + 540f) % 360f) - 180f
    val c0 = if (f.grayscale > 0.5f) Color(0xFFCBD5E1) else theme.primary
    val c1 = if (f.grayscale > 0.5f) Color(0xFF64748B) else theme.shade
    val c2 = if (f.grayscale > 0.5f) Color(0xFF94A3B8) else theme.accent

    val lightX = -r * 0.34f - (yawNorm.coerceIn(-45f, 45f) / 45f) * r * 0.16f
    val lightY = -r * 0.38f - (f.pitchDeg.coerceIn(-30f, 30f) / 30f) * r * 0.14f
    val sphereBrush = Brush.radialGradient(
        0.0f to Color.White.copy(alpha = 0.34f * alpha),
        0.55f to c0.copy(alpha = alpha),
        1.0f to c1.copy(alpha = alpha),
        center = Offset(lightX, lightY),
        radius = r * 1.18f,
    )

    if (theme.archetype == LivingArchetype.FOOTBALLER) {
        // Articulated 3D torso + legs + arms + independent glossy egg head
        drawRoundRect(
            brush = sphereBrush,
            topLeft = Offset(-r * 0.54f, -r * 0.02f),
            size = Size(r * 1.08f, r * 0.78f),
            cornerRadius = CornerRadius(r * 0.24f, r * 0.24f),
        )
        // Boots
        for (side in listOf(-1f, 1f)) {
            drawOval(
                color = Color(0xFF1E293B).copy(alpha = alpha),
                topLeft = Offset(side * r * 0.28f - r * 0.17f, r * 0.88f),
                size = Size(r * 0.34f, r * 0.20f),
            )
        }
        // Independent glossy egg head
        val headR = r * 0.56f
        translate(left = f.eyeGazeX * r * 0.08f, top = -r * 0.52f) {
            rotate(degrees = f.rotationDeg * 0.4f + f.propLag * 8f, pivot = Offset.Zero) {
                drawOval(
                    brush = Brush.radialGradient(
                        0f to Color(0xFFFFF7EC).copy(alpha = alpha),
                        0.6f to Color(0xFFF4E5D2).copy(alpha = alpha),
                        1f to Color(0xFFDDB892).copy(alpha = alpha),
                        center = Offset(-headR * 0.3f, -headR * 0.35f),
                        radius = headR * 1.2f,
                    ),
                    topLeft = Offset(-headR * 0.94f, -headR * 1.06f),
                    size = Size(headR * 1.88f, headR * 2.12f),
                )
                if (!faceless) {
                    drawSpherical3DEyes(headR * 0.96f, f, theme.eyeColor.copy(alpha = alpha), false)
                }
            }
        }
        return
    }

    // Main sculpted 3D silhouette (sphere / keycap / cloud / origami / gem)
    when (theme.archetype) {
        LivingArchetype.KEYCAP -> {
            drawRoundRect(brush = sphereBrush, topLeft = Offset(-r * 0.90f, -r * 0.86f), size = Size(r * 1.80f, r * 1.72f), cornerRadius = CornerRadius(r * 0.32f, r * 0.32f))
        }
        LivingArchetype.CLOUD -> {
            drawCircle(brush = sphereBrush, radius = r * 0.70f, center = Offset(0f, -r * 0.18f))
            drawCircle(brush = sphereBrush, radius = r * 0.54f, center = Offset(-r * 0.56f, r * 0.15f))
            drawCircle(brush = sphereBrush, radius = r * 0.54f, center = Offset(r * 0.56f, r * 0.15f))
            drawCircle(brush = sphereBrush, radius = r * 0.60f, center = Offset(0f, r * 0.28f))
        }
        else -> {
            drawCircle(brush = sphereBrush, radius = r * 0.94f, center = Offset.Zero)
            drawCircle(
                color = (if (darkTheme) Color.White else Color(0xFF0F172A)).copy(alpha = 0.10f * alpha),
                radius = r * 0.94f,
                center = Offset.Zero,
                style = Stroke(width = max(1.2f, r * 0.03f)),
            )
        }
    }

    // Reflective visor for space/mecha/cyber sets
    if (theme.archetype == LivingArchetype.ASTRONAUT || theme.archetype == LivingArchetype.MECHA) {
        val vx = (yawNorm / 90f).coerceIn(-0.5f, 0.5f) * r * 0.42f
        drawRoundRect(
            color = Color(0xFF0F172A).copy(alpha = alpha),
            topLeft = Offset(vx - r * 0.68f, -r * 0.40f),
            size = Size(r * 1.36f, r * 0.78f),
            cornerRadius = CornerRadius(r * 0.36f, r * 0.36f),
        )
        drawRoundRect(
            color = c2.copy(alpha = alpha),
            topLeft = Offset(vx - r * 0.68f, -r * 0.40f),
            size = Size(r * 1.36f, r * 0.78f),
            cornerRadius = CornerRadius(r * 0.36f, r * 0.36f),
            style = Stroke(width = r * 0.06f),
        )
    }

    // Specular 3D studio highlight
    drawOval(
        color = Color.White.copy(alpha = theme.shiny * 0.32f * alpha),
        topLeft = Offset(-r * 0.62f, -r * 0.57f),
        size = Size(r * 0.56f, r * 0.30f),
    )

    // Live 3D-projected morphing spherical eyes!
    drawSpherical3DEyes(r, f, theme.eyeColor.copy(alpha = alpha), theme.isVisor)
}

private fun DrawScope.drawSpherical3DEyes(
    r: Float,
    f: ExpressiveMotionFrame,
    eyeColor: Color,
    isVisor: Boolean,
) {
    val yawNorm = (((f.yawDeg % 360f) + 540f) % 360f) - 180f
    val faceVis = (1f - (abs(yawNorm) - 68f) / 22f).coerceIn(0f, 1f)
    if (faceVis <= 0.01f) return

    val lookX = (f.eyeGazeX * 0.24f + (yawNorm / 90f) * 0.34f).coerceIn(-0.44f, 0.44f) * r
    val lookY = (f.eyeGazeY * 0.20f + (f.pitchDeg / 90f) * 0.24f).coerceIn(-0.34f, 0.34f) * r
    val eyeSep = r * 0.33f * cos(yawNorm.coerceIn(-75f, 75f) * (PI / 180.0) * 0.65).toFloat()

    val fromPair = LivingEyeGeometry.DEFS[f.previousEyeMood] ?: LivingEyeGeometry.DEFS.getValue(EyeMood.NEUTRAL)
    val toPair = LivingEyeGeometry.DEFS[f.eyeMood] ?: LivingEyeGeometry.DEFS.getValue(EyeMood.NEUTRAL)
    var leftSpec = LivingEyeGeometry.lerpSpec(fromPair.first, toPair.first, f.eyeMorphT)
    var rightSpec = LivingEyeGeometry.lerpSpec(fromPair.second, toPair.second, f.eyeMorphT)
    if (f.eyeMood == EyeMood.INSPECTING && yawNorm < -4f) {
        val tmp = leftSpec; leftSpec = rightSpec; rightSpec = tmp
    }

    listOf(leftSpec to -1f, rightSpec to 1f).forEach { (e, side) ->
        val eyeAngle = (yawNorm * PI / 180.0) + side * 0.28
        val perspW = cos(eyeAngle * 0.72).toFloat().coerceIn(0.35f, 1f)
        val ex = lookX + side * eyeSep
        val ey = lookY + e.oy * r
        val ew = e.w * r * perspW
        val eh = max(r * 0.022f, e.h * r * (1f - f.blinkAmount * 0.90f))

        translate(left = ex, top = ey) {
            rotate(degrees = e.tiltDeg, pivot = Offset.Zero) {
                if (abs(e.curve) > 0.45f && f.blinkAmount < 0.7f) {
                    val dir = if (e.curve > 0f) -1f else 1f
                    val path = Path().apply {
                        moveTo(-ew * 1.08f, -dir * eh * 0.45f)
                        quadraticTo(0f, dir * eh * 1.55f, ew * 1.08f, -dir * eh * 0.45f)
                    }
                    drawPath(
                        path = path,
                        color = eyeColor.copy(alpha = eyeColor.alpha * faceVis),
                        style = Stroke(width = r * (if (e.curve > 0f) 0.092f else 0.072f), cap = StrokeCap.Round),
                    )
                } else {
                    val drawCapsule: DrawScope.() -> Unit = {
                        val cr = min(ew, eh)
                        drawRoundRect(
                            color = eyeColor.copy(alpha = eyeColor.alpha * faceVis),
                            topLeft = Offset(-ew, -eh),
                            size = Size(ew * 2f, eh * 2f),
                            cornerRadius = CornerRadius(cr, cr),
                        )
                        if (!isVisor && eh > r * 0.10f && f.blinkAmount < 0.35f) {
                            drawCircle(
                                color = Color.White.copy(alpha = 0.88f * faceVis),
                                radius = max(1.2f, min(ew, eh) * 0.34f),
                                center = Offset(-ew * 0.28f, -eh * 0.32f),
                            )
                        }
                    }
                    if (e.angry > 0.15f) {
                        val cut = Path().apply {
                            moveTo(-ew * 1.6f, -eh * (1.2f - e.angry * 0.35f * (if (side < 0f) 0f else 1.7f)))
                            lineTo(ew * 1.6f, -eh * (1.2f - e.angry * 0.35f * (if (side > 0f) 0f else 1.7f)))
                            lineTo(ew * 1.6f, eh * 1.6f)
                            lineTo(-ew * 1.6f, eh * 1.6f)
                            close()
                        }
                        clipPath(cut) { drawCapsule() }
                    } else {
                        drawCapsule()
                    }
                }
            }
        }
    }
}

private fun DrawScope.drawSeamless3DMorph(
    kind: MorphIndicator,
    t: Float,
    m: Float,
    s: Float,
    col: Color,
) {
    val cx = size.width / 2f
    val cy = size.height / 2f
    val r = s * 0.36f
    val sw = s * 0.038f

    fun drawOrb(ox: Float, oy: Float, rad: Float, alpha: Float = m) {
        drawCircle(
            brush = Brush.radialGradient(
                0f to Color.White.copy(alpha = 0.45f * alpha),
                0.55f to col.copy(alpha = alpha),
                1f to col.copy(alpha = alpha * 0.78f),
                center = Offset(ox - rad * 0.32f, oy - rad * 0.32f),
                radius = rad * 1.15f,
            ),
            radius = rad,
            center = Offset(ox, oy),
        )
    }

    when (kind) {
        MorphIndicator.DOTS -> {
            val gap = s * 0.175f
            for (i in -1..1) {
                val ph = sin(t * 5.0f - i * 0.78f).coerceAtLeast(0f)
                drawOrb(cx + i * gap, cy + s * 0.02f - ph * s * 0.11f, s * (0.068f + 0.016f * ph))
            }
        }
        MorphIndicator.ORBIT -> {
            val pts = (0 until 5).map { i ->
                val a = t * 2.5f + i * (2f * PI.toFloat() / 5f)
                val z = sin(a)
                Triple(cx + cos(a) * r * 0.92f, cy + z * r * 0.42f, z)
            }.sortedBy { it.third }
            pts.filter { it.third < 0f }.forEach { (x, y, z) -> drawOrb(x, y, s * (0.044f + 0.018f * (z + 1f) / 2f)) }
            drawOrb(cx, cy, s * 0.135f)
            pts.filter { it.third >= 0f }.forEach { (x, y, z) -> drawOrb(x, y, s * (0.044f + 0.018f * (z + 1f) / 2f)) }
        }
        MorphIndicator.RADAR -> {
            for (i in 0 until 3) {
                val p = (t * 0.55f + i / 3f) % 1f
                drawCircle(col.copy(alpha = (1f - p) * 0.85f * m), radius = s * (0.11f + 0.33f * p), center = Offset(cx, cy), style = Stroke(sw * (1.1f - 0.65f * p)))
            }
            drawOrb(cx, cy, s * 0.125f)
        }
        MorphIndicator.PROGRESS -> {
            val pct = (t % 2.6f) / 2.6f
            drawCircle(col.copy(alpha = 0.18f * m), radius = r * 0.88f, center = Offset(cx, cy), style = Stroke(sw))
            drawArc(col.copy(alpha = m), -90f, 360f * pct, false, Offset(cx - r * 0.88f, cy - r * 0.88f), Size(r * 1.76f, r * 1.76f), style = Stroke(sw, cap = StrokeCap.Round))
            drawOrb(cx, cy, s * 0.11f)
        }
        MorphIndicator.DICTATING -> {
            val gap = s * 0.105f
            val bw = s * 0.062f
            for (i in -2..2) {
                val env = 1f - abs(i) * 0.18f
                val h = s * (0.10f + 0.36f * env * (0.35f + 0.65f * abs(sin(t * 6.5f + i * 1.05f))))
                drawRoundRect(col.copy(alpha = m), Offset(cx + i * gap - bw / 2f, cy - h / 2f), Size(bw, h), CornerRadius(bw / 2f, bw / 2f))
            }
        }
        MorphIndicator.ALERTING -> {
            val pl = 0.5f + 0.5f * sin(t * 10f)
            drawCircle(Color(0xFFEF4444).copy(alpha = (0.35f + 0.65f * pl) * m), radius = r * 0.88f, center = Offset(cx, cy), style = Stroke(sw))
            drawRoundRect(Color(0xFFEF4444).copy(alpha = m), Offset(cx - s * 0.045f, cy - s * 0.22f), Size(s * 0.09f, s * 0.27f), CornerRadius(s * 0.045f, s * 0.045f))
            drawCircle(Color(0xFFEF4444).copy(alpha = m), radius = s * 0.052f, center = Offset(cx, cy + s * 0.16f))
        }
        else -> {
            drawOrb(cx, cy, s * 0.13f)
            val a = (t * 210f) % 360f
            drawArc(col.copy(alpha = 0.90f * m), a, 120f, false, Offset(cx - r * 0.86f, cy - r * 0.86f), Size(r * 1.72f, r * 1.72f), style = Stroke(sw, cap = StrokeCap.Round))
        }
    }
}
