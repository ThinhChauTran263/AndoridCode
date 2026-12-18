package dev.androidcode.app.termux

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** P4-03: the sideload RUN_COMMAND contract must match Rust `ac_backend::termux` byte-for-byte. */
class TermuxRunCommandSpecTest {

    @Test
    fun contractConstantsMatchTermuxAndRust() {
        assertEquals("com.termux", TermuxRunCommandContract.PACKAGE)
        assertEquals("com.termux.permission.RUN_COMMAND", TermuxRunCommandContract.PERMISSION)
        assertEquals("com.termux.RUN_COMMAND", TermuxRunCommandContract.ACTION)
        assertEquals("com.termux.app.RunCommandService", TermuxRunCommandContract.SERVICE)
        assertEquals("com.termux.RUN_COMMAND_PATH", TermuxRunCommandContract.EXTRA_PATH)
        assertEquals("com.termux.RUN_COMMAND_ARGUMENTS", TermuxRunCommandContract.EXTRA_ARGUMENTS)
        assertEquals("com.termux.RUN_COMMAND_WORKDIR", TermuxRunCommandContract.EXTRA_WORKDIR)
        assertEquals(
            "com.termux.RUN_COMMAND_BACKGROUND",
            TermuxRunCommandContract.EXTRA_BACKGROUND,
        )
    }

    @Test
    fun startSshdTargetsPrefixBinSshdInBackground() {
        val spec = TermuxRunCommandSpec.startSshd()
        assertEquals("/data/data/com.termux/files/usr/bin/sshd", spec.path)
        assertTrue(spec.arguments.isEmpty())
        assertNull(spec.workdir)
        assertTrue(spec.background)
        assertEquals("/opt/t/usr/bin/sshd", TermuxRunCommandSpec.startSshd("/opt/t/usr/").path)
    }

    @Test
    fun versionProbeUsesShWithRustIdenticalScript() {
        val spec = TermuxRunCommandSpec.versionProbe()
        assertEquals("/data/data/com.termux/files/usr/bin/sh", spec.path)
        assertEquals(
            listOf("-c", "command -v sshd && command -v tmux && echo androidcode-termux-ok"),
            spec.arguments,
        )
        assertTrue(spec.background)
    }

    @Test
    fun rejectsRelativePathAndNulBytes() {
        assertRejected { TermuxRunCommandSpec(path = "bin/sshd") }
        assertRejected { TermuxRunCommandSpec(path = "/bin/sh", arguments = listOf("a\u0000b")) }
        assertRejected { TermuxRunCommandSpec(path = "/bin/sh", workdir = "/x\u0000") }
    }

    private fun assertRejected(block: () -> Unit) {
        val rejected = try {
            block()
            false
        } catch (_: IllegalArgumentException) {
            true
        }
        assertTrue("expected IllegalArgumentException", rejected)
    }
}
