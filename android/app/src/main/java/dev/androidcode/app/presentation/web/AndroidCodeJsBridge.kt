package dev.androidcode.app.presentation.web

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import android.webkit.JavascriptInterface
import org.json.JSONArray
import org.json.JSONObject
import dev.androidcode.app.core.AutomationWorkScheduler
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.domain.security.SecretMasker
import java.io.File
import java.net.URI
import java.util.Locale
import java.util.UUID
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * Pure security and normalization helpers for [AndroidCodeJsBridge] (100% JVM unit-testable).
 */
object AndroidCodeBridgeSecurity {

    private val EXTENSION_MIME_MAP: Map<String, String> = mapOf(
        ".pdf" to "application/pdf",
        ".txt" to "text/plain",
        ".md" to "text/markdown",
        ".csv" to "text/csv",
        ".tsv" to "text/tab-separated-values",
        ".json" to "application/json",
        ".xml" to "application/xml",
        ".html" to "text/html",
        ".htm" to "text/html",
        ".css" to "text/css",
        ".js" to "application/javascript",
        ".ts" to "text/plain",
        ".kt" to "text/plain",
        ".rs" to "text/plain",
        ".py" to "text/x-python",
        ".png" to "image/png",
        ".jpg" to "image/jpeg",
        ".jpeg" to "image/jpeg",
        ".webp" to "image/webp",
        ".gif" to "image/gif",
        ".svg" to "image/svg+xml",
        ".zip" to "application/zip",
        ".docx" to "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ".xlsx" to "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ".pptx" to "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    )

    /**
     * Normalizes optional strings passed across Chromium's JavaBridge where JS `undefined` or
     * `null` can occasionally arrive as literal `"undefined"` / `"null"` strings.
     */
    fun normalizeJsOptionalString(raw: String?): String? {
        val trimmed = raw?.trim() ?: return null
        if (trimmed.isEmpty()) return null
        if (trimmed == "undefined" || trimmed == "null") return null
        return trimmed
    }

    /**
     * Strictly allows only external `http://` and `https://` URLs with a valid non-blank host
     * and no embedded control characters. Blocks `file:`, `javascript:`, `content:`, `intent:`,
     * `data:`, and malformed URIs.
     */
    fun isSafeExternalUrl(rawUrl: String?): Boolean {
        val candidate = normalizeJsOptionalString(rawUrl) ?: return false
        if (candidate.any { it.code < 0x20 || it.code == 0x7F }) return false
        return try {
            val uri = URI(candidate)
            val scheme = uri.scheme?.lowercase(Locale.ROOT) ?: return false
            val host = uri.host?.trim().orEmpty()
            (scheme == "http" || scheme == "https") && host.isNotEmpty()
        } catch (_: Exception) {
            false
        }
    }

    /**
     * Returns true iff [rawUrl] targets our local offline `WebViewAssetLoader` UI origin.
     */
    fun isAppAssetUiUrl(rawUrl: String?): Boolean {
        val candidate = normalizeJsOptionalString(rawUrl) ?: return false
        return try {
            val uri = URI(candidate)
            val scheme = uri.scheme?.lowercase(Locale.ROOT)
            val host = uri.host?.lowercase(Locale.ROOT)
            val path = uri.path.orEmpty()
            scheme == "https" &&
                host == ZCodeWebShellContract.APP_ASSETS_DOMAIN &&
                (path == "/ui" || path.startsWith(ZCodeWebShellContract.UI_PATH_PREFIX))
        } catch (_: Exception) {
            false
        }
    }

    /**
     * Canonicalizes [rawPath] and verifies it exists (as either a file or a directory) strictly
     * inside one of [allowedRoots].
     */
    fun resolveWorkspacePath(rawPath: String?, allowedRoots: List<File>): File? {
        val candidate = resolvePathWithinAllowedRoots(rawPath, allowedRoots) ?: return null
        return candidate.takeIf { it.exists() }
    }

    /**
     * Returns true when [file] should be opened via the authenticated loopback HTTP server in a
     * real browser (so HTML5, SVG animations, CSS, JS, and relative assets render natively).
     */
    fun isBrowserPreviewableFile(file: File): Boolean {
        val ext = file.extension.lowercase(Locale.ROOT)
        return ext == "html" || ext == "htm" || ext == "svg" || ext == "xhtml"
    }

    /**
     * Builds the authenticated loopback HTTP preview URL served by `ac-zcode-bridge`:
     * `http://127.0.0.1:<port>/local-preview/<token>/fs/<percent-encoded-segments>`.
     */
    fun buildLocalPreviewUrl(port: Int, token: String, file: File): String? {
        if (port !in 1..65535 || token.isBlank()) return null
        val normalized = runCatching { file.canonicalPath }.getOrDefault(file.absolutePath)
            .replace('\\', '/')
            .trimStart('/')
        if (normalized.isEmpty()) return null
        val encodedPath = normalized.split('/')
            .filter { it.isNotEmpty() }
            .joinToString("/") { encodePathSegment(it) }
        return "http://127.0.0.1:$port/local-preview/${encodePathSegment(token)}/fs/$encodedPath"
    }

    fun resolveMimeTypeForFile(file: File, explicitMime: String? = null): String {
        normalizeJsOptionalString(explicitMime)?.let { return it }
        val ext = file.extension.lowercase(Locale.ROOT)
        if (ext.isNotEmpty()) {
            EXTENSION_MIME_MAP[".$ext"]?.let { return it }
            runCatching { android.webkit.MimeTypeMap.getSingleton()?.getMimeTypeFromExtension(ext) }
                .getOrNull()
                ?.takeIf { it.isNotBlank() }
                ?.let { return it }
        }
        return "*/*"
    }

    private fun encodePathSegment(segment: String): String {
        val bytes = segment.toByteArray(Charsets.UTF_8)
        val out = StringBuilder(bytes.size)
        val hex = "0123456789ABCDEF"
        for (b in bytes) {
            val c = b.toInt() and 0xFF
            val unreserved = (c in 'a'.code..'z'.code) ||
                (c in 'A'.code..'Z'.code) ||
                (c in '0'.code..'9'.code) ||
                c == '-'.code || c == '_'.code || c == '.'.code || c == '~'.code
            if (unreserved) {
                out.append(c.toChar())
            } else {
                out.append('%')
                out.append(hex[(c ushr 4) and 0x0F])
                out.append(hex[c and 0x0F])
            }
        }
        return out.toString()
    }

    /**
     * Canonicalizes [filePath] and verifies it exists as a regular file strictly inside one of
     * [allowedRoots] (preventing directory traversal and private-state leaks such as `run/` or
     * Keystore/SharedPreferences files).
     */
    fun resolveShareableFile(filePath: String?, allowedRoots: List<File>): File? {
        val candidate = resolvePathWithinAllowedRoots(filePath, allowedRoots) ?: return null
        return candidate.takeIf { it.exists() && it.isFile }
    }

    /**
     * Canonicalizes [workspacePath] and verifies it exists as a directory strictly inside one of
     * [allowedRoots].
     */
    fun resolveExportWorkspaceDir(workspacePath: String?, allowedRoots: List<File>): File? {
        val candidate = resolvePathWithinAllowedRoots(workspacePath, allowedRoots) ?: return null
        return candidate.takeIf { it.exists() && it.isDirectory }
    }

    private fun resolvePathWithinAllowedRoots(rawPath: String?, allowedRoots: List<File>): File? {
        val cleaned = normalizeJsOptionalString(rawPath) ?: return null
        if (cleaned.contains('\u0000')) return null
        if (allowedRoots.isEmpty()) return null

        val canonicalRoots = allowedRoots.mapNotNull { root ->
            runCatching { root.canonicalFile }.getOrNull()
        }
        if (canonicalRoots.isEmpty()) return null

        fun isInsideAllowedRoots(canonical: File): Boolean = canonicalRoots.any { root ->
            val rootPath = root.path.trimEnd(File.separatorChar)
            val prefix = rootPath + File.separatorChar
            canonical.path == rootPath || canonical.path.startsWith(prefix)
        }

        val rawFile = File(cleaned)
        if (rawFile.isAbsolute) {
            val canonical = runCatching { rawFile.canonicalFile }.getOrNull()
            if (canonical != null && isInsideAllowedRoots(canonical) && canonical.exists()) {
                return canonical
            }
        }

        val relCandidate = cleaned.trimStart('/', '\\')
        val relSegments = relCandidate.split('/', '\\').filter { it.isNotEmpty() }
        val isSafeRelative = relSegments.isNotEmpty() && relSegments.none { it == "." || it == ".." }
        if (!isSafeRelative) {
            // Preserve non-existent absolute path inside roots for legacy callers if any
            val fallbackCanon = if (rawFile.isAbsolute) runCatching { rawFile.canonicalFile }.getOrNull() else null
            return fallbackCanon?.takeIf { isInsideAllowedRoots(it) }
        }

        // 1. Direct match inside any allowed root
        for (root in canonicalRoots) {
            val probe = runCatching { File(root, relCandidate).canonicalFile }.getOrNull() ?: continue
            if (isInsideAllowedRoots(probe) && probe.exists()) {
                return probe
            }
        }

        // 2. Search immediate project subdirectories (e.g. projects/<workspace>/pelican-bicycle.html),
        // picking the most recently modified match strictly inside canonicalRoots.
        var bestMatch: File? = null
        var bestMtime = Long.MIN_VALUE
        for (root in canonicalRoots) {
            val children = root.listFiles() ?: continue
            for (child in children) {
                if (!child.isDirectory) continue
                val probe = runCatching { File(child, relCandidate).canonicalFile }.getOrNull() ?: continue
                if (!isInsideAllowedRoots(probe) || !probe.exists()) continue
                val mtime = probe.lastModified()
                if (bestMatch == null || mtime > bestMtime) {
                    bestMatch = probe
                    bestMtime = mtime
                }
            }
        }
        if (bestMatch != null) {
            return bestMatch
        }

        // Preserve non-existent path inside roots only when rawFile was not an escaping path
        if (!rawFile.isAbsolute) {
            for (root in canonicalRoots) {
                val probe = runCatching { File(root, relCandidate).canonicalFile }.getOrNull() ?: continue
                if (isInsideAllowedRoots(probe)) {
                    return probe
                }
            }
        }
        return null
    }

    /**
     * Converts an HTML `accept` filter (e.g. `.pdf,.json,image/png`) into Android
     * `ActivityResultContracts.OpenDocument` MIME types.
     */
    fun parseAcceptMimeTypes(accept: String?): Array<String> {
        val cleaned = normalizeJsOptionalString(accept) ?: return arrayOf("*/*")
        val tokens = cleaned.split(',')
            .map { it.trim().lowercase(Locale.ROOT) }
            .filter { it.isNotEmpty() }
        if (tokens.isEmpty()) return arrayOf("*/*")

        val resolved = LinkedHashSet<String>()
        for (token in tokens) {
            when {
                token == "*/*" || token == "*" -> return arrayOf("*/*")
                token.contains('/') -> resolved.add(token)
                token.startsWith(".") -> resolved.add(EXTENSION_MIME_MAP[token] ?: "*/*")
                else -> resolved.add(EXTENSION_MIME_MAP[".$token"] ?: "*/*")
            }
        }
        return if (resolved.isEmpty() || "*/*" in resolved) {
            arrayOf("*/*")
        } else {
            resolved.toTypedArray()
        }
    }

    private const val MASKED_SECRET_SENTINEL: String = "••••••••"
    private const val MAX_CREDENTIAL_REF_LENGTH: Int = 160

    fun normalizeThemeMode(mode: String?): AppThemeMode? {
        return when (normalizeJsOptionalString(mode)?.lowercase(Locale.ROOT)) {
            "dark", "zai-dark" -> AppThemeMode.DARK
            "light", "zai-light" -> AppThemeMode.LIGHT
            "system" -> AppThemeMode.SYSTEM
            else -> null
        }
    }

    /**
     * Validates and normalizes a credential reference passed from JS before touching
     * Android Hardware Keystore. Rejects blank values, control chars, and path traversal.
     */
    fun normalizeCredentialRef(raw: String?): String? {
        val cleaned = normalizeJsOptionalString(raw) ?: return null
        if (cleaned.length > MAX_CREDENTIAL_REF_LENGTH) return null
        if (cleaned.any { it.code < 0x20 || it.code == 0x7F }) return null
        if (cleaned.contains('/') || cleaned.contains('\\') || cleaned.contains("..")) return null
        if (cleaned.none { it.isLetterOrDigit() }) return null
        return cleaned
    }

    /**
     * Validates a raw API secret passed from JS before persisting to Android Hardware Keystore.
     * Rejects empty strings, JS `"null"`/`"undefined"`, and masked bullet sentinels (`"••••••••"`).
     */
    fun normalizeCredentialSecret(raw: String?): String? {
        val cleaned = normalizeJsOptionalString(raw) ?: return null
        if (cleaned == MASKED_SECRET_SENTINEL) return null
        if (cleaned.all { it == '\u2022' }) return null
        return cleaned
    }
}

/**
 * Host contract invoked by [AndroidCodeJsBridge] to dispatch native Android OS features
 * (SAF pickers, Voice Recognition, TTS, Clipboard, Native Pro PTY Terminal, Native Preview, Share Sheet).
 */
interface AndroidCodeBridgeHost {
    fun onSelectDirectoryAsync(callbackId: String)
    fun onSelectFileAsync(callbackId: String, mimeTypes: Array<String>)
    fun onOpenExternal(url: String)
    fun onOpenNativeTerminal(workspacePath: String?, initialCommand: String?)
    fun onOpenNativePreview(url: String?)
    fun onOpenNativePreviewWithVault(url: String?, vaultJson: String?) {
        onOpenNativePreview(url)
    }
    /** P2-09: open native Settings -> Runtime Environments / Storage. */
    fun onOpenRuntimeEnvironments() {}
    fun onOpenStorageSettings() {}
    fun onOpenFileInBrowser(filePath: String): Boolean = false
    fun onOpenLocalFile(filePath: String, mimeType: String?): Boolean = false
    fun onOpenInFileManager(path: String, callbackId: String?) {}
    fun onSyncWorkspaceSaf(path: String?) {}
    fun onShareFile(filePath: String, mimeType: String?)
    fun onImportWorkspaceSaf()
    fun onExportWorkspaceSaf(workspacePath: String?)
    fun onVoiceInput(callbackId: String, locale: String?)
    fun onStopVoiceInput() {}
    fun onSpeakText(text: String, locale: String?)
    fun onSpeakText(text: String, locale: String?, speechRate: Float) {
        onSpeakText(text, locale)
    }
    fun onSpeakTextWithOptions(
        text: String,
        locale: String?,
        speechRate: Float,
        pitch: Float,
        voiceHint: String?,
        utteranceId: String?,
    ) {
        onSpeakText(text, locale, speechRate)
    }
    fun onStopSpeaking()
    fun onGetTtsVoicesJson(): String = "[]"
    fun onCopyClipboard(text: String): Boolean
    fun onReadClipboard(): String?
    fun onNotifyReady()
    fun onSetTheme(mode: AppThemeMode)
    fun getDeviceId(): String
    fun onShowToast(message: String)
    fun onScheduleAutomation(jobId: String, delaySeconds: Long): Boolean = false
    fun onCancelAutomation(jobId: String): Boolean = false
    fun onSchedulePeriodicAutomation(intervalMinutes: Long): Boolean = false
    fun onCancelAllAutomations(): Boolean = false
    fun onPutCredentialSecret(credentialRef: String, secret: String): Boolean = false
    fun onDeleteCredentialSecret(credentialRef: String): Boolean = false
    fun onGetFloatingPopupConfigJson(): String =
        "{\"enabled\":false,\"onlyWhenActive\":false,\"hasOverlayPermission\":false,\"hasNotificationPermission\":true}"
    fun onSetFloatingPopupEnabled(enabled: Boolean): String = onGetFloatingPopupConfigJson()
    fun onSetFloatingPopupOnlyWhenActive(onlyWhenActive: Boolean): String = onGetFloatingPopupConfigJson()
    fun onRequestOverlayPermission(): Boolean = false
    fun onSyncTaskNotificationPrefs(enabled: Boolean, soundEnabled: Boolean) {}
    fun onOpenOAuthCustomTab(url: String): Boolean = false
    fun onRequestAndroidPermissions(permissions: Array<String>, callbackId: String) {}
    fun onOpenSystemSettings(kind: String): Boolean = false
    fun onGetVaultHardwareSecurityJson(): String =
        "{\"deviceSecure\":false,\"biometricHardwareReady\":false,\"securityLevel\":\"Software\",\"isHardwareBacked\":false,\"summary\":\"Software-backed Keystore (AES-256-GCM)\"}"
    fun onAuthenticateVaultBiometric(title: String, subtitle: String, callbackId: String) {}
    fun onRequestVaultPolicyChange(patchJson: String, title: String, subtitle: String, callbackId: String) {}
    fun onToggleRawEgressVpnDebug(start: Boolean, allowedHostsCsv: String, durationMs: Long): String =
        "{\"ok\":false,\"error\":\"disabled_in_release\"}"
}

/**
 * Lifecycle-safe wrapper around Android's native [TextToSpeech] engine powering read-aloud TTS
 * from the embedded ZCode WebView (`window.AndroidCodeBridge.speakText` / `stopSpeaking`).
 */
class AndroidTtsController(
    private val appContext: Context,
    private val onUtteranceEvent: ((event: String, utteranceId: String) -> Unit)? = null,
) {

    private data class PendingSpeech(
        val text: String,
        val localeTag: String?,
        val speechRate: Float,
        val pitch: Float,
        val voiceHint: String?,
        val utteranceId: String,
    )

    private val lock = Any()
    private var tts: TextToSpeech? = null
    private var ready: Boolean = false
    private var initializing: Boolean = false
    private var pending: PendingSpeech? = null

    fun speak(
        text: String,
        localeTag: String? = null,
        speechRate: Float = 1.0f,
        pitch: Float = 1.0f,
        voiceHint: String? = null,
        utteranceId: String? = null,
    ) {
        val cleaned = text.trim()
        if (cleaned.isEmpty()) return
        val maxLen = runCatching { TextToSpeech.getMaxSpeechInputLength() }.getOrDefault(3900)
            .coerceIn(200, 4000)
        val bounded = if (cleaned.length > maxLen) cleaned.take(maxLen) else cleaned
        val clampedRate = speechRate.takeIf { it.isFinite() }?.coerceIn(0.5f, 2.0f) ?: 1.0f
        val clampedPitch = pitch.takeIf { it.isFinite() }?.coerceIn(0.5f, 1.8f) ?: 1.0f
        val resolvedId = utteranceId?.trim()?.takeIf { it.isNotEmpty() } ?: "ac_tts_${UUID.randomUUID()}"
        val request = PendingSpeech(
            text = bounded,
            localeTag = localeTag,
            speechRate = clampedRate,
            pitch = clampedPitch,
            voiceHint = voiceHint?.trim()?.takeIf { it.isNotEmpty() },
            utteranceId = resolvedId,
        )

        synchronized(lock) {
            val engine = tts
            if (engine != null && ready) {
                speakInternal(engine, request)
                return
            }
            pending = request
            if (!initializing) {
                initializing = true
                runCatching {
                    tts = TextToSpeech(appContext.applicationContext) { status ->
                        synchronized(lock) {
                            initializing = false
                            if (status == TextToSpeech.SUCCESS) {
                                ready = true
                                val activeEngine = tts
                                activeEngine?.setOnUtteranceProgressListener(
                                    object : UtteranceProgressListener() {
                                        override fun onStart(id: String?) {
                                            if (!id.isNullOrBlank()) {
                                                onUtteranceEvent?.invoke("start", id)
                                            }
                                        }

                                        override fun onDone(id: String?) {
                                            if (!id.isNullOrBlank()) {
                                                onUtteranceEvent?.invoke("done", id)
                                            }
                                        }

                                        @Deprecated("Deprecated in Android API")
                                        override fun onError(id: String?) {
                                            if (!id.isNullOrBlank()) {
                                                onUtteranceEvent?.invoke("error", id)
                                            }
                                        }

                                        override fun onError(id: String?, errorCode: Int) {
                                            if (!id.isNullOrBlank()) {
                                                onUtteranceEvent?.invoke("error", id)
                                            }
                                        }
                                    },
                                )
                                val queued = pending
                                pending = null
                                if (activeEngine != null && queued != null) {
                                    speakInternal(activeEngine, queued)
                                }
                            } else {
                                ready = false
                                val dropped = pending
                                pending = null
                                if (dropped != null) {
                                    onUtteranceEvent?.invoke("error", dropped.utteranceId)
                                }
                            }
                        }
                    }
                }.onFailure {
                    initializing = false
                    ready = false
                    val dropped = pending
                    pending = null
                    if (dropped != null) {
                        onUtteranceEvent?.invoke("error", dropped.utteranceId)
                    }
                }
            }
        }
    }

    fun listVoicesJson(): String {
        val arr = JSONArray()
        val engine = synchronized(lock) { if (ready) tts else null } ?: return "[]"
        val voices = runCatching { engine.voices?.toList().orEmpty() }.getOrDefault(emptyList())
        voices.sortedBy { it.name }.take(80).forEach { v ->
            val obj = JSONObject()
            obj.put("name", v.name)
            obj.put("locale", v.locale?.toLanguageTag().orEmpty())
            obj.put("quality", v.quality)
            obj.put("networkRequired", v.isNetworkConnectionRequired)
            arr.put(obj)
        }
        return arr.toString()
    }

    fun stop() {
        synchronized(lock) {
            pending = null
            runCatching { tts?.stop() }
        }
    }

    fun shutdown() {
        synchronized(lock) {
            pending = null
            ready = false
            initializing = false
            runCatching {
                tts?.stop()
                tts?.shutdown()
            }
            tts = null
        }
    }

    private fun detectAutoLocale(text: String): Locale {
        var viMarks = 0
        var cjk = 0
        var jp = 0
        var kr = 0
        var arabic = 0
        for (ch in text) {
            val code = ch.code
            when {
                ch in "ăâđêôơưĂÂĐÊÔƠƯáàảãạấầẩẫậắằẳẵặéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ" -> viMarks++
                code in 0x3040..0x30FF -> jp++
                code in 0xAC00..0xD7AF -> kr++
                code in 0x4E00..0x9FFF -> cjk++
                code in 0x0600..0x06FF -> arabic++
            }
        }
        return when {
            viMarks >= 2 -> Locale.forLanguageTag("vi-VN")
            jp >= 2 -> Locale.JAPAN
            kr >= 2 -> Locale.KOREA
            cjk >= 3 -> Locale.SIMPLIFIED_CHINESE
            arabic >= 3 -> Locale.forLanguageTag("ar-EG")
            else -> Locale.US
        }
    }

    private fun selectBestVoice(engine: TextToSpeech, targetLocale: Locale, voiceHint: String?) {
        val voices = runCatching { engine.voices?.toList().orEmpty() }.getOrDefault(emptyList())
        if (voices.isEmpty()) return

        // 1. Direct match by Android voice name
        if (!voiceHint.isNullOrBlank()) {
            voices.firstOrNull { it.name.equals(voiceHint, ignoreCase = true) }?.let { exact ->
                engine.voice = exact
                return
            }
        }

        // 2. Match voices in the requested language: prioritize highest neural/natural quality
        //    (QUALITY_VERY_HIGH / QUALITY_HIGH / neural Wavenet voices) instead of legacy robotic voices,
        //    and spread personas deterministically across genuinely distinct installed voices!
        val lang = targetLocale.language
        val candidates = voices
            .filter { it.locale?.language.equals(lang, ignoreCase = true) }
            .sortedWith(
                compareByDescending<android.speech.tts.Voice> {
                    it.locale?.country.equals(targetLocale.country, ignoreCase = true)
                }.thenByDescending { it.quality }
                    .thenByDescending { v ->
                        val n = v.name.lowercase(Locale.ROOT)
                        n.contains("-network") || n.contains("neural") || n.contains("wavenet")
                    }
                    .thenBy { it.name },
            )
        if (candidates.isEmpty()) return

        val hint = voiceHint?.lowercase(Locale.ROOT).orEmpty()
        val femalePool = candidates.filter { v ->
            val n = v.name.lowercase(Locale.ROOT)
            n.contains("female") ||
                n.contains("-sfg") || n.contains("-tpf") || n.contains("-iog") ||
                n.contains("-vdf") || n.contains("-tpc") || n.contains("-x-sfg") ||
                n.contains("-x-iob") || n.contains("-x-iog") || n.contains("-x-tpc") ||
                n.contains("-x-tpf") || n.contains("-x-gba") || n.contains("-x-gbc")
        }
        val malePool = candidates.filter { v ->
            val n = v.name.lowercase(Locale.ROOT)
            (n.contains("male") && !n.contains("female")) ||
                n.contains("-iol") || n.contains("-tpd") || n.contains("-iom") ||
                n.contains("-x-iol") || n.contains("-x-iom") || n.contains("-x-tpd") ||
                n.contains("-x-gbb") || n.contains("-x-gbd")
        }
        val hashIdx = { pool: List<android.speech.tts.Voice> ->
            val idx = (hint.hashCode() and 0x7FFFFFFF) % pool.size
            pool[idx]
        }
        val chosen = when {
            hint.contains("female") ->
                if (femalePool.isNotEmpty()) hashIdx(femalePool) else hashIdx(candidates)
            hint.contains("male") ->
                if (malePool.isNotEmpty()) hashIdx(malePool) else hashIdx(candidates)
            hint.isNotEmpty() -> hashIdx(candidates)
            else -> candidates.first()
        }
        engine.voice = chosen
    }

    private fun speakInternal(
        engine: TextToSpeech,
        request: PendingSpeech,
    ) {
        runCatching {
            val rawLocale = request.localeTag?.trim().orEmpty()
            val targetLocale = when {
                rawLocale.isEmpty() || rawLocale.equals("auto", ignoreCase = true) ->
                    detectAutoLocale(request.text)
                else -> Locale.forLanguageTag(rawLocale)
            }
            val avail = engine.isLanguageAvailable(targetLocale)
            if (avail >= TextToSpeech.LANG_AVAILABLE) {
                engine.language = targetLocale
            } else {
                engine.language = Locale.US
            }
            selectBestVoice(engine, targetLocale, request.voiceHint)
            engine.setSpeechRate(request.speechRate.coerceIn(0.5f, 2.0f))
            engine.setPitch(request.pitch.coerceIn(0.5f, 1.8f))
            val result = engine.speak(request.text, TextToSpeech.QUEUE_FLUSH, null, request.utteranceId)
            if (result != TextToSpeech.SUCCESS) {
                onUtteranceEvent?.invoke("error", request.utteranceId)
            }
        }.onFailure {
            onUtteranceEvent?.invoke("error", request.utteranceId)
        }
    }
}

/**
 * Android WebView `@JavascriptInterface` bridge exposed as `window.AndroidCodeBridge`.
 *
 * Implements EVERY contract method expected by `web-ui/apps/android-shell/src/bridge/androidBridge.ts`
 * including explicit overloads for optional JS arguments so Chromium's JavaBridge arity matcher
 * accepts 0-arg, 1-arg, and 2-arg invocations seamlessly.
 */
class AndroidCodeJsBridge(
    private val host: AndroidCodeBridgeHost,
    private val runOnMain: (() -> Unit) -> Unit = defaultMainRunner(),
    private val runOnMainSyncTimeoutMs: Long = 500L,
) {

    @JavascriptInterface
    fun selectDirectory(): String? = null

    @JavascriptInterface
    fun selectDirectoryAsync(cbId: String?) {
        val callbackId = AndroidCodeBridgeSecurity.normalizeJsOptionalString(cbId) ?: return
        runOnMain { host.onSelectDirectoryAsync(callbackId) }
    }

    @JavascriptInterface
    fun selectFile(): String? = null

    @JavascriptInterface
    fun selectFile(accept: String?): String? = null

    @JavascriptInterface
    fun selectFileAsync(cbId: String?) {
        selectFileAsync(cbId, null)
    }

    @JavascriptInterface
    fun selectFileAsync(cbId: String?, accept: String?) {
        val callbackId = AndroidCodeBridgeSecurity.normalizeJsOptionalString(cbId) ?: return
        val mimeTypes = AndroidCodeBridgeSecurity.parseAcceptMimeTypes(accept)
        runOnMain { host.onSelectFileAsync(callbackId, mimeTypes) }
    }

    @JavascriptInterface
    fun openExternal(url: String?) {
        val cleaned = AndroidCodeBridgeSecurity.normalizeJsOptionalString(url) ?: return
        if (!AndroidCodeBridgeSecurity.isSafeExternalUrl(cleaned)) return
        runOnMain { host.onOpenExternal(cleaned) }
    }

    @JavascriptInterface
    fun openNativeTerminal() {
        openNativeTerminal(null, null)
    }

    @JavascriptInterface
    fun openNativeTerminal(workspacePath: String?) {
        openNativeTerminal(workspacePath, null)
    }

    @JavascriptInterface
    fun openNativeTerminal(workspacePath: String?, initialCommand: String?) {
        val ws = AndroidCodeBridgeSecurity.normalizeJsOptionalString(workspacePath)
        val cmd = AndroidCodeBridgeSecurity.normalizeJsOptionalString(initialCommand)
        runOnMain { host.onOpenNativeTerminal(ws, cmd) }
    }

    @JavascriptInterface
    fun openNativePreview() {
        openNativePreview(null)
    }

    @JavascriptInterface
    fun openNativePreview(url: String?) {
        val normalizedUrl = AndroidCodeBridgeSecurity.normalizeJsOptionalString(url)
        runOnMain { host.onOpenNativePreview(normalizedUrl) }
    }

    @JavascriptInterface
    fun openNativePreviewWithVault(url: String?, vaultJson: String?) {
        val normalizedUrl = AndroidCodeBridgeSecurity.normalizeJsOptionalString(url)
        val normalizedVault = AndroidCodeBridgeSecurity.normalizeJsOptionalString(vaultJson)
        runOnMain { host.onOpenNativePreviewWithVault(normalizedUrl, normalizedVault) }
    }

    /** V21.3 H2 (RT-31e): Returns current In-App Browser `{origin, documentId}` (no page content). */
    @JavascriptInterface
    fun getCurrentPreviewDocument(): String {
        return dev.androidcode.app.presentation.preview.PreviewOtpHandoffHolder.getCurrentDocumentJson()
    }

    /**
     * V21.3 H2 (RT-31a..e): Direct ephemeral OTP handoff from the trusted app UI WebView into
     * the live In-App Browser WebView. Never logs, stores, or forwards the code to Rust/LLM;
     * zeroizes the backing `CharArray` immediately in `finally`.
     */
    @JavascriptInterface
    fun submitOtpHandoff(
        expectedOrigin: String?,
        expectedDocumentId: String?,
        fieldLocator: String?,
        otpCode: String?,
    ): String {
        val chars = (otpCode ?: "").trim().toCharArray()
        return runSyncOnMain(defaultValue = """{"ok":false,"error":"bridge_timeout"}""") {
            dev.androidcode.app.presentation.preview.PreviewOtpHandoffHolder.submitOtpHandoff(
                expectedOrigin = expectedOrigin.orEmpty(),
                expectedDocumentId = expectedDocumentId.orEmpty(),
                fieldLocator = fieldLocator.orEmpty(),
                rawCode = chars,
            )
        }
    }

    @JavascriptInterface
    fun openRuntimeEnvironments() {
        runOnMain { host.onOpenRuntimeEnvironments() }
    }

    @JavascriptInterface
    fun openStorageSettings() {
        runOnMain { host.onOpenStorageSettings() }
    }

    @JavascriptInterface
    fun openFileInBrowser(filePath: String?): Boolean {
        val path = AndroidCodeBridgeSecurity.normalizeJsOptionalString(filePath) ?: return false
        return runSyncOnMain(defaultValue = false) {
            host.onOpenFileInBrowser(path)
        }
    }

    @JavascriptInterface
    fun openLocalFile(filePath: String?): Boolean = openLocalFile(filePath, null)

    @JavascriptInterface
    fun openLocalFile(filePath: String?, mimeType: String?): Boolean {
        val path = AndroidCodeBridgeSecurity.normalizeJsOptionalString(filePath) ?: return false
        val mime = AndroidCodeBridgeSecurity.normalizeJsOptionalString(mimeType)
        return runSyncOnMain(defaultValue = false) {
            host.onOpenLocalFile(path, mime)
        }
    }

    @JavascriptInterface
    fun openInFileManager(path: String?) {
        val cleaned = AndroidCodeBridgeSecurity.normalizeJsOptionalString(path) ?: return
        runOnMain { host.onOpenInFileManager(cleaned, null) }
    }

    @JavascriptInterface
    fun openInFileManagerAsync(cbId: String?, path: String?) {
        val callbackId = AndroidCodeBridgeSecurity.normalizeJsOptionalString(cbId) ?: return
        val cleaned = AndroidCodeBridgeSecurity.normalizeJsOptionalString(path)
        if (cleaned == null) {
            runOnMain { host.onOpenInFileManager("", callbackId) }
            return
        }
        runOnMain { host.onOpenInFileManager(cleaned, callbackId) }
    }

    @JavascriptInterface
    fun syncWorkspaceSaf() {
        syncWorkspaceSaf(null)
    }

    @JavascriptInterface
    fun syncWorkspaceSaf(path: String?) {
        val cleaned = AndroidCodeBridgeSecurity.normalizeJsOptionalString(path)
        runOnMain { host.onSyncWorkspaceSaf(cleaned) }
    }

    @JavascriptInterface
    fun shareFile(filePath: String?) {
        shareFile(filePath, null)
    }

    @JavascriptInterface
    fun shareFile(filePath: String?, mimeType: String?) {
        val path = AndroidCodeBridgeSecurity.normalizeJsOptionalString(filePath) ?: return
        val mime = AndroidCodeBridgeSecurity.normalizeJsOptionalString(mimeType)
        runOnMain { host.onShareFile(path, mime) }
    }

    @JavascriptInterface
    fun importWorkspaceSaf() {
        runOnMain { host.onImportWorkspaceSaf() }
    }

    @JavascriptInterface
    fun exportWorkspaceSaf() {
        exportWorkspaceSaf(null)
    }

    @JavascriptInterface
    fun exportWorkspaceSaf(workspacePath: String?) {
        val ws = AndroidCodeBridgeSecurity.normalizeJsOptionalString(workspacePath)
        runOnMain { host.onExportWorkspaceSaf(ws) }
    }

    @JavascriptInterface
    fun voiceInput(cbId: String?) {
        voiceInput(cbId, null)
    }

    @JavascriptInterface
    fun voiceInput(cbId: String?, locale: String?) {
        val callbackId = AndroidCodeBridgeSecurity.normalizeJsOptionalString(cbId) ?: return
        val normalizedLocale = AndroidCodeBridgeSecurity.normalizeJsOptionalString(locale)
        runOnMain { host.onVoiceInput(callbackId, normalizedLocale) }
    }

    @JavascriptInterface
    fun stopVoiceInput() {
        runOnMain { host.onStopVoiceInput() }
    }

    @JavascriptInterface
    fun speakText(text: String?) {
        speakText(text, null, 1.0f)
    }

    @JavascriptInterface
    fun speakText(text: String?, locale: String?) {
        speakText(text, locale, 1.0f)
    }

    @JavascriptInterface
    fun speakText(text: String?, locale: String?, speechRate: Float) {
        val normalizedText = AndroidCodeBridgeSecurity.normalizeJsOptionalString(text) ?: return
        val normalizedLocale = AndroidCodeBridgeSecurity.normalizeJsOptionalString(locale)
        val clampedRate = speechRate.takeIf { it.isFinite() }?.coerceIn(0.5f, 2.0f) ?: 1.0f
        runOnMain { host.onSpeakText(normalizedText, normalizedLocale, clampedRate) }
    }

    @JavascriptInterface
    fun speakTextWithOptions(
        text: String?,
        locale: String?,
        speechRate: Float,
        pitch: Float,
        voiceHint: String?,
        utteranceId: String?,
    ) {
        val normalizedText = AndroidCodeBridgeSecurity.normalizeJsOptionalString(text) ?: return
        val normalizedLocale = AndroidCodeBridgeSecurity.normalizeJsOptionalString(locale)
        val clampedRate = speechRate.takeIf { it.isFinite() }?.coerceIn(0.5f, 2.0f) ?: 1.0f
        val clampedPitch = pitch.takeIf { it.isFinite() }?.coerceIn(0.5f, 1.8f) ?: 1.0f
        val normalizedVoice = AndroidCodeBridgeSecurity.normalizeJsOptionalString(voiceHint)
        val normalizedId = AndroidCodeBridgeSecurity.normalizeJsOptionalString(utteranceId)
        runOnMain {
            host.onSpeakTextWithOptions(
                normalizedText,
                normalizedLocale,
                clampedRate,
                clampedPitch,
                normalizedVoice,
                normalizedId,
            )
        }
    }

    @JavascriptInterface
    fun getTtsVoices(): String {
        return runCatching { host.onGetTtsVoicesJson() }.getOrDefault("[]")
    }

    @JavascriptInterface
    fun stopSpeaking() {
        runOnMain { host.onStopSpeaking() }
    }

    @JavascriptInterface
    fun copyClipboard(text: String?): Boolean {
        val value = text ?: return false
        return runSyncOnMain(defaultValue = false) {
            host.onCopyClipboard(value)
        }
    }

    @JavascriptInterface
    fun readClipboard(): String? {
        return runSyncOnMain(defaultValue = null) {
            host.onReadClipboard()
        }
    }

    @JavascriptInterface
    fun notifyReady() {
        runOnMain { host.onNotifyReady() }
    }

    @JavascriptInterface
    fun setTheme(mode: String?) {
        val resolved = AndroidCodeBridgeSecurity.normalizeThemeMode(mode) ?: return
        runOnMain { host.onSetTheme(resolved) }
    }

    @JavascriptInterface
    fun getDeviceId(): String = host.getDeviceId()

    @JavascriptInterface
    fun showToast(msg: String?) {
        val cleaned = AndroidCodeBridgeSecurity.normalizeJsOptionalString(msg) ?: return
        val safeMsg = SecretMasker.mask(cleaned)
        runOnMain { host.onShowToast(safeMsg) }
    }

    @JavascriptInterface
    fun scheduleAutomation(jobId: String?): Boolean = scheduleAutomation(jobId, 0L)

    @JavascriptInterface
    fun scheduleAutomation(jobId: String?, delaySeconds: Long): Boolean {
        val normalizedId = AutomationWorkScheduler.normalizeJobId(jobId) ?: return false
        val clampedDelay = AutomationWorkScheduler.clampOneShotDelaySeconds(delaySeconds)
        return runSyncOnMain(defaultValue = false) {
            host.onScheduleAutomation(normalizedId, clampedDelay)
        }
    }

    @JavascriptInterface
    fun cancelAutomation(jobId: String?): Boolean {
        val normalizedId = AutomationWorkScheduler.normalizeJobId(jobId) ?: return false
        return runSyncOnMain(defaultValue = false) {
            host.onCancelAutomation(normalizedId)
        }
    }

    @JavascriptInterface
    fun schedulePeriodicAutomation(intervalMinutes: Long): Boolean {
        val clamped = AutomationWorkScheduler.clampPeriodicIntervalMinutes(intervalMinutes)
        return runSyncOnMain(defaultValue = false) {
            host.onSchedulePeriodicAutomation(clamped)
        }
    }

    @JavascriptInterface
    fun cancelAllAutomations(): Boolean {
        return runSyncOnMain(defaultValue = false) {
            host.onCancelAllAutomations()
        }
    }

    @JavascriptInterface
    fun putCredentialSecret(credentialRef: String?, secret: String?): Boolean {
        val normalizedRef = AndroidCodeBridgeSecurity.normalizeCredentialRef(credentialRef) ?: return false
        val normalizedSecret = AndroidCodeBridgeSecurity.normalizeCredentialSecret(secret) ?: return false
        return runCatching {
            host.onPutCredentialSecret(normalizedRef, normalizedSecret)
        }.getOrDefault(false)
    }

    @JavascriptInterface
    fun deleteCredentialSecret(credentialRef: String?): Boolean {
        val normalizedRef = AndroidCodeBridgeSecurity.normalizeCredentialRef(credentialRef) ?: return false
        return runCatching {
            host.onDeleteCredentialSecret(normalizedRef)
        }.getOrDefault(false)
    }

    @JavascriptInterface
    fun getFloatingPopupConfig(): String {
        return runCatching { host.onGetFloatingPopupConfigJson() }
            .getOrDefault("{\"enabled\":false,\"onlyWhenActive\":false,\"hasOverlayPermission\":false,\"hasNotificationPermission\":true}")
    }

    @JavascriptInterface
    fun setFloatingPopupEnabled(enabled: Boolean): String {
        return runSyncOnMain(defaultValue = getFloatingPopupConfig()) {
            host.onSetFloatingPopupEnabled(enabled)
        }
    }

    @JavascriptInterface
    fun setFloatingPopupOnlyWhenActive(onlyWhenActive: Boolean): String {
        return runSyncOnMain(defaultValue = getFloatingPopupConfig()) {
            host.onSetFloatingPopupOnlyWhenActive(onlyWhenActive)
        }
    }

    @JavascriptInterface
    fun requestOverlayPermission(): Boolean {
        return runSyncOnMain(defaultValue = false) {
            host.onRequestOverlayPermission()
        }
    }

    @JavascriptInterface
    fun syncTaskNotificationPrefs(enabled: Boolean, soundEnabled: Boolean) {
        runOnMain { host.onSyncTaskNotificationPrefs(enabled, soundEnabled) }
    }

    @JavascriptInterface
    fun playToneSteps(stepsJson: String?, outputGain: Float, volume: Float): Boolean {
        return NativeToneSynthesizer.playStepsJson(stepsJson, outputGain, volume)
    }

    @JavascriptInterface
    fun openOAuthCustomTab(url: String?): Boolean {
        val cleaned = AndroidCodeBridgeSecurity.normalizeJsOptionalString(url) ?: return false
        if (!AndroidCodeBridgeSecurity.isSafeExternalUrl(cleaned)) return false
        return runSyncOnMain(defaultValue = false) {
            host.onOpenOAuthCustomTab(cleaned)
        }
    }

    @JavascriptInterface
    fun requestAndroidPermissions(permissionsCsv: String?, callbackId: String?) {
        val cbId = AndroidCodeBridgeSecurity.normalizeJsOptionalString(callbackId) ?: return
        val perms = AndroidCodeBridgeSecurity.normalizeJsOptionalString(permissionsCsv)
            ?.split(',')
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() }
            ?.toTypedArray()
            ?: emptyArray()
        runOnMain { host.onRequestAndroidPermissions(perms, cbId) }
    }

    @JavascriptInterface
    fun openSystemSettings(kind: String?): Boolean {
        val cleaned = AndroidCodeBridgeSecurity.normalizeJsOptionalString(kind) ?: return false
        return runSyncOnMain(defaultValue = false) {
            host.onOpenSystemSettings(cleaned)
        }
    }

    @JavascriptInterface
    fun getVaultHardwareSecurity(): String {
        return runCatching { host.onGetVaultHardwareSecurityJson() }
            .getOrDefault("{\"deviceSecure\":false,\"biometricHardwareReady\":false,\"securityLevel\":\"Software\",\"isHardwareBacked\":false,\"summary\":\"Software-backed Keystore (AES-256-GCM)\"}")
    }

    @JavascriptInterface
    fun authenticateVaultBiometric(title: String?, subtitle: String?, callbackId: String?) {
        val cbId = AndroidCodeBridgeSecurity.normalizeJsOptionalString(callbackId) ?: return
        val t = AndroidCodeBridgeSecurity.normalizeJsOptionalString(title) ?: "Verify AndroidCode Vault"
        val sub = AndroidCodeBridgeSecurity.normalizeJsOptionalString(subtitle)
            ?: "Authenticate to access sensitive Vault protection"
        runOnMain { host.onAuthenticateVaultBiometric(t, sub, cbId) }
    }

    @JavascriptInterface
    fun requestVaultPolicyChange(patchJson: String?, title: String?, subtitle: String?, callbackId: String?) {
        val cbId = AndroidCodeBridgeSecurity.normalizeJsOptionalString(callbackId) ?: return
        val p = AndroidCodeBridgeSecurity.normalizeJsOptionalString(patchJson) ?: "{}"
        val t = AndroidCodeBridgeSecurity.normalizeJsOptionalString(title) ?: "Confirm Vault Security Change"
        val sub = AndroidCodeBridgeSecurity.normalizeJsOptionalString(subtitle)
            ?: "Hardware biometric verification is required to lower Vault protection"
        runOnMain { host.onRequestVaultPolicyChange(p, t, sub, cbId) }
    }

    @JavascriptInterface
    fun toggleRawEgressVpnDebug(start: Boolean, allowedHostsCsv: String?, durationMs: Long): String {
        if (!dev.androidcode.app.BuildConfig.DEBUG) {
            return "{\"ok\":false,\"error\":\"disabled_in_release\"}"
        }
        val hosts = AndroidCodeBridgeSecurity.normalizeJsOptionalString(allowedHostsCsv).orEmpty()
        val boundedMs = durationMs.coerceIn(1_000L, 60_000L)
        return runSyncOnMain(defaultValue = "{\"ok\":false,\"error\":\"timeout\"}") {
            host.onToggleRawEgressVpnDebug(start, hosts, boundedMs)
        }
    }

    private fun <T> runSyncOnMain(defaultValue: T, block: () -> T): T {
        val mainLooper = runCatching { Looper.getMainLooper() }.getOrNull()
        if (mainLooper == null || Looper.myLooper() == mainLooper) {
            return runCatching(block).getOrDefault(defaultValue)
        }
        val ref = AtomicReference(defaultValue)
        val latch = CountDownLatch(1)
        runOnMain {
            try {
                ref.set(block())
            } finally {
                latch.countDown()
            }
        }
        return if (latch.await(runOnMainSyncTimeoutMs, TimeUnit.MILLISECONDS)) {
            ref.get()
        } else {
            defaultValue
        }
    }

    companion object {
        private fun defaultMainRunner(): (() -> Unit) -> Unit {
            val looper = runCatching { Looper.getMainLooper() }.getOrNull() ?: return { task -> task() }
            val handler = Handler(looper)
            return { task ->
                if (Looper.myLooper() == looper) {
                    task()
                } else {
                    handler.post(task)
                }
            }
        }
    }
}
