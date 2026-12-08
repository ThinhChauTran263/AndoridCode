package dev.androidcode.app

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color as AndroidColor
import android.os.Bundle
import android.widget.Toast
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import androidx.appcompat.app.AppCompatActivity
import androidx.appcompat.app.AppCompatDelegate
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.LaunchedEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.runtime.getValue
import androidx.core.os.LocaleListCompat
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import dev.androidcode.app.data.ipc.CoreGatewayImpl
import dev.androidcode.app.data.preferences.AppPreferences
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.data.storage.SafProjectTransfer
import dev.androidcode.app.designsystem.AndroidCodeTheme
import dev.androidcode.app.presentation.AdaptiveAdeScaffold
import dev.androidcode.app.presentation.AdeEffect
import dev.androidcode.app.presentation.AdeViewModel
import kotlinx.coroutines.launch
import java.io.File

class MainActivity : AppCompatActivity() {

    private lateinit var preferences: AppPreferences
    private lateinit var safTransfer: SafProjectTransfer
    private lateinit var adeViewModel: AdeViewModel

    private val importTreeLauncher =
        registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
            if (uri == null) return@registerForActivityResult
            lifecycleScope.launch {
                safTransfer.importFromTreeUri(uri)
                    .onSuccess { summary ->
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
                    .onFailure { err ->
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
            if (uri == null) return@registerForActivityResult
            val activeWs = adeViewModel.uiState.value.activeWorkspace ?: return@registerForActivityResult
            lifecycleScope.launch {
                safTransfer.exportToTreeUri(File(activeWs.rootPath), uri)
                    .onSuccess { summary ->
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

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(AndroidColor.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)

        preferences = AppPreferences(applicationContext)
        safTransfer = SafProjectTransfer(applicationContext)

        val factory = object : ViewModelProvider.Factory {
            @Suppress("UNCHECKED_CAST")
            override fun <T : ViewModel> create(modelClass: Class<T>): T {
                val gateway = CoreGatewayImpl(applicationContext)
                return AdeViewModel(
                    gateway = gateway,
                    initialThemeMode = preferences.getThemeMode(),
                    initialLanguageTag = preferences.getLanguageTag(),
                    showInitialOnboarding = !preferences.isOnboardingDismissed(),
                    onPersistTheme = { preferences.setThemeMode(it) },
                    onPersistLanguage = { preferences.setLanguageTag(it) },
                    onPersistOnboardingDismissed = { preferences.setOnboardingDismissed(true) },
                ) as T
            }
        }
        adeViewModel = ViewModelProvider(this, factory)[AdeViewModel::class.java]

        setContent {
            val uiState by adeViewModel.uiState.collectAsStateWithLifecycle()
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
                        else -> Unit
                    }
                }
            }

            AndroidCodeTheme(themeMode = uiState.themeMode) {
                AdaptiveAdeScaffold(
                    state = uiState,
                    viewModel = adeViewModel,
                    onImportSafFolder = { importTreeLauncher.launch(null) },
                    onExportSafFolder = { exportTreeLauncher.launch(null) },
                    onPickImageAttachment = {
                        pickImageLauncher.launch(
                            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                        )
                    },
                )
            }
        }
    }
}
