package dev.androidcode.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * C14 / P2-05: the Keystore -> daemon `SecretStore` hand-off of the SSH key-store master secret.
 * The ref must equal the daemon's `SSH_MASTER_SECRET_REF` (`ssh:master`), be provisioned exactly once,
 * and never be pushed under its sanitized file name (`ssh_master`).
 */
class SshMasterSecretTest {
    @Test
    fun refMatchesDaemonConstant() {
        assertEquals("ssh:master", SshMasterSecret.REF)
    }

    @Test
    fun generatedSecretIs64LowerHexAndUnique() {
        val a = SshMasterSecret.generate()
        val b = SshMasterSecret.generate()
        assertEquals(64, a.size)
        assertTrue(String(a).all { it in '0'..'9' || it in 'a'..'f' })
        assertNotEquals(String(a), String(b))
    }

    @Test
    fun sanitizedFileNameIsRecognizedAndNeverPushedUnderTheWrongRef() {
        val sanitized = KeystoreSecretStore.sanitizeRef(SshMasterSecret.REF)
        assertEquals("ssh_master", sanitized)
        assertTrue(SshMasterSecret.isMasterFileRef(sanitized))
        assertFalse(SshMasterSecret.isMasterFileRef("openai_key"))
    }

    @Test
    fun missingSecretIsProvisionedOnceThenPushedUnderTheExactRef() {
        val puts = mutableListOf<Pair<String, Int>>()
        val pushes = mutableListOf<String>()
        val code = SshMasterSecret.ensureAndPush(
            has = { false },
            put = { ref, chars -> puts.add(ref to chars.size); true },
            push = { ref -> pushes.add(ref); CoreNativeBridge.RESULT_OK },
        )
        assertEquals(CoreNativeBridge.RESULT_OK, code)
        assertEquals(listOf("ssh:master" to 64), puts)
        assertEquals(listOf("ssh:master"), pushes)
    }

    @Test
    fun existingSecretIsNeverRegeneratedButStillPushed() {
        var putCalls = 0
        val pushes = mutableListOf<String>()
        val code = SshMasterSecret.ensureAndPush(
            has = { true },
            put = { _, _ -> putCalls++; true },
            push = { ref -> pushes.add(ref); CoreNativeBridge.RESULT_OK },
        )
        assertEquals(CoreNativeBridge.RESULT_OK, code)
        assertEquals(0, putCalls)
        assertEquals(listOf("ssh:master"), pushes)
    }

    @Test
    fun failedProvisioningReturnsErrorAndDoesNotPush() {
        var pushed = false
        val code = SshMasterSecret.ensureAndPush(
            has = { false },
            put = { _, _ -> false },
            push = { pushed = true; CoreNativeBridge.RESULT_OK },
        )
        assertNotEquals(CoreNativeBridge.RESULT_OK, code)
        assertFalse(pushed)
    }
}
