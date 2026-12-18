package dev.androidcode.app.flavor

import dev.androidcode.app.domain.runtime.RuntimeBackendInfo
import dev.androidcode.app.domain.runtime.RuntimeEnvironmentsModel
import dev.androidcode.app.domain.runtime.RuntimeState
import dev.androidcode.app.domain.runtime.RuntimeStatusSnapshot
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Runs only under `testSideloadDebugUnitTest`: sideload keeps T1/T2A and shows the real status. */
class SideloadRuntimeVisibleTest {

    @Test
    fun `sideload flavor label is sideload`() {
        assertEquals("sideload", FlavorCapabilities.FLAVOR_LABEL)
    }

    @Test
    fun `sideload lists proot local pack and termux with labels`() {
        listOf("local_pack", "external_termux", "proot_linux").forEach {
            assertTrue(it in FlavorCapabilities.VISIBLE_RUNTIME_KINDS)
            assertNotNull(FlavorCapabilities.runtimeKindLabel(it))
        }
        listOf("rootfs", "oci_image", "packs").forEach {
            assertTrue(it in FlavorCapabilities.VISIBLE_STORAGE_GROUPS)
        }
    }

    @Test
    fun `proot stays unavailable in the rendered rows and is never upgraded to ready`() {
        val snap = RuntimeStatusSnapshot(
            listOf(
                RuntimeBackendInfo("proot_linux", RuntimeState.UNAVAILABLE, "not installed", emptyList(), "", 0f),
                RuntimeBackendInfo("avf_linux", RuntimeState.NEEDS_SETUP, "", listOf("Enable AVF"), "", 0f),
            ),
            0, 20, 28,
        )
        val rows = RuntimeEnvironmentsModel.rows(snap, FlavorCapabilities.VISIBLE_RUNTIME_KINDS)
        assertEquals(RuntimeState.UNAVAILABLE, rows.first { it.kind == "proot_linux" }.state)
        assertEquals(RuntimeState.NEEDS_SETUP, rows.first { it.kind == "avf_linux" }.state)
    }
}
