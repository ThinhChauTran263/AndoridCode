package dev.androidcode.avatars

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/**
 * 100% original AndroidCode 54-Expression Motion & Spring-Physics Engine.
 *
 * Parity with `avatars/tokens/motion-expressions.json` and `avatars/gallery.html`:
 * - 17 Work States (live coding agent runtime states)
 * - 17 Reactions (emotions, milestones, onboarding feedback)
 * - 14 Morph Indicators (bot scales smoothly into a circular core + animated HUD indicator)
 * -  6 Product & Brand Showcase states
 *
 * Every [BotExpression] maps cleanly to a core 6-state [BotState] fallback for static WebP,
 * Glance widgets, and Rive state machines while driving rich 60fps physics in Compose.
 */
enum class ExpressionGroup(val slug: String, val titleVi: String) {
    WORK("work", "Trạng thái làm việc"),
    REACTION("react", "Cảm xúc / Phản ứng"),
    MORPH("morph", "Hình biến thân (Morph)"),
    PRODUCT("other", "Sản phẩm & Trình diễn"),
}

enum class MorphIndicator(val slug: String) {
    DOTS("dots"),
    ORBIT("orbit"),
    RADAR("radar"),
    PROGRESS("progress"),
    SPAWNING("spawning"),
    LOADING("loading"),
    DICTATING("dictating"),
    SENDING("sending"),
    RECEIVING("receiving"),
    UPLOADING("uploading"),
    WRITING("writing"),
    ALERTING("alerting"),
    BOUNCING("bouncing"),
    POWERING_DOWN("powering-down"),
}

enum class ReactionCue(val slug: String) {
    LISTEN("listen"),
    STREAM("stream"),
    READ("read"),
    WORK("work"),
    CODE("code"),
    TERMINAL("terminal"),
    CIRCUIT("circuit"),
    TARGET("target"),
    QUESTION("question"),
    CONFETTI("confetti"),
    ALERT("alert"),
    ZZZ("zzz"),
    SPARK("spark"),
    SPARKLE("sparkle"),
    STARBURST("starburst"),
    JOY("joy"),
    GLEAM("gleam"),
    BLUSH("blush"),
    SHOCK("shock"),
    SQUINT("squint"),
    STEAM("steam"),
    DIZZY("dizzy"),
    RAIN("rain"),
    SIGH("sigh"),
    SWEAT("sweat"),
    CHECK("check"),
    MUSIC("music"),
    BELL("bell"),
    LIFT("lift"),
    RING3D("ring3d"),
}

enum class PokeKind(val durationSec: Float) {
    SPIN(0.90f),
    BOUNCE(0.62f),
    NOD(0.50f),
    SPARK(0.45f),
    BLINK(0.24f),
}

enum class BotExpression(
    val slug: String,
    val displayNameVi: String,
    val group: ExpressionGroup,
    val coreState: BotState,
    val morph: MorphIndicator? = null,
    val cue: ReactionCue? = null,
    val autoNextSlug: String? = null,
    val holdSeconds: Float? = null,
    val usesGrayscale: Boolean = false,
) {
    // --- 17 Work States ---
    IDLE("idle", "Rảnh", ExpressionGroup.WORK, BotState.IDLE),
    LISTENING("listening", "Đang nghe", ExpressionGroup.WORK, BotState.IDLE, cue = ReactionCue.LISTEN),
    THINKING("thinking", "Đang nghĩ", ExpressionGroup.WORK, BotState.THINKING, morph = MorphIndicator.DOTS),
    STREAMING("streaming", "Đang trả lời", ExpressionGroup.WORK, BotState.WORKING, cue = ReactionCue.STREAM),
    SEARCHING("searching", "Đang tìm", ExpressionGroup.WORK, BotState.THINKING, morph = MorphIndicator.RADAR),
    READING("reading", "Đang đọc", ExpressionGroup.WORK, BotState.THINKING, cue = ReactionCue.READ),
    WORKING("working", "Đang làm", ExpressionGroup.WORK, BotState.WORKING, cue = ReactionCue.WORK),
    CODING("coding", "Đang viết code", ExpressionGroup.WORK, BotState.WORKING, cue = ReactionCue.CODE),
    RUNNING("running", "Đang chạy lệnh", ExpressionGroup.WORK, BotState.WORKING, cue = ReactionCue.TERMINAL),
    COMPUTING("computing", "Dùng máy của bot", ExpressionGroup.WORK, BotState.WORKING, cue = ReactionCue.CIRCUIT),
    CONTROLLING("controlling", "Điều khiển máy bạn", ExpressionGroup.WORK, BotState.WORKING, cue = ReactionCue.TARGET),
    WAITING("waiting", "Đang chờ", ExpressionGroup.WORK, BotState.THINKING, morph = MorphIndicator.ORBIT),
    BLOCKED("blocked", "Bị chặn / chờ bạn", ExpressionGroup.WORK, BotState.THINKING, cue = ReactionCue.QUESTION, autoNextSlug = "drowsy", holdSeconds = 120f),
    FINISHED("finished", "Xong việc", ExpressionGroup.WORK, BotState.SUCCESS, cue = ReactionCue.CONFETTI, autoNextSlug = "idle", holdSeconds = 8f),
    FAILED("failed", "Lỗi", ExpressionGroup.WORK, BotState.ERROR, cue = ReactionCue.ALERT, autoNextSlug = "idle", holdSeconds = 4f),
    SLEEPING("sleeping", "Đang ngủ", ExpressionGroup.WORK, BotState.SLEEPING, cue = ReactionCue.ZZZ, usesGrayscale = true),
    WAKING("waking", "Vừa thức", ExpressionGroup.WORK, BotState.IDLE, cue = ReactionCue.SPARK, autoNextSlug = "idle", holdSeconds = 1.6f),

    // --- 17 Reactions ---
    HAPPY("happy", "Vui", ExpressionGroup.REACTION, BotState.SUCCESS, cue = ReactionCue.SPARKLE),
    EXCITED("excited", "Hào hứng", ExpressionGroup.REACTION, BotState.SUCCESS, cue = ReactionCue.STARBURST),
    LAUGHING("laughing", "Cười", ExpressionGroup.REACTION, BotState.SUCCESS, cue = ReactionCue.JOY),
    PROUD("proud", "Tự hào", ExpressionGroup.REACTION, BotState.SUCCESS, cue = ReactionCue.GLEAM),
    CURIOUS("curious", "Tò mò", ExpressionGroup.REACTION, BotState.THINKING, cue = ReactionCue.QUESTION),
    PLAYFUL("playful", "Tinh nghịch", ExpressionGroup.REACTION, BotState.IDLE, cue = ReactionCue.SPARKLE),
    SHY("shy", "Ngại", ExpressionGroup.REACTION, BotState.IDLE, cue = ReactionCue.BLUSH),
    SURPRISED("surprised", "Ngạc nhiên", ExpressionGroup.REACTION, BotState.THINKING, cue = ReactionCue.SHOCK),
    SUSPICIOUS("suspicious", "Nghi ngờ", ExpressionGroup.REACTION, BotState.THINKING, cue = ReactionCue.SQUINT),
    ANGRY("angry", "Bực", ExpressionGroup.REACTION, BotState.ERROR, cue = ReactionCue.STEAM),
    CONFUSED("confused", "Bối rối", ExpressionGroup.REACTION, BotState.THINKING, cue = ReactionCue.DIZZY),
    SAD("sad", "Buồn", ExpressionGroup.REACTION, BotState.ERROR, cue = ReactionCue.RAIN),
    DROWSY("drowsy", "Buồn ngủ", ExpressionGroup.REACTION, BotState.SLEEPING, cue = ReactionCue.ZZZ),
    BORED("bored", "Chán", ExpressionGroup.REACTION, BotState.SLEEPING, cue = ReactionCue.SIGH),
    SCARED("scared", "Sợ", ExpressionGroup.REACTION, BotState.ERROR, cue = ReactionCue.SWEAT),
    CELEBRATE("celebrate", "Ăn mừng", ExpressionGroup.REACTION, BotState.SUCCESS, cue = ReactionCue.CONFETTI),
    APPROVING("approving", "Đồng ý", ExpressionGroup.REACTION, BotState.SUCCESS, cue = ReactionCue.CHECK, autoNextSlug = "idle", holdSeconds = 2.4f),

    // --- 14 Morph Indicators ---
    DOTS("dots", "3 chấm suy nghĩ", ExpressionGroup.MORPH, BotState.THINKING, morph = MorphIndicator.DOTS),
    ORBIT("orbit", "Quỹ đạo", ExpressionGroup.MORPH, BotState.THINKING, morph = MorphIndicator.ORBIT),
    RADAR("radar", "Radar", ExpressionGroup.MORPH, BotState.THINKING, morph = MorphIndicator.RADAR),
    PROGRESS("progress", "Tiến độ", ExpressionGroup.MORPH, BotState.WORKING, morph = MorphIndicator.PROGRESS),
    SPAWNING("spawning", "Sinh bot", ExpressionGroup.MORPH, BotState.THINKING, morph = MorphIndicator.SPAWNING),
    LOADING("loading", "Đang tải", ExpressionGroup.MORPH, BotState.WORKING, morph = MorphIndicator.LOADING),
    DICTATING("dictating", "Đọc chính tả", ExpressionGroup.MORPH, BotState.WORKING, morph = MorphIndicator.DICTATING),
    SENDING("sending", "Đang gửi", ExpressionGroup.MORPH, BotState.WORKING, morph = MorphIndicator.SENDING),
    RECEIVING("receiving", "Đang nhận", ExpressionGroup.MORPH, BotState.WORKING, morph = MorphIndicator.RECEIVING),
    UPLOADING("uploading", "Tải lên", ExpressionGroup.MORPH, BotState.WORKING, morph = MorphIndicator.UPLOADING),
    WRITING("writing", "Đang viết", ExpressionGroup.MORPH, BotState.WORKING, morph = MorphIndicator.WRITING),
    ALERTING("alerting", "Cảnh báo", ExpressionGroup.MORPH, BotState.ERROR, morph = MorphIndicator.ALERTING),
    BOUNCING("bouncing", "Nảy bóng", ExpressionGroup.MORPH, BotState.WORKING, morph = MorphIndicator.BOUNCING),
    POWERING_DOWN("powering-down", "Tắt nguồn", ExpressionGroup.MORPH, BotState.SLEEPING, morph = MorphIndicator.POWERING_DOWN, usesGrayscale = true),

    // --- 6 Product & Showcase ---
    HUMMING("humming", "Ngân nga", ExpressionGroup.PRODUCT, BotState.IDLE, cue = ReactionCue.MUSIC),
    NOTIFYING("notifying", "Báo tin", ExpressionGroup.PRODUCT, BotState.SUCCESS, cue = ReactionCue.BELL),
    DRAGGING("dragging", "Đang bị kéo", ExpressionGroup.PRODUCT, BotState.IDLE, cue = ReactionCue.LIFT),
    LOGO("logo", "Logo", ExpressionGroup.PRODUCT, BotState.IDLE, cue = ReactionCue.GLEAM),
    SHOWCASE("showcase", "Trình diễn", ExpressionGroup.PRODUCT, BotState.SUCCESS, cue = ReactionCue.STARBURST),
    TURNTABLE("turntable", "Bàn xoay", ExpressionGroup.PRODUCT, BotState.IDLE, cue = ReactionCue.RING3D),
    ;

    val autoNext: BotExpression?
        get() = autoNextSlug?.let { fromSlug(it) }

    companion object {
        private val bySlug: Map<String, BotExpression> = entries.associateBy { it.slug }

        fun fromSlug(slug: String): BotExpression? = bySlug[slug.trim().lowercase()]

        fun fromCoreState(state: BotState): BotExpression = when (state) {
            BotState.IDLE -> IDLE
            BotState.THINKING -> THINKING
            BotState.WORKING -> WORKING
            BotState.SUCCESS -> FINISHED
            BotState.ERROR -> FAILED
            BotState.SLEEPING -> SLEEPING
        }

        private val ACTIVITY_TABLE: Map<String, BotExpression> = mapOf(
            "idle" to IDLE,
            "listening" to LISTENING,
            "thinking" to THINKING,
            "reasoning" to THINKING,
            "streaming" to STREAMING,
            "searching" to SEARCHING,
            "browsing" to READING,
            "reading" to READING,
            "working" to WORKING,
            "coding" to CODING,
            "editing" to CODING,
            "running-commands" to RUNNING,
            "running" to RUNNING,
            "testing" to RUNNING,
            "on-its-computer" to COMPUTING,
            "computing" to COMPUTING,
            "on-your-computer" to CONTROLLING,
            "controlling" to CONTROLLING,
            "connecting" to ORBIT,
            "waiting" to WAITING,
            "generating" to PROGRESS,
            "spawning" to SPAWNING,
            "loading" to LOADING,
            "dictating" to DICTATING,
            "messaging" to SENDING,
            "sending" to SENDING,
            "receiving" to RECEIVING,
            "uploading" to UPLOADING,
            "writing" to WRITING,
            "blocked" to BLOCKED,
            "awaiting-approval" to BLOCKED,
            "finished" to FINISHED,
            "success" to FINISHED,
            "failed" to FAILED,
            "error" to FAILED,
            "sleeping" to SLEEPING,
            "hibernating" to SLEEPING,
            "waking" to WAKING,
        )

        /** Map any AndroidCode runtime agent activity string to a live [BotExpression]. */
        fun resolveForActivity(activity: String): BotExpression {
            val key = activity.trim().lowercase()
            return ACTIVITY_TABLE[key] ?: fromSlug(key) ?: IDLE
        }
    }
}

/**
 * Critically-damped 1D spring integrator (`zeta = 1.0`) for buttery state transitions
 * with zero overshoot ringing.
 */
class CriticallyDampedSpring(initial: Float = 0f, var omega: Float = 14f, var zeta: Float = 1.0f) {
    var value: Float = initial
        private set
    var velocity: Float = 0f
        private set
    var target: Float = initial

    fun snap(v: Float) {
        value = v
        target = v
        velocity = 0f
    }

    fun addVelocity(dv: Float) {
        velocity += dv
    }

    fun step(dtSec: Float) {
        val dt = dtSec.coerceIn(0f, 0.05f)
        if (dt <= 0f) return
        // Sub-step at <= 1/120s for numerical stability across 60Hz/120Hz displays
        val subSteps = max(1, ((dt * 120f) + 0.999f).toInt())
        val h = dt / subSteps
        val w2 = omega * omega
        repeat(subSteps) {
            val acc = -2f * zeta * omega * velocity - w2 * (value - target)
            velocity += acc * h
            value += velocity * h
        }
        if (!value.isFinite() || !velocity.isFinite()) {
            snap(target)
        }
    }

    val isSettled: Boolean
        get() = abs(value - target) < 0.001f && abs(velocity) < 0.01f
}

/**
 * Immutable 60fps pose snapshot evaluated by [AvatarMotionController.snapshot].
 * All spatial offsets are normalized to the 512×512 master coordinate space.
 */
data class ExpressiveMotionFrame(
    val expression: BotExpression,
    val elapsedSec: Float,
    val stateSec: Float,
    val offsetX: Float = 0f,
    val offsetY: Float = 0f,
    val scaleX: Float = 1f,
    val scaleY: Float = 1f,
    val rotationDeg: Float = 0f,
    val yawDeg: Float = 0f,
    val pitchDeg: Float = 0f,
    val morphAmount: Float = 0f,
    val activeMorph: MorphIndicator? = null,
    val sparkAmount: Float = 0f,
    val alpha: Float = 1f,
    val grayscale: Float = 0f,
    val shadowScale: Float = 1f,
    val eyeMood: EyeMood = EyeMood.NEUTRAL,
    val previousEyeMood: EyeMood = EyeMood.NEUTRAL,
    val eyeMorphT: Float = 1f,
    val blinkAmount: Float = 0f,
    val eyeGazeX: Float = 0f,
    val eyeGazeY: Float = 0f,
    val propLag: Float = 0f,
    val headTiltDeg: Float = 0f,
    val headOffsetY: Float = 0f,
    val armLeftDeg: Float = 0f,
    val armRightDeg: Float = 0f,
    val legStrideDeg: Float = 0f,
    val ballBounceY: Float = 0f,
    val ballSpinDeg: Float = 0f,
    val keyPressAmount: Float = 0f,
)

private data class ActivePoke(val kind: PokeKind, var t: Float = 0f)

/**
 * Pure Kotlin 60fps Spring-Physics & Expression State Controller.
 * Zero Android framework dependency — runs identically in Compose and JUnit tests.
 */
class AvatarMotionController(
    initialExpression: BotExpression = BotExpression.IDLE,
    var reduceMotion: Boolean = false,
) {
    var expression: BotExpression = initialExpression
        private set

    private var elapsedSec = 0f
    private var stateSec = 0f
    private var gazeTargetX = 0f
    private var gazeTargetY = 0f
    private var gazeHeld = false
    private var dragging = false
    private var dragX = 0f
    private var dragY = 0f
    private var dragPhysics: WorldPhysicsMode = WorldPhysicsMode.TABLETOP
    private var keyHeld = false
    private val pokes = mutableListOf<ActivePoke>()

    private val spX = CriticallyDampedSpring(0f, 14f, 0.78f)
    private val spY = CriticallyDampedSpring(0f, 14f, 0.78f)
    private val spSx = CriticallyDampedSpring(1f, 16f, 0.85f)
    private val spSy = CriticallyDampedSpring(1f, 16f, 0.85f)
    private val spRot = CriticallyDampedSpring(0f, 12f, 0.65f)
    private val spYaw = CriticallyDampedSpring(0f, 14f)
    private val spPitch = CriticallyDampedSpring(0f, 14f)
    private val spMorph = CriticallyDampedSpring(if (initialExpression.morph != null) 1f else 0f, 13f)
    private val spGray = CriticallyDampedSpring(if (initialExpression.usesGrayscale) 1f else 0f, 10f)
    private val spGazeX = CriticallyDampedSpring(0f, 12f)
    private val spGazeY = CriticallyDampedSpring(0f, 12f)
    private val spProp = CriticallyDampedSpring(0f, 8.5f)
    private val spHeadRot = CriticallyDampedSpring(0f, 11.5f)
    private val spHeadY = CriticallyDampedSpring(0f, 12.5f)
    private val spArmL = CriticallyDampedSpring(0f, 12f)
    private val spArmR = CriticallyDampedSpring(0f, 12f)
    private val spLeg = CriticallyDampedSpring(0f, 13f)
    private val spBallY = CriticallyDampedSpring(0f, 11f)
    private val spKey = CriticallyDampedSpring(0f, 26f, 0.78f)
    private var activeMorph: MorphIndicator? = initialExpression.morph
    private var currentEyeMood: EyeMood = LivingEyeGeometry.moodForExpression(initialExpression)
    private var previousEyeMood: EyeMood = currentEyeMood
    private var eyeMorphT: Float = 1f
    private var blinkTimer: Float = -1f
    private var nextBlinkIn: Float = 2.8f

    fun setExpression(next: BotExpression, holdEyeMood: EyeMood? = null) {
        val targetEye = holdEyeMood ?: LivingEyeGeometry.moodForExpression(next)
        if (targetEye != currentEyeMood) {
            previousEyeMood = currentEyeMood
            currentEyeMood = targetEye
            eyeMorphT = if (reduceMotion) 1f else 0f
        }
        if (next == expression && holdEyeMood == null) return
        expression = next
        stateSec = 0f
        if (next.morph != null) {
            activeMorph = next.morph
        }
        if (reduceMotion) {
            spMorph.snap(if (next.morph != null) 1f else 0f)
            spGray.snap(if (next.usesGrayscale) 1f else 0f)
            spX.snap(0f); spY.snap(0f); spSx.snap(1f); spSy.snap(1f)
            spRot.snap(0f); spYaw.snap(0f); spPitch.snap(0f)
            spHeadRot.snap(0f); spHeadY.snap(0f); spArmL.snap(0f); spArmR.snap(0f); spLeg.snap(0f); spBallY.snap(0f)
            if (next.morph == null) activeMorph = null
        }
    }

    fun blink() {
        if (reduceMotion) return
        blinkTimer = 0f
    }

    fun poke(kind: PokeKind) {
        if (reduceMotion) return
        if (kind == PokeKind.BLINK) {
            blink()
            return
        }
        pokes += ActivePoke(kind, 0f)
        if (kind == PokeKind.BOUNCE || kind == PokeKind.SPARK) blink()
    }

    fun setGaze(nx: Float, ny: Float) {
        gazeTargetX = nx.coerceIn(-1f, 1f)
        gazeTargetY = ny.coerceIn(-1f, 1f)
        gazeHeld = true
    }

    fun clearGaze() {
        gazeTargetX = 0f
        gazeTargetY = 0f
        gazeHeld = false
    }

    /** Begin direct tactile grab (pendulum pull, keycap press-hold, or elastic soft-body drag). */
    fun startGrab(physics: WorldPhysicsMode = WorldPhysicsMode.TABLETOP) {
        if (reduceMotion) return
        dragging = true
        dragX = 0f
        dragY = 0f
        dragPhysics = physics
        if (physics == WorldPhysicsMode.KEYCAP) {
            keyHeld = true
        }
    }

    /** Update normalized drag displacement (`-1.25f..1.25f`) while pointer is held. */
    fun moveGrab(normDx: Float, normDy: Float) {
        if (!dragging || reduceMotion) return
        dragX = normDx.coerceIn(-1.25f, 1.25f)
        dragY = normDy.coerceIn(-1.25f, 1.25f)
    }

    /** Release tactile grab with optional pointer velocity for physical fling / keycap rebound. */
    fun releaseGrab(
        velX: Float = 0f,
        velY: Float = 0f,
        physics: WorldPhysicsMode = dragPhysics,
        wasTap: Boolean = false,
    ) {
        val wasKey = keyHeld
        dragging = false
        dragX = 0f
        dragY = 0f
        keyHeld = false
        if (reduceMotion) return
        if (wasKey) {
            spKey.addVelocity(-9.5f)
            return
        }
        if (wasTap) {
            poke(PokeKind.BOUNCE)
            return
        }
        if (physics == WorldPhysicsMode.PENDULUM) {
            spRot.addVelocity((-velX * 0.40f).coerceIn(-240f, 240f))
        } else {
            spX.addVelocity((velX * 0.34f).coerceIn(-220f, 220f))
            spY.addVelocity((velY * 0.34f).coerceIn(-220f, 220f))
            spRot.addVelocity((velX * 0.14f).coerceIn(-100f, 100f))
            spBallY.addVelocity(-130f)
        }
        blink()
    }

    fun advance(dtSec: Float, autoTransition: Boolean = true) {
        val dt = dtSec.coerceIn(0f, 0.05f)
        if (dt <= 0f) return
        elapsedSec += dt
        stateSec += dt

        // Handle spec auto-transitions (finished -> idle @ 8s, blocked -> drowsy @ 120s, waking -> idle @ 1.6s)
        if (autoTransition) {
            val hold = expression.holdSeconds
            val next = expression.autoNext
            if (hold != null && next != null && stateSec >= hold) {
                setExpression(next)
            }
        }

        if (reduceMotion) {
            pokes.clear()
            dragging = false
            keyHeld = false
            dragX = 0f; dragY = 0f
            spKey.snap(0f)
            eyeMorphT = 1f
            blinkTimer = -1f
            spMorph.snap(if (expression.morph != null) 1f else 0f)
            spGray.snap(if (expression.usesGrayscale) 1f else 0f)
            if (expression.morph == null) activeMorph = null
            return
        }

        if (eyeMorphT < 1f) eyeMorphT = min(1f, eyeMorphT + dt / 0.26f)
        if (blinkTimer >= 0f) {
            blinkTimer += dt
            if (blinkTimer >= 0.24f) blinkTimer = -1f
        } else if (currentEyeMood != EyeMood.SLEEPY && expression.morph == null) {
            nextBlinkIn -= dt
            if (nextBlinkIn <= 0f) {
                blinkTimer = 0f
                nextBlinkIn = 3.2f
            }
        }

        // Advance active pokes
        val it = pokes.iterator()
        while (it.hasNext()) {
            val p = it.next()
            p.t += dt
            if (p.t >= p.kind.durationSec) it.remove()
        }

        // Evaluate target procedural clip pose + tactile grab deformation
        val pose = evaluateClipTarget(expression, stateSec)
        var targetX = pose.ox
        var targetY = pose.oy
        var targetSx = pose.sx
        var targetSy = pose.sy
        var targetRot = pose.rot
        var targetHeadR = pose.headRot

        if (dragging) {
            when (dragPhysics) {
                WorldPhysicsMode.PENDULUM -> {
                    targetRot = -dragX * 38f
                    targetY = abs(dragX) * 8f + dragY * 14f
                }
                WorldPhysicsMode.KEYCAP -> {
                    targetRot = dragX * 4f
                }
                else -> {
                    targetX = dragX * 46f
                    targetY = dragY * 40f
                    targetRot = dragX * 16f
                    val stretch = (-dragY * 0.14f).coerceIn(-0.11f, 0.14f)
                    targetSx = (1f - stretch * 0.65f).coerceIn(0.87f, 1.15f)
                    targetSy = (1f + stretch).coerceIn(0.87f, 1.16f)
                    targetHeadR = dragX * 18f
                }
            }
        }

        spRot.zeta = if (dragPhysics == WorldPhysicsMode.PENDULUM && !dragging) 0.28f else 0.68f
        spKey.target = if (keyHeld) 1f else 0f
        spX.target = targetX
        spY.target = targetY
        spSx.target = targetSx
        spSy.target = targetSy
        spRot.target = targetRot
        spYaw.target = pose.yaw
        spPitch.target = pose.pitch
        spMorph.target = if (expression.morph != null) 1f else 0f
        spGray.target = if (expression.usesGrayscale) 1f else 0f
        spGazeX.target = if (gazeHeld) gazeTargetX else 0f
        spGazeY.target = if (gazeHeld) gazeTargetY else 0f
        spProp.target = (-spX.velocity * 0.015f + targetRot * 0.04f).coerceIn(-1.2f, 1.2f)
        spHeadRot.target = targetHeadR + if (gazeHeld && !dragging) gazeTargetX * 12f else 0f
        spHeadY.target = pose.headDy + if (gazeHeld && !dragging) gazeTargetY * 6f else 0f
        spArmL.target = pose.armL
        spArmR.target = pose.armR
        spLeg.target = pose.legStride
        spBallY.target = pose.ballDy

        spX.step(dt); spY.step(dt); spSx.step(dt); spSy.step(dt)
        spRot.step(dt); spYaw.step(dt); spPitch.step(dt)
        spMorph.step(dt); spGray.step(dt)
        spGazeX.step(dt); spGazeY.step(dt); spProp.step(dt)
        spHeadRot.step(dt); spHeadY.step(dt); spArmL.step(dt); spArmR.step(dt); spLeg.step(dt); spBallY.step(dt)
        spKey.step(dt)

        if (expression.morph == null && spMorph.value < 0.01f) {
            activeMorph = null
        } else if (expression.morph != null) {
            activeMorph = expression.morph
        }
    }

    fun snapshot(disabled: Boolean = false): ExpressiveMotionFrame {
        if (reduceMotion) {
            val a = when {
                disabled -> 0.40f
                expression == BotExpression.SLEEPING || expression == BotExpression.POWERING_DOWN -> 0.68f
                else -> 1f
            }
            return ExpressiveMotionFrame(
                expression = expression,
                elapsedSec = elapsedSec,
                stateSec = stateSec,
                morphAmount = if (expression.morph != null) 1f else 0f,
                activeMorph = expression.morph,
                alpha = a,
                grayscale = if (expression.usesGrayscale) 1f else 0f,
                shadowScale = 1f,
            )
        }

        var pokeYaw = 0f
        var pokePitch = 0f
        var pokeLift = 0f
        var pokeSx = 1f
        var pokeSy = 1f
        var spark = 0f
        var pokeArm = 0f
        var pokeHeadR = 0f
        var pokeBallY = 0f
        for (p in pokes) {
            val u = (p.t / p.kind.durationSec).coerceIn(0f, 1f)
            when (p.kind) {
                PokeKind.SPIN -> {
                    // Smooth 360-degree showcase spin
                    pokeYaw += 180f * (1f - cos(PI * u).toFloat())
                    pokeLift -= 10f * sin(PI * u).toFloat()
                    pokeArm += 20f * sin(PI * u).toFloat()
                }
                PokeKind.BOUNCE -> {
                    val squash = smoothBump(u, 0f, 0.20f) + smoothBump(u, 0.80f, 1f)
                    val stretch = smoothBump(u, 0.20f, 0.80f)
                    val hop = sin(PI * ((u - 0.14f) / 0.72f).coerceIn(0f, 1f)).toFloat()
                    pokeLift -= 36f * hop
                    pokeSx *= 1f + 0.11f * squash - 0.06f * stretch
                    pokeSy *= 1f - 0.12f * squash + 0.08f * stretch
                    pokeArm += 24f * hop
                    pokeBallY -= 44f * hop
                }
                PokeKind.NOD -> {
                    val nd = sin(PI * 2f * u).toFloat() * (1f - 0.3f * u)
                    pokePitch += 18f * nd
                    pokeLift += 6f * sin(PI * 2f * u).toFloat()
                    pokeHeadR += 10f * nd
                }
                PokeKind.SPARK -> {
                    val pulse = sin(PI * u).toFloat()
                    spark = max(spark, pulse)
                    pokeSx *= 1f + 0.05f * pulse
                    pokeSy *= 1f + 0.05f * pulse
                    pokeArm += 16f * pulse
                }
                PokeKind.BLINK -> Unit
            }
        }

        val blinkAmt = if (blinkTimer >= 0f) {
            val u = (blinkTimer / 0.24f).coerceIn(0f, 1f)
            when {
                u < 0.42f -> (u / 0.42f).let { it * it * (3f - 2f * it) }
                u < 0.56f -> 1f
                else -> 1f - ((u - 0.56f) / 0.44f).let { it * it * (3f - 2f * it) }
            }
        } else 0f

        val m = spMorph.value.coerceIn(0f, 1f)
        val bodyBlend = 1f - 0.55f * m
        val gazeYaw = spGazeX.value * 24f * (1f - m)
        val gazePitch = -spGazeY.value * 16f * (1f - m)
        val gazeDx = spGazeX.value * 12f * (1f - m)
        val gazeDy = spGazeY.value * 9f * (1f - m)

        val keyPress = spKey.value.coerceIn(-0.25f, 1.15f)
        val keySinkY = if (dragPhysics == WorldPhysicsMode.KEYCAP) keyPress * 26f else 0f
        val ox = (spX.value + gazeDx) * bodyBlend
        val oy = (spY.value + pokeLift + gazeDy + keySinkY) * bodyBlend
        val sx = (spSx.value * pokeSx).coerceIn(0.70f, 1.32f)
        val sy = (spSy.value * pokeSy * (1f - 0.04f * keyPress.coerceAtLeast(0f))).coerceIn(0.70f, 1.32f)
        val rot = spRot.value * bodyBlend
        val yaw = spYaw.value + pokeYaw + gazeYaw
        val pitch = spPitch.value + pokePitch + gazePitch

        val baseAlpha = when {
            disabled -> 0.40f
            expression == BotExpression.POWERING_DOWN -> 0.55f + 0.18f * cos(stateSec * 2.1f)
            expression == BotExpression.SLEEPING -> 0.74f
            else -> 1f
        }
        val shadow = (1f + oy / 160f).coerceIn(0.60f, 1.20f) * (1f - 0.45f * m)

        return ExpressiveMotionFrame(
            expression = expression,
            elapsedSec = elapsedSec,
            stateSec = stateSec,
            offsetX = ox,
            offsetY = oy,
            scaleX = sx,
            scaleY = sy,
            rotationDeg = rot,
            yawDeg = yaw,
            pitchDeg = pitch,
            morphAmount = m,
            activeMorph = activeMorph,
            sparkAmount = spark,
            alpha = baseAlpha,
            grayscale = spGray.value.coerceIn(0f, 1f),
            shadowScale = shadow,
            eyeMood = currentEyeMood,
            previousEyeMood = previousEyeMood,
            eyeMorphT = eyeMorphT,
            blinkAmount = blinkAmt,
            eyeGazeX = spGazeX.value.coerceIn(-1f, 1f),
            eyeGazeY = spGazeY.value.coerceIn(-1f, 1f),
            propLag = spProp.value,
            headTiltDeg = (spHeadRot.value + pokeHeadR) * bodyBlend,
            headOffsetY = spHeadY.value * bodyBlend,
            armLeftDeg = (spArmL.value + pokeArm) * bodyBlend,
            armRightDeg = (spArmR.value - pokeArm) * bodyBlend,
            legStrideDeg = spLeg.value * bodyBlend,
            ballBounceY = (spBallY.value + pokeBallY) * bodyBlend,
            ballSpinDeg = (elapsedSec * if (expression == BotExpression.WORKING || expression == BotExpression.RUNNING) 320f else 55f) % 360f,
            keyPressAmount = keyPress.coerceAtLeast(0f),
        )
    }

    private data class ClipPose(
        val ox: Float = 0f,
        val oy: Float = 0f,
        val sx: Float = 1f,
        val sy: Float = 1f,
        val rot: Float = 0f,
        val yaw: Float = 0f,
        val pitch: Float = 0f,
        val headRot: Float = 0f,
        val headDy: Float = 0f,
        val armL: Float = 0f,
        val armR: Float = 0f,
        val legStride: Float = 0f,
        val ballDy: Float = 0f,
    )

    private fun evaluateClipTarget(expr: BotExpression, t: Float): ClipPose {
        val tau = (2.0 * PI).toFloat()
        return when (expr) {
            BotExpression.IDLE -> {
                val b = 0.5f - 0.5f * cos(tau * t / 3.2f)
                val look = sin(tau * t / 5.4f)
                val sw = sin(tau * t / 3.2f)
                ClipPose(
                    ox = look * 5f, oy = -6f * b, sx = 1f - 0.014f * b, sy = 1f + 0.032f * b,
                    rot = look * 2.2f, yaw = look * 12f,
                    headRot = look * 6f, armL = sw * 4.5f, armR = -sw * 4.5f,
                    ballDy = -abs(sin(tau * t / 2.2f)) * 7f,
                )
            }
            BotExpression.LISTENING -> {
                val p = 0.5f - 0.5f * cos(tau * t / 2.4f)
                ClipPose(oy = -5f * p, sx = 1.02f + 0.02f * p, sy = 1.02f + 0.02f * p, pitch = -8f - 4f * p, rot = 2f * sin(tau * t / 3.2f), headRot = 9f + 4f * sin(tau * t / 2.8f), headDy = -3f * p)
            }
            BotExpression.THINKING, BotExpression.DOTS -> {
                val s = sin(tau * t / 2.0f)
                ClipPose(oy = -5f * abs(s), rot = s * 5f, yaw = s * 14f, headRot = -11f + s * 7f, armL = -10f + s * 6f, armR = 6f)
            }
            BotExpression.STREAMING -> {
                val p = 0.5f - 0.5f * cos(tau * t / 0.85f)
                val w = sin(tau * t / 1.7f)
                ClipPose(oy = -8f * p, sx = 1f - 0.03f * p, sy = 1f + 0.045f * p, rot = w * 4f, yaw = w * 10f, headRot = w * 8f, headDy = -4f * p, armL = -12f * p, armR = 12f * p)
            }
            BotExpression.SEARCHING, BotExpression.RADAR -> {
                val s = sin(tau * t / 2.4f)
                ClipPose(ox = s * 6f, yaw = s * 22f, rot = s * 4f, headRot = s * 14f, armR = -12f * abs(s))
            }
            BotExpression.READING -> {
                val scan = sin(tau * t / 2.2f)
                val line = sin(tau * t / 0.73f)
                ClipPose(ox = scan * 8f, oy = 3f * line, yaw = scan * 18f, pitch = 8f, rot = scan * 3.5f, headRot = scan * 12f, headDy = 5f)
            }
            BotExpression.WORKING -> {
                val p = 0.5f - 0.5f * cos(tau * t / 0.78f)
                val sw = sin(tau * t / 0.78f)
                ClipPose(
                    ox = 7f * p, oy = -12f * p, sx = 1.03f - 0.06f * p, sy = 0.97f + 0.07f * p,
                    rot = 5.5f * p, yaw = 10f * p,
                    headRot = 7f + sw * 5f, headDy = -4f * p,
                    armL = sw * 22f, armR = -sw * 22f, legStride = sw * 14f,
                    ballDy = -abs(sw) * 24f,
                )
            }
            BotExpression.CODING -> {
                val tap = abs(sin(tau * t / 0.55f))
                val sw = sin(tau * t / 0.55f)
                val sway = sin(tau * t / 1.6f)
                ClipPose(
                    ox = sway * 5f, oy = -7f * tap, sx = 1.03f - 0.04f * tap, sy = 0.97f + 0.05f * tap,
                    rot = sway * 3.5f, pitch = 6f,
                    headRot = sway * 7f, headDy = 4f - 4f * tap,
                    armL = 12f * sw, armR = -12f * sw,
                )
            }
            BotExpression.RUNNING -> {
                val pulse = 0.5f - 0.5f * cos(tau * t / 0.95f)
                val sw = sin(tau * t / 0.95f)
                ClipPose(
                    oy = -9f * pulse, sx = 1f - 0.025f * pulse, sy = 1f + 0.04f * pulse, rot = 3f * sw,
                    armL = sw * 24f, armR = -sw * 24f, legStride = sw * 16f, ballDy = -abs(sw) * 20f,
                )
            }
            BotExpression.COMPUTING -> {
                val s = sin(tau * t / 2.2f)
                ClipPose(ox = s * 4f, oy = -4f * abs(s), yaw = s * 14f, pitch = 6f + 3f * cos(tau * t / 1.1f))
            }
            BotExpression.CONTROLLING -> {
                val gx = sin(tau * t / 2.0f)
                val gy = cos(tau * t / 1.5f)
                ClipPose(ox = gx * 11f, oy = gy * 7f - 4f, yaw = gx * 16f, rot = gx * 5f)
            }
            BotExpression.WAITING, BotExpression.ORBIT -> {
                val f = sin(tau * t / 2.6f)
                ClipPose(oy = -6f * f, rot = 2.5f * cos(tau * t / 2.6f))
            }
            BotExpression.BLOCKED, BotExpression.CONFUSED -> {
                val u = (t % 2.1f) / 2.1f
                val shake = if (u < 0.55f) sin(u / 0.55f * tau * 2f) * (1f - u / 0.55f) else 0f
                ClipPose(ox = shake * 12f, rot = shake * 9f, yaw = shake * 22f)
            }
            BotExpression.FINISHED, BotExpression.HAPPY, BotExpression.EXCITED -> {
                val cycle = if (expr == BotExpression.EXCITED) 1.25f else 1.85f
                val u = (t % cycle) / cycle
                val hop = when {
                    u < 0.38f -> sin(PI * (u / 0.38f)).toFloat()
                    u < 0.68f -> 0.55f * sin(PI * ((u - 0.38f) / 0.30f)).toFloat()
                    else -> 0f
                }
                val amp = if (expr == BotExpression.EXCITED) 30f else 22f
                val tilt = sin(tau * u) * (if (expr == BotExpression.EXCITED) 9f else 5f)
                ClipPose(
                    oy = -amp * hop, sx = 1f - 0.07f * hop, sy = 1f + 0.09f * hop, rot = tilt,
                    headRot = -tilt * 1.1f, headDy = -10f * hop, armL = 24f * hop, armR = -24f * hop, ballDy = -36f * hop,
                )
            }
            BotExpression.LAUGHING -> {
                val gigg = abs(sin(tau * t / 0.38f))
                ClipPose(oy = -10f * gigg, sx = 1.07f - 0.09f * gigg, sy = 0.92f + 0.12f * gigg, rot = 4f * sin(tau * t / 0.76f))
            }
            BotExpression.PROUD, BotExpression.LOGO -> {
                val s = 0.5f - 0.5f * cos(tau * t / 2.4f)
                ClipPose(oy = -10f - 5f * s, sx = 1.03f + 0.02f * s, sy = 1.05f + 0.03f * s, pitch = -10f, yaw = sin(tau * t / 4.8f) * 10f)
            }
            BotExpression.CURIOUS -> {
                val s = 0.5f - 0.5f * cos(tau * t / 2.0f)
                ClipPose(ox = 6f * s, oy = -4f * s, sx = 1.04f, sy = 1.04f, rot = 10f * s - 3f, yaw = 14f * s)
            }
            BotExpression.PLAYFUL, BotExpression.SHOWCASE -> {
                val u = (t % 3.6f) / 3.6f
                when {
                    u < 0.22f -> ClipPose(ox = -14f * sin(PI * u / 0.22f).toFloat(), rot = -10f * sin(PI * u / 0.22f).toFloat())
                    u < 0.44f -> ClipPose(ox = 14f * sin(PI * (u - 0.22f) / 0.22f).toFloat(), rot = 10f * sin(PI * (u - 0.22f) / 0.22f).toFloat())
                    u < 0.62f -> ClipPose(oy = -22f * sin(PI * (u - 0.44f) / 0.18f).toFloat(), sx = 0.94f, sy = 1.08f)
                    else -> {
                        val sp = (u - 0.62f) / 0.38f
                        ClipPose(oy = -14f * sin(PI * sp).toFloat(), yaw = 360f * sp, rot = 6f * sin(tau * sp))
                    }
                }
            }
            BotExpression.SHY -> {
                val s = 0.5f - 0.5f * cos(tau * t / 2.8f)
                ClipPose(ox = -8f * s, oy = 4f * s, sx = 0.96f, sy = 0.96f, rot = -7f * s, yaw = -18f * s)
            }
            BotExpression.SURPRISED -> {
                val u = (t % 1.8f) / 1.8f
                val pop = if (u < 0.35f) sin(PI * u / 0.35f).toFloat() else 0.15f * sin(tau * u)
                ClipPose(oy = -24f * pop, sx = 0.92f + 0.08f * (1f - pop), sy = 1.12f * pop + 1f * (1f - pop))
            }
            BotExpression.SUSPICIOUS -> {
                val s = sin(tau * t / 2.8f)
                ClipPose(ox = s * 7f, oy = 6f, sx = 1.05f, sy = 0.93f, yaw = s * 20f, rot = -3f * s)
            }
            BotExpression.ANGRY, BotExpression.ALERTING -> {
                val vib = sin(tau * t * 9.5f)
                ClipPose(ox = vib * 5.5f, oy = 3f, sx = 1.05f, sy = 0.95f, rot = vib * 3.5f)
            }
            BotExpression.FAILED -> {
                val u = (t % 2.2f) / 2.2f
                if (u < 0.36f) {
                    val sh = sin(u / 0.36f * tau * 2.5f) * (1f - u / 0.36f)
                    ClipPose(ox = sh * 14f, rot = sh * 7f)
                } else {
                    ClipPose(oy = 12f, sx = 1.03f, sy = 0.94f, rot = -5f, pitch = 12f)
                }
            }
            BotExpression.SAD -> {
                val s = 0.5f - 0.5f * cos(tau * t / 3.4f)
                ClipPose(oy = 14f + 4f * s, sx = 1.02f, sy = 0.93f, rot = -6f, pitch = 14f)
            }
            BotExpression.SLEEPING, BotExpression.POWERING_DOWN -> {
                val b = 0.5f - 0.5f * cos(tau * t / 4.8f)
                ClipPose(oy = 8f + 3f * b, sx = 1.02f + 0.015f * b, sy = 0.96f - 0.02f * b, rot = 4f)
            }
            BotExpression.DROWSY -> {
                val nod = 0.5f - 0.5f * cos(tau * t / 2.6f)
                ClipPose(oy = 6f + 10f * nod, rot = 7f * sin(tau * t / 3.2f), pitch = 14f * nod)
            }
            BotExpression.BORED -> {
                val s = 0.5f - 0.5f * cos(tau * t / 4.0f)
                ClipPose(ox = -6f, oy = 7f + 3f * s, sx = 1.03f, sy = 0.95f, rot = -8f)
            }
            BotExpression.SCARED -> {
                val shiv = sin(tau * t * 11f)
                ClipPose(ox = -8f + shiv * 3.5f, oy = 8f, sx = 0.90f, sy = 0.90f, rot = -5f + shiv * 2f)
            }
            BotExpression.CELEBRATE -> {
                val u = (t % 2.6f) / 2.6f
                val hop = abs(sin(tau * u))
                ClipPose(
                    oy = -24f * hop, sx = 0.95f + 0.08f * (1f - hop), sy = 1.08f * hop + 0.95f * (1f - hop),
                    yaw = 360f * u, rot = 7f * sin(tau * u),
                    headRot = -12f * sin(tau * u), headDy = -12f * hop,
                    armL = 28f * hop, armR = -28f * hop, ballDy = -40f * hop,
                )
            }
            BotExpression.APPROVING -> {
                val u = (t % 1.4f) / 1.4f
                val nod = if (u < 0.7f) sin(u / 0.7f * tau * 2f) else 0f
                ClipPose(oy = 8f * nod, pitch = 16f * nod, sx = 1f + 0.03f * abs(nod), sy = 1f - 0.03f * abs(nod))
            }
            BotExpression.WAKING -> {
                val u = (t % 1.6f) / 1.6f
                val stretch = sin(PI * min(1f, u / 0.65f)).toFloat()
                ClipPose(oy = -18f * stretch, sx = 1f - 0.08f * stretch, sy = 1f + 0.14f * stretch)
            }
            BotExpression.HUMMING -> {
                val s = sin(tau * t / 1.8f)
                ClipPose(ox = s * 8f, oy = -6f * abs(s), rot = s * 7f, yaw = s * 10f)
            }
            BotExpression.NOTIFYING -> {
                val u = (t % 1.6f) / 1.6f
                val pop = if (u < 0.45f) sin(PI * u / 0.45f).toFloat() else 0f
                val ring = if (u < 0.45f) sin(u * 30f) * 8f * pop else 0f
                ClipPose(oy = -20f * pop, rot = ring, sx = 1f - 0.05f * pop, sy = 1f + 0.08f * pop)
            }
            BotExpression.DRAGGING -> {
                val s = sin(tau * t / 1.8f)
                ClipPose(ox = s * 12f, oy = -20f + cos(tau * t / 1.8f) * 5f, rot = -s * 12f, sx = 0.96f, sy = 1.04f)
            }
            BotExpression.TURNTABLE -> {
                val u = (t % 5.0f) / 5.0f
                ClipPose(oy = -6f * sin(tau * u), yaw = 360f * u)
            }
            else -> {
                val b = 0.5f - 0.5f * cos(tau * t / 2.6f)
                ClipPose(oy = -4f * b, sx = 1f - 0.01f * b, sy = 1f + 0.02f * b)
            }
        }
    }

    private fun smoothBump(u: Float, a: Float, b: Float): Float {
        if (u <= a || u >= b) return 0f
        val s = sin(PI * (u - a) / (b - a)).toFloat()
        return s * s
    }
}
