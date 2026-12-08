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
 * Semantic developer tokens extending Material 3 without purple/neon AI tropes.
 */
@Immutable
data class AdeSemanticColors(
    val isDark: Boolean,
    val canvas: Color,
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
    val textMuted: Color,
    val diffAddedBg: Color,
    val diffRemovedBg: Color,
    val codeBackground: Color,
)

private val DarkSemanticColors = AdeSemanticColors(
    isDark = true,
    canvas = Color(0xFF0E1116),
    surface = Color(0xFF161B22),
    elevated = Color(0xFF1E2530),
    hairlineBorder = Color(0xFF2B3442),
    subtleBorder = Color(0xFF212833),
    emerald = Color(0xFF3FB950),
    emeraldContainer = Color(0xFF132E1C),
    amber = Color(0xFFE3B341),
    amberContainer = Color(0xFF33260F),
    coral = Color(0xFFF85149),
    coralContainer = Color(0xFF3A1617),
    accentBlue = Color(0xFF58A6FF),
    accentBlueContainer = Color(0xFF162B45),
    textMuted = Color(0xFF8B949E),
    diffAddedBg = Color(0x262EA043),
    diffRemovedBg = Color(0x26F85149),
    codeBackground = Color(0xFF0B0E13),
)

private val LightSemanticColors = AdeSemanticColors(
    isDark = false,
    canvas = Color(0xFFF6F8FA),
    surface = Color(0xFFFFFFFF),
    elevated = Color(0xFFEEF2F6),
    hairlineBorder = Color(0xFFD0D7DE),
    subtleBorder = Color(0xFFE1E6EC),
    emerald = Color(0xFF1A7F37),
    emeraldContainer = Color(0xFFDAFBE1),
    amber = Color(0xFF9A6700),
    amberContainer = Color(0xFFFFF8C5),
    coral = Color(0xFFCF222E),
    coralContainer = Color(0xFFFFEBE9),
    accentBlue = Color(0xFF0969DA),
    accentBlueContainer = Color(0xFFDDF4FF),
    textMuted = Color(0xFF57606A),
    diffAddedBg = Color(0x261A7F37),
    diffRemovedBg = Color(0x26CF222E),
    codeBackground = Color(0xFFF0F3F6),
)

private val DarkColorScheme = darkColorScheme(
    primary = Color(0xFF58A6FF),
    onPrimary = Color(0xFF081B33),
    primaryContainer = Color(0xFF162B45),
    onPrimaryContainer = Color(0xFFD2E6FF),
    secondary = Color(0xFF39C5CF),
    onSecondary = Color(0xFF062528),
    secondaryContainer = Color(0xFF123236),
    onSecondaryContainer = Color(0xFFC4F2F5),
    tertiary = Color(0xFFE3B341),
    onTertiary = Color(0xFF2B1E04),
    tertiaryContainer = Color(0xFF3B2B0E),
    onTertiaryContainer = Color(0xFFFCE4A6),
    background = Color(0xFF0E1116),
    onBackground = Color(0xFFE6EDF3),
    surface = Color(0xFF161B22),
    onSurface = Color(0xFFE6EDF3),
    surfaceVariant = Color(0xFF1E2530),
    onSurfaceVariant = Color(0xFF9BA4B0),
    surfaceContainerLowest = Color(0xFF0B0E13),
    surfaceContainerLow = Color(0xFF12161D),
    surfaceContainer = Color(0xFF161B22),
    surfaceContainerHigh = Color(0xFF1E2530),
    surfaceContainerHighest = Color(0xFF262F3D),
    outline = Color(0xFF303947),
    outlineVariant = Color(0xFF242C37),
    error = Color(0xFFF85149),
    onError = Color(0xFF2D0706),
    errorContainer = Color(0xFF3A1617),
    onErrorContainer = Color(0xFFFFD8D6),
)

private val LightColorScheme = lightColorScheme(
    primary = Color(0xFF0969DA),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFFDDF4FF),
    onPrimaryContainer = Color(0xFF053875),
    secondary = Color(0xFF0E7C86),
    onSecondary = Color(0xFFFFFFFF),
    secondaryContainer = Color(0xFFD6F4F7),
    onSecondaryContainer = Color(0xFF063A40),
    tertiary = Color(0xFF9A6700),
    onTertiary = Color(0xFFFFFFFF),
    tertiaryContainer = Color(0xFFFFF8C5),
    onTertiaryContainer = Color(0xFF4A3000),
    background = Color(0xFFF6F8FA),
    onBackground = Color(0xFF1F2328),
    surface = Color(0xFFFFFFFF),
    onSurface = Color(0xFF1F2328),
    surfaceVariant = Color(0xFFEEF2F6),
    onSurfaceVariant = Color(0xFF57606A),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFF6F8FA),
    surfaceContainer = Color(0xFFEEF2F6),
    surfaceContainerHigh = Color(0xFFE6ECF2),
    surfaceContainerHighest = Color(0xFFDCE3EB),
    outline = Color(0xFFD0D7DE),
    outlineVariant = Color(0xFFE1E6EC),
    error = Color(0xFFCF222E),
    onError = Color(0xFFFFFFFF),
    errorContainer = Color(0xFFFFEBE9),
    onErrorContainer = Color(0xFF6E0D14),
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
