package dev.androidcode.app.designsystem

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer

/**
 * Spring physics tokens adhering to Apple Liquid Glass & M3 Expressive motion discipline:
 * - Spatial springs (buoyant, interruptible) for scale/position/layout transitions.
 * - Effects springs (critically damped, dampingRatio = 1.0f) for color/alpha — never bouncing opacity.
 */
object AdeMotion {
    fun <T> fastSpatial(): SpringSpec<T> = spring(
        dampingRatio = 0.76f,
        stiffness = Spring.StiffnessMedium,
    )

    fun <T> defaultSpatial(): SpringSpec<T> = spring(
        dampingRatio = 0.82f,
        stiffness = Spring.StiffnessMediumLow,
    )

    fun <T> slowSpatial(): SpringSpec<T> = spring(
        dampingRatio = 0.86f,
        stiffness = Spring.StiffnessLow,
    )

    fun <T> effects(): SpringSpec<T> = spring(
        dampingRatio = Spring.DampingRatioNoBouncy,
        stiffness = Spring.StiffnessMedium,
    )
}

/**
 * GPU-composited tactile press scale (zero layout reflow) for glass controls and pills.
 */
@Composable
fun Modifier.tactilePressScale(
    interactionSource: InteractionSource,
    pressedScale: Float = 0.97f,
): Modifier {
    val isPressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (isPressed) pressedScale else 1f,
        animationSpec = AdeMotion.fastSpatial(),
        label = "tactile_press_scale",
    )
    return this.graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}
