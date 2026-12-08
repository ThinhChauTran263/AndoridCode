package dev.androidcode.app.data.ipc

import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.currentTime
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class AwaitConditionTest {

    @Test
    fun `returns true as soon as the probe confirms`() = runTest {
        var calls = 0
        val ok = awaitCondition(timeoutMs = 3_000, pollIntervalMs = 50) { ++calls >= 3 }
        assertTrue(ok)
        assertEquals(3, calls)
        assertEquals(100L, currentTime)
    }

    @Test
    fun `gives up after the timeout`() = runTest {
        val ok = awaitCondition(timeoutMs = 200, pollIntervalMs = 50) { false }
        assertFalse(ok)
        assertEquals(200L, currentTime)
    }

    @Test
    fun `stops immediately when the remote side is unreachable`() = runTest {
        var calls = 0
        val ok = awaitCondition(timeoutMs = 3_000, pollIntervalMs = 50) { calls++; null }
        assertFalse(ok)
        assertEquals(1, calls)
        assertEquals(0L, currentTime)
    }
}
