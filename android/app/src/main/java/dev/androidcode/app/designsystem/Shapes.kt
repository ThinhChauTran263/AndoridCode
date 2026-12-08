package dev.androidcode.app.designsystem

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.ui.unit.dp

/**
 * Concentric radius hierarchy matching Apple Liquid Glass geometry and Linear precision:
 * Outer shells carry generous radii; inner nested cores reduce radius by outer padding
 * so every corner stays optically concentric.
 */
object AdeRadii {
    val Chip = RoundedCornerShape(percent = 50)
    val FloatingDock = RoundedCornerShape(28.dp)
    val FloatingRail = RoundedCornerShape(24.dp)
    val Composer = RoundedCornerShape(24.dp)
    val OuterBezel = RoundedCornerShape(20.dp)
    val ElevatedCard = RoundedCornerShape(18.dp)
    val Card = RoundedCornerShape(16.dp)
    val InnerCore = RoundedCornerShape(14.dp)
    val InnerControl = RoundedCornerShape(11.dp)
    val IconTile = RoundedCornerShape(8.dp)
    val CodeBlock = RoundedCornerShape(12.dp)
    val Sheet = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
    val Dialog = RoundedCornerShape(24.dp)
}

val AdeShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(11.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(20.dp),
    extraLarge = RoundedCornerShape(26.dp),
)
