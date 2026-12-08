package dev.androidcode.app.designsystem

import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring

/**
 * Spring physics tokens adhering to M3 Expressive motion discipline:
 * - Spatial springs (slightly buoyant, interruptible) for size/position/layout transitions.
 * - Effects springs (critically damped, dampingRatio = 1.0f) for color/alpha — never bouncing opacity.
 */
object AdeMotion {
    fun <T> fastSpatial(): SpringSpec<T> = spring(
        dampingRatio = 0.78f,
        stiffness = Spring.StiffnessMedium,
    )

    fun <T> defaultSpatial(): SpringSpec<T> = spring(
        dampingRatio = 0.82f,
        stiffness = Spring.StiffnessMediumLow,
    )

    fun <T> effects(): SpringSpec<T> = spring(
        dampingRatio = Spring.DampingRatioNoBouncy,
        stiffness = Spring.StiffnessMedium,
    )
}
