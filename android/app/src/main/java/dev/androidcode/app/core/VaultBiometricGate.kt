package dev.androidcode.app.core

import android.app.KeyguardManager
import android.content.Context
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import androidx.core.content.ContextCompat
import org.json.JSONObject
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory

/**
 * WS8: Hardware Biometric / Device Credential Gate & Honest Keystore Posture (RT-24, RT-25).
 *
 * - Inspects actual Android Keystore [KeyInfo.getSecurityLevel] (StrongBox / TEE / Software)
 *   so emulators honestly report `Software-backed` instead of claiming hardware backing.
 * - On secured devices (`isDeviceSecure == true`), binds [BiometricPrompt] to a Keystore
 *   [BiometricPrompt.CryptoObject] (`setUserAuthenticationParameters(0, BIOMETRIC_STRONG | DEVICE_CREDENTIAL)`,
 *   `setInvalidatedByBiometricEnrollment(true)`).
 */
object VaultBiometricGate {
    private const val ANDROID_KEYSTORE = "AndroidKeyStore"
    private const val BIO_CIPHER_KEY_ALIAS = "dev.androidcode.app.vault.biometric.aes256gcm"

    data class HardwareSecurityStatus(
        val deviceSecure: Boolean,
        val biometricHardwareReady: Boolean,
        val securityLevel: String,
        val isHardwareBacked: Boolean,
        val summary: String,
    )

    private fun inspectActualKeySecurityLevel(context: Context): String {
        val storeLevel = runCatching {
            KeystoreSecretStore(context.applicationContext).inspectKeySecurityLevel()
        }.getOrDefault("Software")
        if (storeLevel != "Software") return storeLevel

        // Double-check directly via KeyInfo on the default Keystore AES key
        return runCatching {
            val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
            val key = ks.getKey("dev.androidcode.app.secrets.aes256gcm", null) as? SecretKey
                ?: return@runCatching "Software"
            val factory = SecretKeyFactory.getInstance(key.algorithm, ANDROID_KEYSTORE)
            val info = factory.getKeySpec(key, KeyInfo::class.java) as KeyInfo
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                when (info.securityLevel) {
                    KeyProperties.SECURITY_LEVEL_STRONGBOX -> "StrongBox"
                    KeyProperties.SECURITY_LEVEL_TRUSTED_ENVIRONMENT -> "TEE"
                    else -> "Software"
                }
            } else {
                @Suppress("DEPRECATION")
                if (info.isInsideSecureHardware) "TEE" else "Software"
            }
        }.getOrDefault("Software")
    }

    fun inspectStatus(context: Context): HardwareSecurityStatus {
        val km = context.getSystemService(Context.KEYGUARD_SERVICE) as? KeyguardManager
        val deviceSecure = runCatching { km?.isDeviceSecure == true }.getOrDefault(false)
        val biometricReady = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            runCatching {
                val bm = context.getSystemService(BiometricManager::class.java)
                val res = bm?.canAuthenticate(
                    BiometricManager.Authenticators.BIOMETRIC_STRONG or
                        BiometricManager.Authenticators.DEVICE_CREDENTIAL,
                )
                res == BiometricManager.BIOMETRIC_SUCCESS
            }.getOrDefault(deviceSecure)
        } else {
            deviceSecure
        }

        val securityLevel = inspectActualKeySecurityLevel(context)
        val isHardwareBacked = securityLevel == "StrongBox" || securityLevel == "TEE"
        val tierLabel = when (securityLevel) {
            "StrongBox" -> "StrongBox Hardware Keystore (AES-256-GCM)"
            "TEE" -> "TEE Hardware Keystore (AES-256-GCM)"
            else -> "Software-backed Keystore (AES-256-GCM)"
        }
        val summary = when {
            isHardwareBacked && biometricReady && deviceSecure ->
                "$tierLabel + Biometric/PIN CryptoObject lock active"
            isHardwareBacked && deviceSecure ->
                "$tierLabel + Device PIN lock active"
            isHardwareBacked ->
                "$tierLabel (set a device PIN/Fingerprint in Android Settings to enable biometric lock)"
            deviceSecure ->
                "$tierLabel + Device PIN active (emulator/software keymaster — verify TEE/StrongBox on physical device)"
            else ->
                "$tierLabel (emulator/no secure hardware; set device PIN/Fingerprint on physical device for TEE/StrongBox)"
        }
        return HardwareSecurityStatus(
            deviceSecure = deviceSecure,
            biometricHardwareReady = biometricReady,
            securityLevel = securityLevel,
            isHardwareBacked = isHardwareBacked,
            summary = summary,
        )
    }

    fun inspectStatusJson(context: Context): String {
        val status = inspectStatus(context)
        return JSONObject()
            .put("deviceSecure", status.deviceSecure)
            .put("biometricHardwareReady", status.biometricHardwareReady)
            .put("securityLevel", status.securityLevel)
            .put("isHardwareBacked", status.isHardwareBacked)
            .put("summary", status.summary)
            .toString()
    }

    private fun initBiometricCipher(): Cipher? {
        return runCatching {
            val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
            val existing = runCatching { ks.getKey(BIO_CIPHER_KEY_ALIAS, null) as? SecretKey }.getOrNull()
            val key = existing ?: run {
                fun create(strongBox: Boolean): SecretKey {
                    val kg = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
                    val b = KeyGenParameterSpec.Builder(
                        BIO_CIPHER_KEY_ALIAS,
                        KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
                    )
                        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                        .setKeySize(256)
                        .setUserAuthenticationRequired(true)
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                        b.setUserAuthenticationParameters(
                            0,
                            KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL,
                        )
                    }
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                        b.setInvalidatedByBiometricEnrollment(true)
                    }
                    if (strongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                        b.setIsStrongBoxBacked(true)
                    }
                    kg.init(b.build())
                    return kg.generateKey()
                }
                try {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) create(true) else create(false)
                } catch (_: StrongBoxUnavailableException) {
                    create(false)
                } catch (_: Throwable) {
                    create(false)
                }
            }
            Cipher.getInstance("AES/GCM/NoPadding").apply {
                init(Cipher.ENCRYPT_MODE, key)
            }
        }.getOrNull()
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
            onDenied("Device PIN or biometric lock screen is required for sensitive Vault actions.")
            return
        }

        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
            onDenied("Android 9+ BiometricPrompt CryptoObject is required for sensitive Vault actions.")
            return
        }

        val executor = ContextCompat.getMainExecutor(context)
        val cancelSignal = CancellationSignal()
        val cipher = initBiometricCipher()
        if (cipher == null) {
            onDenied("Hardware Keystore CryptoObject cipher unavailable (fail-closed).")
            return
        }

        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult?) {
                // Exercise the CryptoObject cipher so Keystore enforces hardware per-use auth!
                val cryptoOk = runCatching {
                    val c = result?.cryptoObject?.cipher ?: return@runCatching false
                    c.doFinal("v21_auth_proof".toByteArray(Charsets.UTF_8))
                    true
                }.getOrDefault(false)
                if (!cryptoOk) {
                    onDenied("Hardware Keystore CryptoObject verification failed")
                    return
                }
                val authType = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    when (result?.authenticationType) {
                        BiometricPrompt.AUTHENTICATION_RESULT_TYPE_BIOMETRIC -> "biometric_crypto_object"
                        BiometricPrompt.AUTHENTICATION_RESULT_TYPE_DEVICE_CREDENTIAL -> "device_credential"
                        else -> "verified_crypto_object"
                    }
                } else {
                    "biometric_crypto_object"
                }
                onAuthenticated(authType, true)
            }

            override fun onAuthenticationError(errorCode: Int, errString: CharSequence?) {
                if (errorCode == BiometricPrompt.BIOMETRIC_ERROR_NO_BIOMETRICS ||
                    errorCode == BiometricPrompt.BIOMETRIC_ERROR_NO_DEVICE_CREDENTIAL ||
                    errorCode == BiometricPrompt.BIOMETRIC_ERROR_HW_NOT_PRESENT
                ) {
                    onDenied("Device has no enrolled strong biometric or PIN credential")
                    return
                }
                onDenied(errString?.toString() ?: "Authentication cancelled")
            }

            override fun onAuthenticationFailed() {
                // Keep prompt open for retry; Android enforces lockout after 5 attempts
            }
        }

        try {
            val builder = BiometricPrompt.Builder(context)
                .setTitle(title)
                .setSubtitle(subtitle)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                builder.setAllowedAuthenticators(
                    BiometricManager.Authenticators.BIOMETRIC_STRONG or
                        BiometricManager.Authenticators.DEVICE_CREDENTIAL,
                )
            } else {
                @Suppress("DEPRECATION")
                builder.setDeviceCredentialAllowed(true)
            }
            val prompt = builder.build()
            if (cipher != null) {
                prompt.authenticate(BiometricPrompt.CryptoObject(cipher), cancelSignal, executor, callback)
            } else {
                prompt.authenticate(cancelSignal, executor, callback)
            }
        } catch (err: Throwable) {
            onDenied(err.message ?: "Biometric authentication unavailable")
        }
    }
}
