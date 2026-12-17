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
import android.util.Base64
import androidx.core.content.ContextCompat
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.SecureRandom
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * WS2: Signed Policy & Native-Only Security Lowering Authority.
 *
 * - Dual EC P-256 Keystore keys (D6):
 *   1. [KEY_ALIAS_RAISE]: non-auth key used for raising security / fail-closed resets without UX friction.
 *   2. [KEY_ALIAS_AUTH]: hardware auth-bound key (`setUserAuthenticationParameters(0, BIOMETRIC_STRONG | DEVICE_CREDENTIAL)`,
 *      `setInvalidatedByBiometricEnrollment(true)`, StrongBox preferred with TEE fallback) used with
 *      [BiometricPrompt.CryptoObject] to authorize ANY security-lowering change or Unsafe Raw Mode.
 * - Mints per-launch 256-bit RAM-only native policy auth secret pushed exclusively over in-process JNI
 *   (`__ac_v21_native_policy_auth_secret`) so JS DevTools or same-UID shell CANNOT forge `{authenticated:true}` (RT-24).
 * - Persists a 256-bit Keystore-encrypted integrity HMAC key (`__ac_v21_vault_integrity_hmac_key`) so
 *   Rust verifies SQLite policy integrity on every load and fails closed on tampering (RT-13e, RT-27b).
 */
object VaultPolicyStore {
    private const val ANDROID_KEYSTORE = "AndroidKeyStore"
    private const val KEY_ALIAS_RAISE = "dev.androidcode.app.vault.policy.ec256.raise"
    private const val KEY_ALIAS_AUTH = "dev.androidcode.app.vault.policy.ec256.auth"
    private const val INTEGRITY_HMAC_KEY_REF = "__ac_v21_vault_integrity_hmac_key"
    private const val NATIVE_AUTH_SECRET_REF = "__ac_v21_native_policy_auth_secret"
    private const val ECDSA_ALG = "SHA256withECDSA"
    private const val POLICY_MIRROR_FILE = "vault_policy.v21.signed.json"
    private const val AUTH_KEY_META_FILE = "vault_auth_key_meta.v21_2.json"
    const val BANNER_VAULT_KEYS_CHANGED = "Vault keys changed, re-confirm items"

    @Volatile
    private var launchNativeAuthSecretHex: String? = null

    private val secureRandom = SecureRandom()

    fun initialize(context: Context, secretStore: KeystoreSecretStore) {
        // 1. Ensure persistent Keystore-encrypted Vault integrity HMAC key exists & push to Rust over JNI
        if (!secretStore.hasSecret(INTEGRITY_HMAC_KEY_REF)) {
            val rawKey = ByteArray(32)
            secureRandom.nextBytes(rawKey)
            val hexKey = rawKey.joinToString("") { "%02x".format(it) }
            rawKey.fill(0)
            secretStore.putSecret(INTEGRITY_HMAC_KEY_REF, hexKey.toCharArray())
        }
        secretStore.pushSecretToNative(INTEGRITY_HMAC_KEY_REF)

        // 2. Mint RAM-only 256-bit per-launch native policy authorization secret (NEVER written to disk or env!)
        val secretHex = launchNativeAuthSecretHex ?: run {
            val buf = ByteArray(32)
            secureRandom.nextBytes(buf)
            val h = buf.joinToString("") { "%02x".format(it) }
            buf.fill(0)
            launchNativeAuthSecretHex = h
            h
        }
        val bytes = secretHex.toByteArray(Charsets.UTF_8)
        try {
            CoreNativeBridge.safePutSecret(NATIVE_AUTH_SECRET_REF, bytes)
        } finally {
            bytes.fill(0)
        }

        // 3. Ensure raise-only EC P-256 key (and auth-tier EC P-256 key when device is secured) exist,
        // extract their 65-byte uncompressed public key points directly from AndroidKeyStore certificates,
        // and push them into Rust daemon RAM exclusively over JNI (FX3 / RT-13o — NEVER read from disk!).
        runCatching { getOrCreateEcKey(context, authRequired = false) }
        if (isDeviceSecured(context)) {
            runCatching { getOrCreateEcKey(context, authRequired = true) }
        }
        pushPolicyPublicKeysToNative(context)
    }

    private fun bigIntToFixed32(value: BigInteger): ByteArray {
        val raw = value.toByteArray()
        val out = ByteArray(32)
        if (raw.size == 32) {
            System.arraycopy(raw, 0, out, 0, 32)
        } else if (raw.size > 32) {
            System.arraycopy(raw, raw.size - 32, out, 0, 32)
        } else {
            System.arraycopy(raw, 0, out, 32 - raw.size, raw.size)
        }
        return out
    }

    private fun exportUncompressedEcP256Point65(alias: String): ByteArray? {
        return runCatching {
            val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
            val cert = ks.getCertificate(alias) ?: return@runCatching null
            val ecPub = cert.publicKey as? ECPublicKey ?: return@runCatching null
            val x = bigIntToFixed32(ecPub.w.affineX)
            val y = bigIntToFixed32(ecPub.w.affineY)
            ByteArray(65).apply {
                this[0] = 0x04
                System.arraycopy(x, 0, this, 1, 32)
                System.arraycopy(y, 0, this, 33, 32)
            }
        }.getOrNull()
    }

    private fun readPersistedSetupSecurityLevel(context: Context): Int? {
        return runCatching {
            val f = File(context.noBackupFilesDir, AUTH_KEY_META_FILE)
            if (!f.exists()) return@runCatching null
            val obj = JSONObject(f.readText(Charsets.UTF_8))
            if (obj.has("setupSecurityLevel")) obj.getInt("setupSecurityLevel") else null
        }.getOrNull()
    }

    private fun persistSetupKeyMetaIfAbsent(context: Context, secLevel: Int, pub65: ByteArray) {
        runCatching {
            val f = File(context.noBackupFilesDir, AUTH_KEY_META_FILE)
            if (f.exists()) return@runCatching
            val fp = java.security.MessageDigest.getInstance("SHA-256")
                .digest(pub65)
                .joinToString("") { "%02x".format(it) }
            val obj = JSONObject()
                .put("setupSecurityLevel", secLevel)
                .put("authPubkeyFingerprint", fp)
                .put("recordedAtMs", System.currentTimeMillis())
            val tmp = File(context.noBackupFilesDir, "$AUTH_KEY_META_FILE.tmp")
            FileOutputStream(tmp).use { fos ->
                fos.write(obj.toString().toByteArray(Charsets.UTF_8))
                fos.flush()
                fos.fd.sync()
            }
            if (!tmp.renameTo(f)) {
                f.writeText(obj.toString(), Charsets.UTF_8)
                tmp.delete()
            }
        }
    }

    /**
     * FX-G1 (`RT-13q`): Strict launch-time `KeyInfo` verification for `KEY_ALIAS_AUTH`.
     * Requires:
     * - `isUserAuthenticationRequired == true`
     * - `userAuthenticationValidityDurationSeconds <= 0` (per-use auth)
     * - API 30+: `userAuthenticationType` includes `AUTH_BIOMETRIC_STRONG`
     * - API 31+: `securityLevel >= persistedSetupSecurityLevel` (no TEE/StrongBox downgrade)
     */
    private fun validateAuthKeyParameters(context: Context, authPub65: ByteArray?): Boolean {
        if (authPub65 == null || authPub65.size != 65 || authPub65[0] != 0x04.toByte()) {
            return false
        }
        return runCatching {
            val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
            val priv = ks.getKey(KEY_ALIAS_AUTH, null) as? PrivateKey ?: return@runCatching false
            val kf = KeyFactory.getInstance(priv.algorithm, ANDROID_KEYSTORE)
            val info = kf.getKeySpec(priv, KeyInfo::class.java)
            if (!info.isUserAuthenticationRequired) return@runCatching false
            if (info.userAuthenticationValidityDurationSeconds > 0) return@runCatching false
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val authType = info.userAuthenticationType
                if ((authType and KeyProperties.AUTH_BIOMETRIC_STRONG) == 0) {
                    return@runCatching false
                }
            }
            val currentSecLevel = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                info.securityLevel
            } else {
                @Suppress("DEPRECATION")
                if (info.isInsideSecureHardware) 1 else 0
            }
            val setupSecLevel = readPersistedSetupSecurityLevel(context)
            if (setupSecLevel != null && currentSecLevel < setupSecLevel) {
                return@runCatching false
            }
            persistSetupKeyMetaIfAbsent(context, currentSecLevel, authPub65)
            true
        }.getOrDefault(false)
    }

    fun pushPolicyPublicKeysToNative(context: Context) {
        val raisePub = exportUncompressedEcP256Point65(KEY_ALIAS_RAISE)
        val authPub = if (isDeviceSecured(context)) exportUncompressedEcP256Point65(KEY_ALIAS_AUTH) else null
        val authPerUse = authPub != null && validateAuthKeyParameters(context, authPub)
        CoreNativeBridge.safeSetVaultPolicyPublicKeys(authPub, raisePub, authPerUse)
    }

    private fun isDeviceSecured(context: Context): Boolean {
        val km = context.getSystemService(Context.KEYGUARD_SERVICE) as? KeyguardManager
        return runCatching { km?.isDeviceSecure == true }.getOrDefault(false)
    }

    private fun getOrCreateEcKey(context: Context, authRequired: Boolean): PrivateKey {
        val deviceSecure = isDeviceSecured(context)
        if (authRequired && !deviceSecure) {
            throw SecurityException("Device PIN or biometric lock screen is required for auth-tier Vault key")
        }
        val alias = if (authRequired) KEY_ALIAS_AUTH else KEY_ALIAS_RAISE
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        val existing = runCatching { ks.getKey(alias, null) as? PrivateKey }.getOrNull()
        if (existing != null) return existing

        fun generate(strongBox: Boolean): PrivateKey {
            val kpg = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, ANDROID_KEYSTORE)
            val builder = KeyGenParameterSpec.Builder(
                alias,
                KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_VERIFY,
            )
                .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
                .setDigests(KeyProperties.DIGEST_SHA256)

            if (authRequired) {
                builder.setUserAuthenticationRequired(true)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    builder.setUserAuthenticationParameters(
                        0,
                        KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL,
                    )
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
                    builder.setInvalidatedByBiometricEnrollment(true)
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    builder.setUnlockedDeviceRequired(true)
                }
            }
            if (strongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                builder.setIsStrongBoxBacked(true)
            }
            kpg.initialize(builder.build())
            return kpg.generateKeyPair().private
        }

        return try {
            generate(strongBox = true)
        } catch (_: StrongBoxUnavailableException) {
            generate(strongBox = false)
        } catch (_: Throwable) {
            generate(strongBox = false)
        }
    }

    private fun computeNativeProofHex(nonce: String, canonicalPatch: String): String {
        val secretHex = launchNativeAuthSecretHex ?: return ""
        val mac = Mac.getInstance("HmacSHA256")
        mac.init(SecretKeySpec(secretHex.toByteArray(Charsets.UTF_8), "HmacSHA256"))
        val digest = mac.doFinal("v21_policy_lower:$nonce:$canonicalPatch".toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun canonicalizePolicyPatch(patch: JSONObject): String {
        val orderedKeys = listOf(
            "phantomTerminalTokens",
            "multiEncodingLeakBlocker",
            "taintGuardVault",
            "zeroPiiContacts",
            "biometricRequiredSensitive",
            "maskSensitiveBrowserDom",
            "visionDuringFill",
            "autofillOriginBinding",
            "strictEgress",
            "unsafeRawModeUntilMs",
            "unsafeRawModeMinutes",
            "unsafeRawModeItemId",
            "unsafeRawModeBinaryPath",
            "unsafeRawModeBinarySha256",
            "unsafeRawModeAllowedHosts",
        )
        val parts = mutableListOf<String>()
        for (k in orderedKeys) {
            if (patch.has(k) && !patch.isNull(k)) {
                val rawVal = patch.get(k)
                val formatted = when (rawVal) {
                    is String -> JSONObject.quote(rawVal)
                    else -> rawVal.toString()
                }
                parts.add("$k=$formatted")
            }
        }
        return parts.joinToString("&")
    }

    fun writeAtomicPolicyMirror(context: Context, payloadJson: String): Boolean {
        return try {
            val dir = context.noBackupFilesDir
            val tmp = File(dir, "$POLICY_MIRROR_FILE.tmp")
            val dest = File(dir, POLICY_MIRROR_FILE)
            FileOutputStream(tmp).use { fos ->
                fos.write(payloadJson.toByteArray(Charsets.UTF_8))
                fos.flush()
                fos.fd.sync()
            }
            if (!tmp.renameTo(dest)) {
                dest.writeText(payloadJson, Charsets.UTF_8)
                tmp.delete()
            }
            true
        } catch (_: Throwable) {
            false
        }
    }

    /**
     * Authorizes a policy mutation strictly on the native side.
     * - On secured devices, binds [BiometricPrompt] to a Keystore EC P-256 [BiometricPrompt.CryptoObject].
     * - Returns a JSON authorization envelope (`authorized`, `nativeAuthNonce`, `nativeAuthProofHex`,
     *   `ecdsaSignatureB64`, `hardwareAuthEnforced`, `minAppVersionCode`) to forward to Rust.
     */
    fun authorizePolicyChange(
        context: Context,
        patchJson: String,
        title: String,
        subtitle: String,
        onResult: (JSONObject) -> Unit,
    ) {
        val patch = runCatching { JSONObject(patchJson) }.getOrElse {
            onResult(JSONObject().put("authorized", false).put("reason", "Invalid policy patch JSON"))
            return
        }
        val canonicalPatch = canonicalizePolicyPatch(patch)
        val nonceBytes = ByteArray(16)
        secureRandom.nextBytes(nonceBytes)
        val nonce = "v21n_" + nonceBytes.joinToString("") { "%02x".format(it) }
        val deviceSecure = isDeviceSecured(context)

        val finishWithSignature: (Signature?, String, Boolean) -> Unit = { sigObj, method, hwEnforced ->
            if (sigObj == null) {
                onResult(
                    JSONObject()
                        .put("authorized", false)
                        .put("reason", "Hardware Keystore ECDSA CryptoObject signature required (fail-closed)"),
                )
            } else {
                val ecdsaB64 = runCatching {
                    sigObj.update("$nonce:$canonicalPatch".toByteArray(Charsets.UTF_8))
                    Base64.encodeToString(sigObj.sign(), Base64.NO_WRAP)
                }.getOrNull()
                val proofHex = computeNativeProofHex(nonce, canonicalPatch)
                if (ecdsaB64.isNullOrBlank() || proofHex.length != 64) {
                    onResult(
                        JSONObject()
                            .put("authorized", false)
                            .put("reason", "Keystore ECDSA signing or native proof generation failed"),
                    )
                } else {
                    val result = JSONObject()
                        .put("authorized", true)
                        .put("nativeAuthNonce", nonce)
                        .put("nativeAuthProofHex", proofHex)
                        .put("ecdsaSignatureB64", ecdsaB64)
                        .put("signerTier", "auth")
                        .put("method", method)
                        .put("hardwareAuthEnforced", hwEnforced)
                        .put("minAppVersionCode", 1)
                    // FX5: Activate time-boxed per-app VaultEgressVpnService ONLY during active raw windows!
                    val rawMins = patch.optLong("unsafeRawModeMinutes", -1L)
                    val rawUntil = patch.optLong("unsafeRawModeUntilMs", 0L)
                    val nowMs = System.currentTimeMillis()
                    val effectiveUntil = when {
                        rawUntil > nowMs -> rawUntil
                        rawMins > 0L -> nowMs + rawMins.coerceIn(1L, 60L) * 60_000L
                        else -> 0L
                    }
                    val otherVpn = VaultEgressVpnService.isOtherVpnActive(context)
                    var vpnStarted = false
                    if (effectiveUntil > nowMs) {
                        val hostsArr = patch.optJSONArray("unsafeRawModeAllowedHosts")
                        val hosts = buildList {
                            if (hostsArr != null) {
                                for (i in 0 until hostsArr.length()) {
                                    val h = hostsArr.optString(i, "").trim()
                                    if (h.isNotEmpty()) add(h)
                                }
                            }
                        }
                        vpnStarted = VaultEgressVpnService.startForRawWindow(context, hosts, effectiveUntil)
                    } else if (rawMins == 0L || (patch.has("unsafeRawModeUntilMs") && rawUntil <= nowMs)) {
                        VaultEgressVpnService.stopRawWindow(context)
                    }
                    result.put("otherVpnActive", otherVpn)
                    result.put("vpnEgressFilterActive", vpnStarted)

                    // F16: Never persist nativeAuthProofHex to disk mirror
                    val publicMirror = JSONObject()
                        .put("signerTier", "auth")
                        .put("ecdsaSignatureB64", ecdsaB64)
                        .put("minAppVersionCode", 1)
                    writeAtomicPolicyMirror(context, publicMirror.toString())
                    onResult(result)
                }
            }
        }

        if (!deviceSecure) {
            // F10 (RT-24): Fail closed on unsecured devices — never auto-authorize policy lowering!
            onResult(
                JSONObject()
                    .put("authorized", false)
                    .put("reason", "Set a device PIN or biometric lock screen in Android Settings before changing Vault guards."),
            )
            return
        }

        val cryptoSignature = runCatching {
            val privKey = getOrCreateEcKey(context, authRequired = true)
            Signature.getInstance(ECDSA_ALG).apply { initSign(privKey) }
        }.getOrNull()
        if (cryptoSignature == null) {
            onResult(
                JSONObject()
                    .put("authorized", false)
                    .put("reason", "Unable to initialize auth-bound Keystore EC P-256 CryptoObject"),
            )
            return
        }

        val executor = ContextCompat.getMainExecutor(context)
        val cancelSignal = CancellationSignal()
        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult?) {
                val verifiedSig = result?.cryptoObject?.signature ?: cryptoSignature
                val authMethod = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    when (result?.authenticationType) {
                        BiometricPrompt.AUTHENTICATION_RESULT_TYPE_BIOMETRIC -> "biometric_crypto_object"
                        BiometricPrompt.AUTHENTICATION_RESULT_TYPE_DEVICE_CREDENTIAL -> "device_credential"
                        else -> "verified_crypto_object"
                    }
                } else {
                    "biometric_crypto_object"
                }
                finishWithSignature(verifiedSig, authMethod, true)
            }

            override fun onAuthenticationError(errorCode: Int, errString: CharSequence?) {
                onResult(
                    JSONObject()
                        .put("authorized", false)
                        .put("reason", errString?.toString() ?: "Authentication cancelled"),
                )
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
            prompt.authenticate(BiometricPrompt.CryptoObject(cryptoSignature), cancelSignal, executor, callback)
        } catch (err: Throwable) {
            onResult(
                JSONObject()
                    .put("authorized", false)
                    .put("reason", err.message ?: "BiometricPrompt failed"),
            )
        }
    }
}
