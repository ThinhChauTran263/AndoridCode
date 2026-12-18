package dev.androidcode.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * C14 / P4-01: the real Android user id handed to the daemon pack installer (packs are built for
 * `/data/data/<app>/files/usr`, so only user 0 may install). Android derives the user from the app uid:
 * `uid / 100000` (PER_USER_RANGE).
 */
class AndroidUserIdTest {
    @Test
    fun primaryUserUidMapsToUserZero() {
        assertEquals(0, AndroidUserId.fromUid(10_123))
        assertFalse(AndroidUserId.isSecondary(0))
    }

    @Test
    fun secondaryUserAndWorkProfileUidsMapToTheirUserId() {
        assertEquals(10, AndroidUserId.fromUid(1_010_123))
        assertEquals(11, AndroidUserId.fromUid(1_110_456))
        assertTrue(AndroidUserId.isSecondary(10))
    }

    @Test
    fun envNameMatchesTheDaemonVariable() {
        assertEquals("ANDROIDCODE_ANDROID_USER_ID", AndroidUserId.ENV_NAME)
    }

    @Test
    fun exportWritesTheIdOnceAndReportsTheValue() {
        val written = mutableMapOf<String, String>()
        val id = AndroidUserId.export(uid = 1_010_123) { k, v -> written[k] = v }
        assertEquals(10, id)
        assertEquals(mapOf("ANDROIDCODE_ANDROID_USER_ID" to "10"), written)
    }

    @Test
    fun secondaryWarningIsShownOnlyForASecondaryUser() {
        assertNull(AndroidUserId.packWarning(0))
        val msg = AndroidUserId.packWarning(10)
        assertTrue(msg != null && msg.contains("10"))
    }
}
