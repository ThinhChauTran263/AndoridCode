package dev.androidcode.app.data.storage

import android.content.Context
import android.net.Uri
import androidx.documentfile.provider.DocumentFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException

data class TransferSummary(
    val workspaceDir: File,
    val filesCopied: Int,
    val bytesCopied: Long,
)

/**
 * Storage Access Framework (`OpenDocumentTree`) import/export manager.
 * Copies project trees cleanly between shared device storage and private executable
 * workspace storage (`${filesDir}/home/projects/<slug>`) with strict canonical path jailing.
 */
class SafProjectTransfer(private val context: Context) {

    fun workspacesRoot(): File =
        File(File(context.filesDir, "home"), "projects").apply { mkdirs() }

    suspend fun importFromTreeUri(treeUri: Uri, requestedName: String? = null): Result<TransferSummary> =
        withContext(Dispatchers.IO) {
            runCatching {
                val rootDoc = DocumentFile.fromTreeUri(context, treeUri)
                    ?: throw IOException("Unable to open selected folder")
                val slug = sanitizeWorkspaceSlug(requestedName ?: rootDoc.name ?: "imported-project")
                val targetDir = resolveSafeChild(workspacesRoot(), slug)
                targetDir.mkdirs()

                var filesCopied = 0
                var bytesCopied = 0L

                fun copyDocTree(doc: DocumentFile, destDir: File) {
                    for (child in doc.listFiles()) {
                        val rawName = child.name ?: continue
                        val safeName = sanitizeSegment(rawName) ?: continue
                        if (safeName in IGNORED_IMPORT_NAMES) continue
                        val target = resolveSafeChild(destDir, safeName)
                        if (child.isDirectory) {
                            target.mkdirs()
                            copyDocTree(child, target)
                        } else if (child.isFile) {
                            context.contentResolver.openInputStream(child.uri)?.use { input ->
                                target.outputStream().use { output ->
                                    bytesCopied += input.copyTo(output)
                                }
                                filesCopied++
                            }
                        }
                    }
                }

                copyDocTree(rootDoc, targetDir)
                TransferSummary(targetDir, filesCopied, bytesCopied)
            }
        }

    suspend fun exportToTreeUri(workspaceDir: File, destTreeUri: Uri): Result<TransferSummary> =
        withContext(Dispatchers.IO) {
            runCatching {
                val canonicalRoot = workspaceDir.canonicalFile
                if (!canonicalRoot.exists() || !canonicalRoot.isDirectory) {
                    throw IOException("Workspace directory does not exist")
                }
                val rootDoc = DocumentFile.fromTreeUri(context, destTreeUri)
                    ?: throw IOException("Unable to open export destination")

                var filesCopied = 0
                var bytesCopied = 0L

                fun exportDir(srcDir: File, targetDoc: DocumentFile) {
                    val entries = srcDir.listFiles() ?: return
                    for (entry in entries) {
                        val safeName = sanitizeSegment(entry.name) ?: continue
                        if (safeName in IGNORED_EXPORT_NAMES) continue
                        val canonicalEntry = entry.canonicalFile
                        if (!canonicalEntry.path.startsWith(canonicalRoot.path)) continue

                        if (entry.isDirectory) {
                            val subDoc = targetDoc.findFile(safeName)?.takeIf { it.isDirectory }
                                ?: targetDoc.createDirectory(safeName)
                                ?: continue
                            exportDir(entry, subDoc)
                        } else if (entry.isFile) {
                            targetDoc.findFile(safeName)?.delete()
                            val created = targetDoc.createFile("application/octet-stream", safeName)
                                ?: continue
                            context.contentResolver.openOutputStream(created.uri)?.use { output ->
                                entry.inputStream().use { input ->
                                    bytesCopied += input.copyTo(output)
                                }
                                filesCopied++
                            }
                        }
                    }
                }

                exportDir(canonicalRoot, rootDoc)
                TransferSummary(canonicalRoot, filesCopied, bytesCopied)
            }
        }

    companion object {
        private val IGNORED_IMPORT_NAMES: Set<String> = setOf(".git", "node_modules", ".gradle", "build")
        private val IGNORED_EXPORT_NAMES: Set<String> = setOf("node_modules", ".gradle")

        /**
         * Converts an untrusted folder name into a safe lowercase slug for private storage.
         */
        fun sanitizeWorkspaceSlug(rawName: String): String {
            val cleaned = rawName.trim()
                .lowercase()
                .replace(Regex("[^a-z0-9._-]+"), "-")
                .trim('-', '.')
            return cleaned.ifEmpty { "project" }.take(48)
        }

        /**
         * Rejects path traversal segments (`..`, `.`, slashes, null bytes, control chars).
         */
        fun sanitizeSegment(segment: String): String? {
            if (segment.isBlank()) return null
            if (segment == "." || segment == "..") return null
            if (segment.contains('/') || segment.contains('\\') || segment.contains('\u0000')) {
                return null
            }
            if (segment.any { it.code < 0x20 }) return null
            return segment
        }

        /**
         * Ensures the resolved child stays strictly inside [parentDir] after canonicalization.
         */
        fun resolveSafeChild(parentDir: File, relativePath: String): File {
            val baseCanonical = parentDir.canonicalFile
            val segments = relativePath.split('/', '\\').filter { it.isNotEmpty() }
            require(segments.isNotEmpty()) { "Relative path must not be empty" }
            var current = baseCanonical
            for (seg in segments) {
                val safe = sanitizeSegment(seg)
                    ?: throw SecurityException("Unsafe path segment rejected: $seg")
                current = File(current, safe)
            }
            val resolved = current.canonicalFile
            val basePrefix = baseCanonical.path.trimEnd(File.separatorChar) + File.separatorChar
            if (resolved != baseCanonical && !resolved.path.startsWith(basePrefix)) {
                throw SecurityException("Path escape outside workspace rejected")
            }
            return resolved
        }
    }
}
