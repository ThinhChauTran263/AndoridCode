package dev.androidcode.app.core

import android.app.ActivityManager
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Build
import android.os.PowerManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/**
 * Monitors device thermal status, network reachability, and available RAM inside `:core`,
 * forwarding updates to `CoreNativeBridge.nativeNotifySystemState` so the Rust resource guard
 * throttles concurrency under thermal pressure or < 600 MB free memory.
 */
class SystemHealthMonitor(
    private val context: Context,
    private val scope: CoroutineScope,
    private val onStateChanged: (thermalStatus: Int, networkAvailable: Boolean, availMemMb: Int) -> Unit,
) {
    private val powerManager = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
    private val connectivityManager =
        context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
    private val activityManager =
        context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager

    private val currentThermal = AtomicInteger(0)
    private val currentNetwork = AtomicBoolean(true)
    private val currentMemMb = AtomicInteger(1024)

    private var thermalListener: Any? = null
    private var networkCallback: ConnectivityManager.NetworkCallback? = null
    private var memoryPollJob: Job? = null

    fun start() {
        currentNetwork.set(queryNetworkAvailable())
        currentMemMb.set(queryAvailableMemoryMb())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            currentThermal.set(powerManager?.currentThermalStatus ?: 0)
            val listener = PowerManager.OnThermalStatusChangedListener { status ->
                currentThermal.set(status)
                dispatchSnapshot()
            }
            thermalListener = listener
            runCatching { powerManager?.addThermalStatusListener(listener) }
        }

        val callback = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                currentNetwork.set(true)
                dispatchSnapshot()
            }

            override fun onLost(network: Network) {
                currentNetwork.set(queryNetworkAvailable())
                dispatchSnapshot()
            }

            override fun onCapabilitiesChanged(
                network: Network,
                networkCapabilities: NetworkCapabilities,
            ) {
                val hasInternet =
                    networkCapabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
                currentNetwork.set(hasInternet)
                dispatchSnapshot()
            }
        }
        networkCallback = callback
        runCatching { connectivityManager?.registerDefaultNetworkCallback(callback) }

        memoryPollJob = scope.launch {
            while (isActive) {
                val avail = queryAvailableMemoryMb()
                if (avail != currentMemMb.getAndSet(avail)) {
                    dispatchSnapshot()
                }
                delay(MEMORY_POLL_INTERVAL_MS)
            }
        }
        dispatchSnapshot()
    }

    fun stop() {
        memoryPollJob?.cancel()
        memoryPollJob = null

        networkCallback?.let { cb ->
            runCatching { connectivityManager?.unregisterNetworkCallback(cb) }
        }
        networkCallback = null

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val listener = thermalListener as? PowerManager.OnThermalStatusChangedListener
            if (listener != null) {
                runCatching { powerManager?.removeThermalStatusListener(listener) }
            }
        }
        thermalListener = null
    }

    private fun queryNetworkAvailable(): Boolean {
        val cm = connectivityManager ?: return true
        val active = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(active) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    private fun queryAvailableMemoryMb(): Int {
        val am = activityManager ?: return 1024
        val memInfo = ActivityManager.MemoryInfo()
        am.getMemoryInfo(memInfo)
        return (memInfo.availMem / (1024L * 1024L)).toInt().coerceAtLeast(0)
    }

    private fun dispatchSnapshot() {
        onStateChanged(currentThermal.get(), currentNetwork.get(), currentMemMb.get())
    }

    companion object {
        private const val MEMORY_POLL_INTERVAL_MS: Long = 15_000L
    }
}
