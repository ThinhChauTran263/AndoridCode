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

    @Test
    fun `resolves MIME-safe SAF types without corrupting code extensions`() {
        assertEquals("text/html", SafProjectTransfer.resolveSafCreateMimeType("pelican-bicycle.html"))
        assertEquals("text/html", SafProjectTransfer.resolveSafCreateMimeType("index.htm"))
        assertEquals("image/svg+xml", SafProjectTransfer.resolveSafCreateMimeType("diagram.svg"))
        assertEquals("text/css", SafProjectTransfer.resolveSafCreateMimeType("styles.css"))
        assertEquals("text/javascript", SafProjectTransfer.resolveSafCreateMimeType("app.js"))
        assertEquals("application/json", SafProjectTransfer.resolveSafCreateMimeType("package.json"))
        // Developer source extensions must use custom fallback MIME so ExternalStorageProvider never appends .bin/.txt
        assertEquals(
            SafProjectTransfer.EXACT_NAME_FALLBACK_MIME,
            SafProjectTransfer.resolveSafCreateMimeType("main.rs"),
        )
        assertEquals(
            SafProjectTransfer.EXACT_NAME_FALLBACK_MIME,
            SafProjectTransfer.resolveSafCreateMimeType("App.tsx"),
        )
        assertEquals(
            SafProjectTransfer.EXACT_NAME_FALLBACK_MIME,
            SafProjectTransfer.resolveSafCreateMimeType("Cargo.toml"),
        )
        assertEquals(
            SafProjectTransfer.EXACT_NAME_FALLBACK_MIME,
            SafProjectTransfer.resolveSafCreateMimeType(".gitignore"),
        )
    }

    @Test
    fun `extracts phone relative path and nested workspace segments`() {
        assertEquals(
            "TestAndroidCode",
            SafProjectTransfer.extractPhoneRelativePath("primary:TestAndroidCode"),
        )
        assertEquals(
            "Documents/MyApp",
            SafProjectTransfer.extractPhoneRelativePath("primary:Documents/MyApp/"),
        )
        assertNull(SafProjectTransfer.extractPhoneRelativePath("primary:"))
        assertNull(SafProjectTransfer.extractPhoneRelativePath("1234-5678:External"))

        val root = tempFolder.newFolder("ws-rel")
        val nested = File(root, "src/web/assets").apply { mkdirs() }
        assertEquals(emptyList<String>(), SafProjectTransfer.relativeDirSegments(root, root))
        assertEquals(listOf("src", "web", "assets"), SafProjectTransfer.relativeDirSegments(root, nested))
    }
}
