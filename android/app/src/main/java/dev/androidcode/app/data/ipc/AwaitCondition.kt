package dev.androidcode.app.data.ipc

import kotlinx.coroutines.delay

/**
 * Polls [probe] until it reports `true` or [timeoutMs] elapses.
 * A `null` probe result means the remote side is unreachable, so waiting stops early.
 */
internal suspend fun awaitCondition(
    timeoutMs: Long,
    pollIntervalMs: Long,
    probe: suspend () -> Boolean?,
): Boolean {
    var waitedMs = 0L
    while (true) {
        val result = probe() ?: return false
        if (result) return true
        if (waitedMs >= timeoutMs) return false
        delay(pollIntervalMs)
        waitedMs += pollIntervalMs
    }
}
