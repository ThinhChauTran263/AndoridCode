package dev.androidcode.app.core

import android.content.Context
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.security.keystore.StrongBoxUnavailableException
import android.util.Base64
import java.io.File
import java.security.KeyStore
import java.security.UnrecoverableKeyException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec

/**
 * Hardware-backed Android Keystore AES/GCM/NoPadding secret store.
 * Encrypted blobs are stored privately in app files (never SQLite, never logs).
 * Plaintext [ByteArray]s are zeroed with `fill(0)` immediately after JNI ingestion.
 */
class KeystoreSecretStore(context: Context) {
    private val secretDir: File = File(context.noBackupFilesDir, SECRET_DIR_NAME).apply {
        if (!exists()) mkdirs()
    }
    private val legacySecretDir: File = File(context.filesDir, SECRET_DIR_NAME)

    private fun resolveExistingFile(sanitizedRef: String): File? {
        val primary = File(secretDir, "$sanitizedRef.enc")
        if (primary.exists()) return primary
        val legacy = File(legacySecretDir, "$sanitizedRef.enc")
        if (legacy.exists()) {
            // Migrate transparently from legacy filesDir -> noBackupFilesDir
            runCatching {
                legacy.copyTo(primary, overwrite = true)
                legacy.delete()
            }
            return if (primary.exists()) primary else legacy
        }
        return null
    }

    private fun getOrCreateKey(recreateOnInvalid: Boolean = false): SecretKey {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        val existing = try {
            ks.getKey(KEY_ALIAS, null) as? SecretKey
        } catch (err: UnrecoverableKeyException) {
            if (!recreateOnInvalid) throw err
            runCatching { ks.deleteEntry(KEY_ALIAS) }
            null
        }
        if (existing != null) return existing

        fun generateKey(strongBox: Boolean): SecretKey {
            val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
            val builder = KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .setRandomizedEncryptionRequired(true)
            if (strongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                builder.setIsStrongBoxBacked(true)
            }
            generator.init(builder.build())
            return generator.generateKey()
        }
        return try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) generateKey(strongBox = true) else generateKey(strongBox = false)
        } catch (_: StrongBoxUnavailableException) {
            generateKey(strongBox = false)
        } catch (_: Throwable) {
            generateKey(strongBox = false)
        }
    }

    /**
     * WS8.5 (RT-25): Queries real Android Keystore [KeyInfo.getSecurityLevel] (API 31+) or
     * `isInsideSecureHardware` (API < 31) so emulators honestly report `Software` instead of
     * claiming Hardware Keystore backing.
     */
    fun inspectKeySecurityLevel(): String {
        return runCatching {
            val key = getOrCreateKey(recreateOnInvalid = false)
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

    private fun initEncryptCipher(): Cipher {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        return try {
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey(recreateOnInvalid = true))
            cipher
        } catch (_: KeyPermanentlyInvalidatedException) {
            runCatching {
                val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
                ks.deleteEntry(KEY_ALIAS)
            }
            val retryCipher = Cipher.getInstance(TRANSFORMATION)
            retryCipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey(recreateOnInvalid = true))
            retryCipher
        }
    }

    fun putSecret(credentialRef: String, secretChars: CharArray): Boolean {
        val sanitizedRef = sanitizeRef(credentialRef)
        val plainBytes = String(secretChars).toByteArray(Charsets.UTF_8)
        return try {
            val cipher = initEncryptCipher()
            val iv = cipher.iv
            val ciphertext = cipher.doFinal(plainBytes)

            val payload = ByteArray(1 + iv.size + ciphertext.size)
            payload[0] = iv.size.toByte()
            System.arraycopy(iv, 0, payload, 1, iv.size)
            System.arraycopy(ciphertext, 0, payload, 1 + iv.size, ciphertext.size)

            val target = File(secretDir, "$sanitizedRef.enc")
            val tmp = File(secretDir, "$sanitizedRef.enc.tmp")
            tmp.writeBytes(Base64.encode(payload, Base64.NO_WRAP))
            if (!tmp.renameTo(target)) {
                target.writeBytes(tmp.readBytes())
                tmp.delete()
            }
            true
        } catch (_: Exception) {
            false
        } finally {
            plainBytes.fill(0)
            secretChars.fill('\u0000')
        }
    }

    fun hasSecret(credentialRef: String): Boolean {
        val sanitizedRef = sanitizeRef(credentialRef)
        return resolveExistingFile(sanitizedRef) != null
    }

    fun listCredentialRefs(): List<String> {
        val refs = linkedSetOf<String>()
        for (dir in listOf(secretDir, legacySecretDir)) {
            dir.listFiles { file -> file.isFile && file.name.endsWith(".enc") }
                ?.forEach {
                    val ref = it.name.removeSuffix(".enc")
                    // V21.3 H1: keep internal WS bridge endpoint sealed in Kotlin (never push to daemon SecretStore)
                    if (ref != "__ac_v21_3_ws_bridge_endpoint") {
                        refs.add(ref)
                    }
                }
        }
        return refs.sorted()
    }

    fun deleteSecret(credentialRef: String): Boolean {
        val sanitizedRef = sanitizeRef(credentialRef)
        val primary = File(secretDir, "$sanitizedRef.enc")
        val legacy = File(legacySecretDir, "$sanitizedRef.enc")
        val ok1 = !primary.exists() || primary.delete()
        val ok2 = !legacy.exists() || legacy.delete()
        return ok1 && ok2
    }

    /**
     * Decrypts a secret into a freshly allocated [ByteArray] and immediately invokes [consumer],
     * guaranteeing the plaintext array is zeroed via `fill(0)` in `finally`.
     */
    fun withDecryptedSecretBytes(credentialRef: String, consumer: (ByteArray) -> Int): Int {
        val sanitizedRef = sanitizeRef(credentialRef)
        val target = resolveExistingFile(sanitizedRef) ?: return -1

        var decrypted: ByteArray? = null
        return try {
            val encoded = target.readBytes()
            val payload = Base64.decode(encoded, Base64.NO_WRAP)
            if (payload.size < 2) return -1
            val ivLen = payload[0].toInt() and 0xFF
            if (ivLen <= 0 || payload.size <= 1 + ivLen) return -1

            val iv = payload.copyOfRange(1, 1 + ivLen)
            val ciphertext = payload.copyOfRange(1 + ivLen, payload.size)

            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateKey(), GCMParameterSpec(GCM_TAG_BITS, iv))
            decrypted = cipher.doFinal(ciphertext)
            consumer(decrypted)
        } catch (_: Exception) {
            -1
        } finally {
            decrypted?.fill(0)
        }
    }

    fun pushSecretToNative(credentialRef: String): Int {
        return withDecryptedSecretBytes(credentialRef) { plainUtf8 ->
            CoreNativeBridge.safePutSecret(credentialRef, plainUtf8)
        }
    }

    /** Provisions (once) and pushes the SSH key-store master secret to the daemon as `ssh:master`. */
    fun ensureSshMasterAndPush(): Int = SshMasterSecret.ensureAndPush(
        has = { hasSecret(SshMasterSecret.REF) },
        put = { ref, chars -> putSecret(ref, chars) },
        push = { ref -> pushSecretToNative(ref) },
    )

    fun pushAllSecretsToNative(): Int {
        var pushed = 0
        for (ref in listCredentialRefs()) {
            // The master file name is sanitized (`ssh_master`); it is pushed below under its real ref.
            if (SshMasterSecret.isMasterFileRef(ref)) continue
            val code = pushSecretToNative(ref)
            if (code == CoreNativeBridge.RESULT_OK) {
                pushed++
            }
        }
        if (ensureSshMasterAndPush() == CoreNativeBridge.RESULT_OK) {
            pushed++
        }
        return pushed
    }

    companion object {
        private const val ANDROID_KEYSTORE = "AndroidKeyStore"
        private val KEY_ALIAS: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.secrets.aes256gcm"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val GCM_TAG_BITS = 128
        private const val SECRET_DIR_NAME = "keystore_secrets"

        fun sanitizeRef(rawRef: String): String {
            val cleaned = rawRef.replace(Regex("[^A-Za-z0-9._-]"), "_")
            require(cleaned.isNotBlank()) { "Credential reference must not be blank" }
            return cleaned
        }
    }
}
