package dev.androidcode.app.core

import java.util.concurrent.atomic.AtomicBoolean

/**
 * Thin JNI lifecycle bridge loaded exclusively inside `CoreForegroundService` (`android:process=":core"`).
 * Exposes the exact 6 native entrypoints defined in `contracts/ipc-protocol.md` while safely
 * reporting load state when running on JVM unit tests or without compiled `.so` artifacts.
 */
object CoreNativeBridge {
    private val attemptedLoad = AtomicBoolean(false)

    @Volatile
    var isNativeLoaded: Boolean = false
        private set

    @Volatile
    var lastLoadError: String? = null
        private set

    fun ensureLoaded(): Boolean {
        if (attemptedLoad.compareAndSet(false, true)) {
            try {
                System.loadLibrary("androidcode")
                isNativeLoaded = true
                lastLoadError = null
            } catch (err: UnsatisfiedLinkError) {
                isNativeLoaded = false
                lastLoadError = err.message ?: "libandroidcode.so unavailable"
            } catch (err: SecurityException) {
                isNativeLoaded = false
                lastLoadError = err.message ?: "SecurityException loading libandroidcode.so"
            }
        }
        return isNativeLoaded
    }

    external fun nativeStartCore(
        filesDir: String,
        cacheDir: String,
        nativeLibDir: String,
        socketPath: String,
        appId: String,
    ): Int

    external fun nativeStopCore()

    external fun nativePushCaCertsDer(certsDer: Array<ByteArray>): Int

    external fun nativePutSecret(credentialRef: String, secretUtf8: ByteArray): Int

    external fun nativeDeleteSecret(credentialRef: String): Int

    external fun nativeSetVaultPolicyPublicKeys(
        authPubKey65: ByteArray?,
        raisePubKey65: ByteArray?,
        authKeyPerUseEnforced: Boolean,
    ): Int

    external fun nativeNotifySystemState(
        thermalStatus: Int,
        isNetworkAvailable: Boolean,
        availMemMb: Int,
    )

    external fun nativeGetWsBridgePort(): Int

    external fun nativeGetWsBridgeToken(): String

    external fun nativePollNotificationEvent(timeoutMs: Int): String

    external fun nativeRespondInteraction(
        sessionId: String,
        interactionId: String,
        kind: String,
        optionId: String,
        freeText: String,
    ): Boolean

    external fun nativeGetActiveAgentCount(): Int

    external fun nativeAttachDeviceBridge(host: Any, isSideload: Boolean): Boolean

    external fun nativeSyncConnectors()

    fun safeStartCore(
        filesDir: String,
        cacheDir: String,
        nativeLibDir: String,
        socketPath: String,
        appId: String,
    ): Int {
        if (!ensureLoaded()) return RESULT_NATIVE_UNAVAILABLE
        return try {
            nativeStartCore(filesDir, cacheDir, nativeLibDir, socketPath, appId)
        } catch (err: UnsatisfiedLinkError) {
            lastLoadError = err.message
            isNativeLoaded = false
            RESULT_NATIVE_UNAVAILABLE
        }
    }

    fun safeStopCore() {
        if (!isNativeLoaded) return
        try {
            nativeStopCore()
        } catch (_: UnsatisfiedLinkError) {
            isNativeLoaded = false
        }
    }

    fun safePushCaCertsDer(certsDer: Array<ByteArray>): Int {
        if (!isNativeLoaded) return RESULT_NATIVE_UNAVAILABLE
        return try {
            nativePushCaCertsDer(certsDer)
        } catch (_: UnsatisfiedLinkError) {
            RESULT_NATIVE_UNAVAILABLE
        }
    }

    fun safePutSecret(credentialRef: String, secretUtf8: ByteArray): Int {
        if (!isNativeLoaded) {
            secretUtf8.fill(0)
            return RESULT_NATIVE_UNAVAILABLE
        }
        return try {
            nativePutSecret(credentialRef, secretUtf8)
        } catch (_: UnsatisfiedLinkError) {
            RESULT_NATIVE_UNAVAILABLE
        } finally {
            secretUtf8.fill(0)
        }
    }

    fun safeDeleteSecret(credentialRef: String): Int {
        if (!isNativeLoaded) return RESULT_NATIVE_UNAVAILABLE
        return try {
            nativeDeleteSecret(credentialRef)
        } catch (_: UnsatisfiedLinkError) {
            RESULT_NATIVE_UNAVAILABLE
        }
    }

    fun safeSetVaultPolicyPublicKeys(
        authPubKey65: ByteArray?,
        raisePubKey65: ByteArray?,
        authKeyPerUseEnforced: Boolean,
    ): Int {
        if (!isNativeLoaded) return RESULT_NATIVE_UNAVAILABLE
        return try {
            nativeSetVaultPolicyPublicKeys(authPubKey65, raisePubKey65, authKeyPerUseEnforced)
        } catch (_: UnsatisfiedLinkError) {
            RESULT_NATIVE_UNAVAILABLE
        }
    }

    fun safeNotifySystemState(
        thermalStatus: Int,
        isNetworkAvailable: Boolean,
        availMemMb: Int,
    ) {
        if (!isNativeLoaded) return
        try {
            nativeNotifySystemState(thermalStatus, isNetworkAvailable, availMemMb)
        } catch (_: UnsatisfiedLinkError) {
            // Ignored when native bridge is not loaded
        }
    }

    fun safeGetWsBridgePort(): Int {
        if (!isNativeLoaded) return 0
        return try {
            nativeGetWsBridgePort()
        } catch (_: UnsatisfiedLinkError) {
            0
        }
    }

    fun safeGetWsBridgeToken(): String {
        if (!isNativeLoaded) return ""
        return try {
            nativeGetWsBridgeToken().orEmpty()
        } catch (_: UnsatisfiedLinkError) {
            ""
        }
    }

    fun safePollNotificationEvent(timeoutMs: Int = 1_000): String {
        if (!isNativeLoaded) return ""
        return try {
            nativePollNotificationEvent(timeoutMs).orEmpty()
        } catch (_: UnsatisfiedLinkError) {
            ""
        }
    }

    fun safeRespondInteraction(
        sessionId: String,
        interactionId: String,
        kind: String,
        optionId: String,
        freeText: String = "",
    ): Boolean {
        if (!isNativeLoaded) return false
        return try {
            nativeRespondInteraction(sessionId, interactionId, kind, optionId, freeText)
        } catch (_: UnsatisfiedLinkError) {
            false
        }
    }

    fun safeGetActiveAgentCount(): Int {
        if (!isNativeLoaded) return 0
        return try {
            nativeGetActiveAgentCount().coerceAtLeast(0)
        } catch (_: UnsatisfiedLinkError) {
            0
        }
    }

    fun safeAttachDeviceBridge(host: Any, isSideload: Boolean): Boolean {
        if (!isNativeLoaded) return false
        return try {
            nativeAttachDeviceBridge(host, isSideload)
        } catch (_: UnsatisfiedLinkError) {
            false
        }
    }

    fun safeSyncConnectors() {
        if (!isNativeLoaded) return
        try {
            nativeSyncConnectors()
        } catch (_: UnsatisfiedLinkError) {
            // Ignored when native bridge is not loaded
        }
    }

    const val RESULT_OK: Int = 0
    const val RESULT_ALREADY_RUNNING: Int = -1
    const val RESULT_NATIVE_UNAVAILABLE: Int = -100
}
