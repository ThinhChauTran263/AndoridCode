package dev.androidcode.app

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color as AndroidColor
import android.media.AudioManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.util.Log
import android.view.KeyEvent
import android.webkit.MimeTypeMap
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.widget.Toast
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.core.os.LocaleListCompat
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import dev.androidcode.app.connectors.OAuthCustomTabLauncher
import dev.androidcode.app.core.AgentNotificationCenter
import dev.androidcode.app.core.AutomationWorkScheduler
import dev.androidcode.app.core.CoreForegroundService
import dev.androidcode.app.core.CoreProcessManager
import dev.androidcode.app.core.KeystoreSecretStore
import dev.androidcode.app.core.VaultBiometricGate
import dev.androidcode.app.overlay.FloatingPopupService
import dev.androidcode.app.data.ipc.CoreGatewayImpl
import dev.androidcode.app.data.preferences.AppPreferences
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.data.preferences.UiShellMode
import dev.androidcode.app.data.storage.SafProjectTransfer
import dev.androidcode.app.data.storage.SafWorkspaceAutoSync
import dev.androidcode.app.designsystem.AndroidCodeTheme
import dev.androidcode.app.presentation.AdaptiveAdeScaffold
import dev.androidcode.app.presentation.AdeEffect
import dev.androidcode.app.presentation.AdeViewModel
import dev.androidcode.app.presentation.web.AndroidCodeBridgeHost
import dev.androidcode.app.presentation.web.AndroidCodeBridgeSecurity
import dev.androidcode.app.presentation.web.AndroidCodeJsBridge
import dev.androidcode.app.presentation.web.AndroidTtsController
import dev.androidcode.app.presentation.web.NativeToneSynthesizer
import dev.androidcode.app.presentation.web.NativeWebOverlay
import dev.androidcode.app.presentation.web.WebViewCallbackDispatcher
import dev.androidcode.app.presentation.web.ZCodeWebShellContract
import dev.androidcode.app.presentation.web.ZCodeWebViewShell
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.Locale

class MainActivity : AppCompatActivity() {

    private lateinit var preferences: AppPreferences
    private lateinit var safTransfer: SafProjectTransfer
    private lateinit var safAutoSync: SafWorkspaceAutoSync
    private lateinit var secretStore: KeystoreSecretStore
    private lateinit var adeViewModel: AdeViewModel
    private lateinit var ttsController: AndroidTtsController
    private lateinit var jsBridge: AndroidCodeJsBridge
    private val webCallbackDispatcher = WebViewCallbackDispatcher()

    private var stopWsBridgeObserver: (() -> Unit)? = null

    private var activeWebOverlay by mutableStateOf(NativeWebOverlay.NONE)
    private var webUiReadySignal by mutableIntStateOf(0)

    private var pendingJsDirectoryCallbackId: String? = null
    private var pendingJsFileCallbackId: String? = null
    private var pendingJsPermissionsCallbackId: String? = null
    private var pendingJsVoiceCallbackId: String? = null
    private var pendingVoiceAfterPermission: Pair<String?, String?>? = null
    private var pendingWebAudioPermissionCallback: ((Boolean) -> Unit)? = null
    private data class SavedStreamAudio(
        val stream: Int,
        val prevVolume: Int,
        val usedAdjustMute: Boolean,
    )
    private var activeSpeechRecognizer: SpeechRecognizer? = null
    private val speechBeepLock = Any()
    private val speechBeepSavedStreams = mutableListOf<SavedStreamAudio>()
    private val speechBeepHandler = Handler(Looper.getMainLooper())
    private var speechBeepRestoreRunnable: Runnable? = null
    private var speechStartElapsedMs: Long = 0L
    @Volatile
    private var speechCancelInProgress: Boolean = false
    private var pendingWebFileChooserCallback: ValueCallback<Array<Uri>>? = null
    private var pendingExportWorkspaceDir: File? = null
    private data class PendingFileManagerLink(
        val workspaceDir: File,
        val targetSubdirSegments: List<String>,
        val callbackId: String?,
    )
    private var pendingFileManagerLink: PendingFileManagerLink? = null

    private val importTreeLauncher =
        registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
            val jsCbId = pendingJsDirectoryCallbackId
            pendingJsDirectoryCallbackId = null
            if (uri == null) {
                if (jsCbId != null) {
                    webCallbackDispatcher.resolveCallback(jsCbId, value = null, error = null)
                }
                return@registerForActivityResult
            }
            lifecycleScope.launch {
                safTransfer.importFromTreeUri(uri)
                    .onSuccess { summary ->
                        safAutoSync.refreshWatchers()
                        if (jsCbId != null) {
                            // Web ProjectEditor owns creating/naming the project on Save;
                            // return the imported local workspace path without leaking a
                            // workspace entry if the user cancels the dialog.
                            webCallbackDispatcher.resolveCallback(
                                callbackId = jsCbId,
                                value = summary.workspaceDir.absolutePath,
                                error = null,
                            )
                        } else {
                            adeViewModel.createWorkspace(
                                name = summary.workspaceDir.name,
                                rootPath = summary.workspaceDir.absolutePath,
                            )
                            Toast.makeText(
                                this@MainActivity,
                                getString(R.string.saf_import_success, summary.filesCopied, summary.workspaceDir.name),
                                Toast.LENGTH_LONG,
                            ).show()
                        }
                    }
                    .onFailure { err ->
                        if (jsCbId != null) {
                            webCallbackDispatcher.resolveCallback(
                                callbackId = jsCbId,
                                value = null,
                                error = err.message ?: "Failed to import folder",
                            )
                        }
                        Toast.makeText(
                            this@MainActivity,
                            getString(R.string.saf_transfer_error, err.message.orEmpty()),
                            Toast.LENGTH_LONG,
                        ).show()
                    }
            }
        }

    private val exportTreeLauncher =
        registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
            val explicitTarget = pendingExportWorkspaceDir
            pendingExportWorkspaceDir = null
            if (uri == null) return@registerForActivityResult
            val targetDir = explicitTarget
                ?: adeViewModel.uiState.value.activeWorkspace?.rootPath?.takeIf { it.isNotBlank() }?.let(::File)
                ?: return@registerForActivityResult
            lifecycleScope.launch {
                safTransfer.exportToTreeUri(targetDir, uri)
                    .onSuccess { summary ->
                        safAutoSync.refreshWatchers()
                        Toast.makeText(
                            this@MainActivity,
                            getString(R.string.saf_export_success, summary.filesCopied),
                            Toast.LENGTH_LONG,
                        ).show()
                    }
                    .onFailure { err ->
                        Toast.makeText(
                            this@MainActivity,
                            getString(R.string.saf_transfer_error, err.message.orEmpty()),
                            Toast.LENGTH_LONG,
                        ).show()
                    }
            }
        }

    private val linkAndOpenFileManagerLauncher =
        registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
            val pending = pendingFileManagerLink
            pendingFileManagerLink = null
            if (pending == null) return@registerForActivityResult
            if (uri == null) {
                pending.callbackId?.let { cb ->
                    webCallbackDispatcher.resolveCallback(cb, value = null, error = "canceled")
                }
                return@registerForActivityResult
            }
            lifecycleScope.launch {
                safTransfer.saveTreeLink(pending.workspaceDir, uri)
                safAutoSync.refreshWatchers()
                safAutoSync.syncWorkspaceNow(pending.workspaceDir)
                val docUri = withContext(Dispatchers.IO) {
                    safTransfer.resolveTreeDocumentUri(uri, pending.targetSubdirSegments)
                }
                val opened = launchSystemFileManagerForTree(uri, docUri)
                if (!opened) {
                    Toast.makeText(
                        this@MainActivity,
                        getString(R.string.open_file_manager_unavailable),
                        Toast.LENGTH_SHORT,
                    ).show()
                }
                pending.callbackId?.let { cb ->
                    if (opened) {
                        webCallbackDispatcher.resolveCallback(cb, value = "ok", error = null)
                    } else {
                        webCallbackDispatcher.resolveCallback(cb, value = null, error = "file_manager_unavailable")
                    }
                }
            }
        }

    private val jsSelectFileLauncher =
        registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
            val jsCbId = pendingJsFileCallbackId ?: return@registerForActivityResult
            pendingJsFileCallbackId = null
            if (uri == null) {
                webCallbackDispatcher.resolveCallback(jsCbId, value = null, error = null)
                return@registerForActivityResult
            }
            lifecycleScope.launch {
                val imported = copyPickedDocumentIntoWorkspace(uri)
                imported
                    .onSuccess { destFile ->
                        adeViewModel.refreshFileTree()
                        webCallbackDispatcher.resolveCallback(jsCbId, value = destFile.absolutePath, error = null)
                    }
                    .onFailure { err ->
                        webCallbackDispatcher.resolveCallback(
                            callbackId = jsCbId,
                            value = null,
                            error = err.message ?: "Unable to read selected file",
                        )
                    }
            }
        }

    private val webFileChooserLauncher =
        registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
            val cb = pendingWebFileChooserCallback
            pendingWebFileChooserCallback = null
            if (cb != null) {
                cb.onReceiveValue(if (uris.isNullOrEmpty()) null else uris.toTypedArray())
            }
        }

    private val pickImageLauncher =
        registerForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
            if (uri == null) return@registerForActivityResult
            lifecycleScope.launch {
                val jpegBytes = withContext(Dispatchers.IO) {
                    runCatching {
                        contentResolver.openInputStream(uri)?.use { input ->
                            val raw = BitmapFactory.decodeStream(input) ?: return@use null
                            val maxDim = 1024
                            val scaled = if (raw.width > maxDim || raw.height > maxDim) {
                                val scale = maxDim.toFloat() / maxOf(raw.width, raw.height).toFloat()
                                val dstW = (raw.width * scale).toInt().coerceAtLeast(1)
                                val dstH = (raw.height * scale).toInt().coerceAtLeast(1)
                                Bitmap.createScaledBitmap(raw, dstW, dstH, true).also {
                                    if (it !== raw) raw.recycle()
                                }
                            } else {
                                raw
                            }
                            val baos = ByteArrayOutputStream()
                            scaled.compress(Bitmap.CompressFormat.JPEG, 82, baos)
                            scaled.recycle()
                            baos.toByteArray()
                        }
                    }.getOrNull()
                }
                if (jpegBytes != null && jpegBytes.isNotEmpty()) {
                    val label = uri.lastPathSegment?.substringAfterLast('/')?.ifBlank { "image.jpg" } ?: "image.jpg"
                    adeViewModel.addImageAttachment(label, jpegBytes)
                }
            }
        }

    private val connectorPermissionsLauncher =
        registerForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { results ->
            val cbId = pendingJsPermissionsCallbackId
            pendingJsPermissionsCallbackId = null
            val json = org.json.JSONObject().apply {
                results.forEach { (k, v) -> put(k, v) }
            }.toString()
            if (cbId != null) {
                webCallbackDispatcher.resolveCallback(cbId, value = json, error = null)
            }
            webCallbackDispatcher.dispatchWindowEvent("androidcode:connectors-updated")
        }

    private val recordAudioPermissionLauncher =
        registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
            val webAudioCb = pendingWebAudioPermissionCallback
            pendingWebAudioPermissionCallback = null
            if (webAudioCb != null) {
                runCatching { webAudioCb(granted) }
            }

            val pendingVoice = pendingVoiceAfterPermission
            pendingVoiceAfterPermission = null
            if (pendingVoice != null) {
                val (cbId, locale) = pendingVoice
                if (granted) {
                    startSpeechRecognitionWithPermission(callbackId = cbId, requestedLocale = locale)
                } else {
                    deliverVoiceError(
                        callbackId = cbId,
                        errorCode = VOICE_ERR_PERMISSION_DENIED,
                        userMessage = getString(R.string.voice_permission_denied),
                    )
                }
            }
        }

    private val speechRecognitionLauncher =
        registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
            val jsCbId = pendingJsVoiceCallbackId
            pendingJsVoiceCallbackId = null
            when (result.resultCode) {
                RESULT_OK -> {
                    val spoken = result.data
                        ?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)
                        ?.firstOrNull()
                        ?.trim()
                        .orEmpty()
                    if (spoken.isNotEmpty()) {
                        deliverVoiceTranscript(callbackId = jsCbId, spoken = spoken)
                    } else {
                        deliverVoiceError(
                            callbackId = jsCbId,
                            errorCode = VOICE_ERR_NO_SPEECH,
                            userMessage = null,
                        )
                    }
                }
                RESULT_CANCELED -> {
                    if (jsCbId != null) {
                        webCallbackDispatcher.resolveCallback(callbackId = jsCbId, value = null, error = null)
                    }
                }
                RecognizerIntent.RESULT_NO_MATCH -> {
                    deliverVoiceError(
                        callbackId = jsCbId,
                        errorCode = VOICE_ERR_NO_SPEECH,
                        userMessage = null,
                    )
                }
                RecognizerIntent.RESULT_AUDIO_ERROR -> {
                    deliverVoiceError(
                        callbackId = jsCbId,
                        errorCode = VOICE_ERR_NO_DEVICE,
                        userMessage = getString(R.string.voice_input_unavailable),
                    )
                }
                else -> {
                    deliverVoiceError(
                        callbackId = jsCbId,
                        errorCode = VOICE_ERR_STT_UNAVAILABLE,
                        userMessage = getString(R.string.voice_input_unavailable),
                    )
                }
            }
        }

    private fun hasRecordAudioPermission(): Boolean =
        ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED

    private fun requestAudioPermissionForWebView(onResult: (Boolean) -> Unit) {
        if (hasRecordAudioPermission()) {
            onResult(true)
            return
        }
        pendingWebAudioPermissionCallback?.let { stale -> runCatching { stale(false) } }
        pendingWebAudioPermissionCallback = onResult
        runCatching {
            recordAudioPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
        }.onFailure {
            pendingWebAudioPermissionCallback = null
            runCatching { onResult(false) }
        }
    }

    private fun resolveSpeechLocale(requestedLocale: String?): String {
        val cleaned = requestedLocale?.trim().orEmpty()
        if (cleaned.equals("auto", ignoreCase = true)) {
            return java.util.Locale.getDefault().toLanguageTag().ifBlank { "en-US" }
        }
        val langTag = cleaned.takeIf { it.isNotBlank() } ?: adeViewModel.uiState.value.languageTag
        return when {
            langTag.contains('-') -> langTag
            langTag.startsWith("vi", ignoreCase = true) -> "vi-VN"
            langTag.startsWith("zh", ignoreCase = true) -> "zh-CN"
            else -> "en-US"
        }
    }

    private fun canResolveSpeechActivity(intent: Intent): Boolean {
        return runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                packageManager.resolveActivity(
                    intent,
                    PackageManager.ResolveInfoFlags.of(PackageManager.MATCH_DEFAULT_ONLY.toLong()),
                ) != null
            } else {
                @Suppress("DEPRECATION")
                packageManager.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY) != null
            }
        }.getOrDefault(false)
    }

    private fun scheduleSpeechBeepRestore(delayMs: Long) {
        synchronized(speechBeepLock) {
            speechBeepRestoreRunnable?.let { speechBeepHandler.removeCallbacks(it) }
            if (speechBeepSavedStreams.isEmpty()) {
                speechBeepRestoreRunnable = null
                return
            }
            val clamped = delayMs.coerceIn(80L, 2600L)
            val restore = Runnable { restoreAndroidSpeechBeep() }
            speechBeepRestoreRunnable = restore
            speechBeepHandler.postDelayed(restore, clamped)
        }
    }

    private fun muteAndroidSpeechBeepTemporarily(durationMs: Long = 1800L) {
        val am = runCatching { getSystemService(Context.AUDIO_SERVICE) as? AudioManager }.getOrNull() ?: return
        synchronized(speechBeepLock) {
            speechBeepRestoreRunnable?.let { speechBeepHandler.removeCallbacks(it) }
            speechBeepRestoreRunnable = null

            if (speechBeepSavedStreams.isEmpty()) {
                val candidateStreams = ArrayList<Int>(5).apply {
                    add(AudioManager.STREAM_MUSIC)
                    add(AudioManager.STREAM_SYSTEM)
                    add(AudioManager.STREAM_NOTIFICATION)
                    add(AudioManager.STREAM_RING)
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        add(AudioManager.STREAM_ACCESSIBILITY)
                    }
                }
                for (stream in candidateStreams) {
                    runCatching {
                        val alreadyMuted = am.isStreamMute(stream)
                        val prevVol = am.getStreamVolume(stream)
                        if (!alreadyMuted && prevVol > 0) {
                            var mutedViaAdjust = false
                            runCatching {
                                am.adjustStreamVolume(stream, AudioManager.ADJUST_MUTE, 0)
                                mutedViaAdjust = am.isStreamMute(stream)
                            }
                            if (!mutedViaAdjust) {
                                runCatching { am.setStreamVolume(stream, 0, 0) }
                            }
                            speechBeepSavedStreams.add(
                                SavedStreamAudio(
                                    stream = stream,
                                    prevVolume = prevVol,
                                    usedAdjustMute = mutedViaAdjust,
                                ),
                            )
                        }
                    }
                }
                if (speechBeepSavedStreams.isNotEmpty()) {
                    Log.i(
                        "SpeechBeepMute",
                        "Silenced ${speechBeepSavedStreams.size} streams for ${durationMs.coerceIn(150L, 2600L)}ms",
                    )
                }
            }

            if (speechBeepSavedStreams.isNotEmpty()) {
                val restore = Runnable { restoreAndroidSpeechBeep() }
                speechBeepRestoreRunnable = restore
                speechBeepHandler.postDelayed(restore, durationMs.coerceIn(150L, 2600L))
            }
        }
    }

    private fun restoreAndroidSpeechBeep() {
        val am = runCatching { getSystemService(Context.AUDIO_SERVICE) as? AudioManager }.getOrNull()
        val streams: List<SavedStreamAudio>
        synchronized(speechBeepLock) {
            speechBeepRestoreRunnable?.let { speechBeepHandler.removeCallbacks(it) }
            speechBeepRestoreRunnable = null
            if (speechBeepSavedStreams.isEmpty()) return
            streams = speechBeepSavedStreams.toList()
            speechBeepSavedStreams.clear()
        }
        if (am != null) {
            for (saved in streams) {
                runCatching {
                    if (saved.usedAdjustMute) {
                        am.adjustStreamVolume(saved.stream, AudioManager.ADJUST_UNMUTE, 0)
                    }
                    if (am.getStreamVolume(saved.stream) == 0 && saved.prevVolume > 0) {
                        am.setStreamVolume(saved.stream, saved.prevVolume, 0)
                    }
                }
            }
            Log.i("SpeechBeepMute", "Restored ${streams.size} audio streams")
        }
    }

    private fun destroyActiveSpeechRecognizer(muteCloseMs: Long = 450L) {
        speechCancelInProgress = true
        val existing = activeSpeechRecognizer
        activeSpeechRecognizer = null
        if (existing != null) {
            if (muteCloseMs > 0L) {
                muteAndroidSpeechBeepTemporarily(muteCloseMs)
            }
            runCatching { existing.cancel() }
            runCatching { existing.destroy() }
        } else if (muteCloseMs <= 0L) {
            restoreAndroidSpeechBeep()
        }
    }

    private fun deliverVoiceTranscript(callbackId: String?, spoken: String) {
        if (callbackId != null) {
            webCallbackDispatcher.resolveCallback(
                callbackId = callbackId,
                value = spoken,
                error = null,
            )
            return
        }
        if (spoken.isNotEmpty()) {
            val current = adeViewModel.uiState.value.composerDraft
            val updated = when {
                current.isBlank() -> spoken
                current.last().isWhitespace() -> current + spoken
                else -> "$current $spoken"
            }
            adeViewModel.updateComposerText(updated)
        }
    }

    private fun deliverVoiceError(callbackId: String?, errorCode: String, userMessage: String?) {
        if (callbackId != null) {
            webCallbackDispatcher.resolveCallback(
                callbackId = callbackId,
                value = null,
                error = errorCode,
            )
        } else if (!userMessage.isNullOrBlank()) {
            adeViewModel.notifyStatusMessage(userMessage)
        }
    }

    private fun launchRecognizerIntentActivity(callbackId: String?, intent: Intent) {
        pendingJsVoiceCallbackId = callbackId
        try {
            speechRecognitionLauncher.launch(intent)
        } catch (_: ActivityNotFoundException) {
            pendingJsVoiceCallbackId = null
            deliverVoiceError(
                callbackId = callbackId,
                errorCode = VOICE_ERR_STT_UNAVAILABLE,
                userMessage = getString(R.string.voice_input_unavailable),
            )
        } catch (_: SecurityException) {
            pendingJsVoiceCallbackId = null
            deliverVoiceError(
                callbackId = callbackId,
                errorCode = VOICE_ERR_PERMISSION_DENIED,
                userMessage = getString(R.string.voice_permission_denied),
            )
        }
    }

    private fun startSpeechRecognitionWithPermission(callbackId: String?, requestedLocale: String?) {
        destroyActiveSpeechRecognizer()
        val speechLocale = resolveSpeechLocale(requestedLocale)
        val intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH).apply {
            putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
            putExtra(RecognizerIntent.EXTRA_LANGUAGE, speechLocale)
            putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            putExtra(RecognizerIntent.EXTRA_MAX_RESULTS, 1)
            putExtra(RecognizerIntent.EXTRA_CALLING_PACKAGE, packageName)
            putExtra(RecognizerIntent.EXTRA_PROMPT, getString(R.string.voice_input_prompt))
        }

        val canUseInAppRecognizer = runCatching {
            SpeechRecognizer.isRecognitionAvailable(this)
        }.getOrDefault(false)
        val canUseActivityFallback = canResolveSpeechActivity(intent)

        if (!canUseInAppRecognizer && !canUseActivityFallback) {
            deliverVoiceError(
                callbackId = callbackId,
                errorCode = VOICE_ERR_STT_UNAVAILABLE,
                userMessage = getString(R.string.voice_input_unavailable),
            )
            return
        }

        if (!canUseInAppRecognizer) {
            launchRecognizerIntentActivity(callbackId = callbackId, intent = intent)
            return
        }

        val recognizer = runCatching { SpeechRecognizer.createSpeechRecognizer(this) }.getOrNull()
        if (recognizer == null) {
            if (canUseActivityFallback) {
                launchRecognizerIntentActivity(callbackId = callbackId, intent = intent)
            } else {
                deliverVoiceError(
                    callbackId = callbackId,
                    errorCode = VOICE_ERR_STT_UNAVAILABLE,
                    userMessage = getString(R.string.voice_input_unavailable),
                )
            }
            return
        }

        activeSpeechRecognizer = recognizer
        pendingJsVoiceCallbackId = callbackId
        speechCancelInProgress = false
        speechStartElapsedMs = android.os.SystemClock.uptimeMillis()
        var latestPartial = ""
        var finished = false
        var lastRmsSentMs = 0L

        recognizer.setRecognitionListener(
            object : RecognitionListener {
                override fun onReadyForSpeech(params: Bundle?) {
                    if (finished || speechCancelInProgress) return
                    // Keep streams muted ~420ms past onReadyForSpeech so Google's mic-open ding
                    // finishes playing completely into muted streams before audio restores.
                    scheduleSpeechBeepRestore(420L)
                }
                override fun onBeginningOfSpeech() {
                    if (finished || speechCancelInProgress) return
                    val elapsed = android.os.SystemClock.uptimeMillis() - speechStartElapsedMs
                    val remaining = (460L - elapsed).coerceAtLeast(140L)
                    scheduleSpeechBeepRestore(remaining)
                }
                override fun onRmsChanged(rmsdB: Float) {
                    if (finished || speechCancelInProgress) return
                    val now = android.os.SystemClock.uptimeMillis()
                    if (now - lastRmsSentMs >= 45L) {
                        lastRmsSentMs = now
                        val linear = ((rmsdB + 2f) / 10.5f).coerceIn(0f, 1f)
                        val norm = Math.pow(linear.toDouble(), 0.78).toFloat().coerceIn(0f, 1f)
                        webCallbackDispatcher.dispatchVoiceLevel(norm)
                    }
                }
                override fun onBufferReceived(buffer: ByteArray?) = Unit
                override fun onEndOfSpeech() {
                    webCallbackDispatcher.dispatchVoiceLevel(0f)
                    if (!finished && !speechCancelInProgress) {
                        // Swallow Android's default mic-close ding when speech ends
                        muteAndroidSpeechBeepTemporarily(450L)
                    }
                }
                override fun onEvent(eventType: Int, params: Bundle?) = Unit

                override fun onPartialResults(partialResults: Bundle?) {
                    if (finished || speechCancelInProgress) return
                    val partial = partialResults
                        ?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)
                        ?.firstOrNull()
                        ?.trim()
                        .orEmpty()
                    if (partial.isNotEmpty()) {
                        latestPartial = partial
                        webCallbackDispatcher.dispatchVoicePartial(partial)
                    }
                }

                override fun onResults(results: Bundle?) {
                    if (finished || speechCancelInProgress) return
                    finished = true
                    val cb = pendingJsVoiceCallbackId
                    pendingJsVoiceCallbackId = null
                    destroyActiveSpeechRecognizer(muteCloseMs = 360L)
                    val spoken = results
                        ?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)
                        ?.firstOrNull()
                        ?.trim()
                        .orEmpty()
                        .ifEmpty { latestPartial }
                    if (spoken.isNotEmpty()) {
                        deliverVoiceTranscript(callbackId = cb, spoken = spoken)
                    } else {
                        deliverVoiceError(
                            callbackId = cb,
                            errorCode = VOICE_ERR_NO_SPEECH,
                            userMessage = null,
                        )
                    }
                }

                override fun onError(error: Int) {
                    if (finished || speechCancelInProgress) return
                    finished = true
                    val cb = pendingJsVoiceCallbackId
                    pendingJsVoiceCallbackId = null
                    destroyActiveSpeechRecognizer(muteCloseMs = 360L)

                    if (latestPartial.isNotEmpty() &&
                        (error == SpeechRecognizer.ERROR_NO_MATCH || error == SpeechRecognizer.ERROR_SPEECH_TIMEOUT)
                    ) {
                        deliverVoiceTranscript(callbackId = cb, spoken = latestPartial)
                        return
                    }

                    // Never auto-launch external Google RecognizerIntent dialog here, because its
                    // system activity plays an unmutable default mic-open ding on Android.
                    val errorCode = when (error) {
                        SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> VOICE_ERR_PERMISSION_DENIED
                        SpeechRecognizer.ERROR_AUDIO -> VOICE_ERR_NO_DEVICE
                        SpeechRecognizer.ERROR_NO_MATCH,
                        SpeechRecognizer.ERROR_SPEECH_TIMEOUT,
                        SpeechRecognizer.ERROR_RECOGNIZER_BUSY,
                        SpeechRecognizer.ERROR_CLIENT,
                        -> VOICE_ERR_NO_SPEECH
                        else -> VOICE_ERR_STT_UNAVAILABLE
                    }
                    val message = when (errorCode) {
                        VOICE_ERR_PERMISSION_DENIED -> getString(R.string.voice_permission_denied)
                        VOICE_ERR_NO_SPEECH -> null
                        else -> getString(R.string.voice_input_unavailable)
                    }
                    deliverVoiceError(callbackId = cb, errorCode = errorCode, userMessage = message)
                }
            },
        )

        // Mute for up to 1800ms before startListening so async Binder IPC startup to Google
        // SpeechService never fires its mic-open ding after an early unmute.
        muteAndroidSpeechBeepTemporarily(1800L)
        runCatching {
            recognizer.startListening(intent)
        }.onFailure {
            restoreAndroidSpeechBeep()
            finished = true
            pendingJsVoiceCallbackId = null
            destroyActiveSpeechRecognizer(muteCloseMs = 0L)
            deliverVoiceError(
                callbackId = callbackId,
                errorCode = VOICE_ERR_STT_UNAVAILABLE,
                userMessage = getString(R.string.voice_input_unavailable),
            )
        }
    }

    private fun launchVoiceInput(callbackId: String? = null, requestedLocale: String? = null) {
        destroyActiveSpeechRecognizer()
        pendingJsVoiceCallbackId?.let { stale ->
            webCallbackDispatcher.resolveCallback(stale, value = null, error = null)
        }
        pendingJsVoiceCallbackId = null
        pendingVoiceAfterPermission?.first?.let { stale ->
            webCallbackDispatcher.resolveCallback(stale, value = null, error = null)
        }
        pendingVoiceAfterPermission = null

        if (!hasRecordAudioPermission()) {
            pendingVoiceAfterPermission = callbackId to requestedLocale
            runCatching {
                recordAudioPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
            }.onFailure {
                pendingVoiceAfterPermission = null
                deliverVoiceError(
                    callbackId = callbackId,
                    errorCode = VOICE_ERR_PERMISSION_DENIED,
                    userMessage = getString(R.string.voice_permission_denied),
                )
            }
            return
        }

        startSpeechRecognitionWithPermission(callbackId = callbackId, requestedLocale = requestedLocale)
    }

    private fun allowedWorkspaceAndShareRoots(): List<File> {
        val roots = ArrayList<File>(4)
        roots.add(safTransfer.workspacesRoot())
        roots.add(safTransfer.conversationWorkspaceRoot())
        roots.add(File(cacheDir, "shared").apply { mkdirs() })
        adeViewModel.uiState.value.activeWorkspace?.rootPath
            ?.takeIf { it.isNotBlank() }
            ?.let(::File)
            ?.takeIf { it.exists() && it.isDirectory }
            ?.let { activeDir ->
                if (roots.none { it.absolutePath == activeDir.absolutePath }) {
                    roots.add(activeDir)
                }
            }
        return roots
    }

    private fun openExternalSafe(url: String) {
        if (!AndroidCodeBridgeSecurity.isSafeExternalUrl(url)) return
        launchBrowserUrl(url)
    }

    private fun launchBrowserUrl(url: String): Boolean {
        val parsed = runCatching { Uri.parse(url) }.getOrNull() ?: return false
        val browsableIntent = Intent(Intent.ACTION_VIEW, parsed).apply {
            addCategory(Intent.CATEGORY_BROWSABLE)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        val launched = runCatching {
            startActivity(browsableIntent)
            true
        }.getOrDefault(false)
        if (launched) return true

        val fallbackIntent = Intent(Intent.ACTION_VIEW, parsed).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        return runCatching {
            startActivity(fallbackIntent)
            true
        }.getOrDefault(false)
    }

    private fun openFileInBrowser(filePath: String): Boolean {
        val file = AndroidCodeBridgeSecurity.resolveShareableFile(filePath, allowedWorkspaceAndShareRoots())
        if (file == null) {
            Toast.makeText(this, getString(R.string.open_browser_unavailable), Toast.LENGTH_SHORT).show()
            return false
        }
        safTransfer.findTreeLinkForPath(file)?.let { (wsDir, _) ->
            safAutoSync.scheduleSync(wsDir, debounceMs = 0L)
        }

        val ep = CoreProcessManager.wsBridgeEndpoint.value
        if (AndroidCodeBridgeSecurity.isBrowserPreviewableFile(file) && ep?.isValid == true) {
            val previewUrl = AndroidCodeBridgeSecurity.buildLocalPreviewUrl(ep.port, ep.token, file)
            if (previewUrl != null && launchBrowserUrl(previewUrl)) {
                return true
            }
        }
        return openLocalFileWithViewer(filePath, mimeType = null)
    }

    private fun openLocalFileWithViewer(filePath: String, mimeType: String?): Boolean {
        val file = AndroidCodeBridgeSecurity.resolveShareableFile(filePath, allowedWorkspaceAndShareRoots())
        if (file == null) {
            Toast.makeText(this, getString(R.string.open_file_unavailable), Toast.LENGTH_SHORT).show()
            return false
        }
        if (mimeType == null && AndroidCodeBridgeSecurity.isBrowserPreviewableFile(file)) {
            val ep = CoreProcessManager.wsBridgeEndpoint.value
            if (ep?.isValid == true) {
                val previewUrl = AndroidCodeBridgeSecurity.buildLocalPreviewUrl(ep.port, ep.token, file)
                if (previewUrl != null && launchBrowserUrl(previewUrl)) {
                    return true
                }
            }
        }
        val opened = runCatching {
            val contentUri = FileProvider.getUriForFile(
                this,
                "$packageName.fileprovider",
                file,
            )
            val resolvedMime = AndroidCodeBridgeSecurity.resolveMimeTypeForFile(file, mimeType)
            val viewIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(contentUri, resolvedMime)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            startActivity(viewIntent)
            true
        }.getOrDefault(false)
        if (!opened) {
            Toast.makeText(this, getString(R.string.open_file_unavailable), Toast.LENGTH_SHORT).show()
        }
        return opened
    }

    private fun openInFileManager(rawPath: String, callbackId: String?) {
        val target = AndroidCodeBridgeSecurity.resolveWorkspacePath(rawPath, allowedWorkspaceAndShareRoots())
        if (target == null) {
            Toast.makeText(this, getString(R.string.open_file_manager_unavailable), Toast.LENGTH_SHORT).show()
            callbackId?.let { webCallbackDispatcher.resolveCallback(it, value = null, error = "path_not_found") }
            return
        }
        val targetDir = if (target.isDirectory) target else target.parentFile ?: target
        val linked = safTransfer.findTreeLinkForPath(target)
        if (linked != null) {
            val (workspaceDir, treeUri) = linked
            val relSegments = SafProjectTransfer.relativeDirSegments(workspaceDir, targetDir)
            lifecycleScope.launch {
                safAutoSync.syncWorkspaceNow(workspaceDir)
                val docUri = withContext(Dispatchers.IO) {
                    safTransfer.resolveTreeDocumentUri(treeUri, relSegments)
                }
                val opened = launchSystemFileManagerForTree(treeUri, docUri)
                if (!opened) {
                    Toast.makeText(
                        this@MainActivity,
                        getString(R.string.open_file_manager_unavailable),
                        Toast.LENGTH_SHORT,
                    ).show()
                }
                callbackId?.let { cb ->
                    if (opened) {
                        webCallbackDispatcher.resolveCallback(cb, value = "ok", error = null)
                    } else {
                        webCallbackDispatcher.resolveCallback(cb, value = null, error = "file_manager_unavailable")
                    }
                }
            }
            return
        }

        // Workspace has not been linked to a phone folder yet (e.g., quick-chat scratch workspace
        // or a project created before SAF folder linking). Prompt once to link a phone folder,
        // sync files into it immediately, and open Android's File Manager straight at that folder.
        val workspaceDir = resolveOwningWorkspaceRoot(targetDir)
        val relSegments = SafProjectTransfer.relativeDirSegments(workspaceDir, targetDir)
        pendingFileManagerLink = PendingFileManagerLink(
            workspaceDir = workspaceDir,
            targetSubdirSegments = relSegments,
            callbackId = callbackId,
        )
        Toast.makeText(this, getString(R.string.saf_link_and_open_hint), Toast.LENGTH_LONG).show()
        val initialHintUri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            runCatching {
                DocumentsContract.buildDocumentUri(
                    "com.android.externalstorage.documents",
                    "primary:${workspaceDir.name}",
                )
            }.getOrNull()
        } else {
            null
        }
        runCatching {
            linkAndOpenFileManagerLauncher.launch(initialHintUri)
        }.onFailure {
            pendingFileManagerLink = null
            Toast.makeText(this, getString(R.string.open_file_manager_unavailable), Toast.LENGTH_SHORT).show()
            callbackId?.let { cb ->
                webCallbackDispatcher.resolveCallback(cb, value = null, error = "picker_unavailable")
            }
        }
    }

    private fun resolveOwningWorkspaceRoot(targetDir: File): File {
        val canonicalTarget = runCatching { targetDir.canonicalFile }.getOrDefault(targetDir)
        val projectsRoot = runCatching { safTransfer.workspacesRoot().canonicalFile }
            .getOrDefault(safTransfer.workspacesRoot())
        val projectsPrefix = projectsRoot.path.trimEnd(File.separatorChar) + File.separatorChar
        if (canonicalTarget.path.startsWith(projectsPrefix)) {
            val firstSegment = canonicalTarget.path.removePrefix(projectsPrefix)
                .substringBefore(File.separatorChar)
            if (firstSegment.isNotBlank()) {
                val candidate = File(projectsRoot, firstSegment)
                if (candidate.exists() && candidate.isDirectory) return candidate
            }
        }
        return canonicalTarget
    }

    private fun launchSystemFileManagerForTree(treeUri: Uri, docUri: Uri): Boolean {
        val readWriteFlags = Intent.FLAG_GRANT_READ_URI_PERMISSION or
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
            Intent.FLAG_ACTIVITY_NEW_TASK

        val candidates = ArrayList<Intent>(6)
        // 1. Standard Android DocumentsUI / OEM File Manager directory viewer
        candidates.add(
            Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(docUri, DocumentsContract.Document.MIME_TYPE_DIR)
                addFlags(readWriteFlags)
            },
        )
        // 2. Android DocumentsUI explicit browse action
        candidates.add(
            Intent("android.provider.action.BROWSE").apply {
                data = docUri
                addFlags(readWriteFlags)
            },
        )
        // 3. Explicit Google / AOSP DocumentsUI packages (bypasses broken OEM default resolvers)
        for (pkg in listOf("com.google.android.documentsui", "com.android.documentsui")) {
            candidates.add(
                Intent(Intent.ACTION_VIEW).apply {
                    `package` = pkg
                    setDataAndType(docUri, DocumentsContract.Document.MIME_TYPE_DIR)
                    addFlags(readWriteFlags)
                },
            )
        }
        // 4. Xiaomi / HyperOS / 3rd-party file manager `resource/folder` convention
        candidates.add(
            Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(docUri, "resource/folder")
                addFlags(readWriteFlags)
            },
        )
        // 5. Fallback with raw treeUri as directory
        candidates.add(
            Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(treeUri, DocumentsContract.Document.MIME_TYPE_DIR)
                addFlags(readWriteFlags)
            },
        )

        for (intent in candidates) {
            val canResolve = runCatching { intent.resolveActivity(packageManager) != null }.getOrDefault(false)
            if (!canResolve) continue
            val started = runCatching {
                startActivity(intent)
                true
            }.getOrDefault(false)
            if (started) return true
        }

        // 6. Final fallback: launch any installed system Files app directly
        for (pkg in listOf(
            "com.google.android.documentsui",
            "com.android.documentsui",
            "com.mi.android.globalFileexplorer",
            "com.android.fileexplorer",
            "com.sec.android.app.myfiles",
        )) {
            val launchIntent = runCatching { packageManager.getLaunchIntentForPackage(pkg) }.getOrNull()
                ?: continue
            launchIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            val started = runCatching {
                startActivity(launchIntent)
                true
            }.getOrDefault(false)
            if (started) return true
        }
        return false
    }

    private fun shareWorkspaceFile(filePath: String, mimeType: String?) {
        val file = AndroidCodeBridgeSecurity.resolveShareableFile(filePath, allowedWorkspaceAndShareRoots())
        if (file == null) {
            Toast.makeText(this, getString(R.string.share_file_unavailable), Toast.LENGTH_SHORT).show()
            return
        }
        runCatching {
            val contentUri = FileProvider.getUriForFile(
                this,
                "$packageName.fileprovider",
                file,
            )
            val resolvedMime = mimeType
                ?: MimeTypeMap.getSingleton()
                    .getMimeTypeFromExtension(file.extension.lowercase(Locale.ROOT))
                ?: "*/*"
            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                type = resolvedMime
                putExtra(Intent.EXTRA_STREAM, contentUri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            startActivity(Intent.createChooser(sendIntent, getString(R.string.share_file_chooser_title)))
        }.onFailure {
            Toast.makeText(this, getString(R.string.share_file_unavailable), Toast.LENGTH_SHORT).show()
        }
    }

    private fun handleWebFileChooser(
        filePathCallback: ValueCallback<Array<Uri>>,
        params: WebChromeClient.FileChooserParams,
    ): Boolean {
        pendingWebFileChooserCallback?.onReceiveValue(null)
        pendingWebFileChooserCallback = filePathCallback
        val rawAccept = params.acceptTypes?.filter { !it.isNullOrBlank() }?.joinToString(",")
        val mimeTypes = AndroidCodeBridgeSecurity.parseAcceptMimeTypes(rawAccept)
        return try {
            webFileChooserLauncher.launch(mimeTypes)
            true
        } catch (_: Exception) {
            pendingWebFileChooserCallback = null
            filePathCallback.onReceiveValue(null)
            false
        }
    }

    private suspend fun copyPickedDocumentIntoWorkspace(uri: Uri): Result<File> =
        withContext(Dispatchers.IO) {
            runCatching {
                val baseDir = adeViewModel.uiState.value.activeWorkspace?.rootPath
                    ?.takeIf { it.isNotBlank() }
                    ?.let(::File)
                    ?.takeIf { it.exists() && it.isDirectory }
                    ?: safTransfer.workspacesRoot()
                val importsDir = File(baseDir, "imports").apply { mkdirs() }
                val rawName = queryDocumentDisplayName(uri) ?: "imported-file"
                val safeName = SafProjectTransfer.sanitizeSegment(rawName) ?: "imported-file"
                val destFile = SafProjectTransfer.resolveSafeChild(importsDir, safeName)
                contentResolver.openInputStream(uri)?.use { input ->
                    destFile.outputStream().use { output ->
                        input.copyTo(output)
                    }
                } ?: error("Unable to open selected document stream")
                destFile
            }
        }

    private fun queryDocumentDisplayName(uri: Uri): String? {
        return runCatching {
            contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0) cursor.getString(idx) else null
                } else {
                    null
                }
            }
        }.getOrNull() ?: uri.lastPathSegment?.substringAfterLast('/')
    }

    private fun buildJsBridge(): AndroidCodeJsBridge {
        val host = object : AndroidCodeBridgeHost {
            override fun onSelectDirectoryAsync(callbackId: String) {
                pendingJsDirectoryCallbackId?.let { stale ->
                    webCallbackDispatcher.resolveCallback(stale, value = null, error = null)
                }
                pendingJsDirectoryCallbackId = callbackId
                runCatching { importTreeLauncher.launch(null) }.onFailure { err ->
                    pendingJsDirectoryCallbackId = null
                    webCallbackDispatcher.resolveCallback(
                        callbackId = callbackId,
                        value = null,
                        error = err.message ?: "Unable to open folder picker",
                    )
                }
            }

            override fun onSelectFileAsync(callbackId: String, mimeTypes: Array<String>) {
                pendingJsFileCallbackId?.let { stale ->
                    webCallbackDispatcher.resolveCallback(stale, value = null, error = null)
                }
                pendingJsFileCallbackId = callbackId
                runCatching { jsSelectFileLauncher.launch(mimeTypes) }.onFailure { err ->
                    pendingJsFileCallbackId = null
                    webCallbackDispatcher.resolveCallback(
                        callbackId = callbackId,
                        value = null,
                        error = err.message ?: "Unable to open file picker",
                    )
                }
            }

            override fun onOpenExternal(url: String) {
                openExternalSafe(url)
            }

            override fun onOpenNativeTerminal(workspacePath: String?, initialCommand: String?) {
                adeViewModel.prepareNativeTerminalForBridge(workspacePath, initialCommand)
                activeWebOverlay = NativeWebOverlay.TERMINAL
            }

            override fun onOpenNativePreview(url: String?) {
                val trimmed = url?.trim().orEmpty()
                if (trimmed.isEmpty() || trimmed.equals("about:blank", ignoreCase = true)) {
                    adeViewModel.openBlankBrowserTab()
                } else {
                    adeViewModel.clearPendingVaultAutofill()
                    adeViewModel.updatePreviewUrl(trimmed)
                }
                activeWebOverlay = NativeWebOverlay.PREVIEW
            }

            override fun onOpenNativePreviewWithVault(url: String?, vaultJson: String?) {
                val trimmed = url?.trim().orEmpty()
                adeViewModel.openPreviewWithVaultAutofill(trimmed, vaultJson)
                activeWebOverlay = NativeWebOverlay.PREVIEW
            }

            override fun onOpenRuntimeEnvironments() {
                activeWebOverlay = NativeWebOverlay.RUNTIME_ENVIRONMENTS
            }

            override fun onOpenStorageSettings() {
                activeWebOverlay = NativeWebOverlay.STORAGE
            }

            override fun onOpenFileInBrowser(filePath: String): Boolean {
                return openFileInBrowser(filePath)
            }

            override fun onOpenLocalFile(filePath: String, mimeType: String?): Boolean {
                return openLocalFileWithViewer(filePath, mimeType)
            }

            override fun onOpenInFileManager(path: String, callbackId: String?) {
                openInFileManager(path, callbackId)
            }

            override fun onSyncWorkspaceSaf(path: String?) {
                val target = path?.let {
                    AndroidCodeBridgeSecurity.resolveWorkspacePath(it, allowedWorkspaceAndShareRoots())
                }
                val linked = target?.let { safTransfer.findTreeLinkForPath(it) }
                if (linked != null) {
                    safAutoSync.scheduleSync(linked.first, debounceMs = 50L)
                } else {
                    safAutoSync.syncAllLinkedAsync()
                }
            }

            override fun onShareFile(filePath: String, mimeType: String?) {
                shareWorkspaceFile(filePath, mimeType)
            }

            override fun onImportWorkspaceSaf() {
                pendingJsDirectoryCallbackId = null
                runCatching { importTreeLauncher.launch(null) }
            }

            override fun onExportWorkspaceSaf(workspacePath: String?) {
                pendingExportWorkspaceDir = AndroidCodeBridgeSecurity.resolveExportWorkspaceDir(
                    workspacePath = workspacePath,
                    allowedRoots = allowedWorkspaceAndShareRoots(),
                )
                runCatching { exportTreeLauncher.launch(null) }
            }

            override fun onVoiceInput(callbackId: String, locale: String?) {
                launchVoiceInput(callbackId = callbackId, requestedLocale = locale)
            }

            override fun onStopVoiceInput() {
                val cb = pendingJsVoiceCallbackId
                pendingJsVoiceCallbackId = null
                destroyActiveSpeechRecognizer()
                webCallbackDispatcher.dispatchVoiceLevel(0f)
                if (cb != null) {
                    deliverVoiceError(cb, VOICE_ERR_CANCELLED, null)
                }
            }

            override fun onSpeakText(text: String, locale: String?) {
                restoreAndroidSpeechBeep()
                ttsController.speak(text, locale, 1.0f)
            }

            override fun onSpeakText(text: String, locale: String?, speechRate: Float) {
                restoreAndroidSpeechBeep()
                ttsController.speak(text, locale, speechRate)
            }

            override fun onSpeakTextWithOptions(
                text: String,
                locale: String?,
                speechRate: Float,
                pitch: Float,
                voiceHint: String?,
                utteranceId: String?,
            ) {
                restoreAndroidSpeechBeep()
                ttsController.speak(
                    text = text,
                    localeTag = locale,
                    speechRate = speechRate,
                    pitch = pitch,
                    voiceHint = voiceHint,
                    utteranceId = utteranceId,
                )
            }

            override fun onStopSpeaking() {
                ttsController.stop()
            }

            override fun onGetTtsVoicesJson(): String = ttsController.listVoicesJson()

            override fun onCopyClipboard(text: String): Boolean {
                return runCatching {
                    val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                        ?: return false
                    cm.setPrimaryClip(ClipData.newPlainText("AndroidCode", text))
                    true
                }.getOrDefault(false)
            }

            override fun onReadClipboard(): String? {
                return runCatching {
                    val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                        ?: return null
                    val clip = cm.primaryClip ?: return null
                    if (clip.itemCount <= 0) return null
                    clip.getItemAt(0)?.coerceToText(this@MainActivity)?.toString()
                }.getOrNull()
            }

            override fun onNotifyReady() {
                webUiReadySignal++
            }

            override fun onSetTheme(mode: AppThemeMode) {
                adeViewModel.setThemeMode(mode)
            }

            override fun getDeviceId(): String = preferences.getOrCreateDeviceId()

            override fun onShowToast(message: String) {
                Toast.makeText(this@MainActivity, message, Toast.LENGTH_SHORT).show()
            }

            override fun onScheduleAutomation(jobId: String, delaySeconds: Long): Boolean {
                val scheduled = AutomationWorkScheduler.scheduleOneShot(
                    context = applicationContext,
                    jobId = jobId,
                    delaySeconds = delaySeconds,
                )
                if (scheduled) {
                    preferences.setAutomationsEnabled(true)
                    AutomationWorkScheduler.schedulePeriodicTick(
                        context = applicationContext,
                        intervalMinutes = preferences.getAutomationIntervalMinutes(),
                    )
                }
                return scheduled
            }

            override fun onCancelAutomation(jobId: String): Boolean {
                return AutomationWorkScheduler.cancelJob(applicationContext, jobId)
            }

            override fun onSchedulePeriodicAutomation(intervalMinutes: Long): Boolean {
                val clamped = AutomationWorkScheduler.clampPeriodicIntervalMinutes(intervalMinutes)
                preferences.setAutomationIntervalMinutes(clamped)
                preferences.setAutomationsEnabled(true)
                return AutomationWorkScheduler.schedulePeriodicTick(
                    context = applicationContext,
                    intervalMinutes = clamped,
                )
            }

            override fun onCancelAllAutomations(): Boolean {
                preferences.setAutomationsEnabled(false)
                return AutomationWorkScheduler.cancelAll(applicationContext)
            }

            override fun onPutCredentialSecret(credentialRef: String, secret: String): Boolean {
                val secretChars = secret.toCharArray()
                val stored = try {
                    secretStore.putSecret(credentialRef, secretChars)
                } finally {
                    secretChars.fill('\u0000')
                }
                if (stored) {
                    runCatching { secretStore.pushSecretToNative(credentialRef) }
                    CoreForegroundService.notifySecretUpdated(applicationContext, credentialRef)
                }
                return stored
            }

            override fun onDeleteCredentialSecret(credentialRef: String): Boolean {
                val deleted = runCatching { secretStore.deleteSecret(credentialRef) }.getOrDefault(false)
                CoreForegroundService.notifySecretDeleted(applicationContext, credentialRef)
                return deleted
            }

            override fun onGetFloatingPopupConfigJson(): String =
                FloatingPopupService.buildFloatingConfigJson(applicationContext, preferences)

            override fun onSetFloatingPopupEnabled(enabled: Boolean): String {
                preferences.setFloatingPopupEnabled(enabled)
                FloatingPopupService.syncAllPrefsToCore(applicationContext, preferences)
                if (enabled && !AgentNotificationCenter.canDrawOverlays(applicationContext)) {
                    FloatingPopupService.openOverlayPermissionSettings(this@MainActivity)
                } else if (!enabled) {
                    FloatingPopupService.hideAll(applicationContext)
                }
                return FloatingPopupService.buildFloatingConfigJson(applicationContext, preferences)
            }

            override fun onSetFloatingPopupOnlyWhenActive(onlyWhenActive: Boolean): String {
                preferences.setFloatingPopupOnlyWhenActive(onlyWhenActive)
                FloatingPopupService.syncAllPrefsToCore(applicationContext, preferences)
                return FloatingPopupService.buildFloatingConfigJson(applicationContext, preferences)
            }

            override fun onRequestOverlayPermission(): Boolean =
                FloatingPopupService.openOverlayPermissionSettings(this@MainActivity)

            override fun onSyncTaskNotificationPrefs(enabled: Boolean, soundEnabled: Boolean) {
                preferences.setTaskNotificationsEnabled(enabled)
                preferences.setNotificationSoundEnabled(soundEnabled)
                FloatingPopupService.syncAllPrefsToCore(applicationContext, preferences)
            }

            override fun onOpenOAuthCustomTab(url: String): Boolean {
                dev.androidcode.app.overlay.AppForegroundTracker.suppressNextBackgroundBubble()
                return OAuthCustomTabLauncher.launch(this@MainActivity, url)
            }

            override fun onRequestAndroidPermissions(permissions: Array<String>, callbackId: String) {
                val standardPerms = permissions.filter { !it.startsWith("special:") }.toTypedArray()
                val specialPerm = permissions.firstOrNull { it.startsWith("special:") }
                if (specialPerm != null) {
                    val kind = specialPerm.removePrefix("special:")
                    onOpenSystemSettings(kind)
                    webCallbackDispatcher.resolveCallback(callbackId, value = "{\"openedSettings\":true}", error = null)
                    return
                }
                if (standardPerms.isEmpty()) {
                    webCallbackDispatcher.resolveCallback(callbackId, value = "{}", error = null)
                    return
                }
                pendingJsPermissionsCallbackId = callbackId
                connectorPermissionsLauncher.launch(standardPerms)
            }

            override fun onOpenSystemSettings(kind: String): Boolean {
                val intent = when (kind.lowercase(Locale.ROOT)) {
                    "notification_listener" -> Intent(android.provider.Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)
                    "accessibility" -> Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS)
                    "overlay" -> Intent(
                        android.provider.Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                        Uri.parse("package:$packageName"),
                    )
                    else -> Intent(
                        android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                        Uri.parse("package:$packageName"),
                    )
                }.apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                return runCatching {
                    dev.androidcode.app.overlay.AppForegroundTracker.suppressNextBackgroundBubble()
                    startActivity(intent)
                    true
                }.getOrDefault(false)
            }

            override fun onGetVaultHardwareSecurityJson(): String =
                VaultBiometricGate.inspectStatusJson(this@MainActivity)

            override fun onAuthenticateVaultBiometric(
                title: String,
                subtitle: String,
                callbackId: String,
            ) {
                VaultBiometricGate.authenticate(
                    context = this@MainActivity,
                    title = title,
                    subtitle = subtitle,
                    onAuthenticated = { method, deviceSecure ->
                        val payload = org.json.JSONObject()
                            .put("authenticated", true)
                            .put("method", method)
                            .put("deviceSecure", deviceSecure)
                            .toString()
                        webCallbackDispatcher.resolveCallback(callbackId, value = payload, error = null)
                    },
                    onDenied = { reason ->
                        val payload = org.json.JSONObject()
                            .put("authenticated", false)
                            .put("reason", reason)
                            .toString()
                        webCallbackDispatcher.resolveCallback(callbackId, value = payload, error = null)
                    },
                )
            }

            override fun onRequestVaultPolicyChange(
                patchJson: String,
                title: String,
                subtitle: String,
                callbackId: String,
            ) {
                dev.androidcode.app.core.VaultPolicyStore.authorizePolicyChange(
                    context = this@MainActivity,
                    patchJson = patchJson,
                    title = title,
                    subtitle = subtitle,
                    onResult = { envelope ->
                        webCallbackDispatcher.resolveCallback(
                            callbackId,
                            value = envelope.toString(),
                            error = null,
                        )
                    },
                )
            }

            override fun onToggleRawEgressVpnDebug(
                start: Boolean,
                allowedHostsCsv: String,
                durationMs: Long,
            ): String {
                if (!BuildConfig.DEBUG) {
                    return "{\"ok\":false,\"error\":\"disabled_in_release\"}"
                }
                val ok = if (start) {
                    val hosts = allowedHostsCsv.split(",").map { it.trim() }.filter { it.isNotEmpty() }
                    dev.androidcode.app.core.VaultEgressVpnService.startForRawWindow(
                        context = this@MainActivity,
                        allowedHosts = hosts,
                        expiresAtMs = System.currentTimeMillis() + durationMs.coerceIn(1_000L, 60_000L),
                    )
                } else {
                    dev.androidcode.app.core.VaultEgressVpnService.stopRawWindow(this@MainActivity)
                    true
                }
                val flows = org.json.JSONArray(dev.androidcode.app.core.VaultEgressVpnService.recentBlockedFlows())
                return org.json.JSONObject()
                    .put("ok", ok)
                    .put("running", dev.androidcode.app.core.VaultEgressVpnService.isRunning())
                    .put("blockedFlows", flows)
                    .toString()
            }
        }
        return AndroidCodeJsBridge(host)
    }

    private fun enableAdaptiveHighRefreshRate() {
        runCatching {
            val activeDisplay = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                display
            } else {
                @Suppress("DEPRECATION")
                windowManager.defaultDisplay
            } ?: return
            val currentMode = activeDisplay.mode
            val sameResolutionModes = activeDisplay.supportedModes.filter { mode ->
                mode.physicalWidth == currentMode.physicalWidth &&
                    mode.physicalHeight == currentMode.physicalHeight
            }
            val bestMode = (if (sameResolutionModes.isNotEmpty()) sameResolutionModes else activeDisplay.supportedModes.toList())
                .maxByOrNull { it.refreshRate }
                ?: return
            val lp = window.attributes
            if (lp.preferredDisplayModeId != bestMode.modeId || lp.preferredRefreshRate != bestMode.refreshRate) {
                lp.preferredDisplayModeId = bestMode.modeId
                lp.preferredRefreshRate = bestMode.refreshRate
                window.attributes = lp
                Log.i(
                    "MainActivity",
                    "Adaptive high refresh rate enabled: ${bestMode.refreshRate}Hz (modeId=${bestMode.modeId}, ${bestMode.physicalWidth}x${bestMode.physicalHeight})",
                )
            }
        }.onFailure { err ->
            Log.w("MainActivity", "Unable to set adaptive high refresh rate: ${err.message}")
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        enableAdaptiveHighRefreshRate()

        preferences = AppPreferences(applicationContext)
        safTransfer = SafProjectTransfer(applicationContext)
        safAutoSync = SafWorkspaceAutoSync(safTransfer).also { it.refreshWatchers() }
        secretStore = KeystoreSecretStore(applicationContext)
        ttsController = AndroidTtsController(applicationContext) { event, utteranceId ->
            webCallbackDispatcher.dispatchTtsEvent(event, utteranceId)
        }
        NativeToneSynthesizer.onBeforePlayTone = { restoreAndroidSpeechBeep() }
        jsBridge = buildJsBridge()
        if (preferences.isAutomationsEnabled()) {
            AutomationWorkScheduler.schedulePeriodicTick(
                context = applicationContext,
                intervalMinutes = preferences.getAutomationIntervalMinutes(),
            )
        }

        val factory = object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T {
                val gateway = CoreGatewayImpl(applicationContext)
                return AdeViewModel(
                    gateway = gateway,
                    initialThemeMode = preferences.getThemeMode(),
                    initialLanguageTag = preferences.getLanguageTag(),
                    showInitialOnboarding = !preferences.isOnboardingDismissed(),
                    initialPermissionMode = preferences.getPermissionMode(),
                    initialReasoningEffort = preferences.getReasoningEffort(),
                    initialUiShellMode = preferences.getUiShellMode(),
                    initialDisabledBuiltinPlugins = preferences.getDisabledBuiltinPlugins(),
                    initialPreferredRuntimeBackend = preferences.getPreferredRuntimeBackend(),
                    onPersistTheme = { preferences.setThemeMode(it) },
                    onPersistLanguage = { preferences.setLanguageTag(it) },
                    onPersistOnboardingDismissed = { preferences.setOnboardingDismissed(true) },
                    onPersistPermissionMode = { preferences.setPermissionMode(it) },
                    onPersistReasoningEffort = { preferences.setReasoningEffort(it) },
                    onPersistUiShellMode = { preferences.setUiShellMode(it) },
                    onPersistDisabledBuiltinPlugins = { preferences.setDisabledBuiltinPlugins(it) },
                    onPersistPreferredRuntimeBackend = { preferences.setPreferredRuntimeBackend(it) },
                    runtimeFlavor = BuildConfig.DISTRIBUTION_FLAVOR,
                ) as T
            }
        }
        adeViewModel = ViewModelProvider(this, factory)[AdeViewModel::class.java]
        stopWsBridgeObserver = CoreProcessManager.observeWsBridgeEndpoint(applicationContext, this)

        val deviceId = preferences.getOrCreateDeviceId()

        setContent {
            val uiState by adeViewModel.uiState.collectAsStateWithLifecycle()
            val wsBridgeEndpoint by CoreProcessManager.wsBridgeEndpoint.collectAsStateWithLifecycle()
            val hasBundledWebUiAssets = remember {
                ZCodeWebShellContract.hasBundledWebUiAssets(applicationContext)
            }
            val isDark = when (uiState.themeMode) {
                AppThemeMode.DARK -> true
                AppThemeMode.LIGHT -> false
                AppThemeMode.SYSTEM -> isSystemInDarkTheme()
            }

            LaunchedEffect(isDark) {
                val barStyle = if (isDark) {
                    SystemBarStyle.dark(AndroidColor.TRANSPARENT)
                } else {
                    SystemBarStyle.light(AndroidColor.TRANSPARENT, AndroidColor.TRANSPARENT)
                }
                enableEdgeToEdge(statusBarStyle = barStyle, navigationBarStyle = barStyle)
            }

            LaunchedEffect(Unit) {
                adeViewModel.effects.collect { effect ->
                    when (effect) {
                        is AdeEffect.ApplyLanguage -> {
                            AppCompatDelegate.setApplicationLocales(
                                LocaleListCompat.forLanguageTags(effect.languageTag),
                            )
                        }
                        is AdeEffect.ToastMessage -> {
                            Toast.makeText(this@MainActivity, effect.message, Toast.LENGTH_SHORT).show()
                        }
                        is AdeEffect.OpenExternalUrl -> {
                            openExternalSafe(effect.url)
                        }
                        else -> Unit
                    }
                }
            }

            val webShellReady = wsBridgeEndpoint?.isValid == true && hasBundledWebUiAssets
            val useZCodeWebShell = ZCodeWebShellContract.shouldRenderWebShellHost(
                uiShellMode = uiState.uiShellMode,
                assetsAvailable = hasBundledWebUiAssets,
            )

            AndroidCodeTheme(themeMode = uiState.themeMode) {
                if (useZCodeWebShell) {
                    ZCodeWebViewShell(
                        state = uiState,
                        viewModel = adeViewModel,
                        wsBridgeEndpoint = wsBridgeEndpoint,
                        assetsAvailable = hasBundledWebUiAssets,
                        deviceId = deviceId,
                        jsBridge = jsBridge,
                        callbackDispatcher = webCallbackDispatcher,
                        activeOverlay = activeWebOverlay,
                        webUiReadySignal = webUiReadySignal,
                        onDismissOverlay = { activeWebOverlay = NativeWebOverlay.NONE },
                        onSwitchOverlay = { next -> activeWebOverlay = next },
                        onOpenExternal = ::openExternalSafe,
                        onShowFileChooser = ::handleWebFileChooser,
                        onRequestAudioPermission = ::requestAudioPermissionForWebView,
                        onSwitchToClassicUi = {
                            activeWebOverlay = NativeWebOverlay.NONE
                            adeViewModel.setUiShellMode(UiShellMode.NATIVE_COMPOSE)
                        },
                        onExitAtRoot = { moveTaskToBack(false) },
                    )
                } else {
                    AdaptiveAdeScaffold(
                        state = uiState,
                        viewModel = adeViewModel,
                        onImportSafFolder = {
                            pendingJsDirectoryCallbackId = null
                            importTreeLauncher.launch(null)
                        },
                        onExportSafFolder = {
                            pendingExportWorkspaceDir = null
                            exportTreeLauncher.launch(null)
                        },
                        onPickImageAttachment = {
                            pickImageLauncher.launch(
                                PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                            )
                        },
                        onStartVoiceInput = { launchVoiceInput() },
                        webShellAvailable = webShellReady,
                    )
                }
            }
        }
    }

    override fun onStart() {
        super.onStart()
        CoreProcessManager.verifyOrRestartOnForeground(applicationContext, lifecycleScope)
        if (::safAutoSync.isInitialized) {
            safAutoSync.refreshWatchers()
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        if (intent.data?.scheme == "androidcode" && intent.data?.host == "oauth") {
            webCallbackDispatcher.dispatchWindowEvent("androidcode:oauth-completed")
            webCallbackDispatcher.dispatchWindowEvent("androidcode:connectors-updated")
        }
        handleIncomingBotIntent(intent)
        val sid = intent.getStringExtra(AgentNotificationCenter.EXTRA_SESSION_ID)
        if (!sid.isNullOrBlank()) {
            webCallbackDispatcher.openSession(sid)
        }
    }

    override fun onResume() {
        super.onResume()
        if (::preferences.isInitialized) {
            FloatingPopupService.syncAllPrefsToCore(applicationContext, preferences)
            webCallbackDispatcher.dispatchWindowEvent("androidcode:floating-config-changed")
            webCallbackDispatcher.dispatchWindowEvent("androidcode:connectors-updated")
        }
        handleIncomingBotIntent(intent)
        val deepSessionId = intent?.getStringExtra(AgentNotificationCenter.EXTRA_SESSION_ID)
        if (!deepSessionId.isNullOrBlank()) {
            intent?.removeExtra(AgentNotificationCenter.EXTRA_SESSION_ID)
            webCallbackDispatcher.openSession(deepSessionId)
        }
        if (::safAutoSync.isInitialized) {
            safAutoSync.refreshWatchers()
            safAutoSync.syncAllLinkedAsync()
        }
    }

    /**
     * Handles incoming `androidcode://bot/<action>` deep links and Android Share Sheet (`ACTION_SEND`)
     * payloads by opening BotsWorkspace and pre-filling the target Bot's composer (never auto-sends).
     */
    private fun handleIncomingBotIntent(incoming: Intent?) {
        val target = incoming ?: return
        if (target.getBooleanExtra(EXTRA_BOT_INTENT_CONSUMED, false)) return

        val uri = target.data
        if (uri != null && uri.scheme == "androidcode" && uri.host == "bot") {
            target.putExtra(EXTRA_BOT_INTENT_CONSUMED, true)
            val botId = uri.getQueryParameter("id")?.trim()
                ?: uri.pathSegments?.firstOrNull()?.takeIf { it != "open" && it != "prompt" }
            val promptText = uri.getQueryParameter("text")?.trim().orEmpty()
            if (promptText.isNotEmpty()) {
                webCallbackDispatcher.openBotPrompt(botId, promptText.take(1000), source = "deep_link")
            } else {
                webCallbackDispatcher.dispatchWindowEvent("androidcode:open-bots")
            }
            return
        }

        if (target.action == Intent.ACTION_SEND) {
            target.putExtra(EXTRA_BOT_INTENT_CONSUMED, true)
            val sharedText = target.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
            val sharedSubject = target.getStringExtra(Intent.EXTRA_SUBJECT)?.trim().orEmpty()
            val streamUri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                target.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                @Suppress("DEPRECATION")
                target.getParcelableExtra(Intent.EXTRA_STREAM) as? Uri
            }
            val prompt = buildString {
                if (sharedSubject.isNotEmpty()) {
                    append(sharedSubject).append("\n")
                }
                if (sharedText.isNotEmpty()) {
                    append(sharedText)
                } else if (streamUri != null) {
                    val name = queryDocumentDisplayName(streamUri) ?: "shared-image"
                    append("Đã chia sẻ tệp/ảnh từ Android ($name). Hãy hỗ trợ phân tích giúp tôi.")
                }
            }.trim().take(1000)
            if (prompt.isNotEmpty()) {
                webCallbackDispatcher.openBotPrompt(null, prompt, source = "share_sheet")
            } else {
                webCallbackDispatcher.dispatchWindowEvent("androidcode:open-bots")
            }
        }
    }

    override fun onPause() {
        restoreAndroidSpeechBeep()
        if (::safAutoSync.isInitialized) {
            safAutoSync.syncAllLinkedAsync()
        }
        super.onPause()
    }

    override fun onStop() {
        if (::safAutoSync.isInitialized) {
            safAutoSync.syncAllLinkedAsync()
        }
        super.onStop()
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && activeWebOverlay == NativeWebOverlay.NONE) {
            webCallbackDispatcher.ensureWebViewFocus()
        }
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (activeWebOverlay == NativeWebOverlay.NONE &&
            webCallbackDispatcher.dispatchHardwareKeyEvent(event)
        ) {
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun onDestroy() {
        NativeToneSynthesizer.onBeforePlayTone = null
        destroyActiveSpeechRecognizer(muteCloseMs = 0L)
        restoreAndroidSpeechBeep()
        pendingJsVoiceCallbackId?.let { stale ->
            webCallbackDispatcher.resolveCallback(stale, value = null, error = null)
        }
        pendingJsVoiceCallbackId = null
        pendingVoiceAfterPermission = null
        pendingWebAudioPermissionCallback = null
        stopWsBridgeObserver?.invoke()
        stopWsBridgeObserver = null
        pendingWebFileChooserCallback?.onReceiveValue(null)
        pendingWebFileChooserCallback = null
        if (::safAutoSync.isInitialized) {
            safAutoSync.stop()
        }
        if (::ttsController.isInitialized) {
            ttsController.shutdown()
        }
        super.onDestroy()
    }

    private companion object {
        const val VOICE_ERR_STT_UNAVAILABLE = "stt_unavailable"
        const val VOICE_ERR_PERMISSION_DENIED = "permission_denied"
        const val VOICE_ERR_NO_DEVICE = "no_device"
        const val VOICE_ERR_NO_SPEECH = "no_speech"
        const val VOICE_ERR_CANCELLED = "cancelled"
        const val EXTRA_BOT_INTENT_CONSUMED = "androidcode_bot_intent_consumed"
    }
}
