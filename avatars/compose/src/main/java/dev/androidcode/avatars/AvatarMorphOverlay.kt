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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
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
 * Production 60fps Expressive Avatar Composable supporting ALL 54 [BotExpression]s,
 * 14 [MorphIndicator] HUD overlays, interactive [PokeKind] triggers, 2.5D gaze/gyroscope tilt,
 * and EVERY release skin (Core Đội Hình + all 46 public skins in [SkinRegistry]).
 */
@Composable
fun ExpressiveBotAvatar(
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

    // At <= 24dp always render crisp simplified glyph for readability (Bible Section 6.2 & 7)
    if (sizeDp <= 24.dp) {
        DoiHinhGlyph(
            params = params.copy(state = expression.coreState),
            sizeDp = sizeDp,
            darkTheme = darkTheme,
            modifier = modifier.semantics { contentDescription = "${params.contentDescription()} (${expression.displayNameVi})" },
        )
        return
    }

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

    // Touch tick so recomposition reads latest 60fps spring pose
    @Suppress("UNUSED_VARIABLE")
    val tick = frameTick
    val frame = controller.snapshot(disabled = params.disabled)

    val skin = SkinRegistry.findReleaseSkin(params.skinId)
    val actorBitmap: Bitmap? = remember(context, skin?.id, params.figure, expression.coreState) {
        if (skin == null) null
        else runCatching {
            val path = skin.actorAssetPath(params.copy(state = expression.coreState))
            context.assets.open(path).use { BitmapFactory.decodeStream(it) }
        }.getOrNull()
    }

    val grayFilter = remember(frame.grayscale) {
        if (frame.grayscale <= 0.02f) null
        else ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(1f - frame.grayscale * 0.92f) })
    }

    val morphCoreScale = 1f - 0.42f * frame.morphAmount
    val effectiveParams = params.copy(state = expression.coreState)

    Box(
        modifier = modifier
            .size(sizeDp)
            .semantics { contentDescription = "${params.contentDescription()} — ${expression.displayNameVi}" },
        contentAlignment = Alignment.Center,
    ) {
        // Layer 1: Dynamic contact shadow + Back glow
        Canvas(modifier = Modifier.fillMaxSize()) {
            val s = min(size.width, size.height)
            val shadowW = s * 0.38f * frame.shadowScale
            val shadowH = s * 0.07f * frame.shadowScale
            drawOval(
                color = Color.Black.copy(alpha = (if (darkTheme) 0.34f else 0.14f) * frame.alpha * (1f - frame.morphAmount * 0.6f)),
                topLeft = Offset(size.width / 2f - shadowW / 2f, size.height * 0.84f - shadowH / 2f),
                size = Size(shadowW, shadowH),
            )
            if (frame.morphAmount > 0.05f) {
                drawCircle(
                    color = accentColor.copy(alpha = 0.12f * frame.morphAmount),
                    radius = s * 0.25f * frame.morphAmount,
                    center = Offset(size.width / 2f, size.height / 2f),
                )
            }
        }

        // Layer 2: 2.5D Spring-Physics Animated Character (Core Đội Hình OR any of 46 Release Skins!)
        val yawRad = frame.yawDeg * (PI / 180.0)
        val foreshortenX = (0.35f + 0.65f * abs(cos(yawRad)).toFloat()).coerceIn(0.35f, 1f)
        val actorModifier = Modifier
            .fillMaxSize()
            .graphicsLayer {
                val unit = size.width / DoiHinhPaths.VIEWBOX
                translationX = frame.offsetX * unit
                translationY = frame.offsetY * unit
                scaleX = frame.scaleX * morphCoreScale * foreshortenX
                scaleY = frame.scaleY * morphCoreScale
                rotationZ = frame.rotationDeg
                rotationY = (frame.yawDeg % 360f)
                rotationX = frame.pitchDeg
                cameraDistance = 12f * density
                alpha = frame.alpha
            }

        if (actorBitmap != null) {
            Image(
                bitmap = actorBitmap.asImageBitmap(),
                contentDescription = null,
                colorFilter = grayFilter,
                modifier = actorModifier,
            )
        } else {
            DoiHinhCanvas(
                params = effectiveParams,
                sizeDp = sizeDp,
                darkTheme = darkTheme,
                motion = AvatarMotionFrame(displayState = expression.coreState, overallAlpha = frame.alpha),
                parallaxX = gazeX,
                parallaxY = gazeY,
                modifier = actorModifier,
            )
        }

        // Layer 3: Crisp Vector Morph Indicator + Expressive Reaction Cue Overlay
        Canvas(modifier = Modifier.fillMaxSize()) {
            val s = min(size.width, size.height)
            if (frame.activeMorph != null && frame.morphAmount > 0.02f) {
                drawMorphIndicator(
                    kind = frame.activeMorph,
                    t = frame.elapsedSec,
                    amount = frame.morphAmount,
                    color = accentColor,
                    canvasSize = s,
                )
            }
            if (expression.cue != null && !params.disabled) {
                drawReactionCue(
                    cue = expression.cue,
                    t = frame.elapsedSec,
                    color = accentColor,
                    canvasSize = s,
                )
            }
            if (frame.sparkAmount > 0.02f) {
                drawCircle(
                    color = accentColor.copy(alpha = 0.45f * frame.sparkAmount),
                    radius = s * (0.34f + 0.14f * frame.sparkAmount),
                    center = Offset(size.width / 2f, size.height / 2f),
                    style = Stroke(width = s * 0.028f),
                )
            }
        }
    }
}

private fun DrawScope.drawMorphIndicator(
    kind: MorphIndicator,
    t: Float,
    amount: Float,
    color: Color,
    canvasSize: Float,
) {
    val cx = size.width / 2f
    val cy = size.height / 2f
    val r = canvasSize * 0.41f
    val strokeW = canvasSize * 0.036f
    val a = amount.coerceIn(0f, 1f)

    when (kind) {
        MorphIndicator.DOTS -> {
            val baseY = cy + r * 0.78f
            val gap = canvasSize * 0.09f
            for (i in -1..1) {
                val phase = sin((t * 5.2f) - i * 0.75f).coerceAtLeast(0f)
                val dotR = canvasSize * (0.030f + 0.012f * phase)
                drawCircle(
                    color = color.copy(alpha = (0.45f + 0.55f * phase) * a),
                    radius = dotR,
                    center = Offset(cx + i * gap, baseY - phase * canvasSize * 0.055f),
                )
            }
        }
        MorphIndicator.ORBIT -> {
            drawCircle(color.copy(alpha = 0.18f * a), radius = r, center = Offset(cx, cy), style = Stroke(strokeW * 0.55f))
            for (i in 0 until 5) {
                val ang = t * 2.4f + i * (2f * PI.toFloat() / 5f)
                val px = cx + cos(ang) * r
                val py = cy + sin(ang) * r
                val dotR = canvasSize * (0.024f + 0.012f * (0.5f + 0.5f * sin(ang)))
                drawCircle(color.copy(alpha = (0.45f + 0.55f * (i / 4f)) * a), radius = dotR, center = Offset(px, py))
            }
        }
        MorphIndicator.RADAR -> {
            for (i in 0 until 3) {
                val p = ((t * 0.55f + i / 3f) % 1f)
                drawCircle(
                    color = color.copy(alpha = (1f - p) * 0.85f * a),
                    radius = canvasSize * (0.18f + 0.28f * p),
                    center = Offset(cx, cy),
                    style = Stroke(width = strokeW * (1f - 0.5f * p)),
                )
            }
            val sweepDeg = (t * 140f) % 360f
            drawArc(
                color = color.copy(alpha = 0.55f * a),
                startAngle = sweepDeg,
                sweepAngle = 55f,
                useCenter = false,
                topLeft = Offset(cx - r, cy - r),
                size = Size(r * 2f, r * 2f),
                style = Stroke(width = strokeW * 0.9f, cap = StrokeCap.Round),
            )
        }
        MorphIndicator.PROGRESS -> {
            val pct = ((t % 2.5f) / 2.5f)
            drawCircle(color.copy(alpha = 0.18f * a), radius = r, center = Offset(cx, cy), style = Stroke(strokeW))
            drawArc(
                color = color.copy(alpha = 0.95f * a),
                startAngle = -90f,
                sweepAngle = 360f * pct,
                useCenter = false,
                topLeft = Offset(cx - r, cy - r),
                size = Size(r * 2f, r * 2f),
                style = Stroke(width = strokeW, cap = StrokeCap.Round),
            )
        }
        MorphIndicator.SPAWNING -> {
            val p = ((t % 2.0f) / 2.0f)
            val ease = 1f - (1f - p) * (1f - p)
            for (i in 0 until 6) {
                val ang = i * (PI.toFloat() / 3f) + p * 1.4f
                val dist = r * (1.05f - 0.72f * ease)
                drawCircle(
                    color = color.copy(alpha = sin(PI * p).toFloat() * a),
                    radius = canvasSize * 0.032f * (0.6f + 0.4f * (1f - p)),
                    center = Offset(cx + cos(ang) * dist, cy + sin(ang) * dist),
                )
            }
        }
        MorphIndicator.LOADING -> {
            val deg = (t * 210f) % 360f
            drawArc(
                color = color.copy(alpha = 0.92f * a),
                startAngle = deg,
                sweepAngle = 110f,
                useCenter = false,
                topLeft = Offset(cx - r, cy - r),
                size = Size(r * 2f, r * 2f),
                style = Stroke(width = strokeW, cap = StrokeCap.Round),
            )
            val r2 = r * 0.80f
            drawArc(
                color = color.copy(alpha = 0.55f * a),
                startAngle = -deg * 1.3f,
                sweepAngle = 85f,
                useCenter = false,
                topLeft = Offset(cx - r2, cy - r2),
                size = Size(r2 * 2f, r2 * 2f),
                style = Stroke(width = strokeW * 0.75f, cap = StrokeCap.Round),
            )
        }
        MorphIndicator.DICTATING -> {
            val baseY = cy + r * 0.78f
            val gap = canvasSize * 0.068f
            for (i in -2..2) {
                val h = canvasSize * (0.045f + 0.075f * abs(sin(t * 6.5f + i * 1.15f)))
                drawRoundRect(
                    color = color.copy(alpha = 0.90f * a),
                    topLeft = Offset(cx + i * gap - canvasSize * 0.018f, baseY - h / 2f),
                    size = Size(canvasSize * 0.036f, h),
                    cornerRadius = CornerRadius(canvasSize * 0.018f, canvasSize * 0.018f),
                )
            }
        }
        MorphIndicator.SENDING -> {
            for (i in 0 until 3) {
                val p = ((t * 0.95f + i / 3f) % 1f)
                val px = cx + r * (0.25f + 0.85f * p)
                val py = cy - r * (0.25f + 0.85f * p)
                drawCircle(color.copy(alpha = (1f - p) * a), radius = canvasSize * (0.036f - 0.014f * p), center = Offset(px, py))
            }
        }
        MorphIndicator.RECEIVING -> {
            for (i in 0 until 3) {
                val p = ((t * 0.95f + i / 3f) % 1f)
                val px = cx + r * (1.05f - 0.80f * p)
                val py = cy - r * (1.05f - 0.80f * p)
                drawCircle(color.copy(alpha = p * a), radius = canvasSize * (0.022f + 0.016f * p), center = Offset(px, py))
            }
        }
        MorphIndicator.UPLOADING -> {
            for (i in 0 until 3) {
                val p = ((t * 1.0f + i / 3f) % 1f)
                val py = cy + r * 0.75f - r * 1.55f * p
                val px = cx + (i - 1) * canvasSize * 0.14f
                drawCircle(color.copy(alpha = sin(PI * p).toFloat() * a), radius = canvasSize * 0.028f, center = Offset(px, py))
            }
        }
        MorphIndicator.WRITING -> {
            val baseY = cy + r * 0.78f
            val p = ((t * 0.7f) % 1f)
            val x0 = cx - r * 0.65f
            val x1 = cx + r * 0.65f
            val curX = x0 + (x1 - x0) * p
            val waveY = baseY + sin(p * 14f) * canvasSize * 0.025f
            val path = Path().apply {
                moveTo(x0, baseY)
                var x = x0
                while (x <= curX) {
                    val u = (x - x0) / (x1 - x0)
                    lineTo(x, baseY + sin(u * 14f) * canvasSize * 0.022f)
                    x += canvasSize * 0.02f
                }
            }
            drawPath(path, color.copy(alpha = 0.88f * a), style = Stroke(strokeW * 0.8f, cap = StrokeCap.Round))
            drawCircle(color.copy(alpha = a), radius = canvasSize * 0.028f, center = Offset(curX, waveY))
        }
        MorphIndicator.ALERTING -> {
            val pulse = 0.5f + 0.5f * sin(t * 10f)
            drawCircle(
                color = Color(0xFFD7263D).copy(alpha = (0.35f + 0.65f * pulse) * a),
                radius = r,
                center = Offset(cx, cy),
                style = Stroke(width = strokeW * (0.85f + 0.35f * pulse)),
            )
            drawCircle(Color(0xFFD7263D).copy(alpha = a), radius = canvasSize * 0.075f, center = Offset(cx + r * 0.68f, cy - r * 0.68f))
        }
        MorphIndicator.BOUNCING -> {
            val u = (t * 1.4f) % 1f
            val arcY = cy - r * 0.82f + abs(sin(PI * u)).toFloat() * (-canvasSize * 0.09f)
            val arcX = cx + (u - 0.5f) * r * 1.2f
            drawCircle(color.copy(alpha = 0.95f * a), radius = canvasSize * 0.042f, center = Offset(arcX, arcY))
        }
        MorphIndicator.POWERING_DOWN -> {
            val p = 0.5f + 0.5f * cos(t * 2.2f)
            drawCircle(
                color = Color(0xFF8B949E).copy(alpha = (0.25f + 0.45f * p) * a),
                radius = r * (0.94f + 0.05f * p),
                center = Offset(cx, cy),
                style = Stroke(width = strokeW * 0.85f),
            )
        }
    }
}

private fun DrawScope.drawReactionCue(
    cue: ReactionCue,
    t: Float,
    color: Color,
    canvasSize: Float,
) {
    val cx = size.width / 2f
    val cy = size.height / 2f
    val r = canvasSize * 0.40f
    when (cue) {
        ReactionCue.CONFETTI, ReactionCue.STARBURST, ReactionCue.SPARKLE -> {
            val cols = listOf(Color(0xFFFFD54A), Color(0xFF2E9E5B), Color(0xFF2F6FD6), Color(0xFFD7263D))
            for (i in 0 until 6) {
                val p = ((t * 0.8f + i / 6f) % 1f)
                val ang = -PI.toFloat() * 0.85f + i * 0.42f
                val dist = r * (0.65f + 0.42f * p)
                drawCircle(
                    color = cols[i % cols.size].copy(alpha = sin(PI * p).toFloat()),
                    radius = canvasSize * 0.024f,
                    center = Offset(cx + cos(ang) * dist, cy + sin(ang) * dist),
                )
            }
        }
        ReactionCue.ZZZ -> {
            for (i in 0 until 2) {
                val p = ((t * 0.45f + i * 0.5f) % 1f)
                val x = cx + r * (0.45f + 0.35f * p)
                val y = cy - r * (0.35f + 0.55f * p)
                drawCircle(Color(0xFF8B949E).copy(alpha = sin(PI * p).toFloat() * 0.75f), radius = canvasSize * (0.020f + 0.012f * p), center = Offset(x, y))
            }
        }
        ReactionCue.BLUSH -> {
            val p = 0.6f + 0.4f * sin(t * 3.5f)
            drawCircle(Color(0xFFF472B6).copy(alpha = 0.25f * p), radius = canvasSize * 0.14f, center = Offset(cx, cy))
        }
        ReactionCue.STEAM, ReactionCue.ALERT -> {
            val p = 0.5f + 0.5f * sin(t * 9f)
            drawCircle(Color(0xFFD7263D).copy(alpha = 0.22f + 0.22f * p), radius = r, center = Offset(cx, cy), style = Stroke(canvasSize * 0.026f))
        }
        ReactionCue.CHECK -> {
            drawCircle(Color(0xFF2E9E5B).copy(alpha = 0.85f), radius = r, center = Offset(cx, cy), style = Stroke(canvasSize * 0.030f))
        }
        ReactionCue.GLEAM -> {
            val p = ((t * 0.55f) % 1f)
            val ang = -35f
            rotate(ang, Offset(cx, cy)) {
                drawLine(
                    color = Color(0xFFFFE082).copy(alpha = sin(PI * p).toFloat() * 0.55f),
                    start = Offset(cx - r + p * r * 2f, cy - r * 0.6f),
                    end = Offset(cx - r + p * r * 2f, cy + r * 0.6f),
                    strokeWidth = canvasSize * 0.045f,
                    cap = StrokeCap.Round,
                )
            }
        }
        else -> {
            val p = 0.5f + 0.5f * sin(t * 3.2f)
            drawCircle(
                color = color.copy(alpha = 0.22f + 0.28f * p),
                radius = r,
                center = Offset(cx, cy),
                style = Stroke(width = canvasSize * 0.022f, join = StrokeJoin.Round),
            )
        }
    }
}
