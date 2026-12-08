package dev.androidcode.app.domain

import dev.androidcode.app.domain.security.SecretMasker
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SecretMaskerTest {

    @Test
    fun `masks prefixed provider api keys and github tokens`() {
        val fakeOpenAiKey = listOf("sk", "proj", "9a8b7c6d5e4f3g2h1i0jKLMN").joinToString("-")
        val fakeGhToken = listOf("ghp", "A1B2C3D4E5F6G7H8I9J0K1L2M3N4").joinToString("_")
        val fakeGoogleKey = "AIza" + "SyFakeExampleKey0123456789abcdef"

        val input = "openai=$fakeOpenAiKey gh=$fakeGhToken google=$fakeGoogleKey"
        val masked = SecretMasker.mask(input)

        assertFalse(masked.contains(fakeOpenAiKey))
        assertFalse(masked.contains(fakeGhToken))
        assertFalse(masked.contains(fakeGoogleKey))
        assertTrue(masked.contains(SecretMasker.REDACTED))
    }

    @Test
    fun `masks bearer basic jwt env assignments and pem private keys`() {
        val bearerToken = "tok_" + "9876543210abcdef123456"
        val jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signaturePayloadXYZ123"
        val pem = "-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEAtest\n-----END RSA PRIVATE KEY-----"
        val input = buildString {
            appendLine("Authorization: Bearer $bearerToken")
            appendLine("token=$jwt")
            appendLine("OPENAI_API_KEY=\"customSecretValue9999\"")
            appendLine(pem)
        }

        val masked = SecretMasker.mask(input)
        assertFalse(masked.contains(bearerToken))
        assertFalse(masked.contains("eyJhbGci"))
        assertFalse(masked.contains("customSecretValue9999"))
        assertFalse(masked.contains("MIIEpAIBAAKCAQEAtest"))
        assertTrue(masked.contains("Bearer ${SecretMasker.REDACTED}"))
    }

    @Test
    fun `preserves normal code output verbatim`() {
        val code = "fun greet(name: String) = \"Hello, \$name!\"\nval count = 42\n"
        assertEquals(code, SecretMasker.mask(code))
    }

    @Test
    fun `runs in strictly linear time on large adversarial input`() {
        val repeated = buildString(260_000) {
            repeat(8000) {
                append("Authorization: Bearer ")
                append("short ")
                append("key=false ")
            }
        }
        val startNs = System.nanoTime()
        val result = SecretMasker.mask(repeated)
        val elapsedMs = (System.nanoTime() - startNs) / 1_000_000L

        assertEquals(repeated.length, result.length)
        assertTrue("Expected linear scan < 500ms, took ${elapsedMs}ms", elapsedMs < 500L)
    }
}
