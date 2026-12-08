package dev.androidcode.app.core

import java.security.KeyStore
import java.security.cert.X509Certificate

/**
 * Exports trusted system and user CA certificates from Android's `AndroidCAStore`
 * into DER-encoded byte arrays so the Rust `rustls` TLS verifier inside `:core`
 * trusts corporate/enterprise CAs without touching OpenSSL.
 */
object CaCertExporter {
    private const val ANDROID_CA_STORE = "AndroidCAStore"

    fun exportTrustedDerCertificates(): Array<ByteArray> {
        return try {
            val keyStore = KeyStore.getInstance(ANDROID_CA_STORE)
            keyStore.load(null)
            val derList = ArrayList<ByteArray>()
            val aliases = keyStore.aliases()
            while (aliases.hasMoreElements()) {
                val alias = aliases.nextElement()
                val cert = keyStore.getCertificate(alias) as? X509Certificate ?: continue
                runCatching { cert.encoded }.getOrNull()?.let { derList.add(it) }
            }
            derList.toTypedArray()
        } catch (_: Exception) {
            emptyArray()
        }
    }
}
