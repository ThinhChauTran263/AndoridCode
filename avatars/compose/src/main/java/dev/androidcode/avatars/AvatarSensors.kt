package dev.androidcode.avatars

import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.PowerManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.PI

/**
 * Normalized gyroscope parallax vector in `[-1f..1f]`, scaled to max ±4dp in [DoiHinhCanvas].
 */
@Immutable
data class ParallaxVector(
    val x: Float = 0f,
    val y: Float = 0f,
) {
    companion object {
        val ZERO = ParallaxVector(0f, 0f)
    }
}

/**
 * Pure low-pass filter for gyroscope tilt parallax (Bible Section 4.4).
 *
 * - Uses `Sensor.TYPE_GAME_ROTATION_VECTOR` pitch/roll mapped into `[-1f..1f]` (representing ±4dp max).
 * - Low-pass alpha smooths handheld micro-jitter cleanly.
 */
class LowPassParallaxFilter(
    private val alpha: Float = 0.15f,
    private val maxTiltRad: Float = (PI / 6.0).toFloat(), // 30 degrees -> full ±4dp parallax
) {
    private var currentX = 0f
    private var currentY = 0f

    fun reset() {
        currentX = 0f
        currentY = 0f
    }

    fun update(rollRad: Float, pitchRad: Float): ParallaxVector {
        val targetX = (rollRad / maxTiltRad).coerceIn(-1f, 1f)
        val targetY = (pitchRad / maxTiltRad).coerceIn(-1f, 1f)
        currentX += alpha * (targetX - currentX)
        currentY += alpha * (targetY - currentY)
        return ParallaxVector(
            x = currentX.coerceIn(-1f, 1f),
            y = currentY.coerceIn(-1f, 1f),
        )
    }
}

/**
 * Gate deciding whether gyroscope parallax should run (Bible Section 4.4):
 * - Active ONLY when `sizeDp >= 96.dp` (detail screen)
 * - Disabled when `sizeDp <= 48.dp`, `reduceMotion == true`, `powerSaveMode == true`, or `!active`
 */
fun shouldEnableGyroParallax(
    sizeDp: Dp,
    active: Boolean,
    reduceMotion: Boolean,
    powerSaveMode: Boolean,
): Boolean = active && sizeDp >= 96.dp && !reduceMotion && !powerSaveMode

/**
 * Lifecycle-aware gyroscope parallax hook using `Sensor.TYPE_GAME_ROTATION_VECTOR`.
 * Automatically unregisters on dispose and stays off in small lists, reduce-motion, or battery saver.
 */
@Composable
fun rememberGyroParallax(
    sizeDp: Dp,
    active: Boolean = true,
    reduceMotionOverride: Boolean? = null,
): ParallaxVector {
    val context = LocalContext.current
    val reduceMotion = reduceMotionOverride ?: remember(context) { isSystemReduceMotionEnabled(context) }
    val powerSave = remember(context) {
        runCatching {
            val pm = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
            pm?.isPowerSaveMode == true
        }.getOrDefault(false)
    }

    val enabled = shouldEnableGyroParallax(
        sizeDp = sizeDp,
        active = active,
        reduceMotion = reduceMotion,
        powerSaveMode = powerSave,
    )

    var vector by remember { mutableStateOf(ParallaxVector.ZERO) }

    DisposableEffect(context, enabled) {
        if (!enabled) {
            vector = ParallaxVector.ZERO
            return@DisposableEffect onDispose {}
        }

        val sensorManager = context.getSystemService(Context.SENSOR_SERVICE) as? SensorManager
        val rotationSensor = sensorManager?.getDefaultSensor(Sensor.TYPE_GAME_ROTATION_VECTOR)
        if (sensorManager == null || rotationSensor == null) {
            return@DisposableEffect onDispose {}
        }

        val filter = LowPassParallaxFilter()
        val rotationMatrix = FloatArray(9)
        val orientation = FloatArray(3)

        val listener = object : SensorEventListener {
            override fun onSensorChanged(event: SensorEvent) {
                SensorManager.getRotationMatrixFromVector(rotationMatrix, event.values)
                SensorManager.getOrientation(rotationMatrix, orientation)
                // orientation[1] = pitch, orientation[2] = roll
                vector = filter.update(rollRad = orientation[2], pitchRad = orientation[1])
            }

            override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) = Unit
        }

        sensorManager.registerListener(listener, rotationSensor, SensorManager.SENSOR_DELAY_GAME)
        onDispose {
            sensorManager.unregisterListener(listener)
            filter.reset()
            vector = ParallaxVector.ZERO
        }
    }

    return vector
}
