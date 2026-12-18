package dev.androidcode.app.presentation.web

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.inputmethod.InputMethodManager
import android.webkit.ConsoleMessage
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imeAnimationTarget
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsAnimationCompat
import androidx.core.view.WindowInsetsCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.webkit.WebViewAssetLoader
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import androidx.webkit.WebViewRenderProcess
import androidx.webkit.WebViewRenderProcessClient
import dev.androidcode.app.BuildConfig
import dev.androidcode.app.R
import dev.androidcode.app.core.CoreForegroundService
import dev.androidcode.app.core.WsBridgeEndpoint
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.data.preferences.UiShellMode
import dev.androidcode.app.designsystem.AdeRadii
import dev.androidcode.app.designsystem.AdeTheme
import dev.androidcode.app.designsystem.AppleIconTile
import dev.androidcode.app.designsystem.GlassButtonStyle
import dev.androidcode.app.designsystem.GlassThickness
import dev.androidcode.app.designsystem.LiquidGlassBackdrop
import dev.androidcode.app.designsystem.LiquidGlassButton
import dev.androidcode.app.designsystem.LiquidGlassSurface
import dev.androidcode.app.domain.security.SecretMasker
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.app.presentation.AdeViewModel
import dev.androidcode.app.presentation.preview.PreviewScreen
import dev.androidcode.app.presentation.settings.RuntimeEnvironmentsScreen
import dev.androidcode.app.presentation.settings.StorageSettingsScreen
import dev.androidcode.app.presentation.terminal.TerminalScreen
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import java.io.IOException
import java.net.URLEncoder
import java.util.Locale
import java.util.concurrent.atomic.AtomicInteger
import kotlin.coroutines.resume
import kotlin.math.roundToInt

/**
 * Boot configuration serialized into `window.__ANDROIDCODE_BOOT__` and URL query parameters
 * for the embedded offline ZCode Web UI (`web-ui/apps/android-shell`).
 */
data class WebShellBootConfig(
    val wsPort: Int,
    val wsToken: String,
    val wsHost: String = WsBridgeEndpoint.DEFAULT_WS_HOST,
    val workspace: String? = null,
    val theme: String = "dark",
    val locale: String = "en",
    val safeAreaTopPx: Int = 0,
    val safeAreaBottomPx: Int = 0,
    val appVersion: String = BuildConfig.VERSION_NAME,
    val deviceId: String = "",
)

/**
 * Pure Kotlin contract helpers for `WebViewAssetLoader` URI formatting, `window.__ANDROIDCODE_BOOT__`
 * JSON serialization, and JS bridge host->web callbacks (100% JVM unit-testable).
 */
object ZCodeWebShellContract {
    const val APP_ASSETS_DOMAIN: String = "appassets.androidplatform.net"
    const val UI_PATH_PREFIX: String = "/ui/"
    const val UI_ASSET_SUBDIR: String = "ui"
    const val UI_ENTRY_ASSET_PATH: String = "ui/index.html"
    const val JS_BRIDGE_NAME: String = "AndroidCodeBridge"

    private const val UI_BASE_URL: String = "https://$APP_ASSETS_DOMAIN${UI_PATH_PREFIX}index.html"

    fun hasBundledWebUiAssets(context: Context): Boolean {
        return try {
            context.assets.open(UI_ENTRY_ASSET_PATH).use { true }
        } catch (_: IOException) {
            false
        } catch (_: RuntimeException) {
            false
        }
    }

    /**
     * Returns true when `MainActivity` should keep [ZCodeWebViewShell] mounted directly (including
     * during the brief cold-boot window while `:core` publishes its loopback WS endpoint) instead
     * of mounting and tearing down `AdaptiveAdeScaffold` on frame 0.
     */
    fun shouldRenderWebShellHost(
        uiShellMode: UiShellMode,
        assetsAvailable: Boolean,
    ): Boolean = uiShellMode == UiShellMode.ZCODE_WEB && assetsAvailable

    /**
     * Formats the offline `WebViewAssetLoader` entry URI with query parameters matching
     * `resolveBootConfig()` in `web-ui/apps/android-shell/src/bridge/androidBridge.ts`.
     */
    fun buildEntryUrl(boot: WebShellBootConfig): String {
        val params = ArrayList<Pair<String, String>>(6)
        params.add("wsPort" to boot.wsPort.toString())
        params.add("wsToken" to boot.wsToken)
        if (boot.wsHost.isNotBlank() && boot.wsHost != WsBridgeEndpoint.DEFAULT_WS_HOST) {
            params.add("wsHost" to boot.wsHost.trim())
        }
        val ws = boot.workspace?.trim().orEmpty()
        if (ws.isNotEmpty()) {
            params.add("workspace" to ws)
        }
        if (boot.theme.isNotBlank()) {
            params.add("theme" to boot.theme.trim())
        }
        if (boot.locale.isNotBlank()) {
            params.add("locale" to boot.locale.trim())
        }
        val query = params.joinToString("&") { (k, v) -> "${encodeQueryPart(k)}=${encodeQueryPart(v)}" }
        return "$UI_BASE_URL?$query"
    }

    /**
     * Produces a strict, XSS-safe JSON object for `window.__ANDROIDCODE_BOOT__`.
     */
    fun buildBootJson(boot: WebShellBootConfig): String {
        val fields = ArrayList<String>(10)
        fields.add("\"wsPort\":${boot.wsPort}")
        fields.add("\"wsToken\":${quoteJson(boot.wsToken)}")
        fields.add("\"wsHost\":${quoteJson(boot.wsHost.ifBlank { WsBridgeEndpoint.DEFAULT_WS_HOST })}")
        val ws = boot.workspace?.trim().orEmpty()
        if (ws.isNotEmpty()) {
            fields.add("\"workspace\":${quoteJson(ws)}")
        }
        if (boot.theme.isNotBlank()) {
            fields.add("\"theme\":${quoteJson(boot.theme.trim())}")
        }
        if (boot.locale.isNotBlank()) {
            fields.add("\"locale\":${quoteJson(boot.locale.trim())}")
        }
        fields.add("\"safeAreaTopPx\":${boot.safeAreaTopPx.coerceAtLeast(0)}")
        fields.add("\"safeAreaBottomPx\":${boot.safeAreaBottomPx.coerceAtLeast(0)}")
        if (boot.appVersion.isNotBlank()) {
            fields.add("\"appVersion\":${quoteJson(boot.appVersion)}")
        }
        if (boot.deviceId.isNotBlank()) {
            fields.add("\"deviceId\":${quoteJson(boot.deviceId)}")
        }
        return "{${fields.joinToString(",")}}"
    }

    fun buildBootInjectionScript(boot: WebShellBootConfig): String {
        val json = buildBootJson(boot)
        val top = boot.safeAreaTopPx.coerceAtLeast(0)
        val bottom = boot.safeAreaBottomPx.coerceAtLeast(0)
        return "(function(){" +
            "window.__ANDROIDCODE_BOOT__=$json;" +
            "try{if(document.documentElement){" +
            "document.documentElement.style.setProperty('--ac-safe-top-boot','${top}px');" +
            "document.documentElement.style.setProperty('--ac-safe-bottom-boot','${bottom}px');" +
            "}}catch(e){}" +
            "})();"
    }

    fun buildResolveCallbackScript(callbackId: String, value: String?, error: String? = null): String {
        val idJson = quoteJson(callbackId)
        val valJson = if (value == null) "null" else quoteJson(value)
        val errJson = if (error.isNullOrBlank()) "undefined" else quoteJson(error)
        return "(function(){try{" +
            "if(typeof window.__androidCodeResolveCallback==='function'){" +
            "window.__androidCodeResolveCallback($idJson,$valJson,$errJson);" +
            "}}catch(e){}})();"
    }

    const val DEFAULT_IME_ANIMATION_DURATION_MS: Long = 250L

    fun computeWebViewImeOverlapCssPx(
        imeBottomPx: Int,
        navBarBottomPx: Int,
        density: Float,
    ): Int {
        val overlapPx = (imeBottomPx - navBarBottomPx).coerceAtLeast(0)
        val safeDensity = density.takeIf { it.isFinite() && it > 0f } ?: 1f
        return (overlapPx / safeDensity).roundToInt().coerceAtLeast(0)
    }

    fun normalizeImeAnimationDurationMs(rawDurationMs: Long): Long =
        if (rawDurationMs in 100L..450L) rawDurationMs else DEFAULT_IME_ANIMATION_DURATION_MS

    fun buildImeAnimateScript(
        targetCssPx: Int,
        durationMs: Long = DEFAULT_IME_ANIMATION_DURATION_MS,
    ): String {
        val ime = targetCssPx.coerceAtLeast(0)
        val dur = normalizeImeAnimationDurationMs(durationMs)
        return "window.__androidCodeImeAnimate?window.__androidCodeImeAnimate($ime,$dur):(window.__androidCodeSetIme&&window.__androidCodeSetIme($ime))"
    }

    fun buildImeCommitScript(finalCssPx: Int): String {
        val ime = finalCssPx.coerceAtLeast(0)
        return "window.__androidCodeImeCommit?window.__androidCodeImeCommit($ime):(window.__androidCodeSetIme&&window.__androidCodeSetIme($ime))"
    }

    fun buildSetImeScript(imeBottomCssPx: Int): String {
        val ime = imeBottomCssPx.coerceAtLeast(0)
        return "window.__androidCodeSetIme&&window.__androidCodeSetIme($ime)"
    }

    fun buildUpdateInsetsScript(topPx: Int, bottomPx: Int, imeBottomPx: Int): String {
        val top = topPx.coerceAtLeast(0)
        val bottom = bottomPx.coerceAtLeast(0)
        val ime = imeBottomPx.coerceAtLeast(0)
        val keyboardOpen = if (ime > 40) "true" else "false"
        return "(function(){try{" +
            "if(document.documentElement){" +
            "document.documentElement.style.setProperty('--ac-ime-bottom-native','${ime}px');" +
            "document.documentElement.style.setProperty('--ac-keyboard-inset','${ime}px');" +
            "document.documentElement.setAttribute('data-keyboard-open','$keyboardOpen');" +
            "}" +
            "if(typeof window.__androidCodeUpdateInsets==='function'){" +
            "window.__androidCodeUpdateInsets({topPx:$top,bottomPx:$bottom,imeBottomPx:$ime});" +
            "}}catch(e){}})();"
    }

    fun buildHandleBackScript(): String =
        "(function(){try{return Boolean(window.__androidCodeHandleBack&&window.__androidCodeHandleBack());}catch(e){return false;}})()"

    /**
     * Lightweight liveness + resume hook invoked on `ON_RESUME` (e.g. after screen unlock) so
     * the web shell immediately clears any stale Radix modal/pointer-events locks, probes the
     * loopback WebSocket connection, and proves the Blink JS thread is responsive.
     */
    fun buildHostResumeScript(): String =
        "(function(){try{if(typeof window.__androidCodeOnHostResume==='function'){return String(window.__androidCodeOnHostResume());}return 'ok';}catch(e){return 'err';}})()"

    /**
     * Returns true for typing, editing, and navigation hardware keys that should be delivered
     * directly to the active [WebView] (preventing Jetpack Compose's focus owner from intercepting
     * Tab, Arrow, Enter, or printable keys), while keeping Back and system/hardware keys native.
     */
    fun shouldRouteKeyToWebView(keyCode: Int): Boolean = when (keyCode) {
        KeyEvent.KEYCODE_BACK,
        KeyEvent.KEYCODE_HOME,
        KeyEvent.KEYCODE_APP_SWITCH,
        KeyEvent.KEYCODE_MENU,
        KeyEvent.KEYCODE_VOLUME_UP,
        KeyEvent.KEYCODE_VOLUME_DOWN,
        KeyEvent.KEYCODE_VOLUME_MUTE,
        KeyEvent.KEYCODE_MUTE,
        KeyEvent.KEYCODE_POWER,
        KeyEvent.KEYCODE_SLEEP,
        KeyEvent.KEYCODE_WAKEUP,
        KeyEvent.KEYCODE_CAMERA,
        KeyEvent.KEYCODE_HEADSETHOOK,
        KeyEvent.KEYCODE_ASSIST,
        KeyEvent.KEYCODE_VOICE_ASSIST,
        KeyEvent.KEYCODE_BRIGHTNESS_DOWN,
        KeyEvent.KEYCODE_BRIGHTNESS_UP,
        KeyEvent.KEYCODE_MEDIA_PLAY,
        KeyEvent.KEYCODE_MEDIA_PAUSE,
        KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE,
        KeyEvent.KEYCODE_MEDIA_STOP,
        KeyEvent.KEYCODE_MEDIA_NEXT,
        KeyEvent.KEYCODE_MEDIA_PREVIOUS,
        KeyEvent.KEYCODE_MEDIA_REWIND,
        KeyEvent.KEYCODE_MEDIA_FAST_FORWARD,
        KeyEvent.KEYCODE_SYSRQ,
        -> false
        else -> true
    }

    /**
     * Builds a locale-safe DOM hit-test probe for normalized WebView tap coordinates ([normX], [normY])
     * returning `true` only when the tapped point lands inside a genuinely editable control
     * (`contenteditable`, non-readonly `<textarea>`, or text-entry `<input>`).
     */
    fun buildEditableHitTestScript(normX: Float, normY: Float): String {
        val xRatio = String.format(Locale.US, "%.4f", normX.coerceIn(0f, 1f))
        val yRatio = String.format(Locale.US, "%.4f", normY.coerceIn(0f, 1f))
        return "(function(){try{" +
            "var x=Math.round((window.innerWidth||0)*$xRatio);" +
            "var y=Math.round((window.innerHeight||0)*$yRatio);" +
            "var hit=document.elementFromPoint(x,y);" +
            "var active=document.activeElement;" +
            "var isEditable=function(el){" +
            "if(!el||el.nodeType!==1)return false;" +
            "if(el.isContentEditable)return true;" +
            "var tag=(el.tagName||'').toUpperCase();" +
            "if(tag==='TEXTAREA')return !el.disabled&&!el.readOnly;" +
            "if(tag==='INPUT'){" +
            "if(el.disabled||el.readOnly)return false;" +
            "var t=(el.type||'text').toLowerCase();" +
            "return t!=='button'&&t!=='checkbox'&&t!=='color'&&t!=='file'&&t!=='hidden'&&t!=='image'&&t!=='radio'&&t!=='range'&&t!=='reset'&&t!=='submit';" +
            "}" +
            "return false;};" +
            "if(hit&&isEditable(hit)){" +
            "var target=(typeof hit.closest==='function'?hit.closest('[contenteditable=\"true\"],[contenteditable=\"\"],textarea,input'):null)||hit;" +
            "if(document.activeElement!==target&&typeof target.focus==='function'){target.focus();}" +
            "return true;" +
            "}" +
            "if(active&&isEditable(active)&&hit&&(active===hit||active.contains(hit))){" +
            "return true;" +
            "}" +
            "return false;" +
            "}catch(e){return false;}})()"
    }

    fun isSafeAssetRelativePath(rawPath: String): Boolean {
        if (rawPath.contains('\u0000') || rawPath.contains('\\')) return false
        if (rawPath.any { it.code < 0x20 || it.code == 0x7F }) return false
        val segments = rawPath.split('/')
        return segments.none { it == ".." }
    }

    fun guessAssetMimeType(path: String, fallbackMime: String?): String {
        val clean = path.substringBefore('?').substringBefore('#').lowercase(Locale.ROOT)
        return when {
            clean.endsWith(".js") || clean.endsWith(".mjs") -> "application/javascript"
            clean.endsWith(".css") -> "text/css"
            clean.endsWith(".html") || clean.endsWith(".htm") -> "text/html"
            clean.endsWith(".wasm") -> "application/wasm"
            clean.endsWith(".svg") -> "image/svg+xml"
            clean.endsWith(".png") -> "image/png"
            clean.endsWith(".jpg") || clean.endsWith(".jpeg") -> "image/jpeg"
            clean.endsWith(".webp") -> "image/webp"
            clean.endsWith(".woff2") -> "font/woff2"
            clean.endsWith(".woff") -> "font/woff"
            clean.endsWith(".ttf") -> "font/ttf"
            clean.endsWith(".mp3") -> "audio/mpeg"
            clean.endsWith(".bcmap") -> "application/octet-stream"
            !fallbackMime.isNullOrBlank() -> fallbackMime
            else -> "application/octet-stream"
        }
    }

    fun quoteJson(raw: String): String = buildString(raw.length + 4) {
        append('"')
        for (ch in raw) {
            when (ch) {
                '\\' -> append("\\\\")
                '"' -> append("\\\"")
                '\b' -> append("\\b")
                '\u000C' -> append("\\f")
                '\n' -> append("\\n")
                '\r' -> append("\\r")
                '\t' -> append("\\t")
                '<' -> append("\\u003C")
                '>' -> append("\\u003E")
                '&' -> append("\\u0026")
                '\u2028' -> append("\\u2028")
                '\u2029' -> append("\\u2029")
                else -> {
                    if (ch.code < 0x20) {
                        append(String.format(Locale.US, "\\u%04X", ch.code))
                    } else {
                        append(ch)
                    }
                }
            }
        }
        append('"')
    }

    private fun encodeQueryPart(raw: String): String =
        URLEncoder.encode(raw, "UTF-8").replace("+", "%20")
}

/**
 * Sliding-window circuit breaker bounding automatic WebView recreation after
 * `onRenderProcessGone` so repeated renderer crashes degrade cleanly to a recovery card
 * instead of entering an infinite WebView recreate loop.
 */
internal class WebViewCrashLoopGuard(
    private val maxAutoRecoveries: Int = DEFAULT_MAX_AUTO_RECOVERIES,
    private val windowMs: Long = DEFAULT_WINDOW_MS,
) {
    private val lock = Any()
    private val crashTimestamps = ArrayDeque<Long>()

    /**
     * Records a render-process termination at [nowMs]. Returns `true` if automatic WebView
     * recreation is allowed, or `false` once the rapid-crash threshold has been exceeded.
     */
    fun recordCrash(nowMs: Long = System.currentTimeMillis()): Boolean = synchronized(lock) {
        val cutoff = nowMs - windowMs
        while (crashTimestamps.isNotEmpty() && crashTimestamps.first() < cutoff) {
            crashTimestamps.removeFirst()
        }
        crashTimestamps.addLast(nowMs)
        crashTimestamps.size <= maxAutoRecoveries
    }

    fun recentCrashCount(nowMs: Long = System.currentTimeMillis()): Int = synchronized(lock) {
        val cutoff = nowMs - windowMs
        while (crashTimestamps.isNotEmpty() && crashTimestamps.first() < cutoff) {
            crashTimestamps.removeFirst()
        }
        crashTimestamps.size
    }

    fun reset() = synchronized(lock) {
        crashTimestamps.clear()
    }

    companion object {
        const val DEFAULT_MAX_AUTO_RECOVERIES: Int = 3
        const val DEFAULT_WINDOW_MS: Long = 60_000L
    }
}

/**
 * Attaches an AndroidX [WebViewRenderProcessClient] watchdog to [view] so a hung/frozen
 * Chromium renderer process (common on real OEM devices after screen-off / Doze) is
 * terminated and cleanly recovered instead of leaving the screen permanently untouchable.
 */
internal fun installWebViewRenderProcessWatchdog(
    view: WebView,
    graceMs: Long = WEB_RENDERER_UNRESPONSIVE_GRACE_MS,
    onFallbackRecover: (WebView) -> Unit,
) {
    runCatching {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_VIEW_RENDERER_CLIENT_BASIC_USAGE)) {
            return
        }
        var pendingTerminate: Runnable? = null
        WebViewCompat.setWebViewRenderProcessClient(
            view,
            object : WebViewRenderProcessClient() {
                override fun onRenderProcessUnresponsive(
                    webView: WebView,
                    renderer: WebViewRenderProcess?,
                ) {
                    Log.w(LOG_TAG, "WebView render process unresponsive; scheduling recovery in ${graceMs}ms")
                    pendingTerminate?.let { webView.removeCallbacks(it) }
                    val task = Runnable {
                        pendingTerminate = null
                        if (!webView.isAttachedToWindow) return@Runnable
                        if (webView is ImeAwareWebView && webView.isViewDestroyed()) return@Runnable
                        val terminated = runCatching { renderer?.terminate() == true }.getOrDefault(false)
                        if (!terminated) {
                            Log.w(LOG_TAG, "WebView renderer.terminate() unavailable; triggering fallback recovery")
                            onFallbackRecover(webView)
                        }
                    }
                    pendingTerminate = task
                    webView.postDelayed(task, graceMs.coerceAtLeast(500L))
                }

                override fun onRenderProcessResponsive(
                    webView: WebView,
                    renderer: WebViewRenderProcess?,
                ) {
                    pendingTerminate?.let { webView.removeCallbacks(it) }
                    pendingTerminate = null
                }
            },
        )
    }
}

/**
 * Detaches and tears down an Android [WebView] in the Chromium-safe order (stop loading, clear
 * clients and JS interfaces, detach from parent [ViewGroup], pause, and destroy) to avoid
 * `WebViewChromium.onDraw` null-pointer crashes during Jetpack Compose `AndroidView` disposal.
 */
internal fun safeDestroyWebView(
    view: WebView?,
    jsInterfaceName: String? = null,
) {
    if (view == null) return
    if (view is ImeAwareWebView) {
        view.markDestroyed()
    }
    runCatching { view.stopLoading() }
    if (!jsInterfaceName.isNullOrBlank()) {
        runCatching { view.removeJavascriptInterface(jsInterfaceName) }
    }
    runCatching {
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_VIEW_RENDERER_CLIENT_BASIC_USAGE)) {
            WebViewCompat.setWebViewRenderProcessClient(view, null)
        }
    }
    runCatching { ViewCompat.setWindowInsetsAnimationCallback(view, null) }
    runCatching { ViewCompat.setOnApplyWindowInsetsListener(view, null) }
    runCatching { view.webChromeClient = null }
    runCatching { view.webViewClient = WebViewClient() }
    runCatching { view.onPause() }
    runCatching { view.removeAllViews() }
    runCatching { (view.parent as? ViewGroup)?.removeView(view) }
    runCatching { view.destroy() }
}

/**
 * Thread-safe bridge allowing `MainActivity` ActivityResult callbacks (SAF pickers, voice input)
 * to resolve pending JS Promises inside the active [ZCodeWebViewShell] WebView.
 */
class WebViewCallbackDispatcher {
    private val mainHandler: Handler? = runCatching { Looper.getMainLooper() }.getOrNull()?.let(::Handler)

    @Volatile
    private var activeWebView: WebView? = null

    @Volatile
    private var webInteractive: Boolean = false

    fun attach(webView: WebView) {
        activeWebView = webView
    }

    fun detach(webView: WebView) {
        if (activeWebView === webView) {
            activeWebView = null
            webInteractive = false
        }
    }

    fun setWebInteractive(interactive: Boolean) {
        webInteractive = interactive
    }

    fun ensureWebViewFocus(): Boolean {
        val wv = activeWebView ?: return false
        if (!webInteractive || !wv.isAttachedToWindow || !wv.isShown) return false
        if (!wv.hasFocus()) {
            wv.requestFocus()
        }
        return wv.hasFocus()
    }

    fun dispatchWindowEvent(eventName: String) {
        val safeName = eventName.replace("'", "")
        val script = "(function(){try{window.dispatchEvent(new CustomEvent('$safeName'));}catch(e){}})();"
        mainHandler?.post {
            activeWebView?.evaluateJavascript(script, null)
        }
    }

    fun dispatchTtsEvent(event: String, utteranceId: String) {
        val safeEvent = org.json.JSONObject.quote(event)
        val safeId = org.json.JSONObject.quote(utteranceId)
        val script =
            "(function(){try{" +
                "if(typeof window.__androidCodeTtsEvent==='function'){window.__androidCodeTtsEvent($safeEvent,$safeId);}" +
                "window.dispatchEvent(new CustomEvent('androidcode:tts',{detail:{event:$safeEvent,utteranceId:$safeId}}));" +
                "}catch(e){}})();"
        mainHandler?.post {
            activeWebView?.evaluateJavascript(script, null)
        }
    }

    fun dispatchVoiceLevel(level01: Float) {
        val clamped = level01.takeIf { it.isFinite() }?.coerceIn(0f, 1f) ?: 0f
        val formatted = String.format(java.util.Locale.US, "%.3f", clamped)
        val script =
            "(function(){try{if(typeof window.__androidCodeVoiceLevel==='function'){window.__androidCodeVoiceLevel($formatted);}}catch(e){}})();"
        mainHandler?.post {
            activeWebView?.evaluateJavascript(script, null)
        }
    }

    fun dispatchVoicePartial(text: String) {
        val quoted = org.json.JSONObject.quote(text.take(400))
        val script =
            "(function(){try{if(typeof window.__androidCodeVoicePartial==='function'){window.__androidCodeVoicePartial($quoted);}}catch(e){}})();"
        mainHandler?.post {
            activeWebView?.evaluateJavascript(script, null)
        }
    }

    fun openSession(sessionId: String) {
        val trimmed = sessionId.trim()
        if (trimmed.isEmpty()) return
        val quoted = org.json.JSONObject.quote(trimmed)
        val script = "(function(){try{if(typeof window.__androidCodeOpenSession==='function'){window.__androidCodeOpenSession($quoted);}}catch(e){}})();"
        mainHandler?.post {
            activeWebView?.evaluateJavascript(script, null)
        }
    }

    /**
     * Dispatches an incoming deep link (`androidcode://bot/<action>`) or Share Sheet (`ACTION_SEND`)
     * prompt into BotsWorkspace cleanly without auto-sending. Also queues on
     * `window.__androidCodePendingBotPrompt` in case React BotsWorkspace is still mounting.
     */
    fun openBotPrompt(botId: String?, text: String, source: String = "android_intent") {
        val payload = org.json.JSONObject().apply {
            if (!botId.isNullOrBlank()) put("botId", botId.trim())
            put("text", text.take(1000))
            put("source", source)
        }.toString()
        val script = buildString {
            append("(function(){try{")
            append("var p=").append(payload).append(";")
            append("window.__androidCodePendingBotPrompt=p;")
            append("window.dispatchEvent(new CustomEvent('androidcode:open-bots'));")
            append("if(typeof window.__androidCodeOpenBotPrompt==='function'){window.__androidCodeOpenBotPrompt(p);}")
            append("}catch(e){}})();")
        }
        mainHandler?.post {
            activeWebView?.evaluateJavascript(script, null)
        }
    }

    fun dispatchHardwareKeyEvent(event: KeyEvent): Boolean {
        if (!ZCodeWebShellContract.shouldRouteKeyToWebView(event.keyCode)) return false
        val wv = activeWebView ?: return false
        if (!webInteractive || !wv.isAttachedToWindow || !wv.isShown) return false
        if (!wv.hasFocus()) {
            wv.requestFocus()
        }
        wv.dispatchKeyEvent(event)
        // Always consume routed typing/editing keys after handing them to WebView:
        // Chromium processes keys asynchronously and often returns false on ACTION_UP,
        // which would otherwise fall through to AndroidComposeView/ViewRootImpl, exit
        // touch mode, and trigger directional focus traversal back to DOM element #0.
        return true
    }

    fun resolveCallback(callbackId: String, value: String?, error: String? = null) {
        val script = ZCodeWebShellContract.buildResolveCallbackScript(callbackId, value, error)
        evaluateJs(script)
    }

    fun updateInsets(topPx: Int, bottomPx: Int, imeBottomPx: Int) {
        val script = ZCodeWebShellContract.buildUpdateInsetsScript(topPx, bottomPx, imeBottomPx)
        evaluateJs(script)
    }

    private fun evaluateJs(script: String) {
        val task = {
            val wv = activeWebView
            if (wv != null && wv.isAttachedToWindow && (wv !is ImeAwareWebView || !wv.isViewDestroyed())) {
                runCatching { wv.evaluateJavascript(script, null) }
            }
            Unit
        }
        val handler = mainHandler
        if (handler == null || Looper.myLooper() == Looper.getMainLooper()) {
            task()
        } else {
            handler.post(task)
        }
    }
}

enum class NativeWebOverlay {
    NONE,
    TERMINAL,
    PREVIEW,
    RUNTIME_ENVIRONMENTS,
    STORAGE,
}

/**
 * Serves `https://appassets.androidplatform.net/ui/<path>` directly from APK `assets/ui/<path>`
 * using AndroidX [WebViewAssetLoader.AssetsPathHandler] while enforcing accurate MIME types for
 * `.js`/`.mjs`, `.wasm`, `.woff2`, and PDF `.bcmap` assets across Android API 28-35.
 */
private class UiAssetsPathHandler(context: Context) : WebViewAssetLoader.PathHandler {
    private val delegate = WebViewAssetLoader.AssetsPathHandler(context)

    override fun handle(path: String): WebResourceResponse? {
        val normalized = path.trimStart('/').ifEmpty { "index.html" }
        if (!ZCodeWebShellContract.isSafeAssetRelativePath(normalized)) {
            return null
        }
        val response = delegate.handle("${ZCodeWebShellContract.UI_ASSET_SUBDIR}/$normalized") ?: return null
        val mime = ZCodeWebShellContract.guessAssetMimeType(normalized, response.mimeType)
        response.mimeType = mime
        if (mime.startsWith("text/") || mime == "application/javascript" || mime == "image/svg+xml") {
            response.encoding = "utf-8"
        }
        return response
    }
}

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun ZCodeWebViewShell(
    state: AdeUiState,
    viewModel: AdeViewModel,
    wsBridgeEndpoint: WsBridgeEndpoint?,
    assetsAvailable: Boolean,
    deviceId: String,
    jsBridge: AndroidCodeJsBridge,
    callbackDispatcher: WebViewCallbackDispatcher,
    activeOverlay: NativeWebOverlay,
    webUiReadySignal: Int,
    onDismissOverlay: () -> Unit,
    onSwitchOverlay: (NativeWebOverlay) -> Unit = {},
    onOpenExternal: (String) -> Unit,
    onShowFileChooser: (ValueCallback<Array<Uri>>, WebChromeClient.FileChooserParams) -> Boolean,
    onRequestAudioPermission: (((Boolean) -> Unit) -> Unit)? = null,
    onSwitchToClassicUi: () -> Unit,
    onExitAtRoot: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val coroutineScope = rememberCoroutineScope()
    val colors = AdeTheme.colors

    var webViewRef by remember { mutableStateOf<WebView?>(null) }
    var webViewGeneration by remember { mutableIntStateOf(0) }
    val crashLoopGuard = remember { WebViewCrashLoopGuard() }
    var bridgeWaitTimedOut by remember { mutableStateOf(false) }
    var isWebReady by remember(wsBridgeEndpoint, webViewGeneration) { mutableStateOf(false) }
    var loadErrorMessage by remember(wsBridgeEndpoint, webViewGeneration) { mutableStateOf<String?>(null) }
    val latestImeCssPx = remember { AtomicInteger(0) }
    var resumeProbeJob by remember { mutableStateOf<Job?>(null) }
    val webInteractive = isWebReady && loadErrorMessage == null && activeOverlay == NativeWebOverlay.NONE
    val bgArgb = if (colors.isDark) 0xFF161616.toInt() else 0xFFF8F8F8.toInt()

    val recoverWedgedWebView: (WebView?) -> Unit = { wedged ->
        if (wedged != null && webViewRef === wedged) {
            webViewRef = null
            callbackDispatcher.detach(wedged)
        }
        safeDestroyWebView(wedged, ZCodeWebShellContract.JS_BRIDGE_NAME)
        isWebReady = false
        if (crashLoopGuard.recordCrash()) {
            webViewGeneration++
        } else {
            loadErrorMessage = context.getString(R.string.web_shell_load_error)
        }
    }

    LaunchedEffect(wsBridgeEndpoint?.isValid, assetsAvailable, webViewGeneration) {
        if (!assetsAvailable) {
            bridgeWaitTimedOut = true
            return@LaunchedEffect
        }
        if (wsBridgeEndpoint?.isValid == true) {
            bridgeWaitTimedOut = false
            return@LaunchedEffect
        }
        bridgeWaitTimedOut = false
        CoreForegroundService.start(context.applicationContext)
        delay(WEB_BRIDGE_BOOT_GRACE_MS)
        bridgeWaitTimedOut = true
    }

    LaunchedEffect(webInteractive, webViewRef) {
        callbackDispatcher.setWebInteractive(webInteractive)
        if (webInteractive) {
            val wv = webViewRef
            if (wv != null && wv.isAttachedToWindow && !wv.hasFocus()) {
                wv.requestFocus()
            }
        }
    }

    LaunchedEffect(webUiReadySignal) {
        if (webUiReadySignal > 0) {
            isWebReady = true
            loadErrorMessage = null
        }
    }

    // Forward Activity ON_STOP / ON_RESUME cleanly to WebView so real devices (HyperOS, OneUI,
    // Android 13-15) never return from screen-off with a paused Viz compositor, wedged renderer,
    // stale IME animation counter, or half-open loopback WebSocket.
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            val wv = webViewRef
            when (event) {
                Lifecycle.Event.ON_STOP -> {
                    resumeProbeJob?.cancel()
                    resumeProbeJob = null
                    if (wv is ImeAwareWebView) {
                        wv.resetImeAnimationState()
                    }
                    if (wv != null && (wv !is ImeAwareWebView || !wv.isViewDestroyed())) {
                        runCatching { wv.onPause() }
                    }
                }
                Lifecycle.Event.ON_RESUME -> {
                    if (wv == null || (wv is ImeAwareWebView && wv.isViewDestroyed())) {
                        return@LifecycleEventObserver
                    }
                    runCatching { wv.onResume() }
                    runCatching { wv.resumeTimers() }
                    if (wv is ImeAwareWebView) {
                        wv.resetImeAnimationState()
                        wv.syncCurrentImeInsets()
                    }
                    runCatching {
                        wv.postInvalidateOnAnimation()
                        ViewCompat.requestApplyInsets(wv)
                    }
                    if (activeOverlay == NativeWebOverlay.NONE && wv.isAttachedToWindow && !wv.hasFocus()) {
                        runCatching { wv.requestFocus() }
                    }
                    resumeProbeJob?.cancel()
                    resumeProbeJob = coroutineScope.launch {
                        delay(WEB_RESUME_SETTLE_DELAY_MS)
                        val current = webViewRef ?: return@launch
                        if (current !== wv || !current.isAttachedToWindow) return@launch
                        if (current is ImeAwareWebView && current.isViewDestroyed()) return@launch
                        val probeScript = ZCodeWebShellContract.buildHostResumeScript()
                        val firstReply = evaluateJsWithTimeout(current, probeScript, WEB_RESUME_PROBE_TIMEOUT_MS)
                        if (firstReply != null) return@launch

                        Log.w(LOG_TAG, "WebView unresponsive after ON_RESUME; kicking compositor and retrying probe")
                        runCatching {
                            current.onResume()
                            current.resumeTimers()
                            current.requestLayout()
                            current.postInvalidateOnAnimation()
                        }
                        val retryReply = evaluateJsWithTimeout(current, probeScript, WEB_RESUME_RETRY_TIMEOUT_MS)
                        if (retryReply == null && webViewRef === current && current.isAttachedToWindow &&
                            (current !is ImeAwareWebView || !current.isViewDestroyed())
                        ) {
                            Log.w(LOG_TAG, "WebView still unresponsive after ON_RESUME retry; recovering WebView")
                            recoverWedgedWebView(current)
                        }
                    }
                }
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose {
            resumeProbeJob?.cancel()
            resumeProbeJob = null
            lifecycleOwner.lifecycle.removeObserver(observer)
        }
    }

    DisposableEffect(Unit) {
        onDispose {
            resumeProbeJob?.cancel()
            resumeProbeJob = null
            webViewRef?.let { callbackDispatcher.detach(it) }
        }
    }

    // Intercept Back button: dismiss native overlay first, otherwise delegate to window.__androidCodeHandleBack().
    BackHandler(enabled = activeOverlay == NativeWebOverlay.NONE && wsBridgeEndpoint != null && assetsAvailable) {
        val wv = webViewRef
        if (wv == null || !isWebReady) {
            onExitAtRoot()
        } else {
            wv.evaluateJavascript(ZCodeWebShellContract.buildHandleBackScript()) { rawResult ->
                val consumed = rawResult?.trim()?.equals("true", ignoreCase = true) == true
                if (!consumed) {
                    onExitAtRoot()
                }
            }
        }
    }
    BackHandler(enabled = activeOverlay != NativeWebOverlay.NONE) {
        onDismissOverlay()
    }

    // Fallback screen if Web UI assets are missing or loopback WS bridge did not come up after grace period.
    // During normal cold start (~300-800ms while :core binds its loopback WS port), hold the plain
    // dark/light canvas so we never flash AdaptiveAdeScaffold or drop startup frames.
    if (!assetsAvailable || wsBridgeEndpoint == null || !wsBridgeEndpoint.isValid) {
        if (assetsAvailable && !bridgeWaitTimedOut) {
            Box(
                modifier = modifier
                    .fillMaxSize()
                    .background(Color(bgArgb)),
            )
            return
        }
        ZCodeFallbackScreen(
            assetsAvailable = assetsAvailable,
            wsBridgeReady = wsBridgeEndpoint?.isValid == true,
            onSwitchToClassicUi = onSwitchToClassicUi,
            onRetry = {
                CoreForegroundService.start(context.applicationContext)
                bridgeWaitTimedOut = false
                webViewGeneration++
            },
            modifier = modifier,
        )
        return
    }

    val bootConfig = remember(
        wsBridgeEndpoint,
        state.activeWorkspace?.rootPath,
        state.themeMode,
        state.languageTag,
        deviceId,
    ) {
        val themeStr = when (state.themeMode) {
            AppThemeMode.DARK -> "dark"
            AppThemeMode.LIGHT -> "light"
            AppThemeMode.SYSTEM -> "system"
        }
        WebShellBootConfig(
            wsPort = wsBridgeEndpoint.port,
            wsToken = wsBridgeEndpoint.token,
            wsHost = wsBridgeEndpoint.host,
            workspace = state.activeWorkspace?.rootPath,
            theme = themeStr,
            locale = state.languageTag,
            safeAreaTopPx = 0,
            safeAreaBottomPx = 0,
            appVersion = BuildConfig.VERSION_NAME,
            deviceId = deviceId,
        )
    }

    val entryUrl = remember(bootConfig.wsPort, bootConfig.wsToken, bootConfig.wsHost) {
        ZCodeWebShellContract.buildEntryUrl(bootConfig)
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(Color(bgArgb))
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        WebViewImeSyncEffect(
            webViewProvider = { webViewRef },
            latestImeCssPx = latestImeCssPx,
        )
        key(webViewGeneration, wsBridgeEndpoint.port, wsBridgeEndpoint.token) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    val assetLoader = WebViewAssetLoader.Builder()
                        .setDomain(ZCodeWebShellContract.APP_ASSETS_DOMAIN)
                        .addPathHandler(ZCodeWebShellContract.UI_PATH_PREFIX, UiAssetsPathHandler(ctx))
                        .build()

                    if (BuildConfig.DEBUG) {
                        WebView.setWebContentsDebuggingEnabled(true)
                    }

                    ImeAwareWebView(
                        context = ctx,
                        isImeVisibleFallback = { latestImeCssPx.get() > 0 },
                    ).apply {
                        layoutParams = ViewGroup.LayoutParams(
                            ViewGroup.LayoutParams.MATCH_PARENT,
                            ViewGroup.LayoutParams.MATCH_PARENT,
                        )
                        setBackgroundColor(bgArgb)
                        overScrollMode = WebView.OVER_SCROLL_NEVER
                        isVerticalScrollBarEnabled = false
                        isHorizontalScrollBarEnabled = false
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                            setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false)
                        }

                        settings.apply {
                            javaScriptEnabled = true
                            domStorageEnabled = true
                            @Suppress("DEPRECATION")
                            databaseEnabled = true
                            mediaPlaybackRequiresUserGesture = false
                            mixedContentMode = WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE
                            allowFileAccess = false
                            allowContentAccess = true
                            @Suppress("DEPRECATION")
                            allowFileAccessFromFileURLs = false
                            @Suppress("DEPRECATION")
                            allowUniversalAccessFromFileURLs = false
                            setSupportMultipleWindows(false)
                            useWideViewPort = true
                            loadWithOverviewMode = true
                        }

                        addJavascriptInterface(jsBridge, ZCodeWebShellContract.JS_BRIDGE_NAME)

                        // WS8.2 (RT-23): Origin-locked WebMessageListener strictly bound to trusted
                        // offline app assets origin (main frame only; third-party origins rejected).
                        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
                            val allowedOrigin = "https://${ZCodeWebShellContract.APP_ASSETS_DOMAIN}"
                            runCatching {
                                WebViewCompat.addWebMessageListener(
                                    this,
                                    "AndroidCodeVaultChannel",
                                    setOf(allowedOrigin),
                                ) { _, message, sourceOrigin, isMainFrame, replyProxy ->
                                    if (!isMainFrame || sourceOrigin.toString() != allowedOrigin) {
                                        return@addWebMessageListener
                                    }
                                    val payload = runCatching {
                                        org.json.JSONObject(message.data.orEmpty())
                                    }.getOrNull() ?: return@addWebMessageListener
                                    when (payload.optString("type")) {
                                        "getVaultHardwareSecurity" -> {
                                            replyProxy.postMessage(jsBridge.getVaultHardwareSecurity())
                                        }
                                        "requestVaultPolicyChange" -> {
                                            val patchJson = payload.optString("patchJson", "{}")
                                            val title = payload.optString("title", "Confirm Vault Security Change")
                                            val subtitle = payload.optString("subtitle", "Verify to lower Vault security")
                                            val cbId = payload.optString("callbackId", "")
                                            if (cbId.isNotBlank()) {
                                                jsBridge.requestVaultPolicyChange(patchJson, title, subtitle, cbId)
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        webChromeClient = object : WebChromeClient() {
                            override fun onConsoleMessage(consoleMessage: ConsoleMessage): Boolean {
                                val masked = SecretMasker.mask(consoleMessage.message().orEmpty())
                                val src = "${consoleMessage.sourceId().orEmpty()}:${consoleMessage.lineNumber()}"
                                when (consoleMessage.messageLevel()) {
                                    ConsoleMessage.MessageLevel.ERROR -> Log.e(LOG_TAG, "[$src] $masked")
                                    ConsoleMessage.MessageLevel.WARNING -> Log.w(LOG_TAG, "[$src] $masked")
                                    else -> Log.d(LOG_TAG, "[$src] $masked")
                                }
                                return true
                            }

                            override fun onShowFileChooser(
                                webView: WebView?,
                                filePathCallback: ValueCallback<Array<Uri>>,
                                fileChooserParams: FileChooserParams,
                            ): Boolean {
                                return onShowFileChooser(filePathCallback, fileChooserParams)
                            }

                            override fun onPermissionRequest(request: PermissionRequest) {
                                val origin = request.origin
                                val isLocalUiOrigin = origin?.scheme.equals("https", ignoreCase = true) &&
                                    origin?.host.equals(ZCodeWebShellContract.APP_ASSETS_DOMAIN, ignoreCase = true)
                                if (!isLocalUiOrigin) {
                                    request.deny()
                                    return
                                }
                                val allowedResources = request.resources.filter { res ->
                                    res == PermissionRequest.RESOURCE_AUDIO_CAPTURE
                                }.toTypedArray()
                                if (allowedResources.isNotEmpty()) {
                                    val permissionRequester = onRequestAudioPermission
                                    if (permissionRequester != null) {
                                        permissionRequester { granted ->
                                            runCatching {
                                                if (granted) {
                                                    request.grant(allowedResources)
                                                } else {
                                                    request.deny()
                                                }
                                            }
                                        }
                                    } else {
                                        request.grant(allowedResources)
                                    }
                                } else {
                                    request.deny()
                                }
                            }
                        }

                        webViewClient = object : WebViewClient() {
                            override fun shouldInterceptRequest(
                                view: WebView?,
                                request: WebResourceRequest,
                            ): WebResourceResponse? {
                                return assetLoader.shouldInterceptRequest(request.url)
                            }

                            override fun shouldOverrideUrlLoading(
                                view: WebView?,
                                request: WebResourceRequest?,
                            ): Boolean {
                                val target = request?.url?.toString().orEmpty()
                                if (AndroidCodeBridgeSecurity.isAppAssetUiUrl(target)) {
                                    return false
                                }
                                if (AndroidCodeBridgeSecurity.isSafeExternalUrl(target)) {
                                    onOpenExternal(target)
                                }
                                return true
                            }

                            override fun onPageStarted(
                                view: WebView?,
                                url: String?,
                                favicon: Bitmap?,
                            ) {
                                loadErrorMessage = null
                                view?.evaluateJavascript(
                                    ZCodeWebShellContract.buildBootInjectionScript(
                                        bootConfig.copy(
                                            safeAreaTopPx = 0,
                                            safeAreaBottomPx = 0,
                                        ),
                                    ),
                                    null,
                                )
                            }

                            override fun onPageFinished(view: WebView?, url: String?) {
                                val resolved = url.orEmpty()
                                val isErrorPage = resolved.startsWith("chrome-error://") || resolved == "about:blank"
                                if (!isErrorPage && loadErrorMessage == null) {
                                    view?.requestFocus()
                                    isWebReady = true
                                }
                                view?.evaluateJavascript(
                                    ZCodeWebShellContract.buildUpdateInsetsScript(
                                        0,
                                        0,
                                        latestImeCssPx.get(),
                                    ),
                                    null,
                                )
                            }

                            override fun onReceivedError(
                                view: WebView?,
                                request: WebResourceRequest?,
                                error: WebResourceError?,
                            ) {
                                if (request?.isForMainFrame == true) {
                                    loadErrorMessage = error?.description?.toString()
                                        ?.takeIf { it.isNotBlank() }
                                        ?: ctx.getString(R.string.web_shell_load_error)
                                    isWebReady = false
                                }
                            }

                            override fun onRenderProcessGone(
                                view: WebView?,
                                detail: RenderProcessGoneDetail?,
                            ): Boolean {
                                Log.w(
                                    LOG_TAG,
                                    "WebView render process gone (didCrash=${detail?.didCrash() ?: false})",
                                )
                                if (webViewRef === view) webViewRef = null
                                view?.let { callbackDispatcher.detach(it) }
                                safeDestroyWebView(view, ZCodeWebShellContract.JS_BRIDGE_NAME)
                                isWebReady = false
                                if (crashLoopGuard.recordCrash()) {
                                    webViewGeneration++
                                } else {
                                    loadErrorMessage = ctx.getString(R.string.web_shell_load_error)
                                }
                                return true
                            }
                        }

                        installWebViewRenderProcessWatchdog(
                            view = this,
                            onFallbackRecover = { wedged -> recoverWedgedWebView(wedged) },
                        )

                        val resolveImeCssPx: (WindowInsetsCompat) -> Int = { insets ->
                            val rootInsets = ViewCompat.getRootWindowInsets(this@apply)
                            val imeBottom = maxOf(
                                insets.getInsets(WindowInsetsCompat.Type.ime()).bottom,
                                rootInsets?.getInsets(WindowInsetsCompat.Type.ime())?.bottom ?: 0,
                            )
                            val navBottom = rootInsets
                                ?.getInsets(WindowInsetsCompat.Type.navigationBars())
                                ?.bottom
                                ?: insets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom
                            ZCodeWebShellContract.computeWebViewImeOverlapCssPx(
                                imeBottomPx = imeBottom,
                                navBarBottomPx = navBottom,
                                density = resources.displayMetrics.density,
                            )
                        }
                        val commitImeCssPx: (Int) -> Unit = { finalCssPx ->
                            latestImeCssPx.set(finalCssPx)
                            if (!isViewDestroyed() && isAttachedToWindow) {
                                runCatching {
                                    evaluateJavascript(
                                        ZCodeWebShellContract.buildImeCommitScript(finalCssPx),
                                        null,
                                    )
                                }
                            }
                        }
                        val animateImeToCssPx: (Int, Long) -> Unit = { targetCssPx, durationMs ->
                            val prev = latestImeCssPx.getAndSet(targetCssPx)
                            if (prev != targetCssPx && !isViewDestroyed() && isAttachedToWindow) {
                                runCatching {
                                    evaluateJavascript(
                                        ZCodeWebShellContract.buildImeAnimateScript(targetCssPx, durationMs),
                                        null,
                                    )
                                }
                            }
                        }
                        attachImeInsetDispatcher { insets -> commitImeCssPx(resolveImeCssPx(insets)) }

                        // Native 120Hz GPU-composited IME animation handoff:
                        // Send ONE animate call at onStart with the exact final target height and
                        // native OEM duration (zero per-frame evaluateJavascript IPC spam and zero
                        // per-frame Blink layout reflows), then ONE atomic commit at onEnd.
                        ViewCompat.setWindowInsetsAnimationCallback(
                            this,
                            object : WindowInsetsAnimationCompat.Callback(
                                DISPATCH_MODE_CONTINUE_ON_SUBTREE,
                            ) {
                                override fun onPrepare(animation: WindowInsetsAnimationCompat) {
                                    if ((animation.typeMask and WindowInsetsCompat.Type.ime()) != 0) {
                                        incrementImeAnimation()
                                    }
                                }

                                override fun onStart(
                                    animation: WindowInsetsAnimationCompat,
                                    bounds: WindowInsetsAnimationCompat.BoundsCompat,
                                ): WindowInsetsAnimationCompat.BoundsCompat {
                                    if ((animation.typeMask and WindowInsetsCompat.Type.ime()) != 0) {
                                        val rootInsets = ViewCompat.getRootWindowInsets(this@apply)
                                        if (rootInsets != null) {
                                            val imeVisible = rootInsets.isVisible(WindowInsetsCompat.Type.ime())
                                            val navBottom = rootInsets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom
                                            val imeBottom = if (imeVisible) {
                                                maxOf(
                                                    rootInsets.getInsets(WindowInsetsCompat.Type.ime()).bottom,
                                                    bounds.upperBound.bottom,
                                                )
                                            } else {
                                                0
                                            }
                                            val targetCssPx = ZCodeWebShellContract.computeWebViewImeOverlapCssPx(
                                                imeBottomPx = imeBottom,
                                                navBarBottomPx = navBottom,
                                                density = resources.displayMetrics.density,
                                            )
                                            val durMs = ZCodeWebShellContract.normalizeImeAnimationDurationMs(
                                                animation.durationMillis,
                                            )
                                            animateImeToCssPx(targetCssPx, durMs)
                                        }
                                    }
                                    return bounds
                                }

                                override fun onProgress(
                                    insets: WindowInsetsCompat,
                                    runningAnimations: MutableList<WindowInsetsAnimationCompat>,
                                ): WindowInsetsCompat = insets

                                override fun onEnd(animation: WindowInsetsAnimationCompat) {
                                    if ((animation.typeMask and WindowInsetsCompat.Type.ime()) != 0) {
                                        if (decrementImeAnimation() == 0) {
                                            syncCurrentImeInsets()
                                        }
                                    }
                                }
                            },
                        )

                        ViewCompat.setOnApplyWindowInsetsListener(this) { _, insets ->
                            if (!isImeAnimationActive()) {
                                animateImeToCssPx(
                                    resolveImeCssPx(insets),
                                    ZCodeWebShellContract.DEFAULT_IME_ANIMATION_DURATION_MS,
                                )
                            }
                            insets
                        }

                        callbackDispatcher.attach(this)
                        webViewRef = this
                        loadUrl(entryUrl)
                        ViewCompat.requestApplyInsets(this)
                    }
                },
                update = { view ->
                    webViewRef = view
                    callbackDispatcher.attach(view)
                    view.setBackgroundColor(bgArgb)
                    // Hide underlying WebView surface while native overlays (PreviewScreen / TerminalScreen)
                    // are active so Android's ViewGroup.dispatchDraw never paints the ZCode WebView
                    // over Compose chrome (browser toolbar, Vault Auto-Fill bar, terminal bar).
                    val targetVis = if (activeOverlay == NativeWebOverlay.NONE) {
                        android.view.View.VISIBLE
                    } else {
                        android.view.View.GONE
                    }
                    if (view.visibility != targetVis) {
                        view.visibility = targetVis
                    }
                },
                onRelease = { view ->
                    if (webViewRef === view) webViewRef = null
                    callbackDispatcher.detach(view)
                    safeDestroyWebView(view, ZCodeWebShellContract.JS_BRIDGE_NAME)
                },
            )
        }

        // Show a flat monochrome retry card ONLY on actual WebView load failure.
        // Normal startup renders directly over the plain obsidian/light canvas with zero splash/skeleton flash.
        val activeLoadError = loadErrorMessage
        if (activeLoadError != null) {
            ZCodeWebLoadErrorOverlay(
                errorMessage = activeLoadError,
                onRetry = {
                    crashLoopGuard.reset()
                    loadErrorMessage = null
                    webViewGeneration++
                },
                onSwitchToClassicUi = onSwitchToClassicUi,
            )
        }

        // Native Overlay Host (Terminal & Live Preview) keeping WebView alive underneath
        if (activeOverlay != NativeWebOverlay.NONE) {
            NativeWebOverlayHost(
                overlay = activeOverlay,
                state = state,
                viewModel = viewModel,
                onDismiss = onDismissOverlay,
                onSwitchOverlay = onSwitchOverlay,
            )
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WebViewImeSyncEffect(
    webViewProvider: () -> WebView?,
    latestImeCssPx: AtomicInteger,
) {
    val density = LocalDensity.current
    // Reading `imeAnimationTarget` on API 30+ jumps ONCE at t=0ms to the final keyboard height
    // (never recomposing on 60/120Hz intermediate frames) so the WebView runs a single silky
    // GPU-composited WAAPI transform transition with zero per-frame layout thrashing.
    val imeTargetPx = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        WindowInsets.imeAnimationTarget.getBottom(density)
    } else {
        WindowInsets.ime.getBottom(density)
    }
    val navBottomPx = WindowInsets.navigationBars.getBottom(density)
    val targetCssPx = ZCodeWebShellContract.computeWebViewImeOverlapCssPx(
        imeBottomPx = imeTargetPx,
        navBarBottomPx = navBottomPx,
        density = density.density,
    )
    SideEffect {
        val wv = webViewProvider()
        // On API 30+, let WindowInsetsAnimationCompat.Callback.onStart drive animated transitions
        // with the exact OEM duration & bounds; only fall back here when no IME animation is running.
        if (wv is ImeAwareWebView && wv.isImeAnimationActive()) {
            return@SideEffect
        }
        val prev = latestImeCssPx.getAndSet(targetCssPx)
        if (prev != targetCssPx) {
            if (wv != null && wv.isAttachedToWindow && (wv !is ImeAwareWebView || !wv.isViewDestroyed())) {
                runCatching {
                    wv.evaluateJavascript(
                        ZCodeWebShellContract.buildImeAnimateScript(
                            targetCssPx = targetCssPx,
                            durationMs = ZCodeWebShellContract.DEFAULT_IME_ANIMATION_DURATION_MS,
                        ),
                        null,
                    )
                }
            }
        }
    }
}

@Composable
private fun ZCodeWebLoadErrorOverlay(
    errorMessage: String,
    onRetry: () -> Unit,
    onSwitchToClassicUi: () -> Unit,
) {
    val isDark = AdeTheme.colors.isDark
    val surfaceBg = if (isDark) Color(0xFF161616) else Color(0xFFF8F8F8)
    val cardBg = if (isDark) Color(0xFF1C1C1E) else Color(0xFFFFFFFF)
    val buttonBg = if (isDark) Color(0xFF262629) else Color(0xFFEFEFF1)
    val border = if (isDark) Color(0xFF2C2C30) else Color(0xFFE2E2E6)
    val textPrimary = if (isDark) Color(0xFFF2F2F2) else Color(0xFF161616)
    val textMuted = if (isDark) Color(0xFF8E8E93) else Color(0xFF6B7280)
    val cardShape = RoundedCornerShape(12.dp)
    val buttonShape = RoundedCornerShape(8.dp)

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(surfaceBg)
            .padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier
                .widthIn(max = 360.dp)
                .clip(cardShape)
                .background(cardBg)
                .border(1.dp, border, cardShape)
                .padding(horizontal = 20.dp, vertical = 18.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = stringResource(R.string.web_shell_load_error),
                color = textPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.SemiBold,
                textAlign = TextAlign.Center,
            )
            Text(
                text = errorMessage,
                color = textMuted,
                fontSize = 13.sp,
                lineHeight = 18.sp,
                textAlign = TextAlign.Center,
            )
            Spacer(modifier = Modifier.height(2.dp))
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Row(
                    modifier = Modifier
                        .height(40.dp)
                        .clip(buttonShape)
                        .background(buttonBg)
                        .border(1.dp, border, buttonShape)
                        .clickable(role = Role.Button, onClick = onRetry)
                        .padding(horizontal = 16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Refresh,
                        contentDescription = null,
                        tint = textPrimary,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = stringResource(R.string.preview_retry_connection),
                        color = textPrimary,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
                Row(
                    modifier = Modifier
                        .height(40.dp)
                        .clip(buttonShape)
                        .background(buttonBg)
                        .border(1.dp, border, buttonShape)
                        .clickable(role = Role.Button, onClick = onSwitchToClassicUi)
                        .padding(horizontal = 14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.SwapHoriz,
                        contentDescription = null,
                        tint = textPrimary,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = stringResource(R.string.web_shell_switch_classic),
                        color = textPrimary,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

@Composable
private fun ZCodeFallbackScreen(
    assetsAvailable: Boolean,
    wsBridgeReady: Boolean,
    onSwitchToClassicUi: () -> Unit,
    onRetry: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = AdeTheme.colors
    LiquidGlassBackdrop(modifier = modifier.fillMaxSize()) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .padding(24.dp),
            contentAlignment = Alignment.Center,
        ) {
            LiquidGlassSurface(
                modifier = Modifier.widthIn(max = 400.dp),
                shape = AdeRadii.Card,
                thickness = GlassThickness.Thick,
                shadowElevation = 10.dp,
            ) {
                Column(
                    modifier = Modifier.padding(22.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    AppleIconTile(
                        icon = Icons.Rounded.AutoAwesome,
                        tileColor = colors.tileBlue,
                        size = 44.dp,
                        iconSize = 22.dp,
                    )
                    Text(
                        text = stringResource(R.string.web_shell_unavailable_title),
                        style = MaterialTheme.typography.titleMedium,
                        color = colors.textPrimary,
                        textAlign = TextAlign.Center,
                    )
                    Text(
                        text = when {
                            !assetsAvailable -> stringResource(R.string.web_shell_missing_assets_body)
                            !wsBridgeReady -> stringResource(R.string.web_shell_waiting_bridge_body)
                            else -> stringResource(R.string.web_shell_load_error)
                        },
                        style = MaterialTheme.typography.bodySmall,
                        color = colors.textSecondary,
                        textAlign = TextAlign.Center,
                    )
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        LiquidGlassButton(
                            onClick = onRetry,
                            style = GlassButtonStyle.Glass,
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Refresh,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(
                                text = stringResource(R.string.preview_retry_connection),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                        LiquidGlassButton(
                            onClick = onSwitchToClassicUi,
                            style = GlassButtonStyle.Primary,
                            minHeight = 44.dp,
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.SwapHoriz,
                                contentDescription = null,
                                modifier = Modifier.size(16.dp),
                            )
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(
                                text = stringResource(R.string.web_shell_switch_classic),
                                style = MaterialTheme.typography.labelMedium,
                                maxLines = 1,
                                softWrap = false,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun NativeWebOverlayHost(
    overlay: NativeWebOverlay,
    state: AdeUiState,
    viewModel: AdeViewModel,
    onDismiss: () -> Unit,
    onSwitchOverlay: (NativeWebOverlay) -> Unit,
) {
    val isDark = AdeTheme.colors.isDark
    val surfaceBg = if (isDark) Color(0xFF161616) else Color(0xFFF8F8F8)

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(surfaceBg)
            .imePadding(),
    ) {
        when (overlay) {
            NativeWebOverlay.TERMINAL -> TerminalScreen(
                state = state,
                sessionProvider = viewModel::getTerminalSession,
                onCreateTab = { viewModel.createTerminalTab() },
                onSelectTab = viewModel::selectTerminalTab,
                onCloseTab = viewModel::closeTerminalTab,
                onSendSignal = viewModel::sendTerminalSignal,
                onOpenPreviewUrl = { url ->
                    if (viewModel.updatePreviewUrl(url)) {
                        onSwitchOverlay(NativeWebOverlay.PREVIEW)
                    }
                },
                onFontSizeChanged = viewModel::setTerminalFontSizeSp,
                onBack = onDismiss,
                onClose = onDismiss,
                modifier = Modifier.fillMaxSize(),
            )
            NativeWebOverlay.PREVIEW -> PreviewScreen(
                state = state,
                onUpdateUrl = viewModel::updatePreviewUrl,
                onConsoleEvent = viewModel::recordPreviewConsoleEvent,
                onClearConsole = viewModel::clearPreviewConsole,
                onSendErrorToAgent = { entry ->
                    viewModel.sendPreviewErrorToAgent(entry)
                    onDismiss()
                },
                onScreenshotCaptured = viewModel::submitPreviewScreenshotReply,
                onAttachVisionScreenshot = { bytes ->
                    viewModel.attachPreviewScreenshotToAgent(bytes, "preview-vision.jpg")
                    onDismiss()
                },
                onClearVaultAutofill = viewModel::clearPendingVaultAutofill,
                onBack = onDismiss,
                modifier = Modifier.fillMaxSize(),
            )
            NativeWebOverlay.RUNTIME_ENVIRONMENTS -> viewModel.runtimeSettings?.let { controller ->
                RuntimeEnvironmentsScreen(
                    controller = controller,
                    effectiveBackend = state.effectiveRuntimeBackend,
                    onSelectBackend = viewModel::selectRuntimeBackend,
                    onClose = onDismiss,
                    modifier = Modifier.fillMaxSize().statusBarsPadding(),
                )
            }
            NativeWebOverlay.STORAGE -> viewModel.runtimeSettings?.let { controller ->
                StorageSettingsScreen(
                    controller = controller,
                    onClose = onDismiss,
                    modifier = Modifier.fillMaxSize().statusBarsPadding(),
                )
            }
            NativeWebOverlay.NONE -> Unit
        }
    }
}

private const val LOG_TAG: String = "ZCodeWebViewShell"
private const val IME_TAP_FALLBACK_DELAY_MS: Long = 90L
private const val WEB_BRIDGE_BOOT_GRACE_MS: Long = 5_000L
private const val WEB_RENDERER_UNRESPONSIVE_GRACE_MS: Long = 2_500L
private const val WEB_RESUME_SETTLE_DELAY_MS: Long = 250L
private const val WEB_RESUME_PROBE_TIMEOUT_MS: Long = 3_000L
private const val WEB_RESUME_RETRY_TIMEOUT_MS: Long = 2_000L

private suspend fun evaluateJsWithTimeout(
    webView: WebView,
    script: String,
    timeoutMs: Long,
): String? = withTimeoutOrNull(timeoutMs) {
    suspendCancellableCoroutine { cont ->
        runCatching {
            webView.evaluateJavascript(script) { result ->
                if (cont.isActive) {
                    cont.resume(result ?: "ok")
                }
            }
        }.onFailure {
            if (cont.isActive) {
                cont.resume(null)
            }
        }
    }
}

private tailrec fun Context.findActivity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.findActivity()
    else -> null
}

/**
 * [WebView] hardened for hosting inside Jetpack Compose [AndroidView]:
 * - Keeps Android View focus attached on window focus regain and touch down/up so physical
 *   PC/Bluetooth keyboards never lose focus to `AndroidComposeView`.
 * - Adds a clean-tap DOM editable hit-test fallback so re-tapping an already-focused Lexical
 *   `contenteditable` or `<input>` reliably summons Gboard even if Chromium skips `showSoftInput`.
 */
private class ImeAwareWebView(
    context: Context,
    private val isImeVisibleFallback: () -> Boolean,
) : WebView(context) {

    private val touchSlop: Int = ViewConfiguration.get(context).scaledTouchSlop
    private var downX: Float = 0f
    private var downY: Float = 0f
    private var downTimeMs: Long = 0L
    private var movedBeyondSlop: Boolean = false
    private var pendingImeFallback: Runnable? = null

    private val activeImeAnimations = AtomicInteger(0)
    private var imeInsetDispatcher: ((WindowInsetsCompat) -> Unit)? = null

    @Volatile
    private var destroyed: Boolean = false

    fun attachImeInsetDispatcher(dispatcher: (WindowInsetsCompat) -> Unit) {
        imeInsetDispatcher = dispatcher
    }

    fun incrementImeAnimation(): Int = activeImeAnimations.incrementAndGet()

    fun decrementImeAnimation(): Int =
        activeImeAnimations.updateAndGet { current -> (current - 1).coerceAtLeast(0) }

    fun isImeAnimationActive(): Boolean = activeImeAnimations.get() > 0

    fun resetImeAnimationState() {
        activeImeAnimations.set(0)
    }

    fun syncCurrentImeInsets() {
        if (destroyed || !isAttachedToWindow) return
        val dispatcher = imeInsetDispatcher ?: return
        ViewCompat.getRootWindowInsets(this)?.let(dispatcher)
    }

    fun markDestroyed() {
        destroyed = true
        activeImeAnimations.set(0)
        imeInsetDispatcher = null
        pendingImeFallback?.let { removeCallbacks(it) }
        pendingImeFallback = null
    }

    fun isViewDestroyed(): Boolean = destroyed

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        isClickable = true
        descendantFocusability = ViewGroup.FOCUS_AFTER_DESCENDANTS
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        post {
            if (isAttachedToWindow && isShown && !hasFocus()) {
                requestFocus()
            }
        }
    }

    override fun requestFocus(
        direction: Int,
        previouslyFocusedRect: android.graphics.Rect?,
    ): Boolean {
        // Strip directional traversal flags (View.FOCUS_DOWN / FOCUS_FORWARD / etc.)
        // because WebViewChromium.requestFocus(direction, rect) dispatches Blink's async
        // SetInitialFocus(kForward) ~40ms later, teleporting focus to DOM button #0 when
        // Android exits touch mode on the first physical keyboard press.
        return super.requestFocus(0, previouslyFocusedRect)
    }

    override fun onFocusChanged(
        focused: Boolean,
        direction: Int,
        previouslyFocusedRect: android.graphics.Rect?,
    ) {
        // Pass direction=0 so Chromium preserves the active DOM element (chat composer /
        // xterm) instead of invoking directional AdvanceFocus onto the first button.
        super.onFocusChanged(focused, 0, previouslyFocusedRect)
    }

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        super.onWindowFocusChanged(hasWindowFocus)
        if (hasWindowFocus && isShown && !hasFocus()) {
            requestFocus()
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                pendingImeFallback?.let { removeCallbacks(it) }
                pendingImeFallback = null
                downX = event.x
                downY = event.y
                downTimeMs = event.eventTime
                movedBeyondSlop = false
                if (!hasFocus()) {
                    requestFocusFromTouch()
                }
            }
            MotionEvent.ACTION_MOVE -> {
                if (!movedBeyondSlop) {
                    val dx = event.x - downX
                    val dy = event.y - downY
                    if ((dx * dx + dy * dy) > (touchSlop * touchSlop)) {
                        movedBeyondSlop = true
                    }
                }
            }
            MotionEvent.ACTION_CANCEL -> {
                pendingImeFallback?.let { removeCallbacks(it) }
                pendingImeFallback = null
                movedBeyondSlop = true
            }
            MotionEvent.ACTION_UP -> {
                if (!hasFocus()) {
                    requestFocusFromTouch()
                }
                val elapsed = event.eventTime - downTimeMs
                val isCleanTap = !movedBeyondSlop && elapsed in 0..500 && width > 0 && height > 0
                if (isCleanTap) {
                    val normX = (event.x / width.toFloat()).coerceIn(0f, 1f)
                    val normY = (event.y / height.toFloat()).coerceIn(0f, 1f)
                    scheduleEditableImeFallback(normX, normY)
                }
            }
        }
        return super.onTouchEvent(event)
    }

    override fun onDetachedFromWindow() {
        pendingImeFallback?.let { removeCallbacks(it) }
        pendingImeFallback = null
        super.onDetachedFromWindow()
    }

    private fun isImeCurrentlyVisible(): Boolean {
        val rootInsets = ViewCompat.getRootWindowInsets(this)
        if (rootInsets != null) {
            if (rootInsets.isVisible(WindowInsetsCompat.Type.ime())) return true
            if (rootInsets.getInsets(WindowInsetsCompat.Type.ime()).bottom > 0) return true
        }
        return isImeVisibleFallback()
    }

    private fun scheduleEditableImeFallback(normX: Float, normY: Float) {
        if (destroyed) return
        pendingImeFallback?.let { removeCallbacks(it) }
        val task = Runnable {
            pendingImeFallback = null
            if (destroyed || !isAttachedToWindow || !isShown || isImeCurrentlyVisible()) return@Runnable
            val probeScript = ZCodeWebShellContract.buildEditableHitTestScript(normX, normY)
            runCatching {
                evaluateJavascript(probeScript) { rawResult ->
                    val hitEditable = rawResult?.trim()?.equals("true", ignoreCase = true) == true
                    if (!destroyed && hitEditable && isAttachedToWindow && isShown && !isImeCurrentlyVisible()) {
                        showSoftKeyboardNow()
                    }
                }
            }
        }
        pendingImeFallback = task
        postDelayed(task, IME_TAP_FALLBACK_DELAY_MS)
    }

    private fun showSoftKeyboardNow() {
        if (destroyed || !isAttachedToWindow || !isShown) return
        if (!hasFocus()) {
            requestFocusFromTouch()
        }
        val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
        val shown = imm?.showSoftInput(this, InputMethodManager.SHOW_IMPLICIT) == true
        if (!shown) {
            val window = context.findActivity()?.window
            if (window != null) {
                WindowCompat.getInsetsController(window, this).show(WindowInsetsCompat.Type.ime())
            }
        }
    }
}
