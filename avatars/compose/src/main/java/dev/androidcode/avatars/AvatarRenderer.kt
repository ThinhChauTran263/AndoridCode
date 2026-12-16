package dev.androidcode.avatars

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin

/**
 * Pure-vector SVG path geometry shared between master SVG exports (`avatars/tools/doi_hinh_svg.py`)
 * and runtime Compose Canvas rendering (512 × 512 coordinate space, zero external fonts).
 */
internal object DoiHinhPaths {

    const val VIEWBOX = 512f

    private const val JERSEY_D =
        "M 218 194 L 184 210 Q 174 216 176 232 L 184 252 L 194 252 " +
            "L 196 318 Q 196 326 206 326 H 306 Q 316 326 316 318 " +
            "L 318 252 L 328 252 L 336 232 Q 338 216 328 210 L 294 194 Z"

    private const val COAT_D =
        "M 218 194 L 186 208 Q 178 214 178 228 L 176 370 Q 176 378 188 378 " +
            "H 324 Q 336 378 336 370 L 334 228 Q 334 214 326 208 L 294 194 Z"

    private const val SHORTS_D =
        "M 198 320 H 314 L 318 356 Q 318 364 308 364 H 264 L 256 346 L 248 364 " +
            "H 204 Q 194 364 194 356 Z"

    private const val BIB_D =
        "M 216 202 H 232 Q 256 226 280 202 H 296 L 306 236 V 322 H 206 V 236 Z"

    private const val EGG_HEAD_D =
        "M 0 -52 C 28 -52 43 -28 42 2 C 41 28 24 46 0 46 " +
            "C -24 46 -41 28 -42 2 C -43 -28 -28 -52 0 -52 Z"

    private const val GLYPH_SHIRT_D =
        "M 188 96 L 102 142 Q 82 154 90 184 L 114 242 L 156 222 " +
            "L 156 410 Q 156 424 174 424 H 338 Q 356 424 356 410 " +
            "L 356 222 L 398 242 L 422 184 Q 430 154 410 142 L 324 96 " +
            "Q 256 134 188 96 Z"

    private const val GLYPH_COAT_D =
        "M 190 92 L 106 136 Q 86 148 94 176 L 116 232 L 154 216 " +
            "L 150 412 Q 150 424 166 424 H 346 Q 362 424 362 412 " +
            "L 358 216 L 396 232 L 418 176 Q 426 148 406 136 L 322 92 " +
            "Q 256 126 190 92 Z"

    private val DIGIT_SVG: Map<Char, String> = mapOf(
        '0' to "M 20 0 H 80 L 100 20 V 120 L 80 140 H 20 L 0 120 V 20 Z M 32 28 V 112 H 68 V 28 Z",
        '1' to "M 36 0 H 72 V 112 H 94 V 140 H 12 V 112 H 38 V 34 L 14 48 V 18 Z",
        '2' to "M 8 22 L 24 0 H 78 L 96 20 V 56 L 78 78 L 40 112 H 96 V 140 H 6 V 110 L 64 56 V 28 H 36 V 44 H 8 Z",
        '3' to "M 8 0 H 80 L 98 18 V 54 L 82 68 L 98 84 V 122 L 80 140 H 8 V 112 H 66 V 82 H 34 V 56 H 66 V 28 H 8 Z",
        '4' to "M 56 0 H 86 V 82 H 100 V 108 H 86 V 140 H 56 V 108 H 2 V 82 L 48 0 Z M 56 34 L 30 82 H 56 Z",
        '5' to "M 8 0 H 94 V 28 H 36 V 54 H 78 L 96 72 V 122 L 78 140 H 8 V 112 H 66 V 82 H 8 Z",
        '6' to "M 22 0 H 92 V 28 H 34 V 56 H 78 L 96 74 V 122 L 78 140 H 22 L 4 122 V 18 Z M 34 82 V 112 H 66 V 82 Z",
        '7' to "M 6 0 H 96 V 28 L 54 140 H 20 L 62 28 H 6 Z",
        '8' to "M 20 0 H 80 L 96 16 V 54 L 82 68 L 96 84 V 124 L 80 140 H 20 L 4 124 V 84 L 18 68 L 4 54 V 16 Z M 34 26 V 54 H 66 V 26 Z M 34 82 V 114 H 66 V 82 Z",
        '9' to "M 22 0 H 78 L 96 18 V 122 L 78 140 H 8 V 112 H 66 V 84 H 22 L 4 66 V 18 Z M 34 28 V 58 H 66 V 28 Z",
    )

    val jerseyPath: Path by lazy { PathParser().parsePathString(JERSEY_D).toPath() }
    val coatPath: Path by lazy { PathParser().parsePathString(COAT_D).toPath() }
    val shortsPath: Path by lazy { PathParser().parsePathString(SHORTS_D).toPath() }
    val bibPath: Path by lazy { PathParser().parsePathString(BIB_D).toPath() }
    val eggHeadPath: Path by lazy { PathParser().parsePathString(EGG_HEAD_D).toPath() }
    val glyphShirtPath: Path by lazy { PathParser().parsePathString(GLYPH_SHIRT_D).toPath() }
    val glyphCoatPath: Path by lazy { PathParser().parsePathString(GLYPH_COAT_D).toPath() }

    val digitPaths: Map<Char, Path> by lazy {
        DIGIT_SVG.mapValues { (_, d) ->
            PathParser().parsePathString(d).toPath().apply {
                fillType = PathFillType.EvenOdd
            }
        }
    }
}

/**
 * Primary Jetpack Compose entry point for AndroidCode avatars (Bible Section 7).
 *
 * Automatically switches to the ultra-crisp simplified [DoiHinhGlyph] at `<= 24.dp`,
 * and renders the full animated tabletop figurine via [DoiHinhCanvas] above `24.dp`.
 */
@Composable
fun BotAvatar(
    params: AvatarParams,
    sizeDp: Dp,
    modifier: Modifier = Modifier,
    darkTheme: Boolean = isSystemInDarkTheme(),
    reduceMotionOverride: Boolean? = null,
    parallaxOffsetX: Float = 0f,
    parallaxOffsetY: Float = 0f,
    dustRecoveryTrigger: Int = 0,
) {
    val a11yModifier = modifier.semantics {
        contentDescription = params.contentDescription()
    }
    if (sizeDp <= 24.dp) {
        DoiHinhGlyph(
            params = params,
            sizeDp = sizeDp,
            darkTheme = darkTheme,
            modifier = a11yModifier,
        )
        return
    }

    val motion = rememberAvatarMotion(
        state = params.effectiveState,
        disabled = params.disabled,
        reduceMotionOverride = reduceMotionOverride,
        dustRecoveryTrigger = dustRecoveryTrigger,
    )

    // Parallax only enabled at >= 96dp and when motion is enabled (Bible Section 4.4)
    val enableParallax = sizeDp >= 96.dp && !params.disabled && (reduceMotionOverride != true)
    val pxX = if (enableParallax) parallaxOffsetX.coerceIn(-1f, 1f) else 0f
    val pxY = if (enableParallax) parallaxOffsetY.coerceIn(-1f, 1f) else 0f

    if (params.skinId == "doi-hinh" || SkinRegistry.findReleaseSkin(params.skinId) == null) {
        DoiHinhCanvas(
            params = params,
            sizeDp = sizeDp,
            darkTheme = darkTheme,
            motion = motion,
            parallaxX = pxX,
            parallaxY = pxY,
            modifier = a11yModifier,
        )
    } else {
        SkinAvatar(
            params = params,
            sizeDp = sizeDp,
            darkTheme = darkTheme,
            motion = motion,
            parallaxX = pxX,
            parallaxY = pxY,
            modifier = a11yModifier,
        )
    }
}

/**
 * Animated Jetpack Compose renderer for all 46 release skins (Free / Premium / Seasonal).
 *
 * Drives the exact same 60fps [AvatarMotionFrame] state timelines (`idle`, `thinking`, `working`,
 * `success`, `error`, `sleeping`, `disabled`, `reduceMotion`) + gyroscope parallax over the
 * skin's WebP artwork (falling back cleanly to [DoiHinhCanvas] if skin asset isn't bundled yet).
 */
@Composable
fun SkinAvatar(
    params: AvatarParams,
    sizeDp: Dp,
    darkTheme: Boolean = isSystemInDarkTheme(),
    motion: AvatarMotionFrame = AvatarMotionFrame(displayState = params.effectiveState),
    parallaxX: Float = 0f,
    parallaxY: Float = 0f,
    modifier: Modifier = Modifier,
) {
    val skin = SkinRegistry.findReleaseSkin(params.skinId)
    if (skin == null) {
        DoiHinhCanvas(params, sizeDp, darkTheme, motion, parallaxX, parallaxY, modifier)
        return
    }

    val context = LocalContext.current
    val assetSize = when {
        sizeDp <= 32.dp -> 48
        sizeDp <= 64.dp -> 96
        else -> 192
    }
    val assetPath = skin.webpAssetPath(params, assetSize)
    val bitmap: Bitmap? = remember(context, assetPath) {
        runCatching {
            context.assets.open(assetPath)
                .use { BitmapFactory.decodeStream(it) }
        }.getOrNull()
    }

    if (bitmap == null) {
        DoiHinhCanvas(params, sizeDp, darkTheme, motion, parallaxX, parallaxY, modifier)
        return
    }

    val state = motion.displayState
    val ringColor = AvatarTokens.stateColor(state, darkTheme)
    Box(modifier = modifier.size(sizeDp), contentAlignment = Alignment.Center) {
        Image(
            bitmap = bitmap.asImageBitmap(),
            contentDescription = null,
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    val scalePx = size.width / DoiHinhPaths.VIEWBOX
                    scaleY = motion.bodyScaleY
                    translationX = (motion.bodyOffsetX + parallaxX * 10f) * scalePx
                    translationY = (motion.bodyOffsetY + parallaxY * 10f) * scalePx
                    rotationZ = motion.headTiltDeg * 0.35f
                    alpha = motion.overallAlpha
                },
        )
        // Live animated Compose state ring overlay (spins in thinking/working, pulses in success/error)
        if (!params.disabled && state in setOf(BotState.THINKING, BotState.WORKING)) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                val s = min(size.width, size.height) / DoiHinhPaths.VIEWBOX
                scale(scaleX = s, scaleY = s, pivot = Offset.Zero) {
                    drawStateBackground(state, ringColor, motion, params.progress)
                }
            }
        }
    }
}

/**
 * Ultra-legible simplified jersey glyph for 16dp–24dp lists, chips, and notifications
 * (Bible Section 6.2, 6.3, and 7).
 */
@Composable
fun DoiHinhGlyph(
    params: AvatarParams,
    sizeDp: Dp,
    darkTheme: Boolean = isSystemInDarkTheme(),
    modifier: Modifier = Modifier,
) {
    val palette = AvatarTokens.PALETTES[params.paletteIndex.coerceIn(0, AvatarTokens.PALETTES.lastIndex)]
    val baseColor = AvatarTokens.BASES[params.baseIndex.coerceIn(0, AvatarTokens.BASES.lastIndex)].color
    val state = params.effectiveState
    val ringColor = AvatarTokens.stateColor(state, darkTheme)
    val overallAlpha = when {
        params.disabled -> 0.40f
        state == BotState.SLEEPING -> 0.70f
        else -> 1f
    }

    val (c1, c2) = remember(params.figure, palette, params.evolution.dustLevel, state) {
        val raw = when {
            params.figure.isRefereeKit -> Color(0xFF232832) to Color(0xFFF5F5F0)
            params.figure.isCoat -> Color(0xFF333D4E) to Color(0xFFD8C6A0)
            else -> palette.primary to palette.secondary
        }
        val desat = when {
            params.evolution.dustLevel >= 2 -> 0.45f
            params.evolution.dustLevel == 1 -> 0.15f
            state == BotState.SLEEPING -> 0.35f
            else -> 0f
        }
        raw.first.desaturate(desat) to raw.second.desaturate(desat)
    }

    Canvas(modifier = modifier.size(sizeDp)) {
        val s = min(size.width, size.height) / DoiHinhPaths.VIEWBOX
        scale(scaleX = s, scaleY = s, pivot = Offset.Zero) {
            val shirtPath = if (params.figure.isCoat) DoiHinhPaths.glyphCoatPath else DoiHinhPaths.glyphShirtPath

            // Compact state ring for <= 24dp (Bible Section 5)
            if (!params.disabled && state != BotState.SLEEPING) {
                val ringAlpha = if (state == BotState.IDLE) 0.35f else 0.92f
                drawCircle(
                    color = ringColor.copy(alpha = ringAlpha),
                    radius = 236f,
                    center = Offset(256f, 256f),
                    style = Stroke(width = 24f),
                )
            }

            // Base pill
            drawOval(
                color = baseColor.copy(alpha = 0.90f * overallAlpha),
                topLeft = Offset(160f, 422f),
                size = Size(192f, 28f),
            )

            // Dark-mode separation rim on very dark shirts
            if (c1.luminance() < 0.12f) {
                drawPath(
                    path = shirtPath,
                    color = Color(0xFFE2E8F0).copy(alpha = overallAlpha),
                    style = Stroke(width = 26f, join = StrokeJoin.Round),
                )
            }

            // Jersey fill
            drawPath(path = shirtPath, color = c1.copy(alpha = overallAlpha))

            // Clipped high-contrast pattern
            if (!params.figure.isCoat && !params.figure.isRefereeKit) {
                clipPath(shirtPath) {
                    drawGlyphPattern(params.pattern, c2.copy(alpha = overallAlpha))
                }
            }

            // Bold outer stroke
            drawPath(
                path = shirtPath,
                color = AvatarTokens.Outline.copy(alpha = overallAlpha),
                style = Stroke(width = 18f, join = StrokeJoin.Round),
            )

            // Substitute mesh bib
            if (params.figure == Figure.DU_BI) {
                drawRect(
                    color = AvatarTokens.BibOrange.copy(alpha = overallAlpha),
                    topLeft = Offset(168f, 168f),
                    size = Size(176f, 250f),
                )
            }

            // Distinctive role markers
            when {
                params.figure == Figure.THU_MON -> {
                    drawRoundRect(
                        color = AvatarTokens.GloveNeon.copy(alpha = overallAlpha),
                        topLeft = Offset(92f, 256f),
                        size = Size(76f, 114f),
                        cornerRadius = CornerRadius(30f, 30f),
                    )
                    drawRoundRect(
                        color = AvatarTokens.GloveNeon.copy(alpha = overallAlpha),
                        topLeft = Offset(344f, 256f),
                        size = Size(76f, 114f),
                        cornerRadius = CornerRadius(30f, 30f),
                    )
                }
                params.captain || params.accessory == Accessory.BANG_DOI_TRUONG -> {
                    drawRoundRect(
                        color = AvatarTokens.Gold.copy(alpha = overallAlpha),
                        topLeft = Offset(342f, 160f),
                        size = Size(72f, 42f),
                        cornerRadius = CornerRadius(12f, 12f),
                    )
                }
                params.figure.isRefereeKit -> {
                    drawRoundRect(
                        color = AvatarTokens.Gold.copy(alpha = overallAlpha),
                        topLeft = Offset(308f, 98f),
                        size = Size(76f, 106f),
                        cornerRadius = CornerRadius(14f, 14f),
                    )
                    drawCircle(
                        color = Color(0xFFE2E8F0).copy(alpha = overallAlpha),
                        radius = 48f,
                        center = Offset(240f, 294f),
                    )
                }
                params.figure.isCoat -> {
                    drawRoundRect(
                        color = Color(0xFFF5F5F0).copy(alpha = overallAlpha),
                        topLeft = Offset(208f, 236f),
                        size = Size(96f, 126f),
                        cornerRadius = CornerRadius(14f, 14f),
                    )
                }
            }

            // Giant pure-vector shirt number (no live font!)
            if (params.number != null && !params.figure.isCoat && !params.figure.isRefereeKit) {
                val bg = if (params.figure == Figure.DU_BI) AvatarTokens.BibOrange else c1
                val (numFill, numStroke) = bestNumberColors(bg)
                drawVectorNumber(
                    number = params.number,
                    cx = 256f,
                    cy = 290f,
                    height = 168f,
                    fill = numFill.copy(alpha = overallAlpha),
                    stroke = numStroke.copy(alpha = overallAlpha),
                    strokeWidth = 21f,
                )
            }

            // Evolution <= 24dp cap: at most 1 cue (gold border for level >= 4 or single medal dot)
            if (params.evolution.level >= 4) {
                drawCircle(
                    color = AvatarTokens.evoGlow(darkTheme),
                    radius = 244f,
                    center = Offset(256f, 256f),
                    style = Stroke(width = 10f),
                )
            } else if (params.evolution.visibleMedals.isNotEmpty()) {
                drawCircle(
                    color = params.evolution.visibleMedals.first().badgeColor,
                    radius = 34f,
                    center = Offset(404f, 404f),
                )
            }
        }
    }
}

/**
 * Full 512 × 512 Compose Canvas runtime renderer for Đội Hình figurines.
 * Renders directly from pure vector paths in exact Bible layer order.
 */
@Composable
fun DoiHinhCanvas(
    params: AvatarParams,
    sizeDp: Dp,
    darkTheme: Boolean = isSystemInDarkTheme(),
    motion: AvatarMotionFrame = AvatarMotionFrame(displayState = params.effectiveState),
    parallaxX: Float = 0f,
    parallaxY: Float = 0f,
    modifier: Modifier = Modifier,
    articulated: ExpressiveMotionFrame? = null,
    showStateRing: Boolean = true,
) {
    val palette = AvatarTokens.PALETTES[params.paletteIndex.coerceIn(0, AvatarTokens.PALETTES.lastIndex)]
    val baseColorRaw = AvatarTokens.BASES[params.baseIndex.coerceIn(0, AvatarTokens.BASES.lastIndex)].color
    val state = motion.displayState
    val ringColor = AvatarTokens.stateColor(state, darkTheme)
    val evo = params.evolution

    val desatAmount = when {
        evo.dustLevel >= 2 -> 0.45f
        evo.dustLevel == 1 -> 0.15f
        state == BotState.SLEEPING -> 0.35f
        else -> 0f
    }
    val baseAlpha = motion.overallAlpha

    val (c1Raw, c2Raw) = when {
        params.figure == Figure.TRONG_TAI -> Color(0xFF232832) to Color(0xFFF5F5F0)
        params.figure == Figure.TRO_LY_TRONG_TAI -> Color(0xFF232832) to Color(0xFFF2B53C)
        params.figure == Figure.HUAN_LUYEN_VIEN -> Color(0xFF333D4E) to Color(0xFFD8C6A0)
        params.figure == Figure.TRO_LY_HLV -> Color(0xFF2F4159) to Color(0xFF58A6FF)
        else -> palette.primary to palette.secondary
    }
    val c1 = c1Raw.desaturate(desatAmount)
    val c2 = c2Raw.desaturate(desatAmount)
    val baseColor = baseColorRaw.desaturate(desatAmount * 0.7f)
    val shortsCol = if (params.figure.isRefereeKit) Color(0xFF1B1F26) else c2
    val socksCol = c1

    Canvas(modifier = modifier.size(sizeDp)) {
        val s = min(size.width, size.height) / DoiHinhPaths.VIEWBOX
        val pBase = Offset(parallaxX * 4f, parallaxY * 4f)
        val pBody = Offset(parallaxX * 10f, parallaxY * 10f)
        val pAcc = Offset(parallaxX * 16f, parallaxY * 16f)

        scale(scaleX = s, scaleY = s, pivot = Offset.Zero) {
            // 1. Layer: state-bg & evo-aura
            if (!params.disabled) {
                if (showStateRing) {
                    drawStateBackground(state, ringColor, motion, params.progress)
                }
                if (evo.level >= 5) {
                    drawCircle(
                        brush = Brush.radialGradient(
                            0.55f to Color.Transparent,
                            1.0f to AvatarTokens.evoGlow(darkTheme).copy(alpha = 0.48f),
                            center = Offset(256f, 256f),
                            radius = 224f,
                        ),
                        radius = 224f,
                        center = Offset(256f, 256f),
                    )
                }
                if (evo.level >= 4 || evo.streakGlowTier >= 1) {
                    val glowWidth = if (evo.level >= 5 || evo.streakGlowTier >= 3) 10f else 6f
                    drawOval(
                        color = AvatarTokens.evoGlow(darkTheme).copy(alpha = 0.80f),
                        topLeft = Offset(132f + pBase.x, 408f + pBase.y),
                        size = Size(248f, 52f),
                        style = Stroke(width = glowWidth),
                    )
                }
            }

            // 2. Layer: base
            translate(left = pBase.x, top = pBase.y) {
                drawTabletopBase(baseColor, evo.level >= 2, baseAlpha)
            }

            // 3. Layers: body, jersey, pattern, evo-trim, number, evo-medals, accessory
            val torsoRot = when {
                state == BotState.WORKING -> 12f
                state == BotState.ERROR -> -8f
                state == BotState.SLEEPING -> 6f
                params.figure == Figure.THU_MON && state == BotState.IDLE -> -14f
                params.figure == Figure.TIEN_VE_CANH && state == BotState.IDLE -> 10f
                params.figure == Figure.TIEN_DAO && state == BotState.IDLE -> -7f
                else -> 0f
            }
            val torsoDy = when {
                state == BotState.SLEEPING -> 24f
                params.figure == Figure.THU_MON && state in setOf(BotState.IDLE, BotState.WORKING) -> 22f
                else -> 0f
            }

            translate(left = pBody.x + motion.bodyOffsetX, top = pBody.y + motion.bodyOffsetY) {
                scale(scaleX = 1f, scaleY = motion.bodyScaleY, pivot = Offset(256f, 424f)) {
                    // Bench (sleeping)
                    if (state == BotState.SLEEPING) {
                        drawRoundRect(
                            color = Color(0xFF6E7681).copy(alpha = baseAlpha),
                            topLeft = Offset(174f, 346f),
                            size = Size(164f, 20f),
                            cornerRadius = CornerRadius(6f, 6f),
                        )
                        drawRoundRect(
                            color = AvatarTokens.Outline.copy(alpha = baseAlpha),
                            topLeft = Offset(174f, 346f),
                            size = Size(164f, 20f),
                            cornerRadius = CornerRadius(6f, 6f),
                            style = Stroke(width = 6f),
                        )
                    }

                    // Legs & boots (articulated left/right hip stride!)
                    drawRoleLegs(
                        figure = params.figure,
                        state = state,
                        socksCol = socksCol,
                        stripeCol = c2,
                        stripedSocks = params.accessory == Accessory.TAT_SOC,
                        alpha = baseAlpha,
                        strideDeg = articulated?.legStrideDeg ?: 0f,
                    )

                    // Torso group (arms, shorts, jersey, pattern, trim, number, medals, torso accessories)
                    translate(top = torsoDy) {
                        rotate(degrees = torsoRot, pivot = Offset(256f, 290f)) {
                            drawRoleArms(
                                figure = params.figure,
                                state = state,
                                sleeveCol = c1,
                                alpha = baseAlpha,
                                armLeftDeg = articulated?.armLeftDeg ?: 0f,
                                armRightDeg = articulated?.armRightDeg ?: 0f,
                            )

                            if (!params.figure.isCoat) {
                                drawPath(DoiHinhPaths.shortsPath, color = shortsCol.copy(alpha = baseAlpha))
                                drawPath(
                                    DoiHinhPaths.shortsPath,
                                    color = AvatarTokens.Outline.copy(alpha = baseAlpha),
                                    style = Stroke(width = 6.5f, join = StrokeJoin.Round),
                                )
                            }

                            val jerseyPath = if (params.figure.isCoat) DoiHinhPaths.coatPath else DoiHinhPaths.jerseyPath
                            drawPath(jerseyPath, color = c1.copy(alpha = baseAlpha))
                            if (c1.luminance() < 0.08f) {
                                drawPath(
                                    jerseyPath,
                                    color = AvatarTokens.RimLight.copy(alpha = 0.50f * baseAlpha),
                                    style = Stroke(width = 2.5f),
                                )
                            }

                            // Pattern clipped strictly inside jersey
                            clipPath(jerseyPath) {
                                if (!params.figure.isCoat && !params.figure.isRefereeKit) {
                                    drawJerseyPattern(params.pattern, c2.copy(alpha = baseAlpha))
                                }
                                // Soft 3D toy sheen & side shadow
                                drawRect(Color.White.copy(alpha = 0.16f * baseAlpha), Offset(174f, 190f), Size(38f, 192f))
                                drawRect(Color.Black.copy(alpha = 0.14f * baseAlpha), Offset(292f, 190f), Size(50f, 192f))
                            }
                            drawPath(
                                jerseyPath,
                                color = AvatarTokens.Outline.copy(alpha = baseAlpha),
                                style = Stroke(width = 7f, join = StrokeJoin.Round),
                            )

                            // Collar / Lapels
                            if (params.figure.isCoat) {
                                val lapel = Path().apply {
                                    moveTo(226f, 194f); lineTo(256f, 256f); lineTo(286f, 194f); close()
                                }
                                drawPath(lapel, color = c2.copy(alpha = baseAlpha))
                                drawPath(lapel, color = AvatarTokens.Outline.copy(alpha = baseAlpha), style = Stroke(5f))
                            } else {
                                val collar = Path().apply {
                                    moveTo(226f, 194f); quadraticTo(256f, 220f, 286f, 194f)
                                }
                                drawPath(collar, color = c2.copy(alpha = baseAlpha), style = Stroke(9f, cap = StrokeCap.Round))
                                drawPath(collar, color = AvatarTokens.Outline.copy(alpha = baseAlpha), style = Stroke(4f, cap = StrokeCap.Round))
                            }

                            // Evo Level 1+ trim (collar highlight) & Level 2+ sleeve bands (never overlaps number!)
                            if (evo.level >= 1 && !params.figure.isCoat) {
                                val trim = Path().apply {
                                    moveTo(222f, 196f); quadraticTo(256f, 228f, 290f, 196f)
                                }
                                drawPath(trim, color = AvatarTokens.Gold.copy(alpha = baseAlpha), style = Stroke(7f, cap = StrokeCap.Round))
                            }
                            if (evo.level >= 2 && !params.figure.isCoat) {
                                val band = AvatarTokens.evoMedalGold(darkTheme).copy(alpha = baseAlpha)
                                drawRoundRect(band, Offset(178f, 236f), Size(22f, 10f), CornerRadius(4f, 4f))
                                drawRoundRect(band, Offset(312f, 236f), Size(22f, 10f), CornerRadius(4f, 4f))
                            }

                            // Substitute bib
                            if (params.figure == Figure.DU_BI) {
                                drawPath(DoiHinhPaths.bibPath, color = AvatarTokens.BibOrange.copy(alpha = baseAlpha))
                                drawPath(
                                    DoiHinhPaths.bibPath,
                                    color = AvatarTokens.Outline.copy(alpha = baseAlpha),
                                    style = Stroke(5.5f, join = StrokeJoin.Round),
                                )
                            }

                            // Vector shirt number (Level 5 gets gold outline!)
                            if (params.number != null && !params.figure.isCoat && !params.figure.isRefereeKit) {
                                val bg = if (params.figure == Figure.DU_BI) AvatarTokens.BibOrange else c1
                                val (fillC, defaultStrokeC) = bestNumberColors(bg)
                                val strokeC = if (evo.level >= 5) AvatarTokens.Gold else defaultStrokeC
                                drawVectorNumber(
                                    number = params.number,
                                    cx = 256f,
                                    cy = 268f,
                                    height = 60f,
                                    fill = fillC.copy(alpha = baseAlpha),
                                    stroke = strokeC.copy(alpha = baseAlpha),
                                    strokeWidth = 8.5f,
                                )
                            }

                            // Evo Level 3+ medals (positioned on right upper chest, never covering number!)
                            if (evo.level >= 3 && evo.visibleMedals.isNotEmpty()) {
                                evo.visibleMedals.take(3).forEachIndexed { idx, medal ->
                                    val mx = 304f - idx * 18f
                                    val my = 224f
                                    drawCircle(medal.badgeColor.copy(alpha = baseAlpha), radius = 7.5f, center = Offset(mx, my))
                                    drawCircle(AvatarTokens.Gold.copy(alpha = baseAlpha), radius = 7.5f, center = Offset(mx, my), style = Stroke(2.5f))
                                }
                            }

                            // Foreground torso accessories (gloves, armband, whistle, card, clipboard)
                            translate(left = pAcc.x - pBody.x, top = pAcc.y - pBody.y) {
                                drawRoleAccessories(params, state, baseAlpha)
                            }
                        }
                    }

                    // Glossy faceless egg head (articulated neck tilt + vertical bob!)
                    val headX = 256f + (if (params.figure == Figure.THU_MON && state in setOf(BotState.IDLE, BotState.WORKING)) -20f else if (state == BotState.SLEEPING) 10f else 0f) + (articulated?.eyeGazeX ?: 0f) * 4.5f
                    val headY = 146f + torsoDy + motion.headOffsetY + (articulated?.headOffsetY ?: 0f) + if (state == BotState.SLEEPING) 10f else 0f
                    val headTilt = motion.headTiltDeg + (articulated?.headTiltDeg ?: 0f)
                    drawEggHead(headX, headY, headTilt, state == BotState.SLEEPING, baseAlpha)
                }
            }

            // Soccer ball on pitch/base (bounces & spins independently!)
            val showBall = (params.accessory == Accessory.BONG_DUOI_CHAN ||
                params.figure == Figure.TIEN_DAO ||
                params.figure == Figure.TIEN_VE_KIEN_THIET ||
                state == BotState.WORKING) &&
                !params.figure.isCoat && !params.figure.isRefereeKit &&
                params.figure != Figure.THU_MON && state != BotState.SLEEPING
            if (showBall) {
                val bx = if (params.figure == Figure.TIEN_DAO && state == BotState.IDLE) 382f else if (params.figure == Figure.TIEN_VE_KIEN_THIET) 186f else 322f
                val by = (if (params.figure == Figure.TIEN_DAO && state == BotState.IDLE) 356f else 414f) + (articulated?.ballBounceY ?: 0f)
                drawFootball(bx + pBase.x, by + pBase.y, 19.5f, baseAlpha, articulated?.ballSpinDeg ?: 0f)
            }

            // 4. Layer: detail (foreground state markers)
            if (!params.disabled) {
                drawStateForeground(state, ringColor, motion)
            }

            // 5. Layer: evo-dust particles (dustLevel >= 1)
            if (evo.dustLevel >= 1 && !params.disabled) {
                val dustC = AvatarTokens.evoDust(darkTheme).copy(alpha = 0.85f)
                drawCircle(dustC, radius = 5f, center = Offset(172f, 434f))
                drawCircle(dustC, radius = 4f, center = Offset(342f, 438f))
                drawCircle(dustC, radius = 3.5f, center = Offset(214f, 446f))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Internal Drawing Primitives
// ---------------------------------------------------------------------------

private fun Color.desaturate(amount: Float): Color {
    if (amount <= 0f) return this
    val lum = 0.299f * red + 0.587f * green + 0.114f * blue
    return Color(
        red = red * (1f - amount) + lum * amount,
        green = green * (1f - amount) + lum * amount,
        blue = blue * (1f - amount) + lum * amount,
        alpha = alpha,
    )
}

private fun Color.darken(factor: Float): Color = Color(
    red = (red * factor).coerceIn(0f, 1f),
    green = (green * factor).coerceIn(0f, 1f),
    blue = (blue * factor).coerceIn(0f, 1f),
    alpha = alpha,
)

private fun bestNumberColors(bg: Color): Pair<Color, Color> {
    val bgLum = bg.luminance()
    val whiteRatio = (1.0f + 0.05f) / (bgLum + 0.05f)
    val darkLum = Color(0xFF14171F).luminance()
    val darkRatio = (max(bgLum, darkLum) + 0.05f) / (min(bgLum, darkLum) + 0.05f)
    return if (whiteRatio >= darkRatio) {
        Color.White to Color(0xFF14171F)
    } else {
        Color(0xFF14171F) to Color.White
    }
}

private fun DrawScope.drawVectorNumber(
    number: Int,
    cx: Float,
    cy: Float,
    height: Float,
    fill: Color,
    stroke: Color,
    strokeWidth: Float,
) {
    val digits = number.toString()
    val scaleY = height / 140f
    val scaleX = if (digits.length == 2) scaleY * 0.86f else scaleY
    val digitW = 100f * scaleX
    val gap = if (digits.length > 1) 10f * scaleY else 0f
    val totalW = digits.length * digitW + (digits.length - 1) * gap
    val startX = cx - totalW / 2f
    val topY = cy - height / 2f
    val localStroke = strokeWidth / scaleX

    // Pass 1: stroke halo, Pass 2: crisp fill
    digits.forEachIndexed { idx, ch ->
        val path = DoiHinhPaths.digitPaths[ch] ?: return@forEachIndexed
        val tx = startX + idx * (digitW + gap)
        translate(left = tx, top = topY) {
            scale(scaleX = scaleX, scaleY = scaleY, pivot = Offset.Zero) {
                drawPath(path, color = stroke, style = Stroke(width = localStroke, join = StrokeJoin.Round))
            }
        }
    }
    digits.forEachIndexed { idx, ch ->
        val path = DoiHinhPaths.digitPaths[ch] ?: return@forEachIndexed
        val tx = startX + idx * (digitW + gap)
        translate(left = tx, top = topY) {
            scale(scaleX = scaleX, scaleY = scaleY, pivot = Offset.Zero) {
                drawPath(path, color = fill)
            }
        }
    }
}

private fun DrawScope.drawJerseyPattern(pattern: Pattern, c2: Color) {
    when (pattern) {
        Pattern.PLAIN -> Unit
        Pattern.PINSTRIPES -> {
            var x = 170f
            while (x < 350f) {
                drawRect(c2, Offset(x, 175f), Size(10f, 180f))
                x += 22f
            }
        }
        Pattern.HOOPS -> {
            var y = 203f
            while (y < 340f) {
                drawRect(c2, Offset(140f, y), Size(232f, 15f))
                y += 30f
            }
        }
        Pattern.SASH -> {
            val p = Path().apply {
                moveTo(168f, 175f); lineTo(208f, 175f); lineTo(360f, 350f); lineTo(318f, 350f); close()
            }
            drawPath(p, color = c2)
        }
        Pattern.HALVES -> drawRect(c2, Offset(256f, 175f), Size(140f, 180f))
        Pattern.CHEVRON -> {
            val p1 = Path().apply {
                moveTo(140f, 201f); lineTo(256f, 253f); lineTo(372f, 201f)
                lineTo(372f, 229f); lineTo(256f, 281f); lineTo(140f, 229f); close()
            }
            val p2 = Path().apply {
                moveTo(140f, 249f); lineTo(256f, 301f); lineTo(372f, 249f)
                lineTo(372f, 273f); lineTo(256f, 325f); lineTo(140f, 273f); close()
            }
            drawPath(p1, color = c2)
            drawPath(p2, color = c2)
        }
    }
}

private fun DrawScope.drawGlyphPattern(pattern: Pattern, c2: Color) {
    when (pattern) {
        Pattern.PLAIN -> Unit
        Pattern.PINSTRIPES -> listOf(170f, 240f, 310f).forEach { x ->
            drawRect(c2, Offset(x, 80f), Size(32f, 370f))
        }
        Pattern.HOOPS -> listOf(168f, 252f, 336f).forEach { y ->
            drawRect(c2, Offset(70f, y), Size(372f, 36f))
        }
        Pattern.SASH -> {
            val p = Path().apply {
                moveTo(104f, 88f); lineTo(188f, 88f); lineTo(408f, 438f); lineTo(324f, 438f); close()
            }
            drawPath(p, color = c2)
        }
        Pattern.HALVES -> drawRect(c2, Offset(256f, 80f), Size(200f, 370f))
        Pattern.CHEVRON -> {
            val p = Path().apply {
                moveTo(74f, 154f); lineTo(256f, 262f); lineTo(438f, 154f)
                lineTo(438f, 214f); lineTo(256f, 322f); lineTo(74f, 214f); close()
            }
            drawPath(p, color = c2)
        }
    }
}

private fun DrawScope.drawTabletopBase(baseColor: Color, metallicRim: Boolean, alpha: Float) {
    val darkRim = baseColor.darken(0.68f).copy(alpha = alpha)
    // Contact shadow
    drawOval(Color.Black.copy(alpha = 0.22f * alpha), Offset(160f, 432f), Size(192f, 28f))
    // Lower skirt ellipse + top deck ellipse
    drawOval(darkRim, Offset(164f, 424f), Size(184f, 34f))
    drawOval(AvatarTokens.Outline.copy(alpha = alpha), Offset(164f, 424f), Size(184f, 34f), style = Stroke(6.5f))
    drawOval(baseColor.copy(alpha = alpha), Offset(164f, 411f), Size(184f, 34f))
    drawOval(AvatarTokens.Outline.copy(alpha = alpha), Offset(164f, 411f), Size(184f, 34f), style = Stroke(6.5f))
    if (metallicRim) {
        drawOval(AvatarTokens.Gold.copy(alpha = 0.85f * alpha), Offset(170f, 414f), Size(172f, 28f), style = Stroke(3.5f))
    }
}

private fun DrawScope.drawEggHead(cx: Float, cy: Float, tiltDeg: Float, sleeping: Boolean, alpha: Float) {
    translate(left = cx, top = cy) {
        rotate(degrees = tiltDeg, pivot = Offset.Zero) {
            drawRoundRect(
                color = AvatarTokens.SkinShade.copy(alpha = alpha),
                topLeft = Offset(-12f, 36f),
                size = Size(24f, 22f),
                cornerRadius = CornerRadius(8f, 8f),
            )
            drawPath(
                path = DoiHinhPaths.eggHeadPath,
                brush = Brush.radialGradient(
                    0f to Color(0xFFFFF7EC).copy(alpha = alpha),
                    0.55f to AvatarTokens.SkinBase.copy(alpha = alpha),
                    1f to AvatarTokens.SkinShade.copy(alpha = alpha),
                    center = Offset(-14f, -18f),
                    radius = 74f,
                ),
            )
            drawPath(
                path = DoiHinhPaths.eggHeadPath,
                color = AvatarTokens.Outline.copy(alpha = alpha),
                style = Stroke(width = 7f, join = StrokeJoin.Round),
            )
            // Glossy toy highlight
            rotate(-22f, pivot = Offset(-16f, -22f)) {
                drawOval(Color.White.copy(alpha = 0.72f * alpha), Offset(-28f, -40f), Size(24f, 36f))
            }
            if (sleeping) {
                val p = Path().apply {
                    moveTo(-22f, 8f); quadraticTo(-12f, 18f, -2f, 8f)
                    moveTo(6f, 8f); quadraticTo(16f, 18f, 26f, 8f)
                }
                drawPath(p, color = Color(0xFF7A6A58).copy(alpha = alpha), style = Stroke(4.5f, cap = StrokeCap.Round))
            }
        }
    }
}

private fun DrawScope.drawLimb(x1: Float, y1: Float, x2: Float, y2: Float, width: Float, fill: Color, alpha: Float) {
    drawLine(AvatarTokens.Outline.copy(alpha = alpha), Offset(x1, y1), Offset(x2, y2), strokeWidth = width + 13f, cap = StrokeCap.Round)
    drawLine(fill.copy(alpha = alpha), Offset(x1, y1), Offset(x2, y2), strokeWidth = width, cap = StrokeCap.Round)
}

private fun DrawScope.drawBoot(cx: Float, cy: Float, angle: Float, alpha: Float) {
    rotate(angle, pivot = Offset(cx, cy)) {
        drawOval(AvatarTokens.BootDark.copy(alpha = alpha), Offset(cx - 20f, cy - 11f), Size(40f, 22f))
        drawOval(AvatarTokens.Outline.copy(alpha = alpha), Offset(cx - 20f, cy - 11f), Size(40f, 22f), style = Stroke(6f))
    }
}

private fun DrawScope.drawHand(cx: Float, cy: Float, alpha: Float, r: Float = 12.5f) {
    drawCircle(AvatarTokens.SkinBase.copy(alpha = alpha), r, Offset(cx, cy))
    drawCircle(AvatarTokens.Outline.copy(alpha = alpha), r, Offset(cx, cy), style = Stroke(6f))
}

private fun DrawScope.drawGlove(cx: Float, cy: Float, rot: Float, alpha: Float) {
    translate(cx, cy) {
        rotate(rot, pivot = Offset.Zero) {
            drawRoundRect(AvatarTokens.GloveNeon.copy(alpha = alpha), Offset(-20f, -23f), Size(40f, 46f), CornerRadius(16f, 16f))
            drawRoundRect(AvatarTokens.Outline.copy(alpha = alpha), Offset(-20f, -23f), Size(40f, 46f), CornerRadius(16f, 16f), style = Stroke(6.5f))
            drawRoundRect(AvatarTokens.GloveDark.copy(alpha = alpha), Offset(-15f, 10f), Size(30f, 12f), CornerRadius(4f, 4f))
        }
    }
}

private fun DrawScope.drawRoleLegs(
    figure: Figure,
    state: BotState,
    socksCol: Color,
    stripeCol: Color,
    stripedSocks: Boolean,
    alpha: Float,
    strideDeg: Float = 0f,
) {
    val legCol = if (figure.isCoat) Color(0xFF252B36) else socksCol
    val lPivot = Offset(232f, 336f)
    val rPivot = Offset(280f, 336f)
    when {
        state == BotState.SLEEPING -> {
            drawLimb(226f, 354f, 214f, 412f, 22f, legCol, alpha)
            drawLimb(286f, 354f, 298f, 412f, 22f, legCol, alpha)
            drawBoot(208f, 424f, -6f, alpha)
            drawBoot(304f, 424f, 6f, alpha)
        }
        figure == Figure.THU_MON && state in setOf(BotState.IDLE, BotState.WORKING) -> {
            rotate(-strideDeg, lPivot) { drawLimb(236f, 336f, 206f, 414f, 23f, legCol, alpha); drawBoot(198f, 422f, -14f, alpha) }
            rotate(strideDeg, rPivot) { drawLimb(278f, 330f, 334f, 386f, 22f, legCol, alpha); drawBoot(346f, 396f, 34f, alpha) }
        }
        state == BotState.WORKING || (figure == Figure.TIEN_VE_CANH && state == BotState.IDLE) -> {
            rotate(-strideDeg, lPivot) { drawLimb(236f, 334f, 184f, 384f, 22f, legCol, alpha); drawBoot(172f, 390f, 36f, alpha) }
            rotate(strideDeg, rPivot) { drawLimb(278f, 334f, 294f, 414f, 23f, legCol, alpha); drawBoot(304f, 422f, 6f, alpha) }
        }
        figure == Figure.TIEN_DAO && state == BotState.IDLE -> {
            rotate(-strideDeg, lPivot) { drawLimb(232f, 336f, 224f, 416f, 23f, legCol, alpha); drawBoot(220f, 424f, -5f, alpha) }
            rotate(strideDeg, rPivot) { drawLimb(280f, 332f, 344f, 376f, 22f, legCol, alpha); drawBoot(356f, 382f, 16f, alpha) }
        }
        else -> {
            rotate(-strideDeg, lPivot) { drawLimb(232f, 334f, 220f, 416f, 23f, legCol, alpha); drawBoot(214f, 424f, -5f, alpha) }
            rotate(strideDeg, rPivot) { drawLimb(280f, 334f, 292f, 416f, 23f, legCol, alpha); drawBoot(298f, 424f, 5f, alpha) }
        }
    }
    if (stripedSocks && !figure.isCoat) {
        rotate(-strideDeg, lPivot) { drawRoundRect(stripeCol.copy(alpha = alpha), Offset(210f, 378f), Size(26f, 8f), CornerRadius(3f, 3f)) }
        rotate(strideDeg, rPivot) { drawRoundRect(stripeCol.copy(alpha = alpha), Offset(276f, 378f), Size(26f, 8f), CornerRadius(3f, 3f)) }
    }
}

private fun DrawScope.drawRoleArms(
    figure: Figure,
    state: BotState,
    sleeveCol: Color,
    alpha: Float,
    armLeftDeg: Float = 0f,
    armRightDeg: Float = 0f,
) {
    val isKeeper = figure == Figure.THU_MON
    val lSh = Offset(202f, 226f)
    val rSh = Offset(310f, 226f)
    when {
        state == BotState.SUCCESS -> {
            rotate(armLeftDeg, lSh) { drawLimb(202f, 226f, 146f, 140f, 22f, sleeveCol, alpha); if (!isKeeper) drawHand(142f, 132f, alpha) }
            rotate(armRightDeg, rSh) { drawLimb(310f, 226f, 366f, 140f, 22f, sleeveCol, alpha); if (!isKeeper) drawHand(370f, 132f, alpha) }
        }
        state == BotState.THINKING -> {
            rotate(armLeftDeg, lSh) {
                drawLimb(204f, 226f, 166f, 206f, 21f, sleeveCol, alpha)
                drawLimb(166f, 206f, 198f, 164f, 19f, AvatarTokens.SkinBase, alpha)
                if (!isKeeper) drawHand(198f, 160f, alpha)
            }
            rotate(armRightDeg, rSh) { drawLimb(308f, 226f, 336f, 276f, 21f, sleeveCol, alpha); if (!isKeeper) drawHand(338f, 282f, alpha) }
        }
        state == BotState.ERROR -> {
            rotate(armLeftDeg, lSh) { drawLimb(202f, 228f, 152f, 246f, 21f, sleeveCol, alpha); if (!isKeeper) drawHand(146f, 248f, alpha) }
            rotate(armRightDeg, rSh) { drawLimb(308f, 228f, 344f, 268f, 21f, sleeveCol, alpha); if (!isKeeper) drawHand(346f, 274f, alpha) }
        }
        state == BotState.SLEEPING -> {
            drawLimb(206f, 250f, 184f, 316f, 20f, sleeveCol, alpha)
            drawLimb(306f, 250f, 326f, 316f, 20f, sleeveCol, alpha)
            if (!isKeeper) { drawHand(184f, 322f, alpha); drawHand(326f, 322f, alpha) }
        }
        isKeeper -> {
            rotate(armLeftDeg, lSh) { drawLimb(194f, 244f, 130f, 278f, 22f, sleeveCol, alpha) }
            rotate(armRightDeg, rSh) { drawLimb(308f, 240f, 366f, 274f, 22f, sleeveCol, alpha) }
        }
        figure == Figure.DOI_TRUONG -> {
            rotate(armLeftDeg, lSh) { drawLimb(202f, 226f, 158f, 124f, 22f, sleeveCol, alpha); drawHand(154f, 114f, alpha, 14f) }
            rotate(armRightDeg, rSh) { drawLimb(310f, 228f, 342f, 294f, 21f, sleeveCol, alpha); drawHand(344f, 302f, alpha) }
        }
        figure == Figure.TRONG_TAI -> {
            rotate(armLeftDeg, lSh) { drawLimb(202f, 226f, 168f, 134f, 21f, sleeveCol, alpha); drawHand(166f, 126f, alpha) }
            rotate(armRightDeg, rSh) { drawLimb(310f, 228f, 336f, 296f, 21f, sleeveCol, alpha); drawHand(338f, 304f, alpha) }
        }
        figure == Figure.TIEN_VE_KIEN_THIET -> {
            rotate(armLeftDeg, lSh) { drawLimb(202f, 226f, 124f, 214f, 21f, sleeveCol, alpha); drawHand(114f, 214f, alpha) }
            rotate(armRightDeg, rSh) { drawLimb(310f, 228f, 336f, 292f, 21f, sleeveCol, alpha); drawHand(338f, 300f, alpha) }
        }
        else -> {
            rotate(armLeftDeg, lSh) { drawLimb(202f, 228f, 152f, 274f, 21f, sleeveCol, alpha); drawHand(146f, 280f, alpha) }
            rotate(armRightDeg, rSh) { drawLimb(310f, 228f, 360f, 256f, 21f, sleeveCol, alpha); drawHand(366f, 260f, alpha) }
        }
    }
}

private fun DrawScope.drawRoleAccessories(params: AvatarParams, state: BotState, alpha: Float) {
    if (params.figure == Figure.THU_MON || params.accessory == Accessory.GANG_THU_MON) {
        when (state) {
            BotState.SUCCESS -> { drawGlove(140f, 128f, -22f, alpha); drawGlove(372f, 128f, 22f, alpha) }
            BotState.THINKING -> { drawGlove(194f, 158f, -18f, alpha); drawGlove(340f, 286f, 18f, alpha) }
            BotState.ERROR -> { drawGlove(144f, 250f, -20f, alpha); drawGlove(348f, 276f, 20f, alpha) }
            BotState.SLEEPING -> { drawGlove(182f, 322f, -10f, alpha); drawGlove(328f, 322f, 10f, alpha) }
            else -> { drawGlove(118f, 286f, -22f, alpha); drawGlove(376f, 282f, 22f, alpha) }
        }
    }
    if (params.captain || params.accessory == Accessory.BANG_DOI_TRUONG) {
        drawRoundRect(AvatarTokens.Gold.copy(alpha = alpha), Offset(312f, 232f), Size(32f, 17f), CornerRadius(5f, 5f))
        drawRoundRect(AvatarTokens.Outline.copy(alpha = alpha), Offset(312f, 232f), Size(32f, 17f), CornerRadius(5f, 5f), style = Stroke(4.5f))
    }
    if (params.accessory == Accessory.COI || params.figure == Figure.TRONG_TAI) {
        drawCircle(Color(0xFFCBD5E1).copy(alpha = alpha), 9f, Offset(256f, 254f))
        drawCircle(AvatarTokens.Outline.copy(alpha = alpha), 9f, Offset(256f, 254f), style = Stroke(4f))
        if (params.figure == Figure.TRONG_TAI && state in setOf(BotState.IDLE, BotState.WORKING)) {
            drawRoundRect(AvatarTokens.Gold.copy(alpha = alpha), Offset(150f, 74f), Size(32f, 44f), CornerRadius(5f, 5f))
            drawRoundRect(AvatarTokens.Outline.copy(alpha = alpha), Offset(150f, 74f), Size(32f, 44f), CornerRadius(5f, 5f), style = Stroke(5.5f))
        }
    }
    if (params.figure == Figure.HUAN_LUYEN_VIEN) {
        translate(344f, 284f) {
            rotate(-16f, Offset.Zero) {
                drawRoundRect(Color(0xFF2B313C).copy(alpha = alpha), Offset(-24f, -32f), Size(48f, 64f), CornerRadius(6f, 6f))
                drawRoundRect(AvatarTokens.Outline.copy(alpha = alpha), Offset(-24f, -32f), Size(48f, 64f), CornerRadius(6f, 6f), style = Stroke(5.5f))
            }
        }
    }
}

private fun DrawScope.drawFootball(cx: Float, cy: Float, r: Float, alpha: Float, spinDeg: Float = 0f) {
    drawCircle(Color.White.copy(alpha = alpha), r, Offset(cx, cy))
    drawCircle(AvatarTokens.Outline.copy(alpha = alpha), r, Offset(cx, cy), style = Stroke(5.5f))
    rotate(spinDeg, pivot = Offset(cx, cy)) {
        val pent = Path().apply {
            for (k in 0..4) {
                val rad = Math.toRadians((-90 + k * 72).toDouble())
                val px = cx + r * 0.42f * cos(rad).toFloat()
                val py = cy + r * 0.42f * sin(rad).toFloat()
                if (k == 0) moveTo(px, py) else lineTo(px, py)
            }
            close()
        }
        drawPath(pent, color = AvatarTokens.Outline.copy(alpha = alpha))
    }
}

private fun DrawScope.drawStateBackground(
    state: BotState,
    ringColor: Color,
    motion: AvatarMotionFrame,
    progress: Float?,
) {
    when (state) {
        BotState.IDLE -> drawCircle(ringColor.copy(alpha = 0.38f), 202f, Offset(256f, 256f), style = Stroke(8f))
        BotState.THINKING -> rotate(motion.ringRotationDeg, pivot = Offset(256f, 256f)) {
            drawCircle(
                ringColor.copy(alpha = 0.92f),
                202f,
                Offset(256f, 256f),
                style = Stroke(10f, cap = StrokeCap.Round, pathEffect = PathEffect.dashPathEffect(floatArrayOf(28f, 14f))),
            )
        }
        BotState.WORKING -> {
            drawCircle(ringColor.copy(alpha = 0.25f), 202f, Offset(256f, 256f), style = Stroke(8f))
            val sweep = ((progress ?: 0.68f).coerceIn(0.15f, 1f)) * 360f
            drawArc(
                color = ringColor,
                startAngle = -90f + motion.ringRotationDeg,
                sweepAngle = sweep,
                useCenter = false,
                topLeft = Offset(54f, 54f),
                size = Size(404f, 404f),
                style = Stroke(11f, cap = StrokeCap.Round),
            )
        }
        BotState.SUCCESS -> {
            drawCircle(ringColor.copy(alpha = 0.95f), 202f, Offset(256f, 256f), style = Stroke(10f))
            // Goal net behind celebrating figurine
            val frame = Path().apply {
                moveTo(118f, 386f); lineTo(118f, 168f); lineTo(394f, 168f); lineTo(394f, 386f)
            }
            drawRect(Color.White.copy(alpha = 0.16f), Offset(118f, 168f), Size(276f, 218f))
            drawPath(frame, color = AvatarTokens.Outline, style = Stroke(16f, cap = StrokeCap.Round, join = StrokeJoin.Round))
            drawPath(frame, color = Color(0xFFF8FAFC), style = Stroke(9f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        BotState.ERROR -> drawCircle(ringColor.copy(alpha = 0.95f), 202f, Offset(256f, 256f), style = Stroke(10f))
        BotState.SLEEPING -> drawCircle(
            ringColor.copy(alpha = 0.55f),
            202f,
            Offset(256f, 256f),
            style = Stroke(7f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(14f, 14f))),
        )
    }
}

private fun DrawScope.drawStateForeground(state: BotState, ringColor: Color, motion: AvatarMotionFrame) {
    when (state) {
        BotState.THINKING -> {
            val arrow = Path().apply { moveTo(332f, 198f); quadraticTo(372f, 170f, 374f, 126f) }
            drawPath(
                arrow,
                color = ringColor,
                style = Stroke(8.5f, cap = StrokeCap.Round, pathEffect = PathEffect.dashPathEffect(floatArrayOf(14f, 11f))),
            )
            drawCircle(ringColor, 7f, Offset(320f, 116f))
            drawCircle(ringColor, 10f, Offset(338f, 96f))
        }
        BotState.WORKING -> {
            val dx = motion.streakShiftPx
            drawLine(ringColor.copy(alpha = 0.92f), Offset(84f + dx, 216f), Offset(144f + dx, 216f), 9f, StrokeCap.Round)
            drawLine(ringColor.copy(alpha = 0.96f), Offset(72f + dx, 252f), Offset(138f + dx, 252f), 10f, StrokeCap.Round)
            drawLine(ringColor.copy(alpha = 0.82f), Offset(90f + dx, 288f), Offset(144f + dx, 288f), 8f, StrokeCap.Round)
        }
        BotState.SUCCESS -> {
            val s = motion.celebrationProgress.coerceIn(0.2f, 1f)
            scale(s, s, pivot = Offset(378f, 378f)) {
                drawCircle(ringColor, 28f, Offset(378f, 378f))
                drawCircle(AvatarTokens.Outline, 28f, Offset(378f, 378f), style = Stroke(6f))
                val check = Path().apply { moveTo(364f, 378f); lineTo(374f, 389f); lineTo(394f, 366f) }
                drawPath(check, Color.White, style = Stroke(7.5f, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
        BotState.ERROR -> {
            translate(358f, 132f) {
                rotate(13f, Offset.Zero) {
                    drawRoundRect(Color(0xFFD7263D), Offset(-20f, -29f), Size(40f, 58f), CornerRadius(6f, 6f))
                    drawRoundRect(AvatarTokens.Outline, Offset(-20f, -29f), Size(40f, 58f), CornerRadius(6f, 6f), style = Stroke(6f))
                }
            }
            drawCircle(ringColor, 28f, Offset(372f, 372f))
            drawCircle(AvatarTokens.Outline, 28f, Offset(372f, 372f), style = Stroke(6f))
            drawLine(Color.White, Offset(372f, 357f), Offset(372f, 375f), 7.5f, StrokeCap.Round)
            drawCircle(Color.White, 4.5f, Offset(372f, 387f))
        }
        BotState.SLEEPING -> {
            val floatY = -motion.sleepPhase * 12f
            val zPath = Path().apply {
                moveTo(314f, 146f + floatY); lineTo(330f, 146f + floatY); lineTo(314f, 162f + floatY); lineTo(330f, 162f + floatY)
                moveTo(332f, 120f + floatY); lineTo(352f, 120f + floatY); lineTo(332f, 140f + floatY); lineTo(352f, 140f + floatY)
                moveTo(352f, 94f + floatY); lineTo(374f, 94f + floatY); lineTo(352f, 118f + floatY); lineTo(374f, 118f + floatY)
            }
            drawPath(zPath, color = ringColor, style = Stroke(6.5f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
        BotState.IDLE -> Unit
    }
}

// ---------------------------------------------------------------------------
// Compose Previews (16/24/32/48/96dp Light & Dark — Bible Section 7)
// ---------------------------------------------------------------------------

@Preview(name = "Đội Hình Sizes — Light", showBackground = true, backgroundColor = 0xFFFAF9F5)
@Composable
private fun PreviewDoiHinhLight() {
    val sample = AvatarGenerator.generateAvatar(
        BotConfig(botId = "preview-1", name = "Deploy Bot", role = "deployer", repoId = "androidcode", state = BotState.WORKING),
    )
    Row(modifier = Modifier.padding(12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(16.dp, 24.dp, 32.dp, 48.dp, 96.dp).forEach { sz ->
            BotAvatar(params = sample, sizeDp = sz, darkTheme = false, reduceMotionOverride = true)
        }
    }
}

@Preview(name = "Đội Hình Sizes — Dark", showBackground = true, backgroundColor = 0xFF0E1116)
@Composable
private fun PreviewDoiHinhDark() {
    val sample = AvatarGenerator.generateAvatar(
        BotConfig(botId = "preview-2", name = "Guard Bot", role = "security", repoId = "androidcode", state = BotState.SUCCESS),
    )
    Row(modifier = Modifier.padding(12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(16.dp, 24.dp, 32.dp, 48.dp, 96.dp).forEach { sz ->
            BotAvatar(params = sample, sizeDp = sz, darkTheme = true, reduceMotionOverride = true)
        }
    }
}
