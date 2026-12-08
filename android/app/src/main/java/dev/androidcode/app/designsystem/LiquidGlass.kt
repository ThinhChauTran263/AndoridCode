package dev.androidcode.app.designsystem

import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * 5-step Liquid Glass material thickness ladder (matching Apple's ultraThin..ultraThick model).
 * Call sites pick a semantic step rather than ad-hoc alpha values.
 */
enum class GlassThickness {
    UltraThin,
    Thin,
    Regular,
    Thick,
    UltraThick,
}

/**
 * Semantic optical tint mixed into both the glass body AND its specular light bands,
 * so tinted glass refracts colored light rather than wearing a stark white border.
 */
enum class GlassTone {
    Neutral,
    Accent,
    Warn,
    Danger,
    Info,
}

/**
 * Static, single-pass atmospheric ambient canvas behind all floating Liquid Glass chrome.
 * Draws three subtle off-center radial washes (emerald, arctic-sky, soft highlight) so
 * translucent glass panes catch gentle spatial light in both Dark Obsidian and Light Porcelain modes.
 */
@Composable
fun LiquidGlassBackdrop(
    modifier: Modifier = Modifier,
    content: @Composable BoxScope.() -> Unit,
) {
    val colors = AdeTheme.colors
    Box(
        modifier = modifier
            .fillMaxSize()
            .background(colors.canvas)
            .drawBehind {
                val w = size.width
                val h = size.height
                val maxDim = maxOf(w, h).coerceAtLeast(1f)
                // Primary emerald atmospheric wash (upper-left)
                drawCircle(
                    brush = Brush.radialGradient(
                        colors = listOf(colors.ambientPrimary, Color.Transparent),
                        center = Offset(w * 0.16f, h * 0.10f),
                        radius = maxDim * 0.62f,
                    ),
                    radius = maxDim * 0.62f,
                    center = Offset(w * 0.16f, h * 0.10f),
                )
                // Secondary arctic-sky atmospheric wash (upper-right)
                drawCircle(
                    brush = Brush.radialGradient(
                        colors = listOf(colors.ambientSecondary, Color.Transparent),
                        center = Offset(w * 0.88f, h * 0.22f),
                        radius = maxDim * 0.56f,
                    ),
                    radius = maxDim * 0.56f,
                    center = Offset(w * 0.88f, h * 0.22f),
                )
                // Subtle lower depth wash (bottom-center behind floating dock/composer)
                drawCircle(
                    brush = Brush.radialGradient(
                        colors = listOf(colors.ambientTertiary, Color.Transparent),
                        center = Offset(w * 0.50f, h * 0.92f),
                        radius = maxDim * 0.50f,
                    ),
                    radius = maxDim * 0.50f,
                    center = Offset(w * 0.50f, h * 0.92f),
                )
            },
        content = content,
    )
}

/**
 * Core Apple Liquid Glass 2.0 surface primitive:
 * - 5-step thickness fill + optional semantic hue mix
 * - Top-to-mid vertical refraction sheen
 * - Optical specular rim stroke (gleaming top light band -> crisp side edge -> subtle bottom reflection)
 * - Soft diffused shadow + tactile spring press feedback when interactive
 */
@Composable
fun LiquidGlassSurface(
    modifier: Modifier = Modifier,
    shape: Shape = AdeRadii.Card,
    thickness: GlassThickness = GlassThickness.Regular,
    tone: GlassTone = GlassTone.Neutral,
    shadowElevation: Dp = 0.dp,
    refractedSheen: Boolean = true,
    onClick: (() -> Unit)? = null,
    enabled: Boolean = true,
    contentAlignment: Alignment = Alignment.TopStart,
    content: @Composable BoxScope.() -> Unit,
) {
    val colors = AdeTheme.colors
    val baseFill = when (thickness) {
        GlassThickness.UltraThin -> colors.glassUltraThin
        GlassThickness.Thin -> colors.glassThin
        GlassThickness.Regular -> colors.glassRegular
        GlassThickness.Thick -> colors.glassThick
        GlassThickness.UltraThick -> colors.glassUltraThick
    }
    val tintHue = when (tone) {
        GlassTone.Neutral -> null
        GlassTone.Accent -> colors.accent
        GlassTone.Warn -> colors.amber
        GlassTone.Danger -> colors.coral
        GlassTone.Info -> colors.accentBlue
    }
    val mixFraction = if (colors.isDark) 0.16f else 0.12f
    val targetFill = if (tintHue != null) {
        lerp(baseFill, tintHue.copy(alpha = baseFill.alpha.coerceAtLeast(0.82f)), mixFraction)
    } else {
        baseFill
    }
    val animatedFill by animateColorAsState(
        targetValue = targetFill,
        animationSpec = AdeMotion.effects(),
        label = "glass_fill",
    )

    val topRim = if (tintHue != null) {
        lerp(colors.glassSpecularTop, tintHue.copy(alpha = 0.72f), if (colors.isDark) 0.42f else 0.25f)
    } else {
        colors.glassSpecularTop
    }
    val midEdge = if (tintHue != null) {
        lerp(colors.glassSideEdge, tintHue.copy(alpha = 0.40f), 0.35f)
    } else {
        colors.glassSideEdge
    }
    val bottomRim = if (tintHue != null) {
        lerp(colors.glassSpecularBottom, tintHue.copy(alpha = 0.35f), 0.28f)
    } else {
        colors.glassSpecularBottom
    }

    val rimBrush = Brush.verticalGradient(
        0.0f to topRim,
        0.22f to midEdge,
        0.82f to midEdge,
        1.0f to bottomRim,
    )

    val sheenBrush = if (refractedSheen) {
        Brush.verticalGradient(
            0.0f to colors.glassSpecularSheen,
            0.46f to Color.Transparent,
        )
    } else {
        null
    }

    val interactionSource = remember { MutableInteractionSource() }
    val interactiveModifier = if (onClick != null) {
        Modifier
            .tactilePressScale(interactionSource, pressedScale = 0.975f)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            )
    } else {
        Modifier
    }

    val shadowModifier = if (shadowElevation > 0.dp) {
        Modifier.shadow(
            elevation = shadowElevation,
            shape = shape,
            ambientColor = colors.glassShadowSpot,
            spotColor = colors.glassShadowSpot,
        )
    } else {
        Modifier
    }

    Box(
        modifier = modifier
            .then(shadowModifier)
            .clip(shape)
            .background(animatedFill, shape)
            .drawWithContent {
                drawContent()
                if (sheenBrush != null) {
                    drawRect(brush = sheenBrush)
                }
            }
            .border(width = 1.dp, brush = rimBrush, shape = shape)
            .then(interactiveModifier),
        contentAlignment = contentAlignment,
        content = content,
    )
}

/**
 * Machined "Double-Bezel" nested architecture:
 * Outer translucent glass tray with 1dp specular rim + concentric inner core panel.
 * Ideal for code blocks, framed terminal viewports, hero cards, and grouped settings modules.
 */
@Composable
fun DoubleBezelCard(
    modifier: Modifier = Modifier,
    outerShape: Shape = AdeRadii.OuterBezel,
    innerShape: Shape = AdeRadii.InnerCore,
    bezelPadding: Dp = 4.dp,
    innerColor: Color = AdeTheme.colors.surface,
    tone: GlassTone = GlassTone.Neutral,
    shadowElevation: Dp = 6.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = AdeTheme.colors
    LiquidGlassSurface(
        modifier = modifier,
        shape = outerShape,
        thickness = GlassThickness.Thin,
        tone = tone,
        shadowElevation = shadowElevation,
        refractedSheen = false,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(bezelPadding)
                .clip(innerShape)
                .background(innerColor, innerShape)
                .border(
                    width = 0.75.dp,
                    brush = Brush.verticalGradient(
                        0.0f to colors.glassSpecularTop.copy(alpha = if (colors.isDark) 0.18f else 0.75f),
                        0.5f to colors.subtleBorder,
                        1.0f to colors.subtleBorder,
                    ),
                    shape = innerShape,
                ),
            content = content,
        )
    }
}

/**
 * Linear / Apple hairline translucent text field replacing stock Material 3 OutlinedTextField boxes.
 * Renders placeholder text directly inside BasicTextField's decorationBox so accessibility &
 * Compose UI test queries (`onNodeWithText(placeholder).performTextInput(...)`) match naturally.
 */
@Composable
fun LiquidGlassTextField(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    label: String? = null,
    placeholder: String = "",
    leadingIcon: (@Composable () -> Unit)? = null,
    trailingIcon: (@Composable () -> Unit)? = null,
    singleLine: Boolean = true,
    minLines: Int = 1,
    maxLines: Int = if (singleLine) 1 else 6,
    textStyle: TextStyle = MaterialTheme.typography.bodyMedium,
    visualTransformation: VisualTransformation = VisualTransformation.None,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    readOnly: Boolean = false,
    enabled: Boolean = true,
    shape: Shape = AdeRadii.InnerControl,
    contentPadding: PaddingValues = PaddingValues(horizontal = 13.dp, vertical = 11.dp),
) {
    val colors = AdeTheme.colors
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        if (!label.isNullOrBlank()) {
            Text(
                text = label,
                style = MaterialTheme.typography.labelMedium,
                color = colors.textSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        LiquidGlassSurface(
            modifier = Modifier.fillMaxWidth(),
            shape = shape,
            thickness = GlassThickness.Thin,
            refractedSheen = false,
        ) {
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                enabled = enabled,
                readOnly = readOnly,
                singleLine = singleLine,
                minLines = minLines,
                maxLines = maxLines,
                textStyle = textStyle.copy(color = colors.textPrimary),
                cursorBrush = SolidColor(colors.accent),
                visualTransformation = visualTransformation,
                keyboardOptions = keyboardOptions,
                keyboardActions = keyboardActions,
                modifier = Modifier
                    .fillMaxWidth()
                    .defaultMinSize(minHeight = 44.dp),
                decorationBox = { innerTextField ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(contentPadding),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        if (leadingIcon != null) {
                            CompositionLocalProvider(LocalContentColor provides colors.textMuted) {
                                leadingIcon()
                            }
                        }
                        Box(
                            modifier = Modifier.weight(1f),
                            contentAlignment = Alignment.CenterStart,
                        ) {
                            if (value.isEmpty() && placeholder.isNotEmpty()) {
                                Text(
                                    text = placeholder,
                                    style = textStyle,
                                    color = colors.textMuted,
                                    maxLines = if (singleLine) 1 else 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            innerTextField()
                        }
                        if (trailingIcon != null) {
                            CompositionLocalProvider(LocalContentColor provides colors.textSecondary) {
                                trailingIcon()
                            }
                        }
                    }
                },
            )
        }
    }
}

enum class GlassButtonStyle {
    Primary,
    Glass,
    Tinted,
    Danger,
}

/**
 * Tactile pill/rounded action button with specular top rim and spring press response.
 */
@Composable
fun LiquidGlassButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    style: GlassButtonStyle = GlassButtonStyle.Primary,
    shape: Shape = AdeRadii.Chip,
    enabled: Boolean = true,
    minHeight: Dp = 44.dp,
    contentPadding: PaddingValues = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
    content: @Composable RowScope.() -> Unit,
) {
    val colors = AdeTheme.colors
    val interactionSource = remember { MutableInteractionSource() }

    val (container, contentColor, borderBrush) = when (style) {
        GlassButtonStyle.Primary -> Triple(
            if (enabled) colors.accent else colors.accent.copy(alpha = 0.35f),
            if (enabled) colors.accentOn else colors.accentOn.copy(alpha = 0.6f),
            Brush.verticalGradient(
                0.0f to Color.White.copy(alpha = if (colors.isDark) 0.42f else 0.35f),
                1.0f to Color.Black.copy(alpha = 0.14f),
            ),
        )
        GlassButtonStyle.Glass -> Triple(
            colors.glassRegular,
            if (enabled) colors.textPrimary else colors.textMuted,
            Brush.verticalGradient(
                0.0f to colors.glassSpecularTop,
                0.5f to colors.glassSideEdge,
                1.0f to colors.glassSpecularBottom,
            ),
        )
        GlassButtonStyle.Tinted -> Triple(
            colors.accentSubtle,
            if (enabled) colors.accent else colors.textMuted,
            Brush.verticalGradient(
                0.0f to colors.accent.copy(alpha = 0.45f),
                1.0f to colors.accent.copy(alpha = 0.18f),
            ),
        )
        GlassButtonStyle.Danger -> Triple(
            colors.coralContainer,
            colors.dangerText,
            Brush.verticalGradient(
                0.0f to colors.coral.copy(alpha = 0.48f),
                1.0f to colors.coral.copy(alpha = 0.22f),
            ),
        )
    }

    Box(
        modifier = modifier
            .defaultMinSize(minHeight = minHeight)
            .tactilePressScale(interactionSource, pressedScale = 0.965f)
            .clip(shape)
            .background(container, shape)
            .border(1.dp, borderBrush, shape)
            .clickable(
                interactionSource = interactionSource,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            )
            .padding(contentPadding),
        contentAlignment = Alignment.Center,
    ) {
        CompositionLocalProvider(LocalContentColor provides contentColor) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.Center,
                content = content,
            )
        }
    }
}

/**
 * Compact interactive Liquid Glass pill chip (mode selectors, port chips, filters, theme switches).
 */
@Composable
fun LiquidGlassChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = null,
    leadingDotColor: Color? = null,
    tone: GlassTone = if (selected) GlassTone.Accent else GlassTone.Neutral,
    compact: Boolean = false,
) {
    val colors = AdeTheme.colors
    val contentColor by animateColorAsState(
        targetValue = when {
            selected && tone == GlassTone.Accent -> colors.accent
            selected && tone == GlassTone.Warn -> colors.warnText
            selected && tone == GlassTone.Danger -> colors.dangerText
            selected -> colors.textPrimary
            else -> colors.textSecondary
        },
        animationSpec = AdeMotion.effects(),
        label = "glass_chip_fg",
    )

    LiquidGlassSurface(
        modifier = modifier.defaultMinSize(minHeight = if (compact) 32.dp else 38.dp),
        shape = AdeRadii.Chip,
        thickness = if (selected) GlassThickness.Regular else GlassThickness.UltraThin,
        tone = tone,
        refractedSheen = selected,
        onClick = onClick,
        contentAlignment = Alignment.Center,
    ) {
        Row(
            modifier = Modifier.padding(
                horizontal = if (compact) 11.dp else 13.dp,
                vertical = if (compact) 5.dp else 7.dp,
            ),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (leadingDotColor != null) {
                StatusDot(color = leadingDotColor, size = 6.5.dp)
            }
            if (leadingIcon != null) {
                Icon(
                    imageVector = leadingIcon,
                    contentDescription = null,
                    tint = contentColor,
                    modifier = Modifier.size(if (compact) 14.dp else 15.dp),
                )
            }
            Text(
                text = label,
                style = if (compact) MaterialTheme.typography.labelMedium else MaterialTheme.typography.labelLarge,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                color = contentColor,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/**
 * Apple / iOS Settings-style colored rounded-square icon tile with subtle top glass sheen.
 */
@Composable
fun AppleIconTile(
    icon: ImageVector,
    tileColor: Color,
    modifier: Modifier = Modifier,
    size: Dp = 28.dp,
    iconSize: Dp = 16.dp,
) {
    Box(
        modifier = modifier
            .size(size)
            .clip(AdeRadii.IconTile)
            .background(
                Brush.verticalGradient(
                    0.0f to lerp(tileColor, Color.White, 0.16f),
                    1.0f to tileColor,
                ),
            )
            .border(
                width = 0.75.dp,
                color = Color.White.copy(alpha = 0.28f),
                shape = AdeRadii.IconTile,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = Color.White,
            modifier = Modifier.size(iconSize),
        )
    }
}

/**
 * Crisp provider brand monogram tile for the 37-preset ZCode BYOK catalog & sidebar.
 */
@Composable
fun ProviderMonogramBadge(
    name: String,
    modifier: Modifier = Modifier,
    size: Dp = 32.dp,
) {
    val lower = name.lowercase()
    val (glyph, bgColor) = when {
        "anthropic" in lower || "claude" in lower -> "A\\" to Color(0xFFD97757)
        "openai" in lower || "gpt" in lower -> "OA" to Color(0xFF10A37F)
        "z.ai" in lower || "zhipu" in lower || "bigmodel" in lower -> "Z" to Color(0xFF2563EB)
        "deepseek" in lower -> "DS" to Color(0xFF4D6BFE)
        "kimi" in lower || "moonshot" in lower -> "K" to Color(0xFF18181B)
        "minimax" in lower -> "MM" to Color(0xFFE11D48)
        "alibaba" in lower || "qwen" in lower || "dashscope" in lower -> "Q" to Color(0xFFEA580C)
        "google" in lower || "gemini" in lower -> "G" to Color(0xFF0284C7)
        "openrouter" in lower -> "OR" to Color(0xFF6366F1)
        "xai" in lower || "grok" in lower -> "X" to Color(0xFF27272A)
        "opencode" in lower -> "OC" to Color(0xFF0D9488)
        "volcano" in lower || "doubao" in lower -> "VA" to Color(0xFF0EA5E9)
        "tencent" in lower || "hunyuan" in lower -> "TC" to Color(0xFF0284C7)
        "silicon" in lower -> "SF" to Color(0xFF7C3AED)
        "xiaomi" in lower || "mimo" in lower -> "MI" to Color(0xFFF97316)
        "stepfun" in lower -> "ST" to Color(0xFF334155)
        "groq" in lower -> "GQ" to Color(0xFFF55036)
        "mistral" in lower -> "MS" to Color(0xFFFA520F)
        else -> name.trim().take(2).uppercase().ifBlank { "AI" } to Color(0xFF475569)
    }

    Box(
        modifier = modifier
            .size(size)
            .clip(AdeRadii.IconTile)
            .background(
                Brush.verticalGradient(
                    0.0f to lerp(bgColor, Color.White, 0.14f),
                    1.0f to bgColor,
                ),
            )
            .border(
                width = 0.75.dp,
                color = Color.White.copy(alpha = 0.24f),
                shape = AdeRadii.IconTile,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = glyph,
            color = Color.White,
            fontWeight = FontWeight.Bold,
            fontSize = if (glyph.length > 1) 11.sp else 13.sp,
            maxLines = 1,
        )
    }
}

/**
 * Clean Linear-style divider fading subtly at edges inside glass sheets & drawers.
 */
@Composable
fun GlassHairlineDivider(
    modifier: Modifier = Modifier,
) {
    val edgeColor = AdeTheme.colors.hairlineBorder
    Spacer(
        modifier = modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 1.dp)
            .background(
                Brush.horizontalGradient(
                    0.0f to edgeColor.copy(alpha = 0.15f),
                    0.15f to edgeColor,
                    0.85f to edgeColor,
                    1.0f to edgeColor.copy(alpha = 0.15f),
                ),
            ),
    )
}
