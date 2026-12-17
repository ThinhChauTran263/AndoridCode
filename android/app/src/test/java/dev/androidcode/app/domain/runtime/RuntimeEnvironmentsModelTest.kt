package dev.androidcode.app.domain.runtime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RuntimeEnvironmentsModelTest {

    private fun info(kind: String, state: RuntimeState, detail: String = "") =
        RuntimeBackendInfo(kind, state, detail, emptyList(), "", 0f)

    private fun snapshot(vararg b: RuntimeBackendInfo, uid: Int = 0) =
        RuntimeStatusSnapshot(b.toList(), uidProcessCount = uid, processWarnThreshold = 20, processBlockThreshold = 28)

    @Test
    fun `only the exact ready string maps to READY and unknown never does`() {
        assertEquals(RuntimeState.READY, RuntimeState.parse("ready"))
        assertEquals(RuntimeState.NEEDS_SETUP, RuntimeState.parse("needs_setup"))
        assertEquals(RuntimeState.UNAVAILABLE, RuntimeState.parse("unavailable"))
        assertEquals(RuntimeState.UNKNOWN, RuntimeState.parse(""))
        assertEquals(RuntimeState.UNKNOWN, RuntimeState.parse("READY!"))
    }

    @Test
    fun `rows drop kinds outside the visible set and keep reported state verbatim`() {
        val snap = snapshot(
            info("proot_linux", RuntimeState.UNAVAILABLE, "not installed"),
            info("avf_linux", RuntimeState.NEEDS_SETUP),
            info("remote_ssh", RuntimeState.UNAVAILABLE),
        )
        val rows = RuntimeEnvironmentsModel.rows(snap, setOf("avf_linux", "remote_ssh"))
        assertEquals(listOf("avf_linux", "remote_ssh"), rows.map { it.kind })
        assertEquals(RuntimeState.NEEDS_SETUP, rows.first { it.kind == "avf_linux" }.state)
        assertTrue(rows.none { it.state == RuntimeState.READY })
    }

    @Test
    fun `phantom banner appears for suspected kill or process count at warn threshold`() {
        val visible = setOf("avf_linux", "remote_ssh")
        val calm = RuntimeEnvironmentsModel.banners(
            snapshot(info("avf_linux", RuntimeState.READY), uid = 19), null, "avf_linux", false, visible,
        )
        assertTrue(calm.none { it.kind == RuntimeBannerKind.PHANTOM_KILLER })

        val atWarn = RuntimeEnvironmentsModel.banners(
            snapshot(info("avf_linux", RuntimeState.READY), uid = 20), null, "avf_linux", false, visible,
        )
        assertTrue(atWarn.any { it.kind == RuntimeBannerKind.PHANTOM_KILLER })

        val killed = RuntimeEnvironmentsModel.banners(
            snapshot(info("avf_linux", RuntimeState.READY), uid = 0), null, "avf_linux", true, visible,
        )
        assertTrue(killed.any { it.kind == RuntimeBannerKind.PHANTOM_KILLER })
    }

    @Test
    fun `storage low banner needs a known free value below the design minimum`() {
        val visible = setOf("avf_linux")
        fun storage(free: Long, known: Boolean) = StorageUsage(emptyList(), free, 10_000_000_000L, known)
        val min = RuntimeEnvironmentsModel.MIN_FREE_FOR_BASE_INSTALL_BYTES
        assertEquals(500L * 1024 * 1024, min)

        assertTrue(
            RuntimeEnvironmentsModel.banners(null, storage(min - 1, true), "avf_linux", false, visible)
                .any { it.kind == RuntimeBannerKind.STORAGE_LOW },
        )
        assertTrue(
            RuntimeEnvironmentsModel.banners(null, storage(min, true), "avf_linux", false, visible)
                .none { it.kind == RuntimeBannerKind.STORAGE_LOW },
        )
        assertTrue(
            RuntimeEnvironmentsModel.banners(null, storage(0L, false), "avf_linux", false, visible)
                .none { it.kind == RuntimeBannerKind.STORAGE_LOW },
        )
    }

    @Test
    fun `tier switch is suggested only toward a visible backend that is really ready`() {
        val visible = setOf("avf_linux", "remote_ssh")
        val snap = snapshot(
            info("avf_linux", RuntimeState.NEEDS_SETUP),
            info("remote_ssh", RuntimeState.READY),
            info("local_pack", RuntimeState.READY),
        )
        val banners = RuntimeEnvironmentsModel.banners(snap, null, "avf_linux", false, visible)
        val suggest = banners.single { it.kind == RuntimeBannerKind.SUGGEST_TIER_SWITCH }
        assertEquals("remote_ssh", suggest.suggestedKind)

        val noneReady = snapshot(
            info("avf_linux", RuntimeState.NEEDS_SETUP),
            info("remote_ssh", RuntimeState.UNAVAILABLE),
            info("local_pack", RuntimeState.READY),
        )
        assertTrue(
            RuntimeEnvironmentsModel.banners(noneReady, null, "avf_linux", false, visible)
                .none { it.kind == RuntimeBannerKind.SUGGEST_TIER_SWITCH },
        )

        val effectiveFine = snapshot(info("avf_linux", RuntimeState.READY), info("remote_ssh", RuntimeState.READY))
        assertTrue(
            RuntimeEnvironmentsModel.banners(effectiveFine, null, "avf_linux", false, visible)
                .none { it.kind == RuntimeBannerKind.SUGGEST_TIER_SWITCH },
        )
    }

    @Test
    fun `storage groups are filtered by visible ids and clearable flag is preserved`() {
        val usage = StorageUsage(
            listOf(
                StorageGroupUsage("rootfs", 10, true, false),
                StorageGroupUsage("esm_cache", 20, true, true),
                StorageGroupUsage("projects", 30, true, false),
            ),
            freeBytes = 1, totalBytes = 2, freeKnown = true,
        )
        val shown = RuntimeEnvironmentsModel.storageRows(usage, setOf("esm_cache", "projects"))
        assertEquals(listOf("esm_cache", "projects"), shown.map { it.groupId })
        assertTrue(shown.first { it.groupId == "esm_cache" }.clearable)
        assertFalse(shown.first { it.groupId == "projects" }.clearable)
        assertNull(shown.firstOrNull { it.groupId == "rootfs" })
    }
}
