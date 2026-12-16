package dev.androidcode.avatars

import android.view.HapticFeedbackConstants
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AvatarSensorsHapticsTest {

    @Test
    fun lowPassFilter_smoothsAndClampsWithinUnitBounds() {
        val filter = LowPassParallaxFilter(alpha = 0.25f)
        val first = filter.update(rollRad = 2.0f, pitchRad = -2.0f)
        assertTrue(first.x in 0.20f..0.30f)
        assertTrue(first.y in -0.30f..-0.20f)

        var latest = first
        repeat(40) {
            latest = filter.update(rollRad = 2.0f, pitchRad = -2.0f)
        }
        assertTrue("Clamped X <= 1f", latest.x <= 1f && latest.x > 0.99f)
        assertTrue("Clamped Y >= -1f", latest.y >= -1f && latest.y < -0.99f)
    }

    @Test
    fun parallaxGate_respectsSizeReduceMotionAndPowerSave() {
        assertTrue(shouldEnableGyroParallax(96.dp, active = true, reduceMotion = false, powerSaveMode = false))
        assertTrue(shouldEnableGyroParallax(192.dp, active = true, reduceMotion = false, powerSaveMode = false))
        assertFalse(shouldEnableGyroParallax(48.dp, active = true, reduceMotion = false, powerSaveMode = false))
        assertFalse(shouldEnableGyroParallax(96.dp, active = false, reduceMotion = false, powerSaveMode = false))
        assertFalse(shouldEnableGyroParallax(96.dp, active = true, reduceMotion = true, powerSaveMode = false))
        assertFalse(shouldEnableGyroParallax(96.dp, active = true, reduceMotion = false, powerSaveMode = true))
    }

    @Test
    fun hapticConstants_matchApiLevelSpec() {
        // API 30+ uses CONFIRM / REJECT
        assertEquals(HapticFeedbackConstants.CONFIRM, AvatarHaptics.hapticConstantForState(BotState.SUCCESS, sdkInt = 30))
        assertEquals(HapticFeedbackConstants.REJECT, AvatarHaptics.hapticConstantForState(BotState.ERROR, sdkInt = 34))
        // API 28-29 falls back to VIRTUAL_KEY
        assertEquals(HapticFeedbackConstants.VIRTUAL_KEY, AvatarHaptics.hapticConstantForState(BotState.SUCCESS, sdkInt = 28))
        assertEquals(HapticFeedbackConstants.VIRTUAL_KEY, AvatarHaptics.hapticConstantForState(BotState.ERROR, sdkInt = 29))
        // Non-terminal states do not buzz
        assertNull(AvatarHaptics.hapticConstantForState(BotState.IDLE, sdkInt = 34))
        assertNull(AvatarHaptics.hapticConstantForState(BotState.WORKING, sdkInt = 34))
    }

    @Test
    fun tactileHaptics_matchApiLevelsCleanly() {
        assertEquals(HapticFeedbackConstants.KEYBOARD_PRESS, AvatarHaptics.hapticConstantForTouch(TactileHaptic.KEYCAP_DOWN, sdkInt = 34))
        assertEquals(HapticFeedbackConstants.KEYBOARD_RELEASE, AvatarHaptics.hapticConstantForTouch(TactileHaptic.KEYCAP_UP, sdkInt = 34))
        assertEquals(HapticFeedbackConstants.GESTURE_START, AvatarHaptics.hapticConstantForTouch(TactileHaptic.GRAB_START, sdkInt = 30))
        assertEquals(HapticFeedbackConstants.GESTURE_END, AvatarHaptics.hapticConstantForTouch(TactileHaptic.FLING_RELEASE, sdkInt = 34))
        assertEquals(HapticFeedbackConstants.CLOCK_TICK, AvatarHaptics.hapticConstantForTouch(TactileHaptic.GRAB_START, sdkInt = 28))
        assertEquals(HapticFeedbackConstants.CLOCK_TICK, AvatarHaptics.hapticConstantForTouch(TactileHaptic.TAP_POKE, sdkInt = 34))
    }
}
