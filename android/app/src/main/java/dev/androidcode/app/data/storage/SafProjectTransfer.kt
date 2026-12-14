package dev.androidcode.app.data.storage

import android.content.Context
import android.content.Intent
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.FileObserver
import android.provider.DocumentsContract
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.documentfile.provider.DocumentFile
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap

data class TransferSummary(
    val workspaceDir: File,
    val filesCopied: Int,
    val bytesCopied: Long,
)

/**
 * Storage Access Framework (`OpenDocumentTree`) bidirectional import/export manager.
 *
 * Copies project trees cleanly between shared device storage (user-visible folders such as
 * `Internal shared storage > TestAndroidCode`) and private executable workspace storage
 * (`${filesDir}/home/projects/<slug>`) with strict canonical path jailing, persistent SAF
 * folder links, MIME-accurate file creation, and incremental auto-sync back to the phone folder.
 */
class SafProjectTransfer(private val context: Context) {

    private val linksLock = Any()
    private val workspaceMutexes = ConcurrentHashMap<String, Mutex>()

    fun workspacesRoot(): File =
        File(File(context.filesDir, "home"), "projects").apply { mkdirs() }

    fun conversationWorkspaceRoot(): File =
        File(File(context.filesDir, "home"), "workspace").apply { mkdirs() }

    private fun linksStoreFile(): File =
        File(File(context.filesDir, "home").apply { mkdirs() }, SAF_LINKS_FILE_NAME)

    private fun mutexForWorkspace(workspaceDir: File): Mutex {
        val key = runCatching { workspaceDir.canonicalPath }.getOrDefault(workspaceDir.absolutePath)
        return workspaceMutexes.computeIfAbsent(key) { Mutex() }
    }

    /**
     * Persists the SAF `OpenDocumentTree` URI permission (read + write) and stores the
     * canonical workspace -> treeUri mapping so edits created inside the private executable
     * mirror are automatically synced back to the user's real phone folder.
     */
    fun saveTreeLink(workspaceDir: File, treeUri: Uri) {
        runCatching {
            context.contentResolver.takePersistableUriPermission(
                treeUri,
                Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
            )
        }.onFailure { err ->
            Log.w(TAG, "Unable to persist SAF URI permission for $treeUri: ${err.message}")
        }
        val canonicalKey = runCatching { workspaceDir.canonicalPath }.getOrDefault(workspaceDir.absolutePath)
        synchronized(linksLock) {
            val map = readLinksLocked().toMutableMap()
            map[canonicalKey] = treeUri.toString()
            writeLinksLocked(map)
        }
    }

    fun getTreeLink(workspaceDir: File): Uri? {
        val canonicalKey = runCatching { workspaceDir.canonicalPath }.getOrDefault(workspaceDir.absolutePath)
        val raw = synchronized(linksLock) { readLinksLocked()[canonicalKey] }
        if (raw != null) {
            runCatching { Uri.parse(raw) }.getOrNull()?.let { return it }
        }
        return autoRecoverTreeLinkFromPersistedPermissions(workspaceDir)
    }

    fun listTreeLinks(): Map<File, Uri> {
        val raw = synchronized(linksLock) { readLinksLocked() }
        val result = LinkedHashMap<File, Uri>()
        for ((path, uriStr) in raw) {
            val dir = File(path)
            val uri = runCatching { Uri.parse(uriStr) }.getOrNull() ?: continue
            if (dir.exists() && dir.isDirectory) {
                result[dir] = uri
            }
        }
        // Auto-recover any project workspace whose phone folder already has a persisted SAF grant
        // (e.g., created in an earlier build before saf_workspace_links.json existed).
        val projectsDirs = runCatching { workspacesRoot().listFiles()?.filter { it.isDirectory }.orEmpty() }
            .getOrDefault(emptyList())
        for (dir in projectsDirs) {
            val canonical = runCatching { dir.canonicalFile }.getOrDefault(dir)
            if (result.keys.none { runCatching { it.canonicalPath }.getOrDefault(it.absolutePath) == canonical.path }) {
                autoRecoverTreeLinkFromPersistedPermissions(canonical)?.let { recovered ->
                    result[canonical] = recovered
                }
            }
        }
        return result
    }

    /**
     * Finds the deepest SAF-linked workspace root that contains [targetPath] (file or directory),
     * auto-recovering matching persisted SAF tree permissions if not yet recorded in the link map.
     */
    fun findTreeLinkForPath(targetPath: File): Pair<File, Uri>? {
        val canonicalTarget = runCatching { targetPath.canonicalFile }.getOrNull() ?: return null
        val targetNorm = canonicalTarget.path.trimEnd(File.separatorChar)
        val allLinks = listTreeLinks()
        var bestMatch: Pair<File, Uri>? = null
        var bestLen = -1
        for ((rootDir, uri) in allLinks) {
            val rootNorm = runCatching { rootDir.canonicalPath }.getOrDefault(rootDir.absolutePath)
                .trimEnd(File.separatorChar)
            val matches = targetNorm == rootNorm || targetNorm.startsWith(rootNorm + File.separatorChar)
            if (matches && rootNorm.length > bestLen) {
                bestMatch = File(rootNorm) to uri
                bestLen = rootNorm.length
            }
        }
        return bestMatch
    }

    /**
     * Scans Android's system-persisted `OpenDocumentTree` URI grants to automatically reconnect
     * a workspace directory (e.g., `projects/testandroidcode`) with its previously granted phone
     * folder (`Internal shared storage > TestAndroidCode`) even if `saf_workspace_links.json`
     * didn't exist when the folder was originally picked.
     */
    private fun autoRecoverTreeLinkFromPersistedPermissions(workspaceDir: File): Uri? {
        val targetSlug = sanitizeWorkspaceSlug(workspaceDir.name)
        if (targetSlug.isBlank()) return null
        val persisted = runCatching { context.contentResolver.persistedUriPermissions }.getOrNull()
            ?: return null
        for (perm in persisted) {
            if (!perm.isWritePermission || !perm.isReadPermission) continue
            val uri = perm.uri ?: continue
            val treeDocId = runCatching { DocumentsContract.getTreeDocumentId(uri) }.getOrNull()
            val relPath = extractPhoneRelativePath(treeDocId)
            val folderNameFromId = relPath?.substringAfterLast('/')?.trim()
            val folderNameFromDoc = if (folderNameFromId.isNullOrBlank()) {
                runCatching { DocumentFile.fromTreeUri(context, uri)?.name?.trim() }.getOrNull()
            } else {
                folderNameFromId
            }
            if (folderNameFromDoc.isNullOrBlank()) continue
            if (sanitizeWorkspaceSlug(folderNameFromDoc) == targetSlug) {
                val canonicalKey = runCatching { workspaceDir.canonicalPath }.getOrDefault(workspaceDir.absolutePath)
                synchronized(linksLock) {
                    val map = readLinksLocked().toMutableMap()
                    map[canonicalKey] = uri.toString()
                    writeLinksLocked(map)
                }
                Log.i(TAG, "Auto-recovered SAF tree link for ${workspaceDir.name} -> $uri")
                return uri
            }
        }
        return null
    }

    /**
     * Resolves a `DocumentsContract` document URI pointing at [treeUri] (or a nested
     * subdirectory inside it) suitable for launching Android's system File Manager.
     */
    fun resolveTreeDocumentUri(treeUri: Uri, relativeDirSegments: List<String> = emptyList()): Uri {
        val rootDocId = runCatching { DocumentsContract.getTreeDocumentId(treeUri) }.getOrNull()
        val rootDocUri = if (!rootDocId.isNullOrBlank()) {
            DocumentsContract.buildDocumentUriUsingTree(treeUri, rootDocId)
        } else {
            treeUri
        }
        if (relativeDirSegments.isEmpty()) return rootDocUri

        var currentDoc = DocumentFile.fromTreeUri(context, treeUri) ?: return rootDocUri
        for (segment in relativeDirSegments) {
            val safe = sanitizeSegment(segment) ?: return currentDoc.uri
            val child = currentDoc.findFile(safe)?.takeIf { it.isDirectory } ?: return currentDoc.uri
            currentDoc = child
        }
        return currentDoc.uri
    }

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
                saveTreeLink(targetDir, treeUri)
                TransferSummary(targetDir, filesCopied, bytesCopied)
            }
        }

    /**
     * Incrementally mirrors created and modified files from [workspaceDir] back to its linked
     * phone SAF folder (`destTreeUri`), preserving exact filenames (no bogus `.bin`/`.txt` suffixes)
     * and skipping unchanged files so single-file updates finish in milliseconds.
     */
    suspend fun syncWorkspaceToTreeUri(
        workspaceDir: File,
        destTreeUri: Uri,
        ignoredDirNames: Set<String> = IGNORED_AUTO_SYNC_NAMES,
    ): Result<TransferSummary> = withContext(Dispatchers.IO) {
        mutexForWorkspace(workspaceDir).withLock {
            runCatching {
                val canonicalRoot = workspaceDir.canonicalFile
                if (!canonicalRoot.exists() || !canonicalRoot.isDirectory) {
                    throw IOException("Workspace directory does not exist")
                }
                val rootDoc = DocumentFile.fromTreeUri(context, destTreeUri)
                    ?: throw IOException("Unable to open linked phone folder")
                if (!rootDoc.exists() || !rootDoc.canWrite()) {
                    throw IOException("Linked phone folder is no longer writable")
                }

                var filesCopied = 0
                var bytesCopied = 0L
                val writtenRelPaths = ArrayList<String>()

                fun syncDir(srcDir: File, targetDoc: DocumentFile, relPrefix: String) {
                    val entries = srcDir.listFiles() ?: return
                    val existingChildren = HashMap<String, DocumentFile>()
                    for (child in targetDoc.listFiles()) {
                        val name = child.name ?: continue
                        existingChildren[name] = child
                    }

                    for (entry in entries) {
                        val safeName = sanitizeSegment(entry.name) ?: continue
                        if (safeName in ignoredDirNames) continue
                        val canonicalEntry = runCatching { entry.canonicalFile }.getOrNull() ?: continue
                        val rootPrefix = canonicalRoot.path.trimEnd(File.separatorChar) + File.separatorChar
                        if (canonicalEntry.path != canonicalRoot.path && !canonicalEntry.path.startsWith(rootPrefix)) {
                            continue
                        }
                        val childRel = if (relPrefix.isEmpty()) safeName else "$relPrefix/$safeName"

                        if (entry.isDirectory) {
                            val existingDir = existingChildren[safeName]?.takeIf { it.isDirectory }
                                ?: runCatching { targetDoc.createDirectory(safeName) }.getOrNull()
                                ?: continue
                            syncDir(entry, existingDir, childRel)
                        } else if (entry.isFile) {
                            runCatching {
                                val existingFile = existingChildren[safeName]?.takeIf { it.isFile }
                                val srcLen = entry.length()
                                val srcMod = entry.lastModified()
                                if (existingFile != null &&
                                    existingFile.length() == srcLen &&
                                    existingFile.lastModified() >= srcMod - MTIME_TOLERANCE_MS
                                ) {
                                    return@runCatching
                                }

                                val written = writeFileToDocument(
                                    srcFile = entry,
                                    safeName = safeName,
                                    parentDoc = targetDoc,
                                    existingFile = existingFile,
                                )
                                if (written >= 0L) {
                                    bytesCopied += written
                                    filesCopied++
                                    writtenRelPaths.add(childRel)
                                }
                            }.onFailure { err ->
                                Log.w(TAG, "Skipping SAF file sync for $childRel: ${err.message}")
                            }
                        }
                    }
                }

                syncDir(canonicalRoot, rootDoc, "")
                if (writtenRelPaths.isNotEmpty()) {
                    notifyMediaScannerForSyncedFiles(destTreeUri, writtenRelPaths)
                }
                TransferSummary(canonicalRoot, filesCopied, bytesCopied)
            }
        }
    }

    suspend fun syncWorkspaceToLinkedTree(workspaceDir: File): Result<TransferSummary?> {
        val linkedUri = getTreeLink(workspaceDir) ?: return Result.success(null)
        return syncWorkspaceToTreeUri(workspaceDir, linkedUri).map { it }
    }

    suspend fun exportToTreeUri(workspaceDir: File, destTreeUri: Uri): Result<TransferSummary> {
        val result = syncWorkspaceToTreeUri(
            workspaceDir = workspaceDir,
            destTreeUri = destTreeUri,
            ignoredDirNames = IGNORED_EXPORT_NAMES,
        )
        if (result.isSuccess) {
            saveTreeLink(workspaceDir, destTreeUri)
        }
        return result
    }

    private fun writeFileToDocument(
        srcFile: File,
        safeName: String,
        parentDoc: DocumentFile,
        existingFile: DocumentFile?,
    ): Long {
        if (existingFile != null) {
            for (mode in arrayOf("wt", "rwt", "w")) {
                val overwritten = runCatching {
                    val out = context.contentResolver.openOutputStream(existingFile.uri, mode)
                        ?: return@runCatching -1L
                    out.use { output ->
                        srcFile.inputStream().use { input -> input.copyTo(output) }
                    }
                }.getOrDefault(-1L)
                if (overwritten >= 0L) return overwritten
            }
            runCatching { existingFile.delete() }
        }

        val mimeCandidates = linkedSetOf(
            resolveSafCreateMimeType(safeName),
            EXACT_NAME_FALLBACK_MIME,
            "application/octet-stream",
        )
        var created: DocumentFile? = null
        for (mime in mimeCandidates) {
            val attempt = runCatching { parentDoc.createFile(mime, safeName) }.getOrNull() ?: continue
            val actualName = attempt.name
            if (actualName != null && actualName != safeName && mime != "application/octet-stream") {
                // OEM DocumentsProvider appended a duplicate extension (e.g. foo.html.html); retry fallback MIME.
                runCatching { attempt.delete() }
                continue
            }
            created = attempt
            break
        }
        val targetDoc = created ?: return -1L
        return runCatching {
            val out = context.contentResolver.openOutputStream(targetDoc.uri, "w")
                ?: return@runCatching -1L
            out.use { output ->
                srcFile.inputStream().use { input -> input.copyTo(output) }
            }
        }.getOrDefault(-1L)
    }

    /**
     * Notifies Android's MediaStore about newly mirrored files inside `primary:<relPath>` folders
     * so OEM file managers (Xiaomi Mi File Explorer, Samsung My Files, Google Files) immediately
     * refresh folder item counts (`0 mục` -> `1 mục`) and show created files without manual reboot.
     */
    private fun notifyMediaScannerForSyncedFiles(destTreeUri: Uri, writtenRelPaths: List<String>) {
        runCatching {
            val treeDocId = DocumentsContract.getTreeDocumentId(destTreeUri)
            val baseRel = extractPhoneRelativePath(treeDocId) ?: return
            @Suppress("DEPRECATION")
            val primaryRoot = Environment.getExternalStorageDirectory() ?: return
            val scanPaths = writtenRelPaths
                .take(32)
                .map { rel -> File(File(primaryRoot, baseRel), rel).absolutePath }
                .toTypedArray()
            if (scanPaths.isNotEmpty()) {
                MediaScannerConnection.scanFile(context, scanPaths, null, null)
            }
        }
    }

    private fun readLinksLocked(): Map<String, String> {
        val file = linksStoreFile()
        if (!file.exists() || !file.isFile) return emptyMap()
        return runCatching {
            val text = file.readText()
            if (text.isBlank()) return emptyMap()
            val obj = JSONObject(text)
            val result = LinkedHashMap<String, String>()
            val keys = obj.keys()
            while (keys.hasNext()) {
                val k = keys.next()
                val v = obj.optString(k, "").trim()
                if (k.isNotBlank() && v.isNotBlank()) {
                    result[k] = v
                }
            }
            result
        }.getOrDefault(emptyMap())
    }

    private fun writeLinksLocked(links: Map<String, String>) {
        val file = linksStoreFile()
        val tmp = File(file.parentFile, "${file.name}.tmp")
        runCatching {
            val obj = JSONObject()
            for ((k, v) in links) {
                obj.put(k, v)
            }
            tmp.writeText(obj.toString())
            if (!tmp.renameTo(file)) {
                file.writeText(obj.toString())
                tmp.delete()
            }
        }.onFailure { err ->
            Log.w(TAG, "Failed persisting SAF workspace links: ${err.message}")
            runCatching { tmp.delete() }
        }
    }

    companion object {
        private const val TAG = "SafProjectTransfer"
        private const val SAF_LINKS_FILE_NAME = "saf_workspace_links.json"
        private const val MTIME_TOLERANCE_MS = 2_000L

        /**
         * Custom vendor MIME type intentionally unregistered in Android's `MimeTypeMap`, so
         * `ExternalStorageProvider` preserves exact developer filenames (`.rs`, `.tsx`, `.kt`,
         * `.toml`, `.env`, etc.) without appending `.bin` or `.txt`.
         */
        const val EXACT_NAME_FALLBACK_MIME: String = "application/x-androidcode-file"

        private val EXACT_SAF_EXTENSION_MIME: Map<String, String> = mapOf(
            "html" to "text/html",
            "htm" to "text/html",
            "svg" to "image/svg+xml",
            "css" to "text/css",
            "js" to "text/javascript",
            "json" to "application/json",
            "xml" to "application/xml",
            "txt" to "text/plain",
            "csv" to "text/csv",
            "png" to "image/png",
            "jpg" to "image/jpeg",
            "jpeg" to "image/jpeg",
            "gif" to "image/gif",
            "webp" to "image/webp",
            "pdf" to "application/pdf",
            "zip" to "application/zip",
            "mp4" to "video/mp4",
            "mp3" to "audio/mpeg",
            "wav" to "audio/wav",
        )

        private val IGNORED_IMPORT_NAMES: Set<String> = setOf("node_modules", ".gradle", "build")
        private val IGNORED_EXPORT_NAMES: Set<String> = setOf("node_modules", ".gradle")
        val IGNORED_AUTO_SYNC_NAMES: Set<String> = setOf(
            ".git",
            ".androidcode",
            "node_modules",
            ".gradle",
            "target",
            ".androidcode-checkpoints",
            "__pycache__",
        )

        /**
         * Resolves a SAF `DocumentFile.createFile(mime, displayName)` MIME type that matches
         * well-known media/web extensions (`html`, `svg`, `png`, `pdf`, `txt`, etc.) while using
         * [EXACT_NAME_FALLBACK_MIME] for source code extensions so Android's `ExternalStorageProvider`
         * never mutates filenames with `.bin` or `.txt`.
         */
        fun resolveSafCreateMimeType(fileName: String): String {
            val dotIdx = fileName.lastIndexOf('.')
            if (dotIdx <= 0 || dotIdx >= fileName.length - 1) {
                return EXACT_NAME_FALLBACK_MIME
            }
            val ext = fileName.substring(dotIdx + 1).lowercase(Locale.ROOT)
            EXACT_SAF_EXTENSION_MIME[ext]?.let { return it }
            val sysMime = runCatching {
                MimeTypeMap.getSingleton()?.getMimeTypeFromExtension(ext)
            }.getOrNull()
            if (!sysMime.isNullOrBlank()) {
                val reverseExt = runCatching {
                    MimeTypeMap.getSingleton()?.getExtensionFromMimeType(sysMime)
                }.getOrNull()
                if (reverseExt != null && reverseExt.equals(ext, ignoreCase = true)) {
                    return sysMime
                }
            }
            return EXACT_NAME_FALLBACK_MIME
        }

        /**
         * Extracts the human-readable phone storage relative path from a standard Android
         * `ExternalStorageProvider` tree document ID (e.g. `primary:TestAndroidCode` -> `TestAndroidCode`).
         */
        fun extractPhoneRelativePath(treeDocumentId: String?): String? {
            val raw = treeDocumentId?.trim() ?: return null
            if (!raw.startsWith("primary:")) return null
            val rel = raw.removePrefix("primary:").trim('/')
            return rel.ifEmpty { null }
        }

        /**
         * Computes relative path segments from [workspaceRoot] to [targetDir] (empty list if equal).
         */
        fun relativeDirSegments(workspaceRoot: File, targetDir: File): List<String> {
            val rootPath = runCatching { workspaceRoot.canonicalPath }.getOrDefault(workspaceRoot.absolutePath)
                .trimEnd(File.separatorChar)
            val targetPath = runCatching { targetDir.canonicalPath }.getOrDefault(targetDir.absolutePath)
                .trimEnd(File.separatorChar)
            if (targetPath == rootPath) return emptyList()
            val prefix = rootPath + File.separatorChar
            if (!targetPath.startsWith(prefix)) return emptyList()
            return targetPath.removePrefix(prefix)
                .split(File.separatorChar, '/', '\\')
                .mapNotNull(::sanitizeSegment)
        }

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

/**
 * Lightweight, debounced `inotify` ([FileObserver]) monitor that automatically mirrors any file
 * created or edited by the Rust agent (including across `:core` -> main process boundaries) into
 * each workspace's linked phone SAF folder in real time.
 */
class SafWorkspaceAutoSync(
    private val safTransfer: SafProjectTransfer,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val observersLock = Any()
    private val activeObservers = ArrayList<FileObserver>()
    private val pendingJobs = ConcurrentHashMap<String, Job>()

    fun refreshWatchers() {
        val links = safTransfer.listTreeLinks()
        synchronized(observersLock) {
            stopObserversLocked()
            var watchedCount = 0
            for ((workspaceDir, _) in links) {
                val dirsToWatch = collectWatchableDirs(workspaceDir, MAX_WATCHED_DIRS - watchedCount)
                for (dir in dirsToWatch) {
                    val observer = createDirObserver(workspaceDir, dir)
                    runCatching { observer.startWatching() }
                        .onSuccess {
                            activeObservers.add(observer)
                            watchedCount++
                        }
                }
                if (watchedCount >= MAX_WATCHED_DIRS) break
            }
        }
    }

    fun scheduleSync(workspaceDir: File, debounceMs: Long = DEFAULT_DEBOUNCE_MS) {
        val key = runCatching { workspaceDir.canonicalPath }.getOrDefault(workspaceDir.absolutePath)
        pendingJobs.remove(key)?.cancel()
        pendingJobs[key] = scope.launch {
            if (debounceMs > 0L) delay(debounceMs)
            safTransfer.syncWorkspaceToLinkedTree(workspaceDir)
                .onFailure { err ->
                    Log.w(TAG, "Auto-sync failed for ${workspaceDir.name}: ${err.message}")
                }
        }
    }

    suspend fun syncWorkspaceNow(workspaceDir: File): Result<TransferSummary?> {
        val key = runCatching { workspaceDir.canonicalPath }.getOrDefault(workspaceDir.absolutePath)
        pendingJobs.remove(key)?.cancel()
        return safTransfer.syncWorkspaceToLinkedTree(workspaceDir)
    }

    fun syncAllLinkedAsync() {
        val links = safTransfer.listTreeLinks()
        for ((workspaceDir, _) in links) {
            scheduleSync(workspaceDir, debounceMs = 0L)
        }
    }

    fun stop() {
        synchronized(observersLock) {
            stopObserversLocked()
        }
        pendingJobs.values.forEach { it.cancel() }
        pendingJobs.clear()
        scope.cancel()
    }

    private fun stopObserversLocked() {
        for (obs in activeObservers) {
            runCatching { obs.stopWatching() }
        }
        activeObservers.clear()
    }

    private fun collectWatchableDirs(root: File, limit: Int): List<File> {
        if (limit <= 0 || !root.exists() || !root.isDirectory) return emptyList()
        val result = ArrayList<File>()
        val queue = ArrayDeque<File>()
        queue.add(root)
        while (queue.isNotEmpty() && result.size < limit) {
            val cur = queue.removeFirst()
            result.add(cur)
            val children = cur.listFiles() ?: continue
            for (child in children) {
                if (child.isDirectory && child.name !in SafProjectTransfer.IGNORED_AUTO_SYNC_NAMES) {
                    queue.add(child)
                }
            }
        }
        return result
    }

    private fun createDirObserver(workspaceRoot: File, observedDir: File): FileObserver {
        val mask = FileObserver.CLOSE_WRITE or
            FileObserver.MOVED_TO or
            FileObserver.CREATE or
            FileObserver.MODIFY
        val onFsEvent: (Int, String?) -> Unit = { event, relName ->
            val name = relName?.trim().orEmpty()
            if (name.isEmpty() || name !in SafProjectTransfer.IGNORED_AUTO_SYNC_NAMES) {
                if ((event and FileObserver.CREATE) != 0 && name.isNotEmpty()) {
                    val created = File(observedDir, name)
                    if (created.isDirectory) {
                        scope.launch { refreshWatchers() }
                    }
                }
                scheduleSync(workspaceRoot, DEFAULT_DEBOUNCE_MS)
            }
        }
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            object : FileObserver(observedDir, mask) {
                override fun onEvent(event: Int, path: String?) = onFsEvent(event, path)
            }
        } else {
            @Suppress("DEPRECATION")
            object : FileObserver(observedDir.absolutePath, mask) {
                override fun onEvent(event: Int, path: String?) = onFsEvent(event, path)
            }
        }
    }

    private companion object {
        const val TAG = "SafWorkspaceAutoSync"
        const val DEFAULT_DEBOUNCE_MS = 350L
        const val MAX_WATCHED_DIRS = 64
    }
}
