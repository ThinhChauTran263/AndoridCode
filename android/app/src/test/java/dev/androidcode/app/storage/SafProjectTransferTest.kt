package dev.androidcode.app.storage

import dev.androidcode.app.data.storage.SafProjectTransfer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class SafProjectTransferTest {

    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun `sanitizes workspace slugs and rejects traversal segments`() {
        assertEquals("my-vite-app", SafProjectTransfer.sanitizeWorkspaceSlug("  My Vite App!! "))
        assertEquals("project", SafProjectTransfer.sanitizeWorkspaceSlug("..."))

        assertNull(SafProjectTransfer.sanitizeSegment(".."))
        assertNull(SafProjectTransfer.sanitizeSegment("."))
        assertNull(SafProjectTransfer.sanitizeSegment("a/b"))
        assertNull(SafProjectTransfer.sanitizeSegment("a\\b"))
        assertNull(SafProjectTransfer.sanitizeSegment("bad\u0000name"))
        assertEquals("index.ts", SafProjectTransfer.sanitizeSegment("index.ts"))
    }

    @Test
    fun `enforces canonical path jail inside workspace root`() {
        val root = tempFolder.newFolder("ws-root")
        val inside = SafProjectTransfer.resolveSafeChild(root, "src/app/main.ts")
        assertTrue(inside.path.startsWith(root.canonicalPath + File.separator))

        assertThrows(SecurityException::class.java) {
            SafProjectTransfer.resolveSafeChild(root, "../db/androidcode.db")
        }
    }
}
