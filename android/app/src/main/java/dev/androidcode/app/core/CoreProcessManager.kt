package dev.androidcode.app.core

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.system.Os
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import dev.androidcode.app.BuildConfig
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.io.File
import java.net.InetSocketAddress
import java.net.Socket

/**
 * Loopback authenticated WebSocket endpoint exposed by the Rust `ac-zcode-bridge` server
 * once the embedded `:core` daemon starts.
 */
data class WsBridgeEndpoint(
    val port: Int,
    val token: String,
    val host: String = DEFAULT_WS_HOST,
) {
    val isValid: Boolean
        get() = port in 1..65535 && token.isNotBlank() && isLoopbackHost(host)

    companion object {
        const val DEFAULT_WS_HOST: String = "127.0.0.1"

        fun isLoopbackHost(host: String): Boolean {
            val normalized = host.trim().lowercase()
            return normalized == "127.0.0.1" || normalized == "localhost"
        }
    }
}

/**
 * Coordinates `:core` native runtime lifecycle and publishes the authenticated loopback
 * WebSocket bridge endpoint ([wsBridgeEndpoint]) safely across the `:core` and `:ui`
 * Android processes via owner-only (`0600`) descriptor files inside `filesDir/run/`.
 */
object CoreProcessManager {

    private const val WS_BRIDGE_FILE_NAME: String = "ws-bridge.json"
    private const val WS_BRIDGE_TEMP_FILE_NAME: String = "ws-bridge.json.tmp"
    private const val WS_BRIDGE_KEYSTORE_REF: String = "__ac_v21_3_ws_bridge_endpoint"
    private const val WS_PROBE_TIMEOUT_MS: Int = 500
    private const val WS_UNREACHABLE_CONFIRM_DELAY_MS: Long = 350L
    private const val WS_UNREACHABLE_CLEAR_THRESHOLD: Int = 2
    private const val WS_POLL_CONNECTING_MS: Long = 150L
    private const val WS_POLL_CONNECTED_MS: Long = 3_000L
    val ACTION_WS_BRIDGE_READY: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_WS_BRIDGE_READY"
    val ACTION_WS_BRIDGE_CLEARED: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_WS_BRIDGE_CLEARED"

    private val _wsBridgeEndpoint = MutableStateFlow<WsBridgeEndpoint?>(null)
    val wsBridgeEndpoint: StateFlow<WsBridgeEndpoint?> = _wsBridgeEndpoint.asStateFlow()

    /**
     * Boots the native `:core` runtime inside `CoreForegroundService` (`android:process=":core"`)
     * and publishes the loopback WebSocket bridge endpoint once startup succeeds.
     */
    fun startCore(context: Context, socketPath: String): Int {
        val result = CoreNativeBridge.safeStartCore(
            filesDir = context.filesDir.absolutePath,
            cacheDir = context.cacheDir.absolutePath,
            nativeLibDir = context.applicationInfo.nativeLibraryDir,
            socketPath = socketPath,
            appId = context.packageName,
        )
        if (result == CoreNativeBridge.RESULT_OK || result == CoreNativeBridge.RESULT_ALREADY_RUNNING) {
            publishWsBridgeFromNative(context)
        }
        return result
    }

    /**
     * Stops the native `:core` runtime and removes any persisted loopback endpoint descriptor.
     */
    fun stopCore(context: Context) {
        CoreNativeBridge.safeStopCore()
        clearWsBridgeEndpoint(context)
    }

    /**
     * Queries JNI `nativeGetWsBridgePort()` / `nativeGetWsBridgeToken()` after `startCore`
     * succeeds, updates [wsBridgeEndpoint], persists an owner-only (`0600`) descriptor in
     * `filesDir/run/ws-bridge.json`, and notifies the `:ui` process via package-scoped broadcast.
     */
    fun publishWsBridgeFromNative(context: Context): WsBridgeEndpoint? {
        val port = CoreNativeBridge.safeGetWsBridgePort()
        val token = CoreNativeBridge.safeGetWsBridgeToken().trim()
        val candidate = WsBridgeEndpoint(port = port, token = token)
        if (!candidate.isValid) {
            return null
        }
        _wsBridgeEndpoint.value = candidate
        writeEndpointFile(context, candidate)
        runCatching {
            val intent = Intent(ACTION_WS_BRIDGE_READY).setPackage(context.packageName)
            context.sendBroadcast(intent)
        }
        return candidate
    }

    fun clearWsBridgeEndpoint(context: Context) {
        _wsBridgeEndpoint.value = null
        runCatching {
            KeystoreSecretStore(context.applicationContext).deleteSecret(WS_BRIDGE_KEYSTORE_REF)
            wsBridgeFile(context).delete()
            File(runDir(context), WS_BRIDGE_TEMP_FILE_NAME).delete()
        }
        runCatching {
            val intent = Intent(ACTION_WS_BRIDGE_CLEARED).setPackage(context.packageName)
            context.sendBroadcast(intent)
        }
    }

    /**
     * Resolves the current loopback WS bridge endpoint either directly from native JNI
     * (when running in-process) or from the owner-only `filesDir/run/ws-bridge.json` file
     * written by `CoreForegroundService` (`:core`).
     *
     * When [verifyReachable] is true (default), descriptors read from disk are probed over
     * loopback TCP (`127.0.0.1:<port>`) so a stale `ws-bridge.json` left behind after an OS
     * SIGKILL/force-stop never mounts a WebView against a dead port only to tear it down
     * milliseconds later when `:core` publishes a fresh ephemeral port.
     */
    fun refreshWsBridgeEndpoint(
        context: Context,
        verifyReachable: Boolean = true,
    ): WsBridgeEndpoint? {
        val nativePort = CoreNativeBridge.safeGetWsBridgePort()
        val nativeToken = CoreNativeBridge.safeGetWsBridgeToken().trim()
        val nativeEndpoint = WsBridgeEndpoint(port = nativePort, token = nativeToken).takeIf { it.isValid }
        val fileEndpoint = if (nativeEndpoint == null) {
            readEndpointFile(context)?.takeIf { !verifyReachable || isEndpointReachable(it) }
        } else {
            null
        }
        val resolved = nativeEndpoint ?: fileEndpoint
        if (_wsBridgeEndpoint.value != resolved) {
            _wsBridgeEndpoint.value = resolved
        }
        return resolved
    }

    /**
     * Lightweight loopback TCP probe verifying that the `:core` `ac-zcode-bridge` listener
     * recorded in `ws-bridge.json` is actually accepting connections. Must be called off the
     * main thread (takes <1 ms on loopback).
     */
    fun isEndpointReachable(
        endpoint: WsBridgeEndpoint,
        timeoutMs: Int = WS_PROBE_TIMEOUT_MS,
    ): Boolean {
        if (!endpoint.isValid) return false
        return runCatching {
            Socket().use { sock ->
                sock.connect(InetSocketAddress(endpoint.host, endpoint.port), timeoutMs.coerceAtLeast(10))
                true
            }
        }.getOrDefault(false)
    }

    /**
     * Pure hysteresis helper deciding whether an already-active loopback endpoint should be
     * cleared after [consecutiveFailures] failed reachability probes. Requiring at least
     * [threshold] consecutive failures prevents a single slow CPU wake-up tick (e.g. exiting
     * Doze / screen-off) from tearing down and recreating the live WebView.
     */
    internal fun shouldClearActiveEndpointAfterProbeFailure(
        consecutiveFailures: Int,
        threshold: Int = WS_UNREACHABLE_CLEAR_THRESHOLD,
    ): Boolean = consecutiveFailures >= threshold.coerceAtLeast(1)

    /**
     * Immediately verifies `:core` loopback WS reachability off the main thread when the UI
     * returns to the foreground (`onStart` / screen unlock) and restarts `CoreForegroundService`
     * if `:core` was stopped by the user or evicted by the OS while backgrounded.
     */
    fun verifyOrRestartOnForeground(context: Context, scope: CoroutineScope): Job {
        val appContext = context.applicationContext
        return scope.launch(Dispatchers.IO) {
            val resolved = refreshWsBridgeEndpoint(appContext, verifyReachable = true)
            if (resolved == null) {
                CoreForegroundService.startForForegroundUi(appContext)
            }
        }
    }

    /**
     * Begins lifecycle-aware observation of WS bridge endpoint publication inside `:ui`.
     * Polling runs only while [lifecycleOwner] is at least `STARTED` (so screen-off / Doze
     * never wastes wakeups or spuriously tears down the WebView) and immediately re-verifies
     * the endpoint upon returning to foreground.
     */
    fun observeWsBridgeEndpoint(context: Context, lifecycleOwner: LifecycleOwner): () -> Unit {
        val appContext = context.applicationContext
        val scope = lifecycleOwner.lifecycleScope
        val receiver = registerBridgeBroadcastReceiver(appContext, scope)

        val pollJob: Job = scope.launch(Dispatchers.IO) {
            lifecycleOwner.lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
                runPollingLoop(appContext)
            }
        }

        return {
            pollJob.cancel()
            runCatching { appContext.unregisterReceiver(receiver) }
        }
    }

    /**
     * Begins observing WS bridge endpoint publication from `:core` inside the `:ui` process.
     * Returns a disposer callback that must be called when the hosting component stops/destroys.
     */
    fun observeWsBridgeEndpoint(context: Context, scope: CoroutineScope): () -> Unit {
        val appContext = context.applicationContext
        val receiver = registerBridgeBroadcastReceiver(appContext, scope)

        val pollJob: Job = scope.launch(Dispatchers.IO) {
            runPollingLoop(appContext)
        }

        return {
            pollJob.cancel()
            runCatching { appContext.unregisterReceiver(receiver) }
        }
    }

    private fun registerBridgeBroadcastReceiver(
        appContext: Context,
        scope: CoroutineScope,
    ): BroadcastReceiver {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context?, intent: Intent?) {
                when (intent?.action) {
                    ACTION_WS_BRIDGE_READY -> {
                        scope.launch(Dispatchers.IO) {
                            refreshWsBridgeEndpoint(appContext)
                        }
                    }
                    ACTION_WS_BRIDGE_CLEARED -> _wsBridgeEndpoint.value = null
                }
            }
        }
        val filter = IntentFilter().apply {
            addAction(ACTION_WS_BRIDGE_READY)
            addAction(ACTION_WS_BRIDGE_CLEARED)
        }
        runCatching {
            ContextCompat.registerReceiver(
                appContext,
                receiver,
                filter,
                ContextCompat.RECEIVER_NOT_EXPORTED,
            )
        }
        return receiver
    }

    private suspend fun runPollingLoop(appContext: Context) {
        var consecutiveProbeFailures = 0
        while (kotlinx.coroutines.currentCoroutineContext().isActive) {
            val previous = _wsBridgeEndpoint.value
            val nativePort = CoreNativeBridge.safeGetWsBridgePort()
            val nativeToken = CoreNativeBridge.safeGetWsBridgeToken().trim()
            val nativeEndpoint = WsBridgeEndpoint(port = nativePort, token = nativeToken).takeIf { it.isValid }
            val diskEndpoint = if (nativeEndpoint == null) readEndpointFile(appContext) else null

            val candidate = nativeEndpoint ?: diskEndpoint
            val resolved: WsBridgeEndpoint? = when {
                nativeEndpoint != null -> {
                    consecutiveProbeFailures = 0
                    nativeEndpoint
                }
                diskEndpoint == null -> {
                    consecutiveProbeFailures = 0
                    null
                }
                isEndpointReachable(diskEndpoint) -> {
                    consecutiveProbeFailures = 0
                    diskEndpoint
                }
                previous != null && previous == diskEndpoint -> {
                    consecutiveProbeFailures += 1
                    if (shouldClearActiveEndpointAfterProbeFailure(consecutiveProbeFailures)) {
                        consecutiveProbeFailures = 0
                        null
                    } else {
                        delay(WS_UNREACHABLE_CONFIRM_DELAY_MS)
                        continue
                    }
                }
                else -> {
                    consecutiveProbeFailures = 0
                    null
                }
            }

            if (_wsBridgeEndpoint.value != resolved) {
                _wsBridgeEndpoint.value = resolved
            }
            val nextDelay = if (candidate == null || resolved == null) {
                WS_POLL_CONNECTING_MS
            } else {
                WS_POLL_CONNECTED_MS
            }
            delay(nextDelay)
        }
    }

    fun runDir(context: Context): File = File(context.filesDir, CoreForegroundService.RUN_DIR_NAME)

    fun wsBridgeFile(context: Context): File = File(runDir(context), WS_BRIDGE_FILE_NAME)

    private fun writeEndpointFile(context: Context, endpoint: WsBridgeEndpoint) {
        runCatching {
            // V21.3 H1: Seal loopback WS bridge port+token inside AndroidKeyStore so
            // seccomp-sandboxed same-UID shell children (blocked from Binder) cannot read it.
            val chars = serializeEndpointJson(endpoint).toCharArray()
            KeystoreSecretStore(context.applicationContext).putSecret(WS_BRIDGE_KEYSTORE_REF, chars)
            // Always remove any legacy plaintext ws-bridge.json / tmp files from files/run/
            wsBridgeFile(context).delete()
            File(runDir(context), WS_BRIDGE_TEMP_FILE_NAME).delete()
        }
    }

    private fun readEndpointFile(context: Context): WsBridgeEndpoint? {
        runCatching {
            // Remove any stale plaintext ws-bridge.json left from older builds
            val legacy = wsBridgeFile(context)
            if (legacy.exists()) legacy.delete()
        }
        return runCatching {
            var resolved: WsBridgeEndpoint? = null
            KeystoreSecretStore(context.applicationContext).withDecryptedSecretBytes(WS_BRIDGE_KEYSTORE_REF) { bytes ->
                resolved = parseEndpointJson(String(bytes, Charsets.UTF_8))
                0
            }
            resolved
        }.getOrNull()
    }

    /**
     * Pure JSON serializer for the loopback WS bridge descriptor (unit-testable without Android).
     */
    fun serializeEndpointJson(endpoint: WsBridgeEndpoint): String {
        val escapedHost = escapeJsonString(endpoint.host)
        val escapedToken = escapeJsonString(endpoint.token)
        return "{\"host\":\"$escapedHost\",\"port\":${endpoint.port},\"token\":\"$escapedToken\"}"
    }

    /**
     * Pure JSON parser for the loopback WS bridge descriptor, rejecting non-loopback hosts,
     * invalid ports, or blank tokens. Works identically on Android and JVM unit tests.
     */
    fun parseEndpointJson(raw: String): WsBridgeEndpoint? {
        val trimmed = raw.trim()
        if (!trimmed.startsWith("{") || !trimmed.endsWith("}")) return null
        val portMatch = Regex("\"port\"\\s*:\\s*(\\d+)").find(trimmed) ?: return null
        val tokenMatch = Regex("\"token\"\\s*:\\s*\"((?:\\\\.|[^\"\\\\])*)\"").find(trimmed) ?: return null
        val hostMatch = Regex("\"host\"\\s*:\\s*\"((?:\\\\.|[^\"\\\\])*)\"").find(trimmed)
        val port = portMatch.groupValues[1].toIntOrNull() ?: return null
        val token = unescapeJsonString(tokenMatch.groupValues[1]).trim()
        val host = hostMatch?.groupValues?.get(1)?.let(::unescapeJsonString)?.trim()
            ?.ifEmpty { WsBridgeEndpoint.DEFAULT_WS_HOST }
            ?: WsBridgeEndpoint.DEFAULT_WS_HOST
        return WsBridgeEndpoint(port = port, token = token, host = host).takeIf { it.isValid }
    }

    internal fun setWsBridgeEndpointForTest(endpoint: WsBridgeEndpoint?) {
        _wsBridgeEndpoint.value = endpoint?.takeIf { it.isValid }
    }

    private fun escapeJsonString(value: String): String = buildString(value.length + 8) {
        for (ch in value) {
            when (ch) {
                '\\' -> append("\\\\")
                '"' -> append("\\\"")
                '\n' -> append("\\n")
                '\r' -> append("\\r")
                '\t' -> append("\\t")
                else -> append(ch)
            }
        }
    }

    private fun unescapeJsonString(value: String): String = buildString(value.length) {
        var i = 0
        while (i < value.length) {
            val ch = value[i]
            if (ch == '\\' && i + 1 < value.length) {
                when (val next = value[i + 1]) {
                    '\\' -> append('\\')
                    '"' -> append('"')
                    'n' -> append('\n')
                    'r' -> append('\r')
                    't' -> append('\t')
                    else -> append(next)
                }
                i += 2
            } else {
                append(ch)
                i++
            }
        }
    }
}
