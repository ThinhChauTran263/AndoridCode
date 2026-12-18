package dev.androidcode.avatars.v2

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.DrawStyle
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.unit.Dp
import dev.androidcode.avatars.BotState
import dev.androidcode.avatars.EvolutionState
import dev.androidcode.avatars.MedalId
import dev.androidcode.avatars.v2.BotV2Geometry.Master
import dev.androidcode.avatars.v2.BotV2Geometry.RR
import kotlinx.coroutines.launch

/**
 * v2 avatar: one shared foosball-bot skeleton, flat colours, face/pose per state.
 *
 * Cheap motion only: blink (3.6 s), breathe/bounce/shake loops (1.2 s), eye glance from tilt,
 * tap squash (280 ms), pose transitions (240 ms). [reduceMotion] freezes everything on the static pose.
 * Pure Compose (no Android Context) so it is previewable and testable; Android glue lives in BotAvatar.
 */
@Composable
fun BotV2Avatar(
    look: BotLook,
    state: BotState,
    sizeDp: Dp,
    modifier: Modifier = Modifier,
    disabled: Boolean = false,
    reduceMotion: Boolean = false,
    tiltX: Float = 0f,
    tiltY: Float = 0f,
    evolution: EvolutionState? = null,
    showStatusDot: Boolean = true,
    onTap: (() -> Unit)? = null,
) {
    val master = BotV2Geometry.forSizeDp(sizeDp.value)
    val shownState = if (disabled) BotState.IDLE else state
    val loop = rememberInfiniteTransition(label = "botv2-loop")
    val t by loop.animateFloat(0f, 1f, infiniteRepeatable(tween(BotV2Motion.LOOP_MS, easing = LinearEasing)), label = "t")
    val blinkT by loop.animateFloat(0f, 1f, infiniteRepeatable(tween(BotV2Motion.BLINK_EVERY_MS, easing = LinearEasing)), label = "blink")
    val pose = if (master.icon) BotPose() else BotV2States.pose(shownState)
    val spec = tween<Float>(if (reduceMotion) 0 else BotV2Motion.TRANSITION_MS)
    val rot by animateFloatAsState(pose.rotationDeg, spec, label = "rot")
    val pdy by animateFloatAsState(pose.dy, spec, label = "dy")
    val face = BotV2States.face(shownState)
    val visor by animateColorAsState(Color(face.visorOverride ?: look.visor), tween(if (reduceMotion) 0 else BotV2Motion.TRANSITION_MS), label = "visor")
    val tap = remember { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val tapModifier = if (onTap == null && reduceMotion) Modifier else Modifier.pointerInput(onTap, reduceMotion) {
        detectTapGestures(onTap = {
            if (!reduceMotion) scope.launch { tap.snapTo(0f); tap.animateTo(1f, tween(BotV2Motion.TAP_MS)) }
            onTap?.invoke()
        })
    }
    Canvas(
        modifier = modifier
            .size(sizeDp)
            .alpha(if (disabled) 0.55f else 1f)
            .then(tapModifier),
    ) {
        val s = size.minDimension / BotV2Geometry.VIEWBOX
        val motion = BotV2Motion.sample(shownState, t, blinkT, reduceMotion || disabled)
        val (gx, gy) = BotV2Motion.glance(tiltX, tiltY, reduceMotion || master.small)
        val squash = BotV2Motion.tapSquash(tap.value)
        scale(s, s, pivot = Offset.Zero) {
            if (master.icon) {
                // icon master: no pose / glance / marks / evolution - face + corner dot only
                clipPath(CROP_PATH) {
                    val dot = if (showStatusDot) BotV2Icon.dotColor(state, disabled) else null
                    val figure: DrawScope.() -> Unit = {
                        translate(left = motion.dx, top = motion.dy) {
                            scale(1f / squash, squash, pivot = Offset(master.pivotX, master.pivotY)) {
                                drawIconFigure(look, shownState, visor, motion.blink, disabled)
                            }
                        }
                    }
                    if (dot != null) {
                        clipPath(DOT_CUT_PATH, clipOp = ClipOp.Difference) { figure() }
                        drawCircle(Color(dot), BotV2Icon.DOT_R, Offset(BotV2Icon.DOT_X, BotV2Icon.DOT_Y))
                    } else figure()
                }
                return@scale
            }
            clipPath(CROP_PATH) {
                translate(left = motion.dx + gx * 0.4f, top = motion.dy + pdy) {
                    rotate(motion.rotationDeg + rot, Offset(master.pivotX, master.pivotY)) {
                        scale(1f / squash, squash, pivot = Offset(master.pivotX, master.pivotY)) {
                            drawFigure(master, look, face, shownState, visor, motion, gx, gy, disabled)
                        }
                    }
                }
                if (!master.small) drawWorkMarks(shownState, disabled)
                evolution?.let { drawEvolution(it, master.small, disabled) }
                if (showStatusDot && BotV2States.showsStatusDot(state, disabled)) {
                    val pulse = if (reduceMotion) 1f else 0.65f + 0.35f * kotlin.math.sin(2 * Math.PI * t).toFloat()
                    drawCircle(Color.White, 30f, Offset(382f, 130f))
                    drawCircle(Color(BotV2States.statusDotColor(state)).copy(alpha = pulse), 22f, Offset(382f, 130f))
                }
            }
        }
    }
}

// ------------------------------------------------------------------ drawing
private val CROP_PATH = Path().apply { addOval(Rect(36f, 36f, 476f, 476f)) }
private val DOT_CUT_PATH = Path().apply {
    addOval(Rect(BotV2Icon.DOT_X - BotV2Icon.DOT_CUT, BotV2Icon.DOT_Y - BotV2Icon.DOT_CUT, BotV2Icon.DOT_X + BotV2Icon.DOT_CUT, BotV2Icon.DOT_Y + BotV2Icon.DOT_CUT))
}
private val PATH_CACHE = HashMap<String, Path>()
private fun pathOf(d: String): Path = PATH_CACHE.getOrPut(d) { PathParser().parsePathString(d).toPath() }

private fun col(argb: Long, disabled: Boolean): Color = Color(if (disabled) BotV2Color.desaturate(argb) else argb)

private fun DrawScope.rr(r: RR, color: Color, style: DrawStyle = Fill) =
    drawRoundRect(color, Offset(r.x, r.y), Size(r.w, r.h), CornerRadius(r.r, r.r), style = style)

private fun DrawScope.rr(x: Float, y: Float, w: Float, h: Float, r: Float, color: Color, style: DrawStyle = Fill) =
    drawRoundRect(color, Offset(x, y), Size(w, h), CornerRadius(r, r), style = style)

private fun rrPath(r: RR) = Path().apply { addRoundRect(RoundRect(r.x, r.y, r.right, r.bottom, CornerRadius(r.r, r.r))) }

private fun round(width: Float) = Stroke(width = width, cap = StrokeCap.Round, join = StrokeJoin.Round)

private fun quad(x0: Float, y0: Float, cx: Float, cy: Float, x1: Float, y1: Float) =
    Path().apply { moveTo(x0, y0); quadraticTo(cx, cy, x1, y1) }

private fun DrawScope.drawPrims(ps: Array<P>, look: BotLook, ink: Long, pat: Long, disabled: Boolean) {
    for (p in ps) {
        val argb = when (p.role) {
            R_ACC -> look.acc
            R_ACC2 -> look.acc2
            R_INK -> ink
            R_PAT -> pat
            R_ACC_SHADE -> BotV2Color.shade(look.acc, -0.12)
            else -> p.fixed
        }
        val color = col(argb, disabled).copy(alpha = p.alpha)
        val style: DrawStyle = if (p.stroke > 0f) {
            Stroke(width = p.stroke, cap = StrokeCap.Round, join = StrokeJoin.Round,
                pathEffect = if (p.dash) PathEffect.dashPathEffect(floatArrayOf(14f, 12f)) else null)
        } else Fill
        val g = p.g
        rotate(p.rot, Offset(p.rotX, p.rotY)) {
            when (p.kind) {
                K_RECT -> drawRoundRect(color, Offset(g[0], g[1]), Size(g[2], g[3]), CornerRadius(g[4], g[4]), style = style)
                K_CIRCLE -> drawCircle(color, g[2], Offset(g[0], g[1]), style = style)
                K_OVAL -> drawOval(color, Offset(g[0] - g[2], g[1] - g[3]), Size(2 * g[2], 2 * g[3]), style = style)
                else -> p.d?.let { drawPath(pathOf(it), color, style = style) }
            }
        }
    }
}

private fun DrawScope.drawFigure(
    m: Master, look: BotLook, face: BotFace, state: BotState, visor: Color,
    motion: BotV2Motion.Sample, gx: Float, gy: Float, disabled: Boolean,
) {
    val small = m.small
    // rod + grips
    rr(m.rod, col(look.rod, disabled))
    if (m.grip > 0f) {
        rr(m.rod.x, m.rod.y - 6f, m.grip, m.rod.h + 12f, 12f, col(look.grip, disabled))
        rr(m.rod.right - m.grip, m.rod.y - 6f, m.grip, m.rod.h + 12f, 12f, col(look.grip, disabled))
    }
    rr(m.foot, col(look.foot, disabled))
    // torso + pattern + chest badge
    rr(m.torso, col(look.jersey, disabled))
    if (!small) {
        BotV2HatPaths.PATTERNS[look.pattern]?.let { pats ->
            clipPath(rrPath(m.torso)) { drawPrims(pats, look, look.badgeInk, look.patternCol, disabled) }
        }
        val ty = m.torso.y
        val number = look.number
        if (number != null) {
            rr(256f - 40f, ty + 36f, 80f, 68f, 20f, col(look.badge, disabled))
            drawSevenSeg(number, 256f, ty + 46f, 48f, col(look.badgeInk, disabled))
        } else {
            BotV2HatPaths.EMBLEMS[look.emblem]?.let { em ->
                drawCircle(col(look.badge, disabled), 36f, Offset(256f, ty + 70f))
                translate(256f - 27f, ty + 70f - 27f) { scale(0.54f, 0.54f, pivot = Offset.Zero) { drawPrims(em, look, look.badgeInk, look.patternCol, disabled) } }
            }
        }
    }
    val hat = BotV2HatPaths.NORMAL[look.hat]
    val hs = if (small) 1f else BotV2Geometry.HAT_SCALE
    val h = m.head
    hat?.first?.let { back -> scale(hs, hs, pivot = Offset(h.cx, h.y)) { drawPrims(back, look, look.badgeInk, look.patternCol, disabled) } }
    // head + material
    rr(h, col(look.head, disabled))
    clipPath(rrPath(h)) { drawMaterialUnder(look, h, small, disabled) }
    // visor
    val v = m.visor
    rr(v, if (disabled) col(BotV2Color.desaturate(face.visorOverride ?: look.visor), false) else visor)
    if (!small && look.material == "lacquer") rr(v, col(look.acc2, disabled), round(8f))
    if (!small && look.material == "neon") rr(v.x - 2f, v.y - 2f, v.w + 4f, v.h + 4f, v.r + 2f, col(look.glow, disabled).copy(alpha = 0.8f), round(6f))
    drawEyes(m, look, face, motion, gx, gy, disabled)
    if (!small && (look.material == "gloss" || look.material == "lacquer")) drawGloss(h)
    hat?.second?.let { front -> scale(hs, hs, pivot = Offset(h.cx, h.y)) { drawPrims(front, look, look.badgeInk, look.patternCol, disabled) } }
}

/** icon master (16 / 24 / 32 dp) - mirror of tools/v2/icon_v2.compose_icon */
private fun DrawScope.drawIconFigure(look: BotLook, state: BotState, visor: Color, blink: Float, disabled: Boolean) {
    val m = BotV2Geometry.ICON
    val h = m.head
    val hatLook = look.copy(acc = look.iconHat, acc2 = look.iconHat)
    val hat = BotV2HatPaths.ICON[look.hat]
    val k = BotV2Icon.HAT_SCALE
    hat?.first?.let { back -> scale(k, k, pivot = Offset(256f, h.y)) { drawPrims(back, hatLook, look.badgeInk, look.patternCol, disabled) } }
    rr(h, col(look.head, disabled))
    rotate(24f, Offset(h.x + 53f, h.y + 124f)) { rr(h.x + 40f, h.y + 92f, 26f, 64f, 13f, Color.White.copy(alpha = 0.85f)) }
    val face = BotV2States.face(state)
    rr(m.visor, if (disabled) col(BotV2Color.desaturate(face.visorOverride ?: look.visor), false) else visor)
    drawIconEyes(look, state, blink, disabled)
    hat?.second?.let { front -> scale(k, k, pivot = Offset(256f, h.y)) { drawPrims(front, hatLook, look.badgeInk, look.patternCol, disabled) } }
}

private fun DrawScope.drawIconEyes(look: BotLook, state: BotState, blink: Float, disabled: Boolean) {
    val m = BotV2Geometry.ICON
    val ew = m.eyeW
    val eh = m.eyeH
    val ey = m.eyeCy
    val glow = col(look.glow, disabled)
    for (side in intArrayOf(-1, 1)) {
        val ex = m.visor.cx + side * m.eyeDx
        when (state) {
            BotState.IDLE -> { val e = eh * blink; rr(ex - ew / 2f, ey - e / 2f, ew, e, ew / 2f, glow) }
            BotState.THINKING -> rr(ex - ew / 2f + ew * 0.28f, ey - eh / 2f - eh * 0.24f, ew, eh * 0.72f, ew / 2f, glow)
            BotState.WORKING -> { val h2 = eh * 0.32f; rr(ex - ew * 0.62f - ew * 0.22f, ey + eh * 0.12f, ew * 1.24f, h2, h2 / 2f, glow) }
            BotState.SUCCESS -> drawPath(quad(ex - ew * 0.78f, ey + eh * 0.16f, ex, ey - eh * 0.66f, ex + ew * 0.78f, ey + eh * 0.16f), glow, style = round(ew * 0.5f))
            BotState.ERROR -> {
                val s = ew * 0.6f
                val p = Path().apply { moveTo(ex - s, ey - s); lineTo(ex + s, ey + s); moveTo(ex + s, ey - s); lineTo(ex - s, ey + s) }
                drawPath(p, col(BotV2States.ERROR_RED, disabled), style = round(ew * 0.46f))
            }
            BotState.SLEEPING -> drawPath(quad(ex - ew * 0.7f, ey + eh * 0.2f, ex, ey + eh * 0.56f, ex + ew * 0.7f, ey + eh * 0.2f), glow.copy(alpha = 0.7f), style = round(ew * 0.36f))
        }
    }
}

private fun DrawScope.drawGloss(h: RR) {
    val w = Color.White.copy(alpha = 0.9f)
    val x1 = h.x + h.w * 0.16f; val y1 = h.y + h.h * 0.12f
    rotate(-38f, Offset(x1 + 11f, y1 + 26f)) { rr(x1, y1, 22f, 52f, 11f, w) }
    val x2 = h.x + h.w * 0.27f; val y2 = h.y + h.h * 0.06f
    rotate(-38f, Offset(x2 + 9f, y2 + 17f)) { rr(x2, y2, 18f, 34f, 9f, w) }
}

private fun DrawScope.drawMaterialUnder(look: BotLook, h: RR, small: Boolean, disabled: Boolean) {
    val mid = h.cx
    when (look.material) {
        "paper" -> drawRect(col(BotV2Color.shade(look.head, -0.07), disabled), Offset(mid, h.y - 4f), Size(h.w / 2f + 8f, h.h + 8f))
        "clay" -> drawOval(col(BotV2Color.shade(look.head, -0.08), disabled), Offset(mid - h.w * 0.62f, h.y + h.h * 1.02f - h.h * 0.3f), Size(h.w * 1.24f, h.h * 0.6f))
        "metal" -> {
            drawRect(col(BotV2Color.shade(look.head, 0.12), disabled), Offset(h.x - 4f, h.y + h.h * 0.12f), Size(h.w + 8f, h.h * 0.08f))
            if (!small) for (f in floatArrayOf(0.2f, 0.8f)) drawCircle(col(BotV2Color.shade(look.head, -0.12), disabled), 7f, Offset(h.x + h.w * f, h.y + h.h * 0.86f))
        }
        "ceramic" -> if (!small) {
            drawRect(col(look.acc2, disabled), Offset(h.x - 4f, h.y + h.h * 0.84f), Size(h.w + 8f, 10f))
            drawRect(col(look.acc2, disabled), Offset(h.x - 4f, h.y + h.h * 0.9f), Size(h.w + 8f, 5f))
        }
        "pixel" -> if (!small) for ((fx, fy) in listOf(0.18f to 0.1f, 0.26f to 0.1f, 0.18f to 0.18f)) {
            drawRect(col(BotV2Color.shade(look.head, 0.1), disabled), Offset(h.x + h.w * fx, h.y + h.h * fy), Size(22f, 22f))
        }
        "fabric" -> if (!small) rr(h.x + 14f, h.y + 14f, h.w - 28f, h.h - 28f, h.h * 0.42f, col(BotV2Color.shade(look.head, 0.14), disabled),
            Stroke(width = 5f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(14f, 12f))))
    }
}

private fun DrawScope.drawEyes(m: Master, look: BotLook, face: BotFace, motion: BotV2Motion.Sample, gx: Float, gy: Float, disabled: Boolean) {
    val v = m.visor
    val ew = m.eyeW
    val eh = m.eyeH * motion.blink
    val mid = v.cx
    val ey = m.eyeCy + gy
    val glow = col(face.eyeColorOverride ?: look.glow, disabled).copy(alpha = face.eyeAlpha)
    for (side in intArrayOf(-1, 1)) {
        val ex = mid + side * m.eyeDx + gx
        when (face.eyes) {
            EyeShape.PILL -> rr(ex - ew / 2f, ey - eh / 2f, ew, eh, ew / 2f, glow)
            EyeShape.PILL_UP -> rr(ex - ew / 2f + ew * 0.32f, ey - eh / 2f - eh * 0.28f, ew, eh * 0.78f, ew / 2f, glow)
            EyeShape.FOCUS_BAR -> {
                val h2 = eh * 0.36f
                rotate(-side * 12f, Offset(ex, ey)) { rr(ex - ew * 0.62f, ey - h2 / 2f + eh * 0.06f, ew * 1.24f, h2, h2 / 2f, glow) }
            }
            EyeShape.HAPPY_ARC -> drawPath(quad(ex - ew * 0.75f, ey + eh * 0.14f, ex, ey - eh * 0.62f, ex + ew * 0.75f, ey + eh * 0.14f), glow, style = round(ew * 0.5f))
            EyeShape.CROSS -> {
                val s = ew * 0.62f
                val p = Path().apply { moveTo(ex - s, ey - s); lineTo(ex + s, ey + s); moveTo(ex + s, ey - s); lineTo(ex - s, ey + s) }
                drawPath(p, glow, style = round(ew * 0.44f))
            }
            EyeShape.CLOSED_ARC -> drawPath(quad(ex - ew * 0.7f, ey + eh * 0.02f, ex, ey + eh * 0.46f, ex + ew * 0.7f, ey + eh * 0.02f), glow, style = round(ew * 0.42f))
        }
    }
    val g0 = col(look.glow, disabled)
    if (face.thinkingDots) {
        val r = if (m.small) 17f else 11f
        val by = v.bottom - if (m.small) 34f else 26f
        val sp = if (m.small) 46f else 30f
        for (i in 0..2) drawCircle(g0.copy(alpha = BotV2Motion.thinkingDotAlpha(i, motion.dotsPhase)), r, Offset(mid - sp + i * sp, by))
    }
    if (face.smile && !m.small) drawPath(quad(mid - 34f, v.bottom - 40f, mid, v.bottom - 14f, mid + 34f, v.bottom - 40f), g0, style = round(12f))
    if (face.frown && !m.small) drawPath(quad(mid - 30f, v.bottom - 22f, mid, v.bottom - 44f, mid + 30f, v.bottom - 22f), col(BotV2States.ERROR_RED, disabled), style = round(11f))
    if (face.zzz) {
        val x = v.right - if (m.small) 86f else 64f
        val y = v.y + if (m.small) 22f else 26f
        val parts = if (m.small) listOf(Triple(0f, 10f, 40f)) else listOf(Triple(0f, 26f, 22f), Triple(30f, 4f, 16f))
        for ((ox, oy, sz) in parts) {
            val X = x + ox; val Y = y + oy
            val p = Path().apply { moveTo(X, Y); lineTo(X + sz, Y); lineTo(X, Y + sz); lineTo(X + sz, Y + sz) }
            drawPath(p, g0, style = round(if (m.small) 12f else maxOf(5f, sz * 0.24f)))
        }
    }
}

private fun DrawScope.drawWorkMarks(state: BotState, disabled: Boolean) {
    when (state) {
        BotState.SUCCESS -> {
            val c = col(0xFFFFC83DL, disabled)
            for ((x, y, s) in listOf(Triple(96f, 300f, 22f), Triple(420f, 250f, 18f))) {
                val p = Path().apply {
                    moveTo(x, y - s); lineTo(x + s * 0.28f, y - s * 0.28f); lineTo(x + s, y); lineTo(x + s * 0.28f, y + s * 0.28f)
                    lineTo(x, y + s); lineTo(x - s * 0.28f, y + s * 0.28f); lineTo(x - s, y); lineTo(x - s * 0.28f, y - s * 0.28f); close()
                }
                drawPath(p, c)
            }
        }
        BotState.WORKING -> {
            val p = Path().apply { moveTo(74f, 236f); lineTo(50f, 242f); moveTo(78f, 272f); lineTo(48f, 276f); moveTo(84f, 308f); lineTo(58f, 314f) }
            drawPath(p, col(0xFF8A94A6L, disabled), style = round(10f))
        }
        else -> Unit
    }
}

private val LEVEL_COLORS = longArrayOf(0xFFB07A47L, 0xFF8E99A6L, 0xFFD9A33AL, 0xFF7B4FD6L, 0xFFD9A33AL)
private val MEDAL_ICON = mapOf(MedalId.BUG to "bug", MedalId.RELEASE to "rocket", MedalId.REVIEW to "eye", MedalId.NIGHT to "moon", MedalId.STREAK to "flame")
private val MEDAL_COLOR = mapOf(MedalId.BUG to 0xFFD7263DL, MedalId.RELEASE to 0xFF2E9E5BL, MedalId.REVIEW to 0xFF2F6FD6L, MedalId.NIGHT to 0xFF7B4FD6L, MedalId.STREAK to 0xFFD4A73AL)
private val WHITE_LOOK = BotLook(0, 0, 0, 0, 0, 0xFFFFFFFFL, 0xFFFFFFFFL, 0, hat = "none", emblem = null, number = null, material = "matte", pattern = "plain")

/** evolution overlays = core-doi-hinh/evolution/evo-*.svg (rank chip bottom-right, medals bottom-left, dust) */
private fun DrawScope.drawEvolution(e: EvolutionState, small: Boolean, disabled: Boolean) {
    if (small) return
    if (e.dustLevel > 0) {
        val dust = col(0xFF9A8F7EL, disabled).copy(alpha = 0.85f)
        for ((x, y, r) in listOf(Triple(170f, 120f, 7f), Triple(214f, 96f, 5f), Triple(330f, 110f, 6f), Triple(366f, 150f, 4f), Triple(150f, 300f, 6f), Triple(352f, 296f, 5f), Triple(300f, 82f, 4f))) drawCircle(dust, r, Offset(x, y))
    }
    if (e.level in 1..5) {
        val x = 378f; val y = 378f
        drawCircle(Color.White, 47f, Offset(x, y))
        drawCircle(col(LEVEL_COLORS[e.level - 1], disabled), 40f, Offset(x, y))
        if (e.level <= 3) {
            for (i in 0 until e.level) {
                val yy = y + 10f - (e.level - 1) * 9f + i * 18f
                drawPath(Path().apply { moveTo(x - 17f, yy); lineTo(x, yy - 12f); lineTo(x + 17f, yy) }, Color.White, style = round(8f))
            }
        } else {
            val n = e.level - 3
            val sc = if (n == 1) 0.34f else 0.26f
            for (i in 0 until n) {
                val ox = x + (i - (n - 1) / 2f) * 24f
                translate(ox - 50f * sc, y - 50f * sc) { scale(sc, sc, pivot = Offset.Zero) { drawPrims(BotV2HatPaths.EMBLEMS.getValue("star"), WHITE_LOOK, 0xFFFFFFFFL, 0xFFFFFFFFL, false) } }
            }
        }
    }
    e.visibleMedals.take(3).forEachIndexed { i, medal ->
        val x = 134f; val y = 382f - i * 60f
        drawCircle(Color.White, 41f, Offset(x, y))
        drawCircle(col(MEDAL_COLOR.getValue(medal), disabled), 34f, Offset(x, y))
        BotV2HatPaths.EMBLEMS[MEDAL_ICON.getValue(medal)]?.let { em ->
            translate(x - 20f, y - 20f) { scale(0.4f, 0.4f, pivot = Offset.Zero) { drawPrims(em, WHITE_LOOK, 0xFFFFFFFFL, 0xFFFFFFFFL, false) } }
        }
    }
}

private val SEGMENTS = mapOf(
    '0' to "abcdef", '1' to "bc", '2' to "abged", '3' to "abgcd", '4' to "fgbc",
    '5' to "afgcd", '6' to "afgedc", '7' to "abc", '8' to "abcdefg", '9' to "abcdfg",
)

/** jersey number as 7-segment bars (mirror of botv2.seven_seg) */
private fun DrawScope.drawSevenSeg(n: Int, x: Float, y: Float, h: Float, color: Color) {
    val t = h * 0.16f
    val wd = h * 0.55f
    val digits = n.toString()
    val total = digits.length * wd + (digits.length - 1) * t * 1.1f
    var ox = x - total / 2f
    val hh = h / 2f
    for (d in digits) {
        val bars = mapOf(
            'a' to floatArrayOf(ox, y, wd, t), 'g' to floatArrayOf(ox, y + hh - t / 2f, wd, t), 'd' to floatArrayOf(ox, y + h - t, wd, t),
            'f' to floatArrayOf(ox, y, t, hh), 'b' to floatArrayOf(ox + wd - t, y, t, hh), 'e' to floatArrayOf(ox, y + hh, t, hh),
            'c' to floatArrayOf(ox + wd - t, y + hh, t, hh),
        )
        for (k in SEGMENTS.getValue(d)) {
            val b = bars.getValue(k)
            rr(b[0], b[1], b[2], b[3], t / 2f, color)
        }
        ox += wd + t * 1.1f
    }
}
