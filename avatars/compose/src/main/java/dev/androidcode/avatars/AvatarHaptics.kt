package dev.androidcode.avatars

import android.os.Build
import android.view.HapticFeedbackConstants
import android.view.View
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalView
import kotlinx.coroutines.delay

/**
 * Haptic feedback helper for AndroidCode bot state & evolution milestones (Bible Section 4.4).
 *
 * - `SUCCESS` -> `HapticFeedbackConstants.CONFIRM` (API 30+; `VIRTUAL_KEY` on API 28–29)
 * - `ERROR` -> `HapticFeedbackConstants.REJECT` (API 30+; `VIRTUAL_KEY` on API 28–29)
 * - Level-up -> gentle double-pulse confirmation
 * - Respects Android system haptic settings (never passes `FLAG_IGNORE_GLOBAL_SETTING`).
 */
enum class TactileHaptic {
    KEYCAP_DOWN,
    KEYCAP_UP,
    GRAB_START,
    FLING_RELEASE,
    TAP_POKE,
}

object AvatarHaptics {

    fun hapticConstantForState(state: BotState, sdkInt: Int = Build.VERSION.SDK_INT): Int? = when (state) {
        BotState.SUCCESS -> if (sdkInt >= Build.VERSION_CODES.R) {
            HapticFeedbackConstants.CONFIRM
        } else {
            HapticFeedbackConstants.VIRTUAL_KEY
        }
        BotState.ERROR -> if (sdkInt >= Build.VERSION_CODES.R) {
            HapticFeedbackConstants.REJECT
        } else {
            HapticFeedbackConstants.VIRTUAL_KEY
        }
        else -> null
    }

    fun hapticConstantForTouch(kind: TactileHaptic, sdkInt: Int = Build.VERSION.SDK_INT): Int = when (kind) {
        TactileHaptic.KEYCAP_DOWN -> if (sdkInt >= Build.VERSION_CODES.O_MR1) {
            HapticFeedbackConstants.KEYBOARD_PRESS
        } else {
            HapticFeedbackConstants.VIRTUAL_KEY
        }
        TactileHaptic.KEYCAP_UP -> if (sdkInt >= Build.VERSION_CODES.O_MR1) {
            HapticFeedbackConstants.KEYBOARD_RELEASE
        } else {
            HapticFeedbackConstants.CLOCK_TICK
        }
        TactileHaptic.GRAB_START -> if (sdkInt >= Build.VERSION_CODES.R) {
            HapticFeedbackConstants.GESTURE_START
        } else {
            HapticFeedbackConstants.CLOCK_TICK
        }
        TactileHaptic.FLING_RELEASE -> if (sdkInt >= Build.VERSION_CODES.R) {
            HapticFeedbackConstants.GESTURE_END
        } else {
            HapticFeedbackConstants.CLOCK_TICK
        }
        TactileHaptic.TAP_POKE -> HapticFeedbackConstants.CLOCK_TICK
    }

    fun performTactileHaptic(view: View, kind: TactileHaptic): Boolean {
        return view.performHapticFeedback(hapticConstantForTouch(kind))
    }

    fun performStateTransitionHaptic(view: View, state: BotState): Boolean {
        val code = hapticConstantForState(state) ?: return false
        return view.performHapticFeedback(code)
    }

    suspend fun performLevelUpHaptic(view: View) {
        val code = hapticConstantForState(BotState.SUCCESS) ?: return
        view.performHapticFeedback(code)
        delay(110L)
        view.performHapticFeedback(code)
    }
}

/**
 * Composable side-effect that fires system-respecting haptics when a bot transitions
 * into [BotState.SUCCESS] / [BotState.ERROR] or gains an evolution level.
 */
@Composable
fun AvatarHapticEffect(
    state: BotState,
    evolutionLevel: Int,
    enabled: Boolean = true,
) {
    val view = LocalView.current
    var previousState by remember { mutableStateOf(state) }
    var previousLevel by remember { mutableIntStateOf(evolutionLevel) }

    LaunchedEffect(state, enabled) {
        if (enabled && state != previousState) {
            AvatarHaptics.performStateTransitionHaptic(view, state)
        }
        previousState = state
    }

    LaunchedEffect(evolutionLevel, enabled) {
        if (enabled && evolutionLevel > previousLevel) {
            AvatarHaptics.performLevelUpHaptic(view)
        }
        previousLevel = evolutionLevel
    }
}
