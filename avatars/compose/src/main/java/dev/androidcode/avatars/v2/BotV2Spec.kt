package dev.androidcode.avatars.v2

import dev.androidcode.avatars.BotState
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/**
 * AndroidCode avatars v2 — ONE shared foosball-bot skeleton for every set (pure Kotlin, no Android deps).
 *
 * Every number here mirrors avatars/tools/v2/botv2.py 1:1 (512x512 design space, 440 px crop circle),
 * so Compose rendering and the exported SVG/WebP are the same picture.
 */
object BotV2Geometry {
    const val VIEWBOX = 512f
    const val CENTER = 256f
    const val CROP_R = 220f
    const val HAT_SCALE = 1.22f

    /** rounded rect: x, y, w, h, corner radius */
    data class RR(val x: Float, val y: Float, val w: Float, val h: Float, val r: Float) {
        val cx get() = x + w / 2f
        val bottom get() = y + h
        val right get() = x + w
    }

    data class Master(
        val head: RR,
        val visor: RR,
        val eyeW: Float,
        val eyeH: Float,
        val eyeDx: Float,
        val eyeCy: Float,
        val torso: RR,
        val foot: RR,
        val rod: RR,
        val grip: Float,
        val pivotX: Float,
        val pivotY: Float,
        val small: Boolean,
        /** the "icon" optical master: head + visor + eyes + one-colour hat only (no rod / torso / badge) */
        val icon: Boolean = false,
    )

    val NORMAL = Master(
        head = RR(112f, 96f, 288f, 232f, 110f),
        visor = RR(142f, 150f, 228f, 136f, 66f),
        eyeW = 38f, eyeH = 62f, eyeDx = 48f, eyeCy = 218f,
        torso = RR(174f, 322f, 164f, 110f, 44f),
        foot = RR(220f, 418f, 72f, 32f, 14f),
        rod = RR(76f, 360f, 360f, 24f, 12f),
        grip = 32f, pivotX = 256f, pivotY = 450f, small = false,
    )

    /**
     * "icon" optical master for 16 / 24 / 32 dp (mirror of tools/v2/icon_v2.py ICON): one bold blob that fills the
     * crop circle, big glowing eyes, a single identity cue (head colour + one-colour hat silhouette).
     * Torso / foot / rod are zero-size placeholders - the icon path never draws them.
     */
    val ICON = Master(
        head = RR(52f, 146f, 408f, 304f, 150f),
        visor = RR(116f, 208f, 280f, 176f, 88f),
        eyeW = 80f, eyeH = 126f, eyeDx = 74f, eyeCy = 296f,
        torso = RR(256f, 300f, 0f, 0f, 0f),
        foot = RR(256f, 300f, 0f, 0f, 0f),
        rod = RR(256f, 300f, 0f, 0f, 0f),
        grip = 0f, pivotX = 256f, pivotY = 450f, small = true, icon = true,
    )

    const val ICON_MAX_DP = 32f

    /** 16 / 24 / 32 dp use the icon master, 48 dp and up the full foosball bot */
    fun forSizeDp(sizeDp: Float): Master = if (sizeDp <= ICON_MAX_DP) ICON else NORMAL
}

/** eye drawing per state — the face is what changes, not a badge */
enum class EyeShape { PILL, PILL_UP, FOCUS_BAR, HAPPY_ARC, CROSS, CLOSED_ARC }

data class BotPose(val rotationDeg: Float = 0f, val dx: Float = 0f, val dy: Float = 0f)

data class BotFace(
    val eyes: EyeShape,
    val visorOverride: Long? = null,
    val thinkingDots: Boolean = false,
    val smile: Boolean = false,
    val frown: Boolean = false,
    val zzz: Boolean = false,
    val sparkles: Boolean = false,
    val motionLines: Boolean = false,
    val eyeColorOverride: Long? = null,
    val eyeAlpha: Float = 1f,
)

object BotV2States {
    const val ERROR_RED = 0xFFFF4D5EL
    const val ERROR_VISOR = 0xFF3D1018L
    const val SLEEP_VISOR = 0xFF0A0D12L

    fun face(state: BotState): BotFace = when (state) {
        BotState.IDLE -> BotFace(EyeShape.PILL)
        BotState.THINKING -> BotFace(EyeShape.PILL_UP, thinkingDots = true)
        BotState.WORKING -> BotFace(EyeShape.FOCUS_BAR, motionLines = true)
        BotState.SUCCESS -> BotFace(EyeShape.HAPPY_ARC, smile = true, sparkles = true)
        BotState.ERROR -> BotFace(EyeShape.CROSS, visorOverride = ERROR_VISOR, frown = true, eyeColorOverride = ERROR_RED)
        BotState.SLEEPING -> BotFace(EyeShape.CLOSED_ARC, visorOverride = SLEEP_VISOR, zzz = true, eyeAlpha = 0.75f)
    }

    /** whole-figure pose, pivot = foot (256, 450) */
    fun pose(state: BotState): BotPose = when (state) {
        BotState.IDLE -> BotPose()
        BotState.THINKING -> BotPose(rotationDeg = -8f)
        BotState.WORKING -> BotPose(rotationDeg = 7f)
        BotState.SUCCESS -> BotPose(dy = -16f)
        BotState.ERROR -> BotPose(rotationDeg = -4f, dy = 6f)
        BotState.SLEEPING -> BotPose(rotationDeg = 6f, dy = 8f)
    }

    /** corner status dot only while the bot is running (no default ring) */
    fun showsStatusDot(state: BotState, disabled: Boolean): Boolean =
        !disabled && (state == BotState.THINKING || state == BotState.WORKING)

    fun statusDotColor(state: BotState): Long = when (state) {
        BotState.THINKING -> 0xFFF2B53CL
        BotState.WORKING -> 0xFF2F6FD6L
        else -> 0xFF9AA0A6L
    }
}

/** icon-master extras (mirror of tools/v2/icon_v2.py) */
object BotV2Icon {
    const val HAT_SCALE = 1.6f
    const val HAT_MIN_CONTRAST = 1.8
    const val DOT_X = 372f
    const val DOT_Y = 372f
    const val DOT_R = 52f
    const val DOT_CUT = 76f

    /** corner status dot: every state except idle, never when disabled */
    fun dotColor(state: BotState, disabled: Boolean): Long? = if (disabled) null else when (state) {
        BotState.IDLE -> null
        BotState.THINKING -> 0xFFF2B53CL
        BotState.WORKING -> 0xFF2F8CFFL
        BotState.SUCCESS -> 0xFF22B573L
        BotState.ERROR -> 0xFFFF4D5EL
        BotState.SLEEPING -> 0xFF8A94A6L
    }
}

/** colour maths shared by the runtime and the exporter (WCAG relative luminance) */
object BotV2Color {
    const val BG_LIGHT = 0xFFFAF9F5L
    const val BG_DARK = 0xFF0E1116L

    private fun ch(v: Double): Double = if (v <= 0.03928) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)

    fun luminance(argb: Long): Double {
        val r = ((argb shr 16) and 0xFF) / 255.0
        val g = ((argb shr 8) and 0xFF) / 255.0
        val b = (argb and 0xFF) / 255.0
        return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    }

    fun contrast(a: Long, b: Long): Double {
        val la = luminance(a); val lb = luminance(b)
        return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
    }

    private fun toHsl(argb: Long): DoubleArray {
        val r = ((argb shr 16) and 0xFF) / 255.0
        val g = ((argb shr 8) and 0xFF) / 255.0
        val b = (argb and 0xFF) / 255.0
        val mx = max(r, max(g, b)); val mn = min(r, min(g, b))
        val l = (mx + mn) / 2
        if (mx == mn) return doubleArrayOf(0.0, l, 0.0)
        val d = mx - mn
        val s = if (l > 0.5) d / (2 - mx - mn) else d / (mx + mn)
        val h = when (mx) {
            r -> ((g - b) / d + (if (g < b) 6 else 0)) / 6
            g -> ((b - r) / d + 2) / 6
            else -> ((r - g) / d + 4) / 6
        }
        return doubleArrayOf(h, l, s)
    }

    private fun hue(p: Double, q: Double, t0: Double): Double {
        var t = t0
        if (t < 0) t += 1.0
        if (t > 1) t -= 1.0
        return when {
            t < 1.0 / 6 -> p + (q - p) * 6 * t
            t < 1.0 / 2 -> q
            t < 2.0 / 3 -> p + (q - p) * (2.0 / 3 - t) * 6
            else -> p
        }
    }

    private fun fromHsl(h: Double, l: Double, s: Double): Long {
        val (r, g, b) = if (s == 0.0) Triple(l, l, l) else {
            val q = if (l < 0.5) l * (1 + s) else l + s - l * s
            val p = 2 * l - q
            Triple(hue(p, q, h + 1.0 / 3), hue(p, q, h), hue(p, q, h - 1.0 / 3))
        }
        fun c(v: Double) = (v.coerceIn(0.0, 1.0) * 255 + 0.5).toLong()
        return (0xFFL shl 24) or (c(r) shl 16) or (c(g) shl 8) or c(b)
    }

    fun shade(argb: Long, k: Double): Long {
        val hsl = toHsl(argb)
        return fromHsl(hsl[0], (hsl[1] + k).coerceIn(0.0, 1.0), hsl[2])
    }

    /** icon hat colour: the accent, pushed away from the head until it separates (mirror of icon_v2.hat_colour) */
    fun iconHat(acc: Long, head: Long): Long {
        if (contrast(acc, head) >= BotV2Icon.HAT_MIN_CONTRAST) return acc
        val dark = luminance(head) < 0.18
        val k = if (dark) 0.2 else -0.2
        for (i in 1..5) {
            val c = shade(acc, k * i / 2)
            if (contrast(c, head) >= BotV2Icon.HAT_MIN_CONTRAST) return c
        }
        return shade(head, if (dark) 0.35 else -0.3)
    }

    /** move lightness until the colour reads on BOTH app backgrounds (mirror of botv2.fit_body) */
    fun fitBody(argb: Long, lo: Double = 0.075, hi: Double = 0.42): Long {
        val hsl = toHsl(argb)
        var l = hsl[1]
        repeat(80) {
            val y = luminance(fromHsl(hsl[0], l, hsl[2]))
            when {
                y < lo -> l += 0.01
                y > hi -> l -= 0.01
                else -> return fromHsl(hsl[0], l, hsl[2])
            }
        }
        return fromHsl(hsl[0], l, hsl[2])
    }

    fun desaturate(argb: Long): Long {
        val v = (luminance(argb).pow(1 / 2.2) * 255 + 0.5).toLong().coerceIn(0, 255)
        return (argb and (0xFFL shl 24)) or (v shl 16) or (v shl 8) or v
    }
}

/** cheap motion: 1.2 s loops, < 300 ms state transitions, everything off under reduce-motion */
object BotV2Motion {
    const val LOOP_MS = 1200
    const val TRANSITION_MS = 240
    const val TAP_MS = 280
    const val BLINK_EVERY_MS = 3600
    const val MAX_GLANCE = 10f   // design px the eyes may slide toward the tilt
    const val MAX_TILT_PARALLAX = 6f

    data class Sample(
        val dx: Float = 0f,
        val dy: Float = 0f,
        val rotationDeg: Float = 0f,
        val blink: Float = 1f,       // 1 = open, ~0.12 = closed
        val dotsPhase: Float = -1f,  // < 0 = static dots
        val squash: Float = 1f,
    )

    /** t in [0, 1) of the 1.2 s loop; blinkT in [0, 1) of the 3.6 s blink cycle */
    fun sample(state: BotState, t: Float, blinkT: Float = 0.5f, reduceMotion: Boolean = false): Sample {
        if (reduceMotion) return Sample()
        val s2 = sin(2 * PI * t).toFloat()
        val blink = if (blinkT in 0.0f..0.04f) 0.12f else 1f
        return when (state) {
            BotState.IDLE -> Sample(dy = 3f * s2, blink = blink)
            BotState.THINKING -> Sample(rotationDeg = 1.5f * s2, dotsPhase = t, blink = blink)
            BotState.WORKING -> Sample(rotationDeg = 2.5f * sin(4 * PI * t).toFloat())
            BotState.SUCCESS -> Sample(dy = -14f * abs(sin(PI * t).toFloat()))
            BotState.ERROR -> Sample(dx = if (t < 0.5f) 7f * sin(6 * PI * t).toFloat() else 0f)
            BotState.SLEEPING -> Sample(dy = 2.5f * s2)
        }
    }

    /** tap reaction: quick squash-and-stretch, 0..1 progress over TAP_MS */
    fun tapSquash(progress: Float): Float {
        if (progress <= 0f || progress >= 1f) return 1f
        return 1f - 0.08f * sin(PI * progress).toFloat()
    }

    /** eye glance from device tilt (-1..1 each axis) */
    fun glance(tiltX: Float, tiltY: Float, reduceMotion: Boolean): Pair<Float, Float> =
        if (reduceMotion) 0f to 0f else (tiltX.coerceIn(-1f, 1f) * MAX_GLANCE) to (tiltY.coerceIn(-1f, 1f) * MAX_GLANCE * 0.6f)

    fun thinkingDotAlpha(index: Int, phase: Float): Float =
        if (phase < 0f) floatArrayOf(0.45f, 0.7f, 1f)[index] else if ((phase * 3).toInt() % 3 == index) 1f else 0.35f
}
