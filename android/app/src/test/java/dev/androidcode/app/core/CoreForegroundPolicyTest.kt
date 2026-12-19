package dev.androidcode.app.core

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CoreForegroundPolicyTest {

    @Test
    fun attemptsPromotionOnlyBeforePromotedOrTimedOut() {
        assertTrue(CoreForegroundPolicy.shouldAttemptForegroundPromotion(alreadyPromoted = false, fgsTimedOut = false))
        assertFalse(CoreForegroundPolicy.shouldAttemptForegroundPromotion(alreadyPromoted = true, fgsTimedOut = false))
        assertFalse(CoreForegroundPolicy.shouldAttemptForegroundPromotion(alreadyPromoted = false, fgsTimedOut = true))
        assertFalse(CoreForegroundPolicy.shouldAttemptForegroundPromotion(alreadyPromoted = true, fgsTimedOut = true))
    }

    @Test
    fun stopsOnPromotionFailureOnlyWhenBackgroundAndUnbound() {
        // Background startForegroundService() with no bound Activity must stopSelf to satisfy Android O+/15 FGS contract.
        assertTrue(CoreForegroundPolicy.shouldStopOnPromotionFailure(requireForeground = true, uiBoundCount = 0))
        // Foreground UI startService() (requireForeground = false) must NOT abort when Android 15 6h dataSync quota is exhausted.
        assertFalse(CoreForegroundPolicy.shouldStopOnPromotionFailure(requireForeground = false, uiBoundCount = 0))
        // Active bound MainActivity keeps :core alive at foreground importance even without FGS promotion.
        assertFalse(CoreForegroundPolicy.shouldStopOnPromotionFailure(requireForeground = true, uiBoundCount = 1))
        assertFalse(CoreForegroundPolicy.shouldStopOnPromotionFailure(requireForeground = false, uiBoundCount = 1))
    }

    @Test
    fun bootsRuntimeWhenPromotedOrForegroundOrBound() {
        assertTrue(CoreForegroundPolicy.shouldBootRuntime(promotionSucceeded = true, requireForeground = true, uiBoundCount = 0))
        assertTrue(CoreForegroundPolicy.shouldBootRuntime(promotionSucceeded = false, requireForeground = false, uiBoundCount = 0))
        assertTrue(CoreForegroundPolicy.shouldBootRuntime(promotionSucceeded = false, requireForeground = true, uiBoundCount = 1))
        assertFalse(CoreForegroundPolicy.shouldBootRuntime(promotionSucceeded = false, requireForeground = true, uiBoundCount = 0))
    }
}
