package dev.androidcode.app.termux

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Bundle
import android.util.Log
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import java.net.InetSocketAddress
import java.net.Socket
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * P4-03 live check (sideload debug only, NEVER play): drives the REAL Termux app installed on the
 * device through [TermuxRunCommandBridge]. No mocks. Host prerequisites (documented in the evidence
 * report): official Termux installed, `com.termux.permission.RUN_COMMAND` granted to this app,
 * `allow-external-apps = true` in Termux `termux.properties`, Termux bootstrap installed.
 */
@RunWith(AndroidJUnit4::class)
class TermuxRunCommandLiveTest {

    private val ctx: Context get() = InstrumentationRegistry.getInstrumentation().targetContext
    private val bridge get() = TermuxRunCommandBridge(ctx)
    private val prefix = TermuxRunCommandContract.DEFAULT_PREFIX

    private fun runAndWait(spec: TermuxRunCommandSpec, timeoutSec: Long = 90): Pair<TermuxDispatchResult, Bundle?> {
        val action = "dev.androidcode.app.test.TERMUX_RESULT_${System.nanoTime()}"
        val latch = CountDownLatch(1)
        val box = AtomicReference<Bundle?>(null)
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                box.set(i.extras)
                latch.countDown()
            }
        }
        val filter = IntentFilter(action)
        if (Build.VERSION.SDK_INT >= 33) {
            ctx.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            ctx.registerReceiver(receiver, filter)
        }
        try {
            val pi = PendingIntent.getBroadcast(
                ctx,
                0,
                Intent(action).setPackage(ctx.packageName),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
            )
            val sent = bridge.dispatch(spec, pi)
            if (sent != TermuxDispatchResult.Sent) return sent to null
            latch.await(timeoutSec, TimeUnit.SECONDS)
            return sent to box.get()
        } finally {
            ctx.unregisterReceiver(receiver)
        }
    }

    private fun resultOf(extras: Bundle?): Bundle? {
        extras?.keySet()?.forEach { Log.i(TAG, "extra key=$it") }
        val result = extras?.getBundle("result")
        result?.keySet()?.forEach { Log.i(TAG, "result key=$it value=${result.get(it)}") }
        return result
    }

    private fun sh(script: String) =
        TermuxRunCommandSpec(path = "$prefix/bin/sh", arguments = listOf("-c", script))

    @Before
    fun requireTermuxOnDevice() {
        // Device-bound check: skip (not fail) on devices without the official Termux installed.
        assumeTrue("Official Termux must be installed on the device", bridge.isTermuxInstalled())
    }

    @Test
    fun detectsTermuxAndPermission() {
        assertTrue("Termux must be detected as installed", bridge.isTermuxInstalled())
        assertTrue("RUN_COMMAND permission must be granted", bridge.hasRunCommandPermission())
        Log.i(TAG, "detection OK installed=true permission=granted")
    }

    @Test
    fun runCommandExecutesInRealTermux() {
        val (sent, extras) = runAndWait(sh("echo androidcode-live-ok; id -u"))
        assertEquals(TermuxDispatchResult.Sent, sent)
        assertNotNull("Termux must return a result bundle", extras)
        val result = resultOf(extras)
        assertNotNull("result bundle missing", result)
        val stdout = result!!.getString("stdout").orEmpty()
        assertTrue("stdout was: $stdout", stdout.contains("androidcode-live-ok"))
        assertEquals(0, result.getInt("exitCode", -1))
        Log.i(TAG, "RUN_COMMAND OK stdout=${stdout.trim().replace('\n', '|')}")
    }

    @Test
    fun startSshdOpensPort8022WithSshBanner() {
        val (sent, extras) = runAndWait(TermuxRunCommandSpec.startSshd(prefix))
        assertEquals(TermuxDispatchResult.Sent, sent)
        val result = resultOf(extras)
        assertNotNull("result bundle missing", result)
        assertEquals(0, result!!.getInt("exitCode", -1))
        var banner = ""
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(30)
        while (System.nanoTime() < deadline && !banner.startsWith("SSH-2.0")) {
            try {
                Socket().use { s ->
                    s.connect(InetSocketAddress("127.0.0.1", 8022), 1000)
                    s.soTimeout = 2000
                    banner = s.getInputStream().bufferedReader().readLine().orEmpty()
                }
            } catch (_: Exception) {
                Thread.sleep(500)
            }
        }
        Log.i(TAG, "sshd banner=$banner")
        assertTrue("banner was: $banner", banner.startsWith("SSH-2.0"))
    }

    private companion object {
        const val TAG = "P403Live"
    }
}
