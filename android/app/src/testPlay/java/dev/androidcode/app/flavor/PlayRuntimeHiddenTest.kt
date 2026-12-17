package dev.androidcode.app.flavor

import dev.androidcode.app.domain.runtime.RuntimeBackendInfo
import dev.androidcode.app.domain.runtime.RuntimeEnvironmentsModel
import dev.androidcode.app.domain.runtime.RuntimeState
import dev.androidcode.app.domain.runtime.RuntimeStatusSnapshot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Runs only under `testPlayDebugUnitTest`: proves the play build hides T1/T2A entries entirely. */
class PlayRuntimeHiddenTest {

    // C6/C1 (D-021): cloud_sandbox is deferred for v1 (P3-02 DROPPED) and hidden like T1/T2A.
    private val hiddenKinds = listOf("local_pack", "external_termux", "proot_linux", "cloud_sandbox")
    private val hiddenGroups = listOf("rootfs", "oci_image", "packs")

    @Test
    fun `play flavor label is play`() {
        assertEquals("play", FlavorCapabilities.FLAVOR_LABEL)
    }

    @Test
    fun `play visible runtime kinds exclude proot local pack termux and cloud`() {
        hiddenKinds.forEach { assertFalse("$it must be hidden", it in FlavorCapabilities.VISIBLE_RUNTIME_KINDS) }
        assertTrue("avf_linux" in FlavorCapabilities.VISIBLE_RUNTIME_KINDS)
        assertTrue("remote_ssh" in FlavorCapabilities.VISIBLE_RUNTIME_KINDS)
    }

    @Test
    fun `play has no label text for hidden kinds so nothing can render them`() {
        hiddenKinds.forEach { assertNull(FlavorCapabilities.runtimeKindLabel(it)) }
        assertTrue(FlavorCapabilities.runtimeKindLabel("avf_linux") != null)
    }

    @Test
    fun `play storage groups exclude rootfs oci and pack groups`() {
        hiddenGroups.forEach { assertFalse(it in FlavorCapabilities.VISIBLE_STORAGE_GROUPS) }
        assertTrue("esm_cache" in FlavorCapabilities.VISIBLE_STORAGE_GROUPS)
        assertTrue("projects" in FlavorCapabilities.VISIBLE_STORAGE_GROUPS)
    }

    @Test
    fun `rendered rows for a full daemon snapshot contain no hidden kind in play`() {
        val all = (hiddenKinds + listOf("instant", "avf_linux", "remote_ssh")).map {
            RuntimeBackendInfo(it, RuntimeState.READY, "", emptyList(), "", 0f)
        }
        val rows = RuntimeEnvironmentsModel.rows(
            RuntimeStatusSnapshot(all, 0, 20, 28),
            FlavorCapabilities.VISIBLE_RUNTIME_KINDS,
        )
        hiddenKinds.forEach { hidden -> assertTrue(rows.none { it.kind == hidden }) }
        assertEquals(setOf("instant", "avf_linux", "remote_ssh"), rows.map { it.kind }.toSet())
    }
}
