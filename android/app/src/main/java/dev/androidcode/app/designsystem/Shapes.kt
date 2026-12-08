package dev.androidcode.app.designsystem

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.ui.unit.dp

/**
 * Concentric radius & intentional shape contrast:
 * pills for badges/chips, rounded squares for cards/buttons, generous corners for sheets.
 */
object AdeRadii {
    val Chip = RoundedCornerShape(percent = 50)
    val InnerControl = RoundedCornerShape(8.dp)
    val Card = RoundedCornerShape(14.dp)
    val ElevatedCard = RoundedCornerShape(16.dp)
    val Sheet = RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp)
    val Dialog = RoundedCornerShape(20.dp)
    val CodeBlock = RoundedCornerShape(10.dp)
}

val AdeShapes = Shapes(
    extraSmall = RoundedCornerShape(6.dp),
    small = RoundedCornerShape(10.dp),
    medium = RoundedCornerShape(14.dp),
    large = RoundedCornerShape(18.dp),
    extraLarge = RoundedCornerShape(24.dp),
)
