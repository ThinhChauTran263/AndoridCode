package dev.androidcode.avatars

import android.content.Context
import android.provider.Settings
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.keyframes
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlin.math.PI
import kotlin.math.sin

/**
 * Per-frame motion parameters consumed by [DoiHinhCanvas].
 *
 * Implements all 6 mandatory states + `disabled` + `reduceMotion` from
 * Bible Section 5 and `core-doi-hinh/riv/doi-hinh.rive-spec.md`.
 */
@Immutable
data class AvatarMotionFrame(
    val bodyScaleY: Float = 1f,
    val bodyOffsetX: Float = 0f,
    val bodyOffsetY: Float = 0f,
    val headTiltDeg: Float = 0f,
    val headOffsetY: Float = 0f,
    val ringRotationDeg: Float = 0f,
    val streakShiftPx: Float = 0f,
    val celebrationProgress: Float = 1f,  // 0..1 for success one-shot
    val errorShakePx: Float = 0f,         // 2-beat shake for error
    val sleepPhase: Float = 0f,           // 0..1 slow Zzz float
    val overallAlpha: Float = 1f,
    val displayState: BotState = BotState.IDLE,
    val dustShakeProgress: Float = 0f,    // 0..1 for 800ms dust recovery
)

/**
 * Checks Android's system-wide `ANIMATOR_DURATION_SCALE` (Bible Section 5 & 7).
 */
fun isSystemReduceMotionEnabled(context: Context): Boolean = runCatching {
    Settings.Global.getFloat(
        context.contentResolver,
        Settings.Global.ANIMATOR_DURATION_SCALE,
        1f,
    ) == 0f
}.getOrDefault(false)

/**
 * Debounce rapid [BotState] updates from Rust core by 150ms to prevent UI flicker
 * (Bible Section 7).
 */
@Suppress("OPT_IN_USAGE")
fun Flow<BotState>.debounceAvatarState(debounceMs: Long = 150L): Flow<BotState> =
    distinctUntilChanged().debounce(debounceMs)

/**
 * Pure static frame returned when system animations are disabled (`reduceMotion == true`)
 * or when the bot is `disabled` (static sleeping at 40% opacity).
 */
fun staticMotionFrame(state: BotState, disabled: Boolean): AvatarMotionFrame {
    if (disabled) {
        return AvatarMotionFrame(
            headTiltDeg = 18f,
            overallAlpha = 0.40f,
            displayState = BotState.SLEEPING,
        )
    }
    return when (state) {
        BotState.IDLE -> AvatarMotionFrame(displayState = BotState.IDLE)
        BotState.THINKING -> AvatarMotionFrame(headTiltDeg = -10f, displayState = BotState.THINKING)
        BotState.WORKING -> AvatarMotionFrame(headTiltDeg = 9f, displayState = BotState.WORKING)
        BotState.SUCCESS -> AvatarMotionFrame(
            bodyOffsetY = -6f,
            celebrationProgress = 1f,
            displayState = BotState.SUCCESS,
        )
        BotState.ERROR -> AvatarMotionFrame(headTiltDeg = -11f, displayState = BotState.ERROR)
        BotState.SLEEPING -> AvatarMotionFrame(
            headTiltDeg = 18f,
            overallAlpha = 0.70f,
            displayState = BotState.SLEEPING,
        )
    }
}

/**
 * Drives all 6 state timelines natively in Jetpack Compose (primary runtime implementation).
 *
 * - `IDLE`: 3.4s gentle breathing (`scaleY` 1.00..1.022)
 * - `THINKING`: 1.4s thoughtful head tilt + rotating dashed ring
 * - `WORKING`: 0.75s rapid sprint bounce + sliding speed streaks + rotating progress arc
 * - `SUCCESS`: 780ms one-shot jump & net celebration, auto-returning to `IDLE` if [autoReturnSuccessToIdle] is true
 * - `ERROR`: 420ms 2-beat horizontal shake, holding error frame
 * - `SLEEPING`: 6.0s slow breathing at 70% opacity + rising non-text Zzz phase
 * - `disabled`: frozen `SLEEPING` frame at 40% opacity
 */
@Composable
fun rememberAvatarMotion(
    state: BotState,
    disabled: Boolean = false,
    reduceMotionOverride: Boolean? = null,
    autoReturnSuccessToIdle: Boolean = true,
    dustRecoveryTrigger: Int = 0,
): AvatarMotionFrame {
    val context = LocalContext.current
    val reduceMotion = reduceMotionOverride ?: remember(context) {
        isSystemReduceMotionEnabled(context)
    }

    if (disabled || reduceMotion) {
        return remember(state, disabled) { staticMotionFrame(state, disabled) }
    }

    var activeState by remember(state) { mutableStateOf(state) }
    val successAnim = remember { Animatable(0f) }
    val errorShakeAnim = remember { Animatable(0f) }
    val dustShakeAnim = remember { Animatable(0f) }

    // One-shot animations on entering SUCCESS or ERROR
    LaunchedEffect(state) {
        activeState = state
        when (state) {
            BotState.SUCCESS -> {
                successAnim.snapTo(0f)
                successAnim.animateTo(
                    targetValue = 1f,
                    animationSpec = tween(durationMillis = 780, easing = FastOutSlowInEasing),
                )
                if (autoReturnSuccessToIdle) {
                    delay(240L)
                    activeState = BotState.IDLE
                }
            }
            BotState.ERROR -> {
                errorShakeAnim.snapTo(0f)
                errorShakeAnim.animateTo(
                    targetValue = 0f,
                    animationSpec = keyframes {
                        durationMillis = 420
                        0f at 0
                        -10f at 70
                        10f at 140
                        -7f at 220
                        7f at 300
                        0f at 420
                    },
                )
            }
            else -> {
                successAnim.snapTo(1f)
                errorShakeAnim.snapTo(0f)
            }
        }
    }

    // 800ms dust shake-off recovery animation (Bible Section 4.2)
    LaunchedEffect(dustRecoveryTrigger) {
        if (dustRecoveryTrigger > 0) {
            dustShakeAnim.snapTo(0f)
            dustShakeAnim.animateTo(
                targetValue = 1f,
                animationSpec = tween(durationMillis = 800, easing = FastOutSlowInEasing),
            )
            dustShakeAnim.snapTo(0f)
        }
    }

    val infinite = rememberInfiniteTransition(label = "doi_hinh_motion")

    // Idle 3.4s breathing
    val idleBreath by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1700, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "idle_breath",
    )

    // Thinking 1.4s oscillation + slow dashed ring rotation
    val thinkingPulse by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 700, easing = FastOutSlowInEasing),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "thinking_pulse",
    )
    val slowSpin by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 6000, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "slow_spin",
    )

    // Working 0.75s rapid cycle
    val workCycle by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 750, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "work_cycle",
    )

    // Sleeping 6.0s ultra-slow breathing
    val sleepCycle by infinite.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 6000, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "sleep_cycle",
    )

    val dustShakeX = if (dustShakeAnim.value > 0f && dustShakeAnim.value < 1f) {
        sin(dustShakeAnim.value * 6f * PI.toFloat()) * (1f - dustShakeAnim.value) * 8f
    } else {
        0f
    }

    return when (activeState) {
        BotState.IDLE -> AvatarMotionFrame(
            bodyScaleY = 1f + idleBreath * 0.022f,
            bodyOffsetX = dustShakeX,
            headOffsetY = -idleBreath * 2.5f,
            displayState = BotState.IDLE,
            dustShakeProgress = dustShakeAnim.value,
        )
        BotState.THINKING -> AvatarMotionFrame(
            bodyScaleY = 1f + thinkingPulse * 0.012f,
            bodyOffsetX = dustShakeX,
            headTiltDeg = -6f - thinkingPulse * 6f,
            ringRotationDeg = slowSpin,
            displayState = BotState.THINKING,
            dustShakeProgress = dustShakeAnim.value,
        )
        BotState.WORKING -> {
            val bounce = sin(workCycle * 2f * PI.toFloat())
            AvatarMotionFrame(
                bodyScaleY = 1f + bounce * 0.028f,
                bodyOffsetX = dustShakeX,
                bodyOffsetY = -kotlin.math.abs(bounce) * 7f,
                headTiltDeg = 9f + bounce * 3f,
                ringRotationDeg = workCycle * 360f,
                streakShiftPx = (0.5f - workCycle) * 24f,
                displayState = BotState.WORKING,
                dustShakeProgress = dustShakeAnim.value,
            )
        }
        BotState.SUCCESS -> {
            val p = successAnim.value
            val jump = sin(p * PI.toFloat()) * 16f
            AvatarMotionFrame(
                bodyScaleY = 1f + sin(p * PI.toFloat()) * 0.04f,
                bodyOffsetX = dustShakeX,
                bodyOffsetY = -jump,
                celebrationProgress = p,
                displayState = BotState.SUCCESS,
                dustShakeProgress = dustShakeAnim.value,
            )
        }
        BotState.ERROR -> AvatarMotionFrame(
            bodyOffsetX = errorShakeAnim.value + dustShakeX,
            headTiltDeg = -11f,
            errorShakePx = errorShakeAnim.value,
            displayState = BotState.ERROR,
            dustShakeProgress = dustShakeAnim.value,
        )
        BotState.SLEEPING -> {
            val breathe = (sin(sleepCycle * 2f * PI.toFloat()) + 1f) * 0.5f
            AvatarMotionFrame(
                bodyScaleY = 1f + breathe * 0.015f,
                headTiltDeg = 16f + breathe * 3f,
                sleepPhase = sleepCycle,
                overallAlpha = 0.70f,
                displayState = BotState.SLEEPING,
            )
        }
    }
}
