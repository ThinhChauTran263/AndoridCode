package dev.androidcode.app.overlay

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FloatingPopupGeometryTest {

    @Test
    fun snapsBubbleToNearestScreenEdge() {
        val (leftX, leftRight) = FloatingPopupGeometry.snapBubbleX(
            currentX = 200,
            bubbleSizePx = 168,
            screenWidthPx = 1080,
            edgeMarginPx = 36,
        )
        assertEquals(36, leftX)
        assertFalse(leftRight)

        val (rightX, rightRight) = FloatingPopupGeometry.snapBubbleX(
            currentX = 720,
            bubbleSizePx = 168,
            screenWidthPx = 1080,
            edgeMarginPx = 36,
        )
        assertEquals(1080 - 168 - 36, rightX)
        assertTrue(rightRight)
    }

    @Test
    fun clampsBubbleYWithinSafeInsets() {
        assertEquals(84, FloatingPopupGeometry.clampBubbleY(-20, 168, 2400, 84, 72))
        assertEquals(2400 - 72 - 168, FloatingPopupGeometry.clampBubbleY(2500, 168, 2400, 84, 72))
        assertEquals(600, FloatingPopupGeometry.clampBubbleY(600, 168, 2400, 84, 72))
    }

    @Test
    fun detectsDismissZoneHitAccurately() {
        assertTrue(
            FloatingPopupGeometry.isInsideDismissTarget(
                bubbleCenterX = 540f,
                bubbleCenterY = 2400f - 72f - 168f,
                screenWidthPx = 1080,
                screenHeightPx = 2400,
                bottomInsetPx = 72,
                dismissCenterOffsetFromBottomPx = 168f,
                hitRadiusPx = 160f,
            ),
        )
        assertFalse(
            FloatingPopupGeometry.isInsideDismissTarget(
                bubbleCenterX = 120f,
                bubbleCenterY = 800f,
                screenWidthPx = 1080,
                screenHeightPx = 2400,
                bottomInsetPx = 72,
                dismissCenterOffsetFromBottomPx = 168f,
                hitRadiusPx = 160f,
            ),
        )
    }

    @Test
    fun computesResponsivePopupBoundsOnPhoneAndTabletAndRestoresSavedFractions() {
        val phone = FloatingPopupGeometry.computePopupBounds(1080, 2400, 3.0f, 84, 72)
        assertTrue(phone.widthPx in 900..1080)
        assertTrue(phone.heightPx in 1200..1900)
        assertTrue(phone.initialX >= 0)
        assertTrue(phone.initialY >= 84)

        val tablet = FloatingPopupGeometry.computePopupBounds(1600, 2560, 2.0f, 48, 48)
        assertEquals(880, tablet.widthPx) // capped at 440dp * 2
        assertEquals(1240, tablet.heightPx) // capped at 620dp * 2

        val restored = FloatingPopupGeometry.computePopupBounds(
            screenWidthPx = 1080,
            screenHeightPx = 2400,
            density = 3.0f,
            topInsetPx = 84,
            bottomInsetPx = 72,
            savedWidthFraction = 0.75f,
            savedHeightFraction = 0.50f,
            savedXFraction = 0.12f,
            savedYFraction = 0.15f,
        )
        assertEquals(810, restored.widthPx)
        assertEquals(1122, restored.heightPx)
        assertEquals(130, restored.initialX)
        assertEquals(360, restored.initialY)
    }

    @Test
    fun freeResizeAllFiveEdgesAnchorsOppositeSideAndClampsBounds() {
        val start = FloatingPopupBounds(widthPx = 840, heightPx = 1200, initialX = 120, initialY = 200)

        // 1. BOTTOM_RIGHT grows/shrinks both width and height while anchoring (initialX, initialY)
        val brShrink = FloatingPopupGeometry.applyResize(
            start, PopupResizeEdge.BOTTOM_RIGHT, dx = -100, dy = -250,
            screenWidthPx = 1080, screenHeightPx = 2400, density = 3.0f, topInsetPx = 84, bottomInsetPx = 72,
        )
        assertEquals(120, brShrink.initialX)
        assertEquals(200, brShrink.initialY)
        assertEquals(740, brShrink.widthPx)
        assertEquals(950, brShrink.heightPx)

        // 2. BOTTOM_LEFT anchors right edge (120 + 840 = 960) while growing height
        val blResize = FloatingPopupGeometry.applyResize(
            start, PopupResizeEdge.BOTTOM_LEFT, dx = -80, dy = 300,
            screenWidthPx = 1080, screenHeightPx = 2400, density = 3.0f, topInsetPx = 84, bottomInsetPx = 72,
        )
        assertEquals(40, blResize.initialX)
        assertEquals(920, blResize.widthPx)
        assertEquals(960, blResize.initialX + blResize.widthPx)
        assertEquals(1500, blResize.heightPx)

        // 3. BOTTOM resizes height only
        val bottomOnly = FloatingPopupGeometry.applyResize(
            start, PopupResizeEdge.BOTTOM, dx = 200, dy = 400,
            screenWidthPx = 1080, screenHeightPx = 2400, density = 3.0f, topInsetPx = 84, bottomInsetPx = 72,
        )
        assertEquals(840, bottomOnly.widthPx)
        assertEquals(1600, bottomOnly.heightPx)

        // 4. LEFT / RIGHT clamp strictly at min (240dp = 720px) and max screen width
        val minClamped = FloatingPopupGeometry.applyResize(
            start, PopupResizeEdge.RIGHT, dx = -500, dy = 0,
            screenWidthPx = 1080, screenHeightPx = 2400, density = 3.0f, topInsetPx = 84, bottomInsetPx = 72,
        )
        assertEquals(720, minClamped.widthPx)

        val maxClamped = FloatingPopupGeometry.applyResize(
            start, PopupResizeEdge.BOTTOM_RIGHT, dx = 9999, dy = 9999,
            screenWidthPx = 1080, screenHeightPx = 2400, density = 3.0f, topInsetPx = 84, bottomInsetPx = 72,
        )
        assertTrue(maxClamped.initialX + maxClamped.widthPx <= 1080)
        assertTrue(maxClamped.initialY + maxClamped.heightPx <= 2400 - 72)
    }
}
