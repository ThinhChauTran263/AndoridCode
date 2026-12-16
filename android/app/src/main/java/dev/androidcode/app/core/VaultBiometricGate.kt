package dev.androidcode.app.core

import android.app.KeyguardManager
import android.content.Context
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import androidx.core.content.ContextCompat
import org.json.JSONObject

/**
 * Hardware Biometric / Device Credential Gate for AndroidCode Zero-Trust Vault.
 *
 * Uses native Android [BiometricPrompt] (API 28+) with BIOMETRIC_STRONG | BIOMETRIC_WEAK |
 * DEVICE_CREDENTIAL (API 30+) or setDeviceCredentialAllowed (API 29) — zero extra dependencies.
 * Gracefully detects unsecured devices/emulators (no lock screen enrolled) so test devices never
 * deadlock, while reporting `deviceSecure = false` transparently to the Security panel & audit log.
 */
object VaultBiometricGate {

    data class HardwareSecurityStatus(
        val deviceSecure: Boolean,
        val biometricHardwareReady: Boolean,
        val summary: String,
    )

    fun inspectStatus(context: Context): HardwareSecurityStatus {
        val km = context.getSystemService(Context.KEYGUARD_SERVICE) as? KeyguardManager
        val deviceSecure = runCatching { km?.isDeviceSecure == true }.getOrDefault(false)
        val biometricReady = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            runCatching {
                val bm = context.getSystemService(BiometricManager::class.java)
                val res = bm?.canAuthenticate(
                    BiometricManager.Authenticators.BIOMETRIC_STRONG or
                        BiometricManager.Authenticators.BIOMETRIC_WEAK or
                        BiometricManager.Authenticators.DEVICE_CREDENTIAL,
                )
                res == BiometricManager.BIOMETRIC_SUCCESS
            }.getOrDefault(deviceSecure)
        } else {
            deviceSecure
        }
        val summary = when {
            biometricReady && deviceSecure -> "Hardware Keystore AES-256-GCM + Biometric/PIN lock active"
            deviceSecure -> "Hardware Keystore AES-256-GCM + Device PIN lock active"
            else -> "Hardware Keystore AES-256-GCM active (set a device PIN/Fingerprint in Android Settings to enable lock prompt)"
        }
        return HardwareSecurityStatus(
            deviceSecure = deviceSecure,
            biometricHardwareReady = biometricReady,
            summary = summary,
        )
    }

    fun inspectStatusJson(context: Context): String {
        val status = inspectStatus(context)
        return JSONObject()
            .put("deviceSecure", status.deviceSecure)
            .put("biometricHardwareReady", status.biometricHardwareReady)
            .put("summary", status.summary)
            .toString()
    }

    fun authenticate(
        context: Context,
        title: String,
        subtitle: String,
        onAuthenticated: (method: String, deviceSecure: Boolean) -> Unit,
        onDenied: (reason: String) -> Unit,
    ) {
        val status = inspectStatus(context)
        if (!status.deviceSecure) {
            // Device/emulator has no PIN, pattern, password, or biometric enrolled.
            // Allow completion with explicit `deviceSecure = false` telemetry instead of deadlocking.
            onAuthenticated("no_lock_screen_enrolled", false)
            return
        }

        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            onAuthenticated("legacy_api_fallback", true)
            return
        }

        val executor = ContextCompat.getMainExecutor(context)
        val cancelSignal = CancellationSignal()

        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult?) {
                val authType = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    when (result?.authenticationType) {
                        BiometricPrompt.AUTHENTICATION_RESULT_TYPE_BIOMETRIC -> "biometric"
                        BiometricPrompt.AUTHENTICATION_RESULT_TYPE_DEVICE_CREDENTIAL -> "device_credential"
                        else -> "verified"
                    }
                } else {
                    "biometric"
                }
                onAuthenticated(authType, true)
            }

            override fun onAuthenticationError(errorCode: Int, errString: CharSequence?) {
                if (errorCode == BiometricPrompt.BIOMETRIC_ERROR_NO_BIOMETRICS ||
                    errorCode == BiometricPrompt.BIOMETRIC_ERROR_NO_DEVICE_CREDENTIAL ||
                    errorCode == BiometricPrompt.BIOMETRIC_ERROR_HW_NOT_PRESENT
                ) {
                    onAuthenticated("hardware_unavailable_fallback", false)
                    return
                }
                onDenied(errString?.toString()?.takeIf { it.isNotBlank() } ?: "Authentication cancelled")
            }

            override fun onAuthenticationFailed() {
                // System prompt stays open for retry; do not prematurely fail.
            }
        }

        runCatching {
            val builder = BiometricPrompt.Builder(context)
                .setTitle(title.ifBlank { "Verify AndroidCode Vault" })
                .setSubtitle(subtitle.ifBlank { "Authenticate to decrypt sensitive Vault entry" })

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                builder.setAllowedAuthenticators(
                    BiometricManager.Authenticators.BIOMETRIC_STRONG or
                        BiometricManager.Authenticators.BIOMETRIC_WEAK or
                        BiometricManager.Authenticators.DEVICE_CREDENTIAL,
                )
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                @Suppress("DEPRECATION")
                builder.setDeviceCredentialAllowed(true)
            } else {
                builder.setNegativeButton("Cancel", executor) { _, _ ->
                    onDenied("Authentication cancelled")
                }
            }

            builder.build().authenticate(cancelSignal, executor, callback)
        }.onFailure { err ->
            onDenied(err.message ?: "Unable to launch biometric prompt")
        }
    }
}
