package dev.androidcode.app.overlay

import kotlin.math.hypot
import kotlin.math.roundToInt

/**
 * Pure geometry, edge-snapping, and interactive free-resize math for [FloatingPopupService]
 * (100% JVM unit-testable).
 */
data class FloatingPopupBounds(
    val widthPx: Int,
    val heightPx: Int,
    val initialX: Int,
    val initialY: Int,
)

enum class PopupResizeEdge {
    LEFT,
    RIGHT,
    BOTTOM,
    BOTTOM_LEFT,
    BOTTOM_RIGHT,
}

object FloatingPopupGeometry {

    private const val MIN_WIDTH_DP = 240f
    private const val MIN_HEIGHT_DP = 240f
    private const val EDGE_INSET_DP = 4f
    private const val DEFAULT_MAX_WIDTH_DP = 440f
    private const val DEFAULT_MAX_HEIGHT_DP = 620f

    fun snapBubbleX(
        currentX: Int,
        bubbleSizePx: Int,
        screenWidthPx: Int,
        edgeMarginPx: Int,
    ): Pair<Int, Boolean> {
        val center = currentX + (bubbleSizePx / 2)
        val snapRight = center >= (screenWidthPx / 2)
        val targetX = if (snapRight) {
            (screenWidthPx - bubbleSizePx - edgeMarginPx).coerceAtLeast(edgeMarginPx)
        } else {
            edgeMarginPx
        }
        return targetX to snapRight
    }

    fun clampBubbleY(
        rawY: Int,
        bubbleSizePx: Int,
        screenHeightPx: Int,
        topInsetPx: Int,
        bottomInsetPx: Int,
    ): Int {
        val minY = topInsetPx.coerceAtLeast(0)
        val maxY = (screenHeightPx - bottomInsetPx - bubbleSizePx).coerceAtLeast(minY)
        return rawY.coerceIn(minY, maxY)
    }

    fun isInsideDismissTarget(
        bubbleCenterX: Float,
        bubbleCenterY: Float,
        screenWidthPx: Int,
        screenHeightPx: Int,
        bottomInsetPx: Int,
        dismissCenterOffsetFromBottomPx: Float,
        hitRadiusPx: Float,
    ): Boolean {
        val targetX = screenWidthPx / 2f
        val targetY = screenHeightPx - bottomInsetPx - dismissCenterOffsetFromBottomPx
        return hypot((bubbleCenterX - targetX).toDouble(), (bubbleCenterY - targetY).toDouble()) <= hitRadiusPx
    }

    fun minPopupWidthPx(density: Float, screenWidthPx: Int): Int {
        val safeDensity = density.coerceAtLeast(1f)
        val maxW = maxPopupWidthPx(safeDensity, screenWidthPx)
        return (MIN_WIDTH_DP * safeDensity).roundToInt().coerceAtMost(maxW)
    }

    fun maxPopupWidthPx(density: Float, screenWidthPx: Int): Int {
        val safeDensity = density.coerceAtLeast(1f)
        val pad = (EDGE_INSET_DP * 2f * safeDensity).roundToInt()
        return (screenWidthPx - pad).coerceAtLeast((200f * safeDensity).roundToInt())
    }

    fun minPopupHeightPx(density: Float, screenHeightPx: Int, topInsetPx: Int, bottomInsetPx: Int): Int {
        val safeDensity = density.coerceAtLeast(1f)
        val maxH = maxPopupHeightPx(safeDensity, screenHeightPx, topInsetPx, bottomInsetPx)
        return (MIN_HEIGHT_DP * safeDensity).roundToInt().coerceAtMost(maxH)
    }

    fun maxPopupHeightPx(density: Float, screenHeightPx: Int, topInsetPx: Int, bottomInsetPx: Int): Int {
        val safeDensity = density.coerceAtLeast(1f)
        val pad = (EDGE_INSET_DP * 2f * safeDensity).roundToInt()
        val usable = (screenHeightPx - topInsetPx - bottomInsetPx - pad)
        return usable.coerceAtLeast((220f * safeDensity).roundToInt())
    }

    fun computePopupBounds(
        screenWidthPx: Int,
        screenHeightPx: Int,
        density: Float,
        topInsetPx: Int,
        bottomInsetPx: Int,
        savedWidthFraction: Float? = null,
        savedHeightFraction: Float? = null,
        savedXFraction: Float? = null,
        savedYFraction: Float? = null,
    ): FloatingPopupBounds {
        val safeDensity = density.coerceAtLeast(1f)
        val minW = minPopupWidthPx(safeDensity, screenWidthPx)
        val maxW = maxPopupWidthPx(safeDensity, screenWidthPx)
        val minH = minPopupHeightPx(safeDensity, screenHeightPx, topInsetPx, bottomInsetPx)
        val maxH = maxPopupHeightPx(safeDensity, screenHeightPx, topInsetPx, bottomInsetPx)

        val defaultW = (screenWidthPx * 0.92f)
            .roundToInt()
            .coerceAtMost((DEFAULT_MAX_WIDTH_DP * safeDensity).roundToInt())
            .coerceIn(minW, maxW)
        val defaultH = ((screenHeightPx - topInsetPx - bottomInsetPx) * 0.68f)
            .roundToInt()
            .coerceAtMost((DEFAULT_MAX_HEIGHT_DP * safeDensity).roundToInt())
            .coerceIn(minH, maxH)

        val widthPx = if (savedWidthFraction != null) {
            (screenWidthPx * savedWidthFraction).roundToInt().coerceIn(minW, maxW)
        } else {
            defaultW
        }
        val heightPx = if (savedHeightFraction != null) {
            ((screenHeightPx - topInsetPx - bottomInsetPx) * savedHeightFraction)
                .roundToInt()
                .coerceIn(minH, maxH)
        } else {
            defaultH
        }

        val edgePad = (EDGE_INSET_DP * safeDensity).roundToInt()
        val maxX = (screenWidthPx - widthPx - edgePad).coerceAtLeast(edgePad)
        val minY = topInsetPx.coerceAtLeast(0)
        val maxY = (screenHeightPx - bottomInsetPx - heightPx - edgePad).coerceAtLeast(minY)

        val initialX = if (savedXFraction != null) {
            (screenWidthPx * savedXFraction).roundToInt().coerceIn(edgePad, maxX)
        } else {
            ((screenWidthPx - widthPx) / 2).coerceIn(edgePad, maxX)
        }
        val initialY = if (savedYFraction != null) {
            (screenHeightPx * savedYFraction).roundToInt().coerceIn(minY, maxY)
        } else {
            (topInsetPx + (12f * safeDensity).roundToInt()).coerceIn(minY, maxY)
        }

        return FloatingPopupBounds(
            widthPx = widthPx,
            heightPx = heightPx,
            initialX = initialX,
            initialY = initialY,
        )
    }

    /**
     * Applies a drag delta `(dx, dy)` from the starting [startBounds] on [edge], anchoring the
     * opposite edge pixel-accurately and enforcing screen & minimum-size constraints.
     */
    fun applyResize(
        startBounds: FloatingPopupBounds,
        edge: PopupResizeEdge,
        dx: Int,
        dy: Int,
        screenWidthPx: Int,
        screenHeightPx: Int,
        density: Float,
        topInsetPx: Int,
        bottomInsetPx: Int,
    ): FloatingPopupBounds {
        val safeDensity = density.coerceAtLeast(1f)
        val edgePad = (EDGE_INSET_DP * safeDensity).roundToInt()
        val minW = minPopupWidthPx(safeDensity, screenWidthPx)
        val maxW = maxPopupWidthPx(safeDensity, screenWidthPx)
        val minH = minPopupHeightPx(safeDensity, screenHeightPx, topInsetPx, bottomInsetPx)
        val maxH = maxPopupHeightPx(safeDensity, screenHeightPx, topInsetPx, bottomInsetPx)

        var newX = startBounds.initialX
        var newY = startBounds.initialY
        var newW = startBounds.widthPx
        var newH = startBounds.heightPx

        when (edge) {
            PopupResizeEdge.RIGHT, PopupResizeEdge.BOTTOM_RIGHT -> {
                val maxWidthFromLeft = (screenWidthPx - edgePad - startBounds.initialX).coerceAtLeast(minW)
                newW = (startBounds.widthPx + dx).coerceIn(minW, maxW.coerceAtMost(maxWidthFromLeft))
            }
            PopupResizeEdge.LEFT, PopupResizeEdge.BOTTOM_LEFT -> {
                val rightAnchor = startBounds.initialX + startBounds.widthPx
                val maxWidthFromRight = (rightAnchor - edgePad).coerceAtLeast(minW)
                newW = (startBounds.widthPx - dx).coerceIn(minW, maxW.coerceAtMost(maxWidthFromRight))
                newX = (rightAnchor - newW).coerceAtLeast(edgePad)
            }
            PopupResizeEdge.BOTTOM -> Unit
        }

        when (edge) {
            PopupResizeEdge.BOTTOM, PopupResizeEdge.BOTTOM_LEFT, PopupResizeEdge.BOTTOM_RIGHT -> {
                val maxHeightFromTop = (screenHeightPx - bottomInsetPx - edgePad - startBounds.initialY).coerceAtLeast(minH)
                newH = (startBounds.heightPx + dy).coerceIn(minH, maxH.coerceAtMost(maxHeightFromTop))
            }
            PopupResizeEdge.LEFT, PopupResizeEdge.RIGHT -> Unit
        }

        val maxX = (screenWidthPx - newW - edgePad).coerceAtLeast(edgePad)
        val minY = topInsetPx.coerceAtLeast(0)
        val maxY = (screenHeightPx - bottomInsetPx - newH - edgePad).coerceAtLeast(minY)
        newX = newX.coerceIn(edgePad, maxX)
        newY = newY.coerceIn(minY, maxY)

        return FloatingPopupBounds(
            widthPx = newW,
            heightPx = newH,
            initialX = newX,
            initialY = newY,
        )
    }
}
