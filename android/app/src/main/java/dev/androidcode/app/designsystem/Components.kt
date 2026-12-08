package dev.androidcode.app.designsystem

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * Luminous status indicator dot with optional soft optical halo.
 */
@Composable
fun StatusDot(
    color: Color,
    modifier: Modifier = Modifier,
    size: Dp = 8.dp,
    glow: Boolean = true,
) {
    val animatedColor by animateColorAsState(
        targetValue = color,
        animationSpec = AdeMotion.effects(),
        label = "status_dot_color",
    )
    Box(
        modifier = modifier
            .size(size)
            .drawBehind {
                if (glow) {
                    drawCircle(
                        color = animatedColor.copy(alpha = 0.30f),
                        radius = this.size.minDimension * 0.92f,
                    )
                }
            }
            .clip(CircleShape)
            .background(animatedColor),
    )
}

/**
 * Linear-precision content card: clean opaque surface layer with top micro-specular edge
 * and ultra-fine hairline border (follows Apple's two-layer rule: glass on chrome, crisp
 * readable surfaces on content).
 */
@Composable
fun HairlineCard(
    modifier: Modifier = Modifier,
    containerColor: Color = AdeTheme.colors.surface,
    borderColor: Color = AdeTheme.colors.hairlineBorder,
    shape: Shape = AdeRadii.Card,
    elevation: Dp = 0.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = AdeTheme.colors
    val topHighlight = if (colors.isDark) {
        Color.White.copy(alpha = 0.14f)
    } else {
        Color.White.copy(alpha = 0.95f)
    }
    val borderBrush = remember(topHighlight, borderColor) {
        Brush.verticalGradient(
            0.0f to topHighlight,
            0.25f to borderColor,
            1.0f to borderColor,
        )
    }
    val shadowMod = if (elevation > 0.dp) {
        Modifier.shadow(
            elevation = elevation,
            shape = shape,
            ambientColor = colors.glassShadowSpot,
            spotColor = colors.glassShadowSpot,
        )
    } else if (!colors.isDark) {
        Modifier.shadow(
            elevation = 2.dp,
            shape = shape,
            ambientColor = colors.glassShadowSpot,
            spotColor = colors.glassShadowSpot,
        )
    } else {
        Modifier
    }

    Column(
        modifier = modifier
            .then(shadowMod)
            .clip(shape)
            .background(containerColor, shape)
            .border(width = 1.dp, brush = borderBrush, shape = shape),
        content = content,
    )
}

/**
 * Refined capsule metadata badge (context size, Vision/Tools capabilities, exit codes).
 */
@Composable
fun CapabilityBadge(
    label: String,
    containerColor: Color = AdeTheme.colors.elevated,
    contentColor: Color = AdeTheme.colors.textSecondary,
    borderColor: Color = AdeTheme.colors.hairlineBorder,
    style: TextStyle = MaterialTheme.typography.labelSmall,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
) {
    Row(
        modifier = modifier
            .clip(AdeRadii.Chip)
            .background(containerColor, AdeRadii.Chip)
            .border(0.75.dp, borderColor, AdeRadii.Chip)
            .padding(horizontal = 8.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
    ) {
        if (icon != null) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = contentColor,
                modifier = Modifier.size(12.dp),
            )
        }
        Text(
            text = label,
            style = style,
            color = contentColor,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * Tactile 48dp-hit-target icon control with optional frosted circular glass backing and
 * GPU-composited spring press scale.
 */
@Composable
fun TactileIconButton(
    icon: ImageVector,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color = AdeTheme.colors.textPrimary,
    enabled: Boolean = true,
    glassCircle: Boolean = false,
    iconSize: Dp = 20.dp,
) {
    val colors = AdeTheme.colors
    val interactionSource = remember { MutableInteractionSource() }
    Box(
        modifier = modifier
            .defaultMinSize(minWidth = 44.dp, minHeight = 44.dp)
            .tactilePressScale(interactionSource, pressedScale = 0.92f)
            .semantics { this.contentDescription = contentDescription }
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = if (glassCircle) {
                Modifier
                    .size(36.dp)
                    .clip(CircleShape)
                    .background(colors.glassThin, CircleShape)
                    .border(
                        width = 0.75.dp,
                        brush = Brush.verticalGradient(
                            0.0f to colors.glassSpecularTop,
                            1.0f to colors.glassSideEdge,
                        ),
                        shape = CircleShape,
                    )
            } else {
                Modifier.size(36.dp)
            },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = if (enabled) tint else tint.copy(alpha = 0.36f),
                modifier = Modifier.size(iconSize),
            )
        }
    }
}

/**
 * Clean title-case section header (Apple iOS 26 / Linear style — never shouty ALL-CAPS).
 */
@Composable
fun SectionHeader(
    title: String,
    trailing: (@Composable () -> Unit)? = null,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = AdeTheme.colors.accent,
                modifier = Modifier.size(16.dp),
            )
        }
        Text(
            text = title,
            style = MaterialTheme.typography.titleSmall,
            color = AdeTheme.colors.textSecondary,
            maxLines = 1,
            softWrap = false,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        trailing?.invoke()
    }
}
