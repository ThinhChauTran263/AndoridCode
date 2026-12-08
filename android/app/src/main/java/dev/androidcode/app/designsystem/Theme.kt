package dev.androidcode.app.designsystem

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import dev.androidcode.app.data.preferences.AppThemeMode

/**
 * Semantic design tokens fusing Apple Liquid Glass 2.0 optics with Linear-style
 * high-tech minimalism in first-class Dark (Obsidian) and Light (Porcelain) modes.
 *
 * All foreground/surface pairings maintain WCAG 4.5:1+ contrast for body text and
 * 3:1+ for icons/controls in both theme polarities.
 */
@Immutable
data class AdeSemanticColors(
    val isDark: Boolean,
    val canvas: Color,
    val canvasElevated: Color,
    val surface: Color,
    val elevated: Color,
    val hairlineBorder: Color,
    val subtleBorder: Color,
    val emerald: Color,
    val emeraldContainer: Color,
    val amber: Color,
    val amberContainer: Color,
    val coral: Color,
    val coralContainer: Color,
    val accentBlue: Color,
    val accentBlueContainer: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textMuted: Color,
    val accent: Color,
    val accentOn: Color,
    val accentSubtle: Color,
    val accentGlow: Color,
    val okText: Color,
    val warnText: Color,
    val dangerText: Color,
    val diffAddedBg: Color,
    val diffRemovedBg: Color,
    val codeBackground: Color,
    // 5-step Apple / Liquid Glass thickness ladder
    val glassUltraThin: Color,
    val glassThin: Color,
    val glassRegular: Color,
    val glassThick: Color,
    val glassUltraThick: Color,
    // Liquid Glass specular light bands & refraction edges
    val glassSpecularTop: Color,
    val glassSpecularBottom: Color,
    val glassSpecularSheen: Color,
    val glassSideEdge: Color,
    val glassOuterHairline: Color,
    val glassShadowSpot: Color,
    // Atmospheric radial backdrop washes
    val ambientPrimary: Color,
    val ambientSecondary: Color,
    val ambientTertiary: Color,
    // Apple Settings-style identity icon tiles
    val tileBlue: Color,
    val tileEmerald: Color,
    val tileIndigo: Color,
    val tileAmber: Color,
    val tileTeal: Color,
    val tileCoral: Color,
    val tileSlate: Color,
)

private val DarkSemanticColors = AdeSemanticColors(
    isDark = true,
    canvas = Color(0xFF0A0C11),
    canvasElevated = Color(0xFF0F1219),
    surface = Color(0xFF131720),
    elevated = Color(0xFF1A1F2B),
    hairlineBorder = Color(0x1FFFFFFF),
    subtleBorder = Color(0x12FFFFFF),
    emerald = Color(0xFF00D492),
    emeraldContainer = Color(0xFF0B2B22),
    amber = Color(0xFFF5B73B),
    amberContainer = Color(0xFF2F230C),
    coral = Color(0xFFF85149),
    coralContainer = Color(0xFF341417),
    accentBlue = Color(0xFF38BDF8),
    accentBlueContainer = Color(0xFF0F2638),
    textPrimary = Color(0xFFF4F6FA),
    textSecondary = Color(0xFFACB6C6),
    textMuted = Color(0xFF8E9AAF),
    accent = Color(0xFF00D492),
    accentOn = Color(0xFF031A12),
    accentSubtle = Color(0x2600D492),
    accentGlow = Color(0x4200D492),
    okText = Color(0xFF34D399),
    warnText = Color(0xFFF6C244),
    dangerText = Color(0xFFFF7B72),
    diffAddedBg = Color(0x262EA043),
    diffRemovedBg = Color(0x26F85149),
    codeBackground = Color(0xFF080A0F),
    glassUltraThin = Color(0x52191E2A),
    glassThin = Color(0x70181D28),
    glassRegular = Color(0x8F161B26),
    glassThick = Color(0xBA141923),
    glassUltraThick = Color(0xE011151E),
    glassSpecularTop = Color(0x47FFFFFF),
    glassSpecularBottom = Color(0x1FFFFFFF),
    glassSpecularSheen = Color(0x16FFFFFF),
    glassSideEdge = Color(0x24FFFFFF),
    glassOuterHairline = Color(0x88000000),
    glassShadowSpot = Color(0xA6000000),
    ambientPrimary = Color(0x1A00D492),
    ambientSecondary = Color(0x1438BDF8),
    ambientTertiary = Color(0x0EE2E8F0),
    tileBlue = Color(0xFF0A84FF),
    tileEmerald = Color(0xFF10B981),
    tileIndigo = Color(0xFF5E5CE6),
    tileAmber = Color(0xFFFF9F0A),
    tileTeal = Color(0xFF38BDF8),
    tileCoral = Color(0xFFFF453A),
    tileSlate = Color(0xFF64748B),
)

private val LightSemanticColors = AdeSemanticColors(
    isDark = false,
    canvas = Color(0xFFF2F4F8),
    canvasElevated = Color(0xFFEBEEF5),
    surface = Color(0xFFFFFFFF),
    elevated = Color(0xFFF7F8FC),
    hairlineBorder = Color(0x1F0F172A),
    subtleBorder = Color(0x120F172A),
    emerald = Color(0xFF047857),
    emeraldContainer = Color(0xFFD9F7EC),
    amber = Color(0xFFB45309),
    amberContainer = Color(0xFFFEF3C7),
    coral = Color(0xFFDC2626),
    coralContainer = Color(0xFFFEE2E2),
    accentBlue = Color(0xFF0284C7),
    accentBlueContainer = Color(0xFFE0F2FE),
    textPrimary = Color(0xFF111827),
    textSecondary = Color(0xFF475569),
    textMuted = Color(0xFF5B6779),
    accent = Color(0xFF047857),
    accentOn = Color(0xFFFFFFFF),
    accentSubtle = Color(0x1C047857),
    accentGlow = Color(0x2B047857),
    okText = Color(0xFF065F46),
    warnText = Color(0xFF92400E),
    dangerText = Color(0xFFB91C1C),
    diffAddedBg = Color(0x2216A34A),
    diffRemovedBg = Color(0x22DC2626),
    codeBackground = Color(0xFFEFF2F7),
    // Cool frosted porcelain-silver tints so pure white top specular bands gleam like crystal
    glassUltraThin = Color(0x7AF8FAFC),
    glassThin = Color(0x99F5F7FB),
    glassRegular = Color(0xBDF4F6FA),
    glassThick = Color(0xDCF6F8FC),
    glassUltraThick = Color(0xF0FFFFFF),
    glassSpecularTop = Color(0xF5FFFFFF),
    glassSpecularBottom = Color(0xA6FFFFFF),
    glassSpecularSheen = Color(0x8AFFFFFF),
    glassSideEdge = Color(0x2B0F172A),
    glassOuterHairline = Color(0x260F172A),
    glassShadowSpot = Color(0x240F172A),
    ambientPrimary = Color(0x14047857),
    ambientSecondary = Color(0x140284C7),
    ambientTertiary = Color(0x26FFFFFF),
    tileBlue = Color(0xFF007AFF),
    tileEmerald = Color(0xFF059669),
    tileIndigo = Color(0xFF5856D6),
    tileAmber = Color(0xFFD97706),
    tileTeal = Color(0xFF0284C7),
    tileCoral = Color(0xFFDC2626),
    tileSlate = Color(0xFF64748B),
)

private val DarkColorScheme = darkColorScheme(
    primary = Color(0xFF00D492),
    onPrimary = Color(0xFF031A12),
    primaryContainer = Color(0xFF0B2B22),
    onPrimaryContainer = Color(0xFFB4F9E0),
    secondary = Color(0xFF38BDF8),
    onSecondary = Color(0xFF06202E),
    secondaryContainer = Color(0xFF0F2638),
    onSecondaryContainer = Color(0xFFC9ECFF),
    tertiary = Color(0xFFF5B73B),
    onTertiary = Color(0xFF281B03),
    tertiaryContainer = Color(0xFF2F230C),
    onTertiaryContainer = Color(0xFFFDE6A8),
    background = Color(0xFF0A0C11),
    onBackground = Color(0xFFF4F6FA),
    surface = Color(0xFF131720),
    onSurface = Color(0xFFF4F6FA),
    surfaceVariant = Color(0xFF1A1F2B),
    onSurfaceVariant = Color(0xFFA6B0C0),
    surfaceContainerLowest = Color(0xFF080A0F),
    surfaceContainerLow = Color(0xFF0F1219),
    surfaceContainer = Color(0xFF131720),
    surfaceContainerHigh = Color(0xFF1A1F2B),
    surfaceContainerHighest = Color(0xFF232938),
    outline = Color(0xFF30384A),
    outlineVariant = Color(0xFF1E2432),
    error = Color(0xFFF85149),
    onError = Color(0xFF2D0706),
    errorContainer = Color(0xFF341417),
    onErrorContainer = Color(0xFFFFD8D6),
)

private val LightColorScheme = lightColorScheme(
    primary = Color(0xFF047857),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFD9F7EC),
    onPrimaryContainer = Color(0xFF023E2D),
    secondary = Color(0xFF0284C7),
    onSecondary = Color(0xFFFFFFFF),
    secondaryContainer = Color(0xFFE0F2FE),
    onSecondaryContainer = Color(0xFF073A57),
    tertiary = Color(0xFFB45309),
    onTertiary = Color(0xFFFFFFFF),
    tertiaryContainer = Color(0xFFFEF3C7),
    onTertiaryContainer = Color(0xFF451A03),
    background = Color(0xFFF2F4F8),
    onBackground = Color(0xFF111827),
    surface = Color(0xFFFFFFFF),
    onSurface = Color(0xFF111827),
    surfaceVariant = Color(0xFFEBEEF5),
    onSurfaceVariant = Color(0xFF475569),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFF7F8FC),
    surfaceContainer = Color(0xFFF2F4F8),
    surfaceContainerHigh = Color(0xFFE8ECF4),
    surfaceContainerHighest = Color(0xFFDDE3EE),
    outline = Color(0xFFCBD5E1),
    outlineVariant = Color(0xFFE2E8F0),
    error = Color(0xFFDC2626),
    onError = Color(0xFFFFFFFF),
    errorContainer = Color(0xFFFEE2E2),
    onErrorContainer = Color(0xFF7F1D1D),
)

val LocalAdeColors = staticCompositionLocalOf { DarkSemanticColors }

object AdeTheme {
    val colors: AdeSemanticColors
        @Composable
        get() = LocalAdeColors.current
}

@Composable
fun AndroidCodeTheme(
    themeMode: AppThemeMode = AppThemeMode.DARK,
    content: @Composable () -> Unit,
) {
    val dark = when (themeMode) {
        AppThemeMode.DARK -> true
        AppThemeMode.LIGHT -> false
        AppThemeMode.SYSTEM -> isSystemInDarkTheme()
    }
    val scheme = if (dark) DarkColorScheme else LightColorScheme
    val semantic = if (dark) DarkSemanticColors else LightSemanticColors

    CompositionLocalProvider(LocalAdeColors provides semantic) {
        MaterialTheme(
            colorScheme = scheme,
            typography = AdeTypography,
            shapes = AdeShapes,
            content = content,
        )
    }
}
