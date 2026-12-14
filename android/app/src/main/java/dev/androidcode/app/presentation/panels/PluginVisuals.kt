package dev.androidcode.app.presentation.panels

import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.AutoFixHigh
import androidx.compose.material.icons.rounded.BarChart
import androidx.compose.material.icons.rounded.BuildCircle
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Extension
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.PictureAsPdf
import androidx.compose.material.icons.rounded.School
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Slideshow
import androidx.compose.material.icons.rounded.TableChart
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import dev.androidcode.app.designsystem.AdeSemanticColors

/**
 * Distinct Apple Settings-style icon and saturated tile color mapping for all
 * 12 built-in AndroidCode official plugins (11 official + Safety Core).
 */
fun builtinPluginVisual(
    iconKey: String,
    colors: AdeSemanticColors,
): Pair<ImageVector, Color> = when (iconKey.lowercase()) {
    "guide", "androidcode-guide" -> Icons.Rounded.School to colors.tileSlate
    "pdf" -> Icons.Rounded.PictureAsPdf to colors.tileCoral
    "presentations", "pptx" -> Icons.Rounded.Slideshow to colors.tileAmber
    "spreadsheets", "xlsx", "csv" -> Icons.Rounded.TableChart to colors.tileEmerald
    "documents", "docx", "md" -> Icons.Rounded.Description to colors.tileBlue
    "browser", "browser-use" -> Icons.Rounded.Language to colors.tileTeal
    "design" -> Icons.Rounded.Palette to Color(0xFFEC4899)
    "visualize" -> Icons.Rounded.BarChart to colors.tileIndigo
    "superpowers" -> Icons.Rounded.AutoAwesome to Color(0xFF8B5CF6)
    "skill-creator" -> Icons.Rounded.AutoFixHigh to colors.tileTeal
    "plugin-creator" -> Icons.Rounded.BuildCircle to colors.tileAmber
    "safety", "safety-core" -> Icons.Rounded.Shield to colors.tileEmerald
    else -> Icons.Rounded.Extension to colors.tileIndigo
}

fun documentExtensionVisual(
    ext: String,
    colors: AdeSemanticColors,
): Pair<ImageVector, Color> = when (ext.lowercase()) {
    "pdf" -> Icons.Rounded.PictureAsPdf to colors.tileCoral
    "pptx" -> Icons.Rounded.Slideshow to colors.tileAmber
    "xlsx", "csv", "tsv" -> Icons.Rounded.TableChart to colors.tileEmerald
    "docx", "md", "markdown", "txt" -> Icons.Rounded.Description to colors.tileBlue
    "html", "htm", "svg" -> Icons.Rounded.BarChart to colors.tileIndigo
    else -> Icons.Rounded.Description to colors.tileSlate
}
