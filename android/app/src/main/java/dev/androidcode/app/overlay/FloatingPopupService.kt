package dev.androidcode.app.overlay

import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.app.PendingIntent
import android.app.Service
import androidx.annotation.DrawableRes
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Outline
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.provider.Settings
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import android.view.WindowManager
import android.view.animation.DecelerateInterpolator
import android.webkit.ConsoleMessage
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.view.ContextThemeWrapper
import androidx.core.content.ContextCompat
import androidx.webkit.WebViewAssetLoader
import dev.androidcode.app.MainActivity
import dev.androidcode.app.R
import dev.androidcode.app.connectors.OAuthCustomTabLauncher
import dev.androidcode.app.core.AgentNotificationCenter
import dev.androidcode.app.core.CoreForegroundService
import dev.androidcode.app.core.CoreProcessManager
import dev.androidcode.app.core.CrossProcessNotificationPrefs
import dev.androidcode.app.core.KeystoreSecretStore
import dev.androidcode.app.core.WsBridgeEndpoint
import dev.androidcode.app.data.preferences.AppPreferences
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.presentation.web.AndroidCodeBridgeHost
import dev.androidcode.app.presentation.web.AndroidCodeBridgeSecurity
import dev.androidcode.app.presentation.web.AndroidCodeJsBridge
import dev.androidcode.app.presentation.web.WebShellBootConfig
import dev.androidcode.app.presentation.web.ZCodeWebShellContract
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import kotlin.math.hypot
import kotlin.math.roundToInt

/**
 * Runs in the default `:ui` process (same process as [MainActivity]) so the Mini Popup [WebView]
 * shares 100% of `localStorage`, settings, drafts, theme, and loopback WS connection to `:core`.
 *
 * - Collapsed state: Clean draggable app icon (NO status dots/badges) snapping cleanly to left/
 *   right screen edge with a bottom `×` dismiss zone while dragging.
 * - Expanded state: Rounded, draggable Mini Popup window hosting the live AndroidCode WebView UI
 *   using `FLAG_NOT_TOUCH_MODAL` so background apps like TikTok keep playing uninterrupted.
 * - Swiping AndroidCode away from Recents triggers [onTaskRemoved] and tears down everything.
 */
class FloatingPopupService : Service() {

    private val mainHandler = Handler(Looper.getMainLooper())
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    private lateinit var windowManager: WindowManager
    private lateinit var preferences: AppPreferences
    private lateinit var secretStore: KeystoreSecretStore

    private var bubbleView: View? = null
    private var bubbleParams: WindowManager.LayoutParams? = null
    private var bubbleSnapAnimator: ValueAnimator? = null

    private var dismissView: View? = null
    private var dismissParams: WindowManager.LayoutParams? = null
    private var isOverDismissTarget: Boolean = false

    private var popupContainer: View? = null
    private var popupParams: WindowManager.LayoutParams? = null
    private var popupWebView: WebView? = null
    private var loadedEndpoint: WsBridgeEndpoint? = null
    private var isPopupExpanded: Boolean = false
    private var pendingFocusSessionId: String? = null

    private var controlReceiver: BroadcastReceiver? = null

    override fun onCreate() {
        super.onCreate()
        windowManager = getSystemService(Context.WINDOW_SERVICE) as WindowManager
        preferences = AppPreferences(this)
        secretStore = KeystoreSecretStore(this)
        registerControlReceiver()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!AgentNotificationCenter.canDrawOverlays(this)) {
            teardownAll()
            stopSelf()
            return START_NOT_STICKY
        }

        when (intent?.action) {
            ACTION_HIDE_ALL -> {
                teardownAll()
                stopSelf()
            }
            ACTION_OPEN_POPUP -> {
                val sid = intent.getStringExtra(AgentNotificationCenter.EXTRA_SESSION_ID)?.trim()
                if (!sid.isNullOrEmpty()) {
                    pendingFocusSessionId = sid
                }
                showMiniPopup()
            }
            ACTION_SHOW_BUBBLE, null -> {
                if (!isPopupExpanded) {
                    showFloatingIcon()
                }
            }
        }
        return START_NOT_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /**
     * Triggered when the user swipes AndroidCode out of Android's Recents / multitasking screen:
     * immediately remove the floating icon and popup cleanly.
     */
    override fun onTaskRemoved(rootIntent: Intent?) {
        super.onTaskRemoved(rootIntent)
        teardownAll()
        stopSelf()
    }

    override fun onDestroy() {
        unregisterControlReceiver()
        teardownAll()
        serviceScope.cancel()
        super.onDestroy()
    }

    private fun registerControlReceiver() {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                when (intent?.action) {
                    BROADCAST_EXPAND_POPUP -> {
                        val sid = intent.getStringExtra(AgentNotificationCenter.EXTRA_SESSION_ID)?.trim()
                        if (!sid.isNullOrEmpty()) {
                            pendingFocusSessionId = sid
                        }
                        mainHandler.post { showMiniPopup() }
                    }
                    BROADCAST_HIDE_ALL -> {
                        mainHandler.post {
                            teardownAll()
                            stopSelf()
                        }
                    }
                }
            }
        }
        val filter = IntentFilter().apply {
            addAction(BROADCAST_EXPAND_POPUP)
            addAction(BROADCAST_HIDE_ALL)
        }
        runCatching {
            ContextCompat.registerReceiver(
                this,
                receiver,
                filter,
                ContextCompat.RECEIVER_NOT_EXPORTED,
            )
            controlReceiver = receiver
        }
    }

    private fun unregisterControlReceiver() {
        controlReceiver?.let { r ->
            runCatching { unregisterReceiver(r) }
        }
        controlReceiver = null
    }

    // ── Clean Floating App Icon (Zero Status Dots / Badges) ─────────────────────────────────

    @SuppressLint("ClickableViewAccessibility")
    private fun showFloatingIcon() {
        if (!AgentNotificationCenter.canDrawOverlays(this)) return
        collapseMiniPopup(keepWebViewWarm = true)

        if (bubbleView != null) {
            bubbleView?.visibility = View.VISIBLE
            return
        }

        val density = resources.displayMetrics.density
        val screenW = resources.displayMetrics.widthPixels
        val screenH = resources.displayMetrics.heightPixels
        val bubbleSize = dp(56)
        val marginPx = dp(12)
        val topInset = estimateStatusBarHeightPx()
        val bottomInset = estimateNavBarHeightPx()

        val initialOnRight = preferences.isFloatingBubbleOnRight()
        val initialX = if (initialOnRight) {
            (screenW - bubbleSize - marginPx).coerceAtLeast(marginPx)
        } else {
            marginPx
        }
        val initialY = FloatingPopupGeometry.clampBubbleY(
            rawY = (screenH * preferences.getFloatingBubbleYFraction()).roundToInt(),
            bubbleSizePx = bubbleSize,
            screenHeightPx = screenH,
            topInsetPx = topInset,
            bottomInsetPx = bottomInset,
        )

        val container = FrameLayout(this).apply {
            contentDescription = getString(R.string.floating_bubble_content_desc)
            elevation = dp(10).toFloat()
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Color.parseColor("#18181C"))
                setStroke(dp(1), Color.parseColor("#44FFFFFF"))
            }
            outlineProvider = object : ViewOutlineProvider() {
                override fun getOutline(view: View, outline: Outline) {
                    outline.setOval(0, 0, view.width, view.height)
                }
            }
            clipToOutline = true
        }

        val iconView = ImageView(this).apply {
            setImageResource(R.mipmap.ic_launcher)
            scaleType = ImageView.ScaleType.CENTER_CROP
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }
        container.addView(iconView)

        val params = WindowManager.LayoutParams(
            bubbleSize,
            bubbleSize,
            overlayWindowType(),
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
                WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = initialX
            y = initialY
        }

        val touchSlop = ViewConfiguration.get(this).scaledTouchSlop.coerceAtLeast(dp(8))
        var downRawX = 0f
        var downRawY = 0f
        var startX = 0
        var startY = 0
        var dragging = false

        container.setOnTouchListener { view, event ->
            val currentParams = bubbleParams ?: return@setOnTouchListener false
            val curW = resources.displayMetrics.widthPixels
            val curH = resources.displayMetrics.heightPixels
            val dismissOffsetBottom = dp(56).toFloat()
            val dismissHitRadius = dp(54).toFloat()

            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    bubbleSnapAnimator?.cancel()
                    downRawX = event.rawX
                    downRawY = event.rawY
                    startX = currentParams.x
                    startY = currentParams.y
                    dragging = false
                    isOverDismissTarget = false
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val dx = event.rawX - downRawX
                    val dy = event.rawY - downRawY
                    if (!dragging && hypot(dx.toDouble(), dy.toDouble()) > touchSlop) {
                        dragging = true
                        showDismissTarget()
                    }
                    if (dragging) {
                        currentParams.x = (startX + dx).roundToInt().coerceIn(0, (curW - bubbleSize).coerceAtLeast(0))
                        currentParams.y = FloatingPopupGeometry.clampBubbleY(
                            rawY = (startY + dy).roundToInt(),
                            bubbleSizePx = bubbleSize,
                            screenHeightPx = curH,
                            topInsetPx = topInset,
                            bottomInsetPx = bottomInset,
                        )
                        safeUpdateViewLayout(view, currentParams)

                        val centerX = currentParams.x + bubbleSize / 2f
                        val centerY = currentParams.y + bubbleSize / 2f
                        val over = FloatingPopupGeometry.isInsideDismissTarget(
                            bubbleCenterX = centerX,
                            bubbleCenterY = centerY,
                            screenWidthPx = curW,
                            screenHeightPx = curH,
                            bottomInsetPx = bottomInset,
                            dismissCenterOffsetFromBottomPx = dismissOffsetBottom,
                            hitRadiusPx = dismissHitRadius,
                        )
                        if (over != isOverDismissTarget) {
                            isOverDismissTarget = over
                            updateDismissTargetHighlight(over)
                            if (over) {
                                view.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                            }
                        }
                    }
                    true
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    hideDismissTarget()
                    if (!dragging) {
                        // Clean tap -> expand mini popup right over current app
                        showMiniPopup()
                    } else if (isOverDismissTarget) {
                        // Dismissed for this background trip
                        teardownAll()
                        stopSelf()
                    } else {
                        val (targetX, onRight) = FloatingPopupGeometry.snapBubbleX(
                            currentX = currentParams.x,
                            bubbleSizePx = bubbleSize,
                            screenWidthPx = curW,
                            edgeMarginPx = marginPx,
                        )
                        preferences.setFloatingBubbleOnRight(onRight)
                        if (curH > 0) {
                            preferences.setFloatingBubbleYFraction(currentParams.y.toFloat() / curH.toFloat())
                        }
                        animateBubbleSnapX(view, currentParams, targetX)
                    }
                    dragging = false
                    isOverDismissTarget = false
                    true
                }
                else -> false
            }
        }

        runCatching {
            windowManager.addView(container, params)
            bubbleView = container
            bubbleParams = params
        }.onFailure { err ->
            Log.w(LOG_TAG, "Failed to add floating bubble view: ${err.message}")
        }
    }

    private fun animateBubbleSnapX(view: View, params: WindowManager.LayoutParams, targetX: Int) {
        bubbleSnapAnimator?.cancel()
        val fromX = params.x
        bubbleSnapAnimator = ValueAnimator.ofInt(fromX, targetX).apply {
            duration = 210L
            interpolator = DecelerateInterpolator()
            addUpdateListener { anim ->
                params.x = anim.animatedValue as Int
                safeUpdateViewLayout(view, params)
            }
            start()
        }
    }

    private fun showDismissTarget() {
        if (dismissView != null) {
            dismissView?.visibility = View.VISIBLE
            return
        }
        val size = dp(56)
        val target = TextView(this).apply {
            text = "×"
            setTextColor(Color.WHITE)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 26f)
            gravity = Gravity.CENTER
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Color.parseColor("#B824242A"))
                setStroke(dp(1), Color.parseColor("#66FFFFFF"))
            }
            elevation = dp(8).toFloat()
        }
        val params = WindowManager.LayoutParams(
            size,
            size,
            overlayWindowType(),
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
            y = estimateNavBarHeightPx() + dp(28)
        }
        runCatching {
            windowManager.addView(target, params)
            dismissView = target
            dismissParams = params
        }
    }

    private fun updateDismissTargetHighlight(active: Boolean) {
        val target = dismissView as? TextView ?: return
        target.background = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(if (active) Color.parseColor("#E6DC2626") else Color.parseColor("#B824242A"))
            setStroke(dp(1), if (active) Color.WHITE else Color.parseColor("#66FFFFFF"))
        }
        val scale = if (active) 1.14f else 1.0f
        target.animate().scaleX(scale).scaleY(scale).setDuration(110L).start()
    }

    private fun hideDismissTarget() {
        dismissView?.let { v ->
            runCatching { windowManager.removeView(v) }
        }
        dismissView = null
        dismissParams = null
    }

    // ── Mini Popup Window Hosting Live AndroidCode WebView ──────────────────────────────────

    @SuppressLint("ClickableViewAccessibility")
    private fun showMiniPopup() {
        if (!AgentNotificationCenter.canDrawOverlays(this)) return

        // Hide the floating icon while expanded
        bubbleView?.visibility = View.GONE
        hideDismissTarget()
        isPopupExpanded = true
        CoreForegroundService.notifyUiVisibility(this, visible = true)

        val existing = popupContainer
        if (existing != null) {
            reclampExistingPopupToDisplay(existing)
            existing.visibility = View.VISIBLE
            ensurePopupWebViewLoaded()
            dispatchPendingSessionFocus()
            return
        }

        val density = resources.displayMetrics.density
        val screenW = resources.displayMetrics.widthPixels
        val screenH = resources.displayMetrics.heightPixels
        val topInset = estimateStatusBarHeightPx()
        val bottomInset = estimateNavBarHeightPx()
        val bounds = FloatingPopupGeometry.computePopupBounds(
            screenWidthPx = screenW,
            screenHeightPx = screenH,
            density = density,
            topInsetPx = topInset,
            bottomInsetPx = bottomInset,
            savedWidthFraction = preferences.getFloatingPopupWidthFraction(),
            savedHeightFraction = preferences.getFloatingPopupHeightFraction(),
            savedXFraction = preferences.getFloatingPopupXFraction(),
            savedYFraction = preferences.getFloatingPopupYFraction(),
        )

        val themedContext = ContextThemeWrapper(this, R.style.Theme_AndroidCode)
        val cornerRadius = dp(20).toFloat()
        val cardBg = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(Color.parseColor("#141416"))
            setCornerRadius(cornerRadius)
            setStroke(dp(1), Color.parseColor("#2E2E36"))
        }

        // Custom root intercepting system BACK key so pressing Back collapses popup back to icon
        // instead of exiting TikTok behind us. Wrapped in FrameLayout so subtle translucent left/
        // right edge strips can provide free horizontal width resizing without stealing WebView taps.
        val root = object : FrameLayout(themedContext) {
            override fun dispatchKeyEvent(event: KeyEvent): Boolean {
                if (event.keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
                    val wv = popupWebView
                    if (wv != null) {
                        wv.evaluateJavascript(
                            "(function(){try{return typeof window.__androidCodeHandleBack==='function'&&window.__androidCodeHandleBack()?'1':'0';}catch(e){return '0';}})();",
                        ) { res ->
                            if (res?.trim()?.trim('"') != "1") {
                                showFloatingIcon()
                            }
                        }
                    } else {
                        showFloatingIcon()
                    }
                    return true
                }
                return super.dispatchKeyEvent(event)
            }
        }.apply {
            elevation = dp(16).toFloat()
            background = cardBg
            outlineProvider = object : ViewOutlineProvider() {
                override fun getOutline(view: View, outline: Outline) {
                    outline.setRoundRect(0, 0, view.width, view.height, cornerRadius)
                }
            }
            clipToOutline = true
        }

        val cardColumn = LinearLayout(themedContext).apply {
            orientation = LinearLayout.VERTICAL
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT,
            )
        }

        // Slim 42dp top chrome bar (drag handle + Expand Full / Minimize / Close)
        val header = LinearLayout(themedContext).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#1A1A1F"))
            setPadding(dp(12), 0, dp(6), 0)
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                dp(42),
            )
        }

        val appIcon = ImageView(themedContext).apply {
            setImageResource(R.mipmap.ic_launcher)
            layoutParams = LinearLayout.LayoutParams(dp(22), dp(22)).apply {
                marginEnd = dp(8)
            }
            outlineProvider = object : ViewOutlineProvider() {
                override fun getOutline(view: View, outline: Outline) {
                    outline.setRoundRect(0, 0, view.width, view.height, dp(6).toFloat())
                }
            }
            clipToOutline = true
        }
        val titleView = TextView(themedContext).apply {
            text = getString(R.string.app_name)
            setTextColor(Color.parseColor("#F4F4F5"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }
        val expandBtn = buildHeaderIconButton(
            context = themedContext,
            drawableRes = R.drawable.ic_popup_fullscreen,
            contentDesc = getString(R.string.floating_popup_expand),
        ) {
            openFullApp(pendingFocusSessionId)
        }
        val minimizeBtn = buildHeaderIconButton(
            context = themedContext,
            drawableRes = R.drawable.ic_popup_minimize,
            contentDesc = getString(R.string.floating_popup_minimize),
        ) {
            showFloatingIcon()
        }
        val closeBtn = buildHeaderIconButton(
            context = themedContext,
            drawableRes = R.drawable.ic_popup_close,
            contentDesc = getString(R.string.floating_popup_close),
        ) {
            teardownAll()
            stopSelf()
        }

        header.addView(appIcon)
        header.addView(titleView)
        header.addView(expandBtn)
        header.addView(minimizeBtn)
        header.addView(closeBtn)

        val divider = View(themedContext).apply {
            setBackgroundColor(Color.parseColor("#26FFFFFF"))
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1).coerceAtLeast(1))
        }

        val webView = createMiniWebView(themedContext)
        popupWebView = webView

        val bottomDivider = View(themedContext).apply {
            setBackgroundColor(Color.parseColor("#1AFFFFFF"))
            layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(1).coerceAtLeast(1))
        }

        // Sleek 24dp bottom resize chrome:
        //  - Bottom-Left curved corner arc (free diagonal W x H resize)
        //  - Bottom-Center rounded pill (vertical height resize; double-tap resets default size)
        //  - Bottom-Right curved corner arc (free diagonal W x H resize)
        val resizeFooter = LinearLayout(themedContext).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#1A1A1F"))
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                dp(24),
            )
        }

        val bottomLeftCorner = CornerResizeGripView(themedContext, isRightCorner = false).apply {
            layoutParams = LinearLayout.LayoutParams(dp(56), ViewGroup.LayoutParams.MATCH_PARENT)
            contentDescription = "Resize bottom-left"
        }

        val centerPillBg = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(Color.parseColor("#52FFFFFF"))
            setCornerRadius(dp(2).toFloat())
        }
        val centerPill = View(themedContext).apply {
            background = centerPillBg
            layoutParams = FrameLayout.LayoutParams(dp(42), dp(4), Gravity.CENTER)
        }
        val bottomCenterHandle = FrameLayout(themedContext).apply {
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f)
            contentDescription = "Resize height"
            addView(centerPill)
        }

        val bottomRightCorner = CornerResizeGripView(themedContext, isRightCorner = true).apply {
            layoutParams = LinearLayout.LayoutParams(dp(56), ViewGroup.LayoutParams.MATCH_PARENT)
            contentDescription = "Resize bottom-right"
        }

        resizeFooter.addView(bottomLeftCorner)
        resizeFooter.addView(bottomCenterHandle)
        resizeFooter.addView(bottomRightCorner)

        cardColumn.addView(header)
        cardColumn.addView(divider)
        cardColumn.addView(
            webView,
            LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f),
        )
        cardColumn.addView(bottomDivider)
        cardColumn.addView(resizeFooter)
        root.addView(cardColumn)

        // Subtle 8dp translucent side-edge strips between header (42dp) and footer (24dp)
        // for pure horizontal width stretching without overlapping WebView controls.
        val leftEdgeHandle = View(themedContext).apply {
            contentDescription = "Resize left edge"
            layoutParams = FrameLayout.LayoutParams(
                dp(8),
                ViewGroup.LayoutParams.MATCH_PARENT,
                Gravity.START,
            ).apply {
                topMargin = dp(42)
                bottomMargin = dp(24)
            }
        }
        val rightEdgeHandle = View(themedContext).apply {
            contentDescription = "Resize right edge"
            layoutParams = FrameLayout.LayoutParams(
                dp(8),
                ViewGroup.LayoutParams.MATCH_PARENT,
                Gravity.END,
            ).apply {
                topMargin = dp(42)
                bottomMargin = dp(24)
            }
        }
        root.addView(leftEdgeHandle)
        root.addView(rightEdgeHandle)

        val params = WindowManager.LayoutParams(
            bounds.widthPx,
            bounds.heightPx,
            overlayWindowType(),
            // FLAG_NOT_TOUCH_MODAL (without FLAG_NOT_FOCUSABLE):
            //  - Taps inside popup work & open Android soft keyboard smoothly.
            //  - Taps/swipes OUTSIDE popup go straight to TikTok behind without pausing video!
            WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL or
                WindowManager.LayoutParams.FLAG_WATCH_OUTSIDE_TOUCH or
                WindowManager.LayoutParams.FLAG_LAYOUT_IN_SCREEN or
                WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED,
            PixelFormat.TRANSLUCENT,
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = bounds.initialX
            y = bounds.initialY
            softInputMode = WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
        }

        // Allow dragging the mini popup anywhere by its header bar and persisting its position
        var dragDownX = 0f
        var dragDownY = 0f
        var dragStartX = 0
        var dragStartY = 0
        header.setOnTouchListener { _, event ->
            val curParams = popupParams ?: return@setOnTouchListener false
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    dragDownX = event.rawX
                    dragDownY = event.rawY
                    dragStartX = curParams.x
                    dragStartY = curParams.y
                    true
                }
                MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP -> {
                    val curW = resources.displayMetrics.widthPixels
                    val curH = resources.displayMetrics.heightPixels
                    val curTopInset = estimateStatusBarHeightPx()
                    val curBottomInset = estimateNavBarHeightPx()
                    val edgePad = dp(4)
                    val maxX = (curW - curParams.width - edgePad).coerceAtLeast(edgePad)
                    val maxY = (curH - curBottomInset - curParams.height - edgePad).coerceAtLeast(curTopInset)
                    curParams.x = (dragStartX + (event.rawX - dragDownX)).roundToInt()
                        .coerceIn(edgePad, maxX)
                    curParams.y = (dragStartY + (event.rawY - dragDownY)).roundToInt()
                        .coerceIn(curTopInset, maxY)
                    safeUpdateViewLayout(root, curParams)
                    if (event.actionMasked == MotionEvent.ACTION_UP) {
                        persistCurrentPopupBounds(curParams)
                    }
                    true
                }
                MotionEvent.ACTION_CANCEL -> {
                    persistCurrentPopupBounds(curParams)
                    true
                }
                else -> false
            }
        }

        // Attach interactive free-resize listeners to all 5 resize edges/corners
        attachResizeTouchListener(
            handleView = bottomLeftCorner,
            edge = PopupResizeEdge.BOTTOM_LEFT,
            root = root,
            cardBg = cardBg,
            onActiveChange = { active -> bottomLeftCorner.setActive(active) },
        )
        attachResizeTouchListener(
            handleView = bottomRightCorner,
            edge = PopupResizeEdge.BOTTOM_RIGHT,
            root = root,
            cardBg = cardBg,
            onActiveChange = { active -> bottomRightCorner.setActive(active) },
        )
        attachResizeTouchListener(
            handleView = bottomCenterHandle,
            edge = PopupResizeEdge.BOTTOM,
            root = root,
            cardBg = cardBg,
            onActiveChange = { active ->
                centerPillBg.setColor(
                    if (active) Color.parseColor("#FF60A5FA") else Color.parseColor("#52FFFFFF"),
                )
            },
            onDoubleTapReset = { resetPopupToDefaultBounds(root) },
        )
        attachResizeTouchListener(
            handleView = leftEdgeHandle,
            edge = PopupResizeEdge.LEFT,
            root = root,
            cardBg = cardBg,
        )
        attachResizeTouchListener(
            handleView = rightEdgeHandle,
            edge = PopupResizeEdge.RIGHT,
            root = root,
            cardBg = cardBg,
        )

        runCatching {
            windowManager.addView(root, params)
            popupContainer = root
            popupParams = params
            ensurePopupWebViewLoaded()
        }.onFailure { err ->
            Log.w(LOG_TAG, "Failed to attach mini popup window: ${err.message}")
            isPopupExpanded = false
            CoreForegroundService.notifyUiVisibility(this, visible = false)
            destroyMiniWebView()
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    private fun attachResizeTouchListener(
        handleView: View,
        edge: PopupResizeEdge,
        root: View,
        cardBg: GradientDrawable,
        onActiveChange: ((Boolean) -> Unit)? = null,
        onDoubleTapReset: (() -> Unit)? = null,
    ) {
        val touchSlop = ViewConfiguration.get(this).scaledTouchSlop
        var downRawX = 0f
        var downRawY = 0f
        var startBounds: FloatingPopupBounds? = null
        var movedBeyondSlop = false
        var lastTapUpAtMs = 0L

        handleView.setOnTouchListener { v, event ->
            val curParams = popupParams ?: return@setOnTouchListener false
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    downRawX = event.rawX
                    downRawY = event.rawY
                    movedBeyondSlop = false
                    startBounds = FloatingPopupBounds(
                        widthPx = curParams.width,
                        heightPx = curParams.height,
                        initialX = curParams.x,
                        initialY = curParams.y,
                    )
                    cardBg.setStroke(dp(2).coerceAtLeast(2), Color.parseColor("#60A5FA"))
                    onActiveChange?.invoke(true)
                    v.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                    true
                }
                MotionEvent.ACTION_MOVE -> {
                    val sb = startBounds ?: return@setOnTouchListener true
                    val dxFloat = event.rawX - downRawX
                    val dyFloat = event.rawY - downRawY
                    if (!movedBeyondSlop && hypot(dxFloat.toDouble(), dyFloat.toDouble()) > touchSlop) {
                        movedBeyondSlop = true
                    }
                    val curW = resources.displayMetrics.widthPixels
                    val curH = resources.displayMetrics.heightPixels
                    val next = FloatingPopupGeometry.applyResize(
                        startBounds = sb,
                        edge = edge,
                        dx = dxFloat.roundToInt(),
                        dy = dyFloat.roundToInt(),
                        screenWidthPx = curW,
                        screenHeightPx = curH,
                        density = resources.displayMetrics.density,
                        topInsetPx = estimateStatusBarHeightPx(),
                        bottomInsetPx = estimateNavBarHeightPx(),
                    )
                    if (curParams.width != next.widthPx ||
                        curParams.height != next.heightPx ||
                        curParams.x != next.initialX ||
                        curParams.y != next.initialY
                    ) {
                        curParams.width = next.widthPx
                        curParams.height = next.heightPx
                        curParams.x = next.initialX
                        curParams.y = next.initialY
                        safeUpdateViewLayout(root, curParams)
                    }
                    true
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    val sb = startBounds
                    if (event.actionMasked == MotionEvent.ACTION_UP && sb != null && movedBeyondSlop) {
                        val finalNext = FloatingPopupGeometry.applyResize(
                            startBounds = sb,
                            edge = edge,
                            dx = (event.rawX - downRawX).roundToInt(),
                            dy = (event.rawY - downRawY).roundToInt(),
                            screenWidthPx = resources.displayMetrics.widthPixels,
                            screenHeightPx = resources.displayMetrics.heightPixels,
                            density = resources.displayMetrics.density,
                            topInsetPx = estimateStatusBarHeightPx(),
                            bottomInsetPx = estimateNavBarHeightPx(),
                        )
                        if (curParams.width != finalNext.widthPx ||
                            curParams.height != finalNext.heightPx ||
                            curParams.x != finalNext.initialX ||
                            curParams.y != finalNext.initialY
                        ) {
                            curParams.width = finalNext.widthPx
                            curParams.height = finalNext.heightPx
                            curParams.x = finalNext.initialX
                            curParams.y = finalNext.initialY
                            safeUpdateViewLayout(root, curParams)
                        }
                    }
                    cardBg.setStroke(dp(1), Color.parseColor("#2E2E36"))
                    onActiveChange?.invoke(false)
                    startBounds = null
                    if (event.actionMasked == MotionEvent.ACTION_UP && !movedBeyondSlop && onDoubleTapReset != null) {
                        val now = System.currentTimeMillis()
                        if (now - lastTapUpAtMs <= 300L) {
                            lastTapUpAtMs = 0L
                            onDoubleTapReset.invoke()
                            v.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                            return@setOnTouchListener true
                        }
                        lastTapUpAtMs = now
                    }
                    persistCurrentPopupBounds(curParams)
                    true
                }
                else -> false
            }
        }
    }

    private fun resetPopupToDefaultBounds(root: View) {
        val curParams = popupParams ?: return
        val bounds = FloatingPopupGeometry.computePopupBounds(
            screenWidthPx = resources.displayMetrics.widthPixels,
            screenHeightPx = resources.displayMetrics.heightPixels,
            density = resources.displayMetrics.density,
            topInsetPx = estimateStatusBarHeightPx(),
            bottomInsetPx = estimateNavBarHeightPx(),
        )
        curParams.width = bounds.widthPx
        curParams.height = bounds.heightPx
        curParams.x = bounds.initialX
        curParams.y = bounds.initialY
        safeUpdateViewLayout(root, curParams)
        persistCurrentPopupBounds(curParams)
    }

    private fun reclampExistingPopupToDisplay(root: View) {
        val curParams = popupParams ?: return
        val curW = resources.displayMetrics.widthPixels
        val curH = resources.displayMetrics.heightPixels
        val clamped = FloatingPopupGeometry.applyResize(
            startBounds = FloatingPopupBounds(
                widthPx = curParams.width,
                heightPx = curParams.height,
                initialX = curParams.x,
                initialY = curParams.y,
            ),
            edge = PopupResizeEdge.BOTTOM_RIGHT,
            dx = 0,
            dy = 0,
            screenWidthPx = curW,
            screenHeightPx = curH,
            density = resources.displayMetrics.density,
            topInsetPx = estimateStatusBarHeightPx(),
            bottomInsetPx = estimateNavBarHeightPx(),
        )
        if (curParams.width != clamped.widthPx ||
            curParams.height != clamped.heightPx ||
            curParams.x != clamped.initialX ||
            curParams.y != clamped.initialY
        ) {
            curParams.width = clamped.widthPx
            curParams.height = clamped.heightPx
            curParams.x = clamped.initialX
            curParams.y = clamped.initialY
            safeUpdateViewLayout(root, curParams)
        }
    }

    private fun persistCurrentPopupBounds(params: WindowManager.LayoutParams) {
        val screenW = resources.displayMetrics.widthPixels.coerceAtLeast(1)
        val screenH = resources.displayMetrics.heightPixels.coerceAtLeast(1)
        val topInset = estimateStatusBarHeightPx()
        val bottomInset = estimateNavBarHeightPx()
        val usableH = (screenH - topInset - bottomInset).coerceAtLeast(1)
        preferences.setFloatingPopupBoundsFractions(
            widthFraction = params.width.toFloat() / screenW.toFloat(),
            heightFraction = params.height.toFloat() / usableH.toFloat(),
            xFraction = params.x.toFloat() / screenW.toFloat(),
            yFraction = params.y.toFloat() / screenH.toFloat(),
        )
    }

    /**
     * Custom-drawn curved corner resize grip (`⌞` / `⌟`) concentric with the rounded popup corner.
     */
    private class CornerResizeGripView(
        context: Context,
        private val isRightCorner: Boolean,
    ) : View(context) {
        private val density = context.resources.displayMetrics.density
        private val arcRect = RectF()
        private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeWidth = 2.5f * density
            color = Color.parseColor("#66FFFFFF")
        }

        fun setActive(active: Boolean) {
            paint.color = if (active) Color.parseColor("#FF60A5FA") else Color.parseColor("#66FFFFFF")
            invalidate()
        }

        override fun onDraw(canvas: Canvas) {
            super.onDraw(canvas)
            val arcR = 11f * density
            val sideInset = 8f * density
            val bottomInset = 6.5f * density
            val bottom = height - bottomInset
            val top = bottom - (arcR * 2f)
            if (isRightCorner) {
                val right = width - sideInset
                val left = right - (arcR * 2f)
                arcRect.set(left, top, right, bottom)
                canvas.drawArc(arcRect, 4f, 82f, false, paint)
            } else {
                val left = sideInset
                val right = left + (arcR * 2f)
                arcRect.set(left, top, right, bottom)
                canvas.drawArc(arcRect, 94f, 82f, false, paint)
            }
        }
    }

    private fun buildHeaderIconButton(
        context: Context,
        @DrawableRes drawableRes: Int,
        contentDesc: String,
        onClick: () -> Unit,
    ): ImageView = ImageView(context).apply {
        setImageResource(drawableRes)
        contentDescription = contentDesc
        scaleType = ImageView.ScaleType.CENTER_INSIDE
        val pad = dp(9)
        setPadding(pad, pad, pad, pad)
        layoutParams = LinearLayout.LayoutParams(dp(36), dp(36)).apply {
            marginStart = dp(2)
        }
        val ripple = TypedValue()
        if (context.theme.resolveAttribute(android.R.attr.selectableItemBackgroundBorderless, ripple, true)) {
            setBackgroundResource(ripple.resourceId)
        } else {
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Color.TRANSPARENT)
            }
        }
        isClickable = true
        isFocusable = true
        setOnClickListener { onClick() }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun createMiniWebView(themedContext: Context): WebView {
        val assetLoader = WebViewAssetLoader.Builder()
            .setDomain(ZCodeWebShellContract.APP_ASSETS_DOMAIN)
            .addPathHandler(
                ZCodeWebShellContract.UI_PATH_PREFIX,
                WebViewAssetLoader.AssetsPathHandler(this),
            )
            .build()

        val bridgeHost = FloatingBridgeHost()
        val jsBridge = AndroidCodeJsBridge(bridgeHost)

        return WebView(themedContext).apply {
            setBackgroundColor(Color.parseColor("#141416"))
            isFocusable = true
            isFocusableInTouchMode = true
            settings.apply {
                javaScriptEnabled = true
                domStorageEnabled = true
                databaseEnabled = true
                mediaPlaybackRequiresUserGesture = false
                allowFileAccess = false
                allowContentAccess = false
                mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                useWideViewPort = true
                loadWithOverviewMode = true
                setSupportZoom(false)
                builtInZoomControls = false
                displayZoomControls = false
            }
            addJavascriptInterface(jsBridge, ZCodeWebShellContract.JS_BRIDGE_NAME)
            webChromeClient = object : WebChromeClient() {
                override fun onConsoleMessage(consoleMessage: ConsoleMessage?): Boolean {
                    if (consoleMessage != null && consoleMessage.messageLevel() == ConsoleMessage.MessageLevel.ERROR) {
                        Log.w(LOG_TAG, "MiniPopup JS error: ${consoleMessage.message()}")
                    }
                    return true
                }
            }
            webViewClient = object : WebViewClient() {
                override fun shouldInterceptRequest(
                    view: WebView?,
                    request: WebResourceRequest?,
                ): WebResourceResponse? {
                    val uri = request?.url ?: return null
                    if (uri.scheme.equals("https", ignoreCase = true) &&
                        uri.host.equals(ZCodeWebShellContract.APP_ASSETS_DOMAIN, ignoreCase = true)
                    ) {
                        val path = uri.path.orEmpty()
                        if (path.startsWith(ZCodeWebShellContract.UI_PATH_PREFIX)) {
                            val assetPath = path.removePrefix("/")
                            runCatching {
                                assets.open(assetPath)
                            }.getOrNull()?.let { stream ->
                                val mime = guessAssetMimeType(assetPath)
                                val enc = if (mime.startsWith("text/") || mime == "application/javascript" || mime == "image/svg+xml") {
                                    "utf-8"
                                } else {
                                    null
                                }
                                return WebResourceResponse(mime, enc, stream)
                            }
                        }
                    }
                    return assetLoader.shouldInterceptRequest(uri)
                }

                override fun shouldOverrideUrlLoading(
                    view: WebView?,
                    request: WebResourceRequest?,
                ): Boolean {
                    val raw = request?.url?.toString().orEmpty()
                    if (AndroidCodeBridgeSecurity.isAppAssetUiUrl(raw)) {
                        return false
                    }
                    if (AndroidCodeBridgeSecurity.isSafeExternalUrl(raw)) {
                        openExternalUri(raw)
                    }
                    return true
                }

                override fun onPageFinished(view: WebView?, url: String?) {
                    super.onPageFinished(view, url)
                    dispatchPendingSessionFocus()
                }
            }
        }
    }

    private fun ensurePopupWebViewLoaded() {
        val wv = popupWebView ?: return
        serviceScope.launch {
            var endpoint = CoreProcessManager.refreshWsBridgeEndpoint(this@FloatingPopupService, verifyReachable = true)
            if (endpoint == null) {
                CoreForegroundService.startForForegroundUi(this@FloatingPopupService)
                repeat(15) {
                    kotlinx.coroutines.delay(200L)
                    endpoint = CoreProcessManager.refreshWsBridgeEndpoint(this@FloatingPopupService, verifyReachable = true)
                    if (endpoint != null) return@repeat
                }
            }
            val resolved = endpoint ?: return@launch
            withContext(Dispatchers.Main) {
                if (popupWebView == null) return@withContext
                if (loadedEndpoint == resolved && !wv.url.isNullOrBlank()) {
                    wv.evaluateJavascript(
                        "(function(){try{window.__androidCodeOnHostResume&&window.__androidCodeOnHostResume();}catch(e){}})();",
                        null,
                    )
                    dispatchPendingSessionFocus()
                    return@withContext
                }
                val boot = WebShellBootConfig(
                    wsPort = resolved.port,
                    wsToken = resolved.token,
                    wsHost = resolved.host,
                    theme = preferences.getThemeMode().prefValue,
                    locale = preferences.getLanguageTag(),
                    safeAreaTopPx = 0,
                    safeAreaBottomPx = 0,
                    deviceId = preferences.getOrCreateDeviceId(),
                )
                loadedEndpoint = resolved
                val entryUrl = ZCodeWebShellContract.buildEntryUrl(boot)
                wv.evaluateJavascript(ZCodeWebShellContract.buildBootInjectionScript(boot), null)
                wv.loadUrl(entryUrl)
            }
        }
    }

    private fun dispatchPendingSessionFocus() {
        val sid = pendingFocusSessionId?.trim().orEmpty()
        if (sid.isEmpty()) return
        val wv = popupWebView ?: return
        val quoted = JSONObject.quote(sid)
        wv.evaluateJavascript(
            "(function(){try{if(typeof window.__androidCodeOpenSession==='function'){window.__androidCodeOpenSession($quoted);}}catch(e){}})();",
            null,
        )
        pendingFocusSessionId = null
    }

    private fun collapseMiniPopup(keepWebViewWarm: Boolean) {
        if (isPopupExpanded) {
            isPopupExpanded = false
            CoreForegroundService.notifyUiVisibility(this, visible = false)
        }
        if (keepWebViewWarm) {
            popupContainer?.visibility = View.GONE
        } else {
            destroyMiniWebView()
        }
    }

    private fun destroyMiniWebView() {
        popupContainer?.let { v ->
            runCatching { windowManager.removeView(v) }
        }
        popupContainer = null
        popupParams = null
        popupWebView?.let { wv ->
            runCatching {
                wv.stopLoading()
                wv.removeJavascriptInterface(ZCodeWebShellContract.JS_BRIDGE_NAME)
                wv.destroy()
            }
        }
        popupWebView = null
        loadedEndpoint = null
    }

    private fun teardownAll() {
        bubbleSnapAnimator?.cancel()
        bubbleSnapAnimator = null
        hideDismissTarget()
        bubbleView?.let { v ->
            runCatching { windowManager.removeView(v) }
        }
        bubbleView = null
        bubbleParams = null
        collapseMiniPopup(keepWebViewWarm = false)
    }

    private fun openFullApp(sessionId: String?) {
        val intent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_NEW_TASK or
                Intent.FLAG_ACTIVITY_SINGLE_TOP or
                Intent.FLAG_ACTIVITY_REORDER_TO_FRONT
            if (!sessionId.isNullOrBlank()) {
                putExtra(AgentNotificationCenter.EXTRA_SESSION_ID, sessionId)
            }
        }
        // Launch MainActivity BEFORE detaching the visible overlay so Android 14/15 BAL rules
        // always honor the active SYSTEM_ALERT_WINDOW exemption and avoid a Home-screen flash.
        val launched = runCatching {
            startActivity(intent)
            true
        }.getOrElse { err ->
            Log.w(LOG_TAG, "startActivity(MainActivity) failed, trying PendingIntent fallback: ${err.message}")
            runCatching {
                PendingIntent.getActivity(
                    this,
                    9401,
                    intent,
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                ).send()
                true
            }.getOrDefault(false)
        }
        if (launched) {
            mainHandler.postDelayed({
                teardownAll()
                stopSelf()
            }, 220L)
        } else {
            teardownAll()
            stopSelf()
        }
    }

    private fun openExternalUri(rawUrl: String) {
        runCatching {
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(rawUrl)).apply {
                flags = Intent.FLAG_ACTIVITY_NEW_TASK
            }
            startActivity(intent)
        }
    }

    private fun safeUpdateViewLayout(view: View, params: WindowManager.LayoutParams) {
        if (!view.isAttachedToWindow) return
        runCatching { windowManager.updateViewLayout(view, params) }
    }

    private fun overlayWindowType(): Int =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY
        } else {
            @Suppress("DEPRECATION")
            WindowManager.LayoutParams.TYPE_PHONE
        }

    private fun dp(value: Int): Int =
        (value * resources.displayMetrics.density).roundToInt()

    private fun estimateStatusBarHeightPx(): Int {
        val resId = resources.getIdentifier("status_bar_height", "dimen", "android")
        return if (resId > 0) resources.getDimensionPixelSize(resId) else dp(28)
    }

    private fun estimateNavBarHeightPx(): Int {
        val resId = resources.getIdentifier("navigation_bar_height", "dimen", "android")
        return if (resId > 0) resources.getDimensionPixelSize(resId) else dp(24)
    }

    private fun guessAssetMimeType(path: String): String = when {
        path.endsWith(".html", ignoreCase = true) -> "text/html"
        path.endsWith(".js", ignoreCase = true) || path.endsWith(".mjs", ignoreCase = true) -> "application/javascript"
        path.endsWith(".css", ignoreCase = true) -> "text/css"
        path.endsWith(".json", ignoreCase = true) -> "application/json"
        path.endsWith(".svg", ignoreCase = true) -> "image/svg+xml"
        path.endsWith(".png", ignoreCase = true) -> "image/png"
        path.endsWith(".webp", ignoreCase = true) -> "image/webp"
        path.endsWith(".woff2", ignoreCase = true) -> "font/woff2"
        path.endsWith(".wasm", ignoreCase = true) -> "application/wasm"
        else -> "application/octet-stream"
    }

    /**
     * Lightweight [AndroidCodeBridgeHost] backing the Mini Popup WebView; handles clipboard, links,
     * toast, secrets, preferences inline and escalates Activity-only pickers/terminals smoothly to
     * [MainActivity].
     */
    private inner class FloatingBridgeHost : AndroidCodeBridgeHost {
        override fun onSelectDirectoryAsync(callbackId: String) {
            onShowToast(getString(R.string.floating_popup_open_full_for_picker))
            openFullApp(pendingFocusSessionId)
        }

        override fun onSelectFileAsync(callbackId: String, mimeTypes: Array<String>) {
            onShowToast(getString(R.string.floating_popup_open_full_for_picker))
            openFullApp(pendingFocusSessionId)
        }

        override fun onOpenExternal(url: String) = openExternalUri(url)

        override fun onOpenNativeTerminal(workspacePath: String?, initialCommand: String?) {
            openFullApp(pendingFocusSessionId)
        }

        override fun onOpenNativePreview(url: String?) {
            if (!url.isNullOrBlank() && AndroidCodeBridgeSecurity.isSafeExternalUrl(url)) {
                openExternalUri(url)
            } else {
                openFullApp(pendingFocusSessionId)
            }
        }

        override fun onOpenFileInBrowser(filePath: String): Boolean {
            val endpoint = loadedEndpoint ?: return false
            val roots = listOf(java.io.File(filesDir, "projects"), filesDir)
            val resolved = AndroidCodeBridgeSecurity.resolveShareableFile(filePath, roots) ?: return false
            val previewUrl = AndroidCodeBridgeSecurity.buildLocalPreviewUrl(endpoint.port, endpoint.token, resolved)
                ?: return false
            openExternalUri(previewUrl)
            return true
        }

        override fun onShareFile(filePath: String, mimeType: String?) = openFullApp(pendingFocusSessionId)
        override fun onImportWorkspaceSaf() = openFullApp(pendingFocusSessionId)
        override fun onExportWorkspaceSaf(workspacePath: String?) = openFullApp(pendingFocusSessionId)
        override fun onVoiceInput(callbackId: String, locale: String?) {
            onShowToast(getString(R.string.floating_popup_open_full_for_voice))
            openFullApp(pendingFocusSessionId)
        }

        override fun onSpeakText(text: String, locale: String?) {}
        override fun onStopSpeaking() {}

        override fun onCopyClipboard(text: String): Boolean {
            return runCatching {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return false
                cm.setPrimaryClip(ClipData.newPlainText("AndroidCode", text))
                true
            }.getOrDefault(false)
        }

        override fun onReadClipboard(): String? {
            return runCatching {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
                cm.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(this@FloatingPopupService)?.toString()
            }.getOrNull()
        }

        override fun onNotifyReady() {
            dispatchPendingSessionFocus()
        }

        override fun onSetTheme(mode: AppThemeMode) {
            preferences.setThemeMode(mode)
        }

        override fun getDeviceId(): String = preferences.getOrCreateDeviceId()

        override fun onShowToast(message: String) {
            Toast.makeText(this@FloatingPopupService, message, Toast.LENGTH_SHORT).show()
        }

        override fun onPutCredentialSecret(credentialRef: String, secret: String): Boolean {
            val chars = secret.toCharArray()
            val saved = try {
                secretStore.putSecret(credentialRef, chars)
                true
            } catch (_: Exception) {
                false
            } finally {
                chars.fill('\u0000')
            }
            if (saved) CoreForegroundService.notifySecretUpdated(this@FloatingPopupService, credentialRef)
            return saved
        }

        override fun onDeleteCredentialSecret(credentialRef: String): Boolean {
            val deleted = runCatching {
                secretStore.deleteSecret(credentialRef)
                true
            }.getOrDefault(false)
            if (deleted) CoreForegroundService.notifySecretDeleted(this@FloatingPopupService, credentialRef)
            return deleted
        }

        override fun onGetFloatingPopupConfigJson(): String = buildFloatingConfigJson(this@FloatingPopupService, preferences)

        override fun onSetFloatingPopupEnabled(enabled: Boolean): String {
            preferences.setFloatingPopupEnabled(enabled)
            syncAllPrefsToCore(this@FloatingPopupService, preferences)
            if (!enabled) {
                mainHandler.post {
                    teardownAll()
                    stopSelf()
                }
            }
            return buildFloatingConfigJson(this@FloatingPopupService, preferences)
        }

        override fun onSetFloatingPopupOnlyWhenActive(onlyWhenActive: Boolean): String {
            preferences.setFloatingPopupOnlyWhenActive(onlyWhenActive)
            syncAllPrefsToCore(this@FloatingPopupService, preferences)
            return buildFloatingConfigJson(this@FloatingPopupService, preferences)
        }

        override fun onRequestOverlayPermission(): Boolean {
            return openOverlayPermissionSettings(this@FloatingPopupService)
        }

        override fun onSyncTaskNotificationPrefs(enabled: Boolean, soundEnabled: Boolean) {
            preferences.setTaskNotificationsEnabled(enabled)
            preferences.setNotificationSoundEnabled(soundEnabled)
            syncAllPrefsToCore(this@FloatingPopupService, preferences)
        }

        override fun onOpenOAuthCustomTab(url: String): Boolean {
            return OAuthCustomTabLauncher.launch(this@FloatingPopupService, url)
        }

        override fun onOpenSystemSettings(kind: String): Boolean {
            val intent = when (kind.lowercase()) {
                "notification_listener" -> Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)
                "accessibility" -> Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)
                "overlay" -> Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, Uri.parse("package:$packageName"))
                else -> Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:$packageName"))
            }.apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            return runCatching {
                startActivity(intent)
                true
            }.getOrDefault(false)
        }
    }

    companion object {
        val ACTION_SHOW_BUBBLE: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.overlay.ACTION_SHOW_BUBBLE"
        val ACTION_OPEN_POPUP: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.overlay.ACTION_OPEN_POPUP"
        val ACTION_HIDE_ALL: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.overlay.ACTION_HIDE_ALL"

        private val BROADCAST_EXPAND_POPUP: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.overlay.BROADCAST_EXPAND_POPUP"
        private val BROADCAST_HIDE_ALL: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.overlay.BROADCAST_HIDE_ALL"
        private const val LOG_TAG: String = "FloatingPopupService"

        fun showBubble(context: Context) {
            if (!AgentNotificationCenter.canDrawOverlays(context)) return
            val intent = Intent(context, FloatingPopupService::class.java).apply {
                action = ACTION_SHOW_BUBBLE
            }
            runCatching { context.startService(intent) }
        }

        fun openPopup(context: Context, sessionId: String? = null) {
            if (!AgentNotificationCenter.canDrawOverlays(context)) return
            // Fast path: if service is already running with the floating icon, expand via local broadcast
            // (zero background-service start needed on Android 12-15).
            runCatching {
                val bc = Intent(BROADCAST_EXPAND_POPUP).setPackage(context.packageName)
                if (!sessionId.isNullOrBlank()) {
                    bc.putExtra(AgentNotificationCenter.EXTRA_SESSION_ID, sessionId)
                }
                context.sendBroadcast(bc)
            }
            val intent = Intent(context, FloatingPopupService::class.java).apply {
                action = ACTION_OPEN_POPUP
                if (!sessionId.isNullOrBlank()) {
                    putExtra(AgentNotificationCenter.EXTRA_SESSION_ID, sessionId)
                }
            }
            runCatching { context.startService(intent) }
        }

        fun hideAll(context: Context) {
            runCatching {
                context.sendBroadcast(Intent(BROADCAST_HIDE_ALL).setPackage(context.packageName))
            }
            val intent = Intent(context, FloatingPopupService::class.java).apply {
                action = ACTION_HIDE_ALL
            }
            runCatching { context.stopService(intent) }
        }

        fun openOverlayPermissionSettings(context: Context): Boolean {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return true
            return runCatching {
                val intent = Intent(
                    Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                    Uri.parse("package:${context.packageName}"),
                ).apply {
                    flags = Intent.FLAG_ACTIVITY_NEW_TASK
                }
                context.startActivity(intent)
                true
            }.getOrDefault(false)
        }

        fun syncAllPrefsToCore(context: Context, preferences: AppPreferences) {
            CoreForegroundService.syncNotificationPrefs(
                context,
                CrossProcessNotificationPrefs(
                    taskNotificationsEnabled = preferences.isTaskNotificationsEnabled(),
                    notificationSoundEnabled = preferences.isNotificationSoundEnabled(),
                    floatingPopupEnabled = preferences.isFloatingPopupEnabled(),
                    floatingPopupOnlyWhenActive = preferences.isFloatingPopupOnlyWhenActive(),
                ),
            )
        }

        fun buildFloatingConfigJson(context: Context, preferences: AppPreferences): String {
            val hasOverlay = AgentNotificationCenter.canDrawOverlays(context)
            val hasNotif = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                ContextCompat.checkSelfPermission(
                    context,
                    android.Manifest.permission.POST_NOTIFICATIONS,
                ) == android.content.pm.PackageManager.PERMISSION_GRANTED
            } else {
                true
            }
            return JSONObject()
                .put("enabled", preferences.isFloatingPopupEnabled())
                .put("onlyWhenActive", preferences.isFloatingPopupOnlyWhenActive())
                .put("hasOverlayPermission", hasOverlay)
                .put("hasNotificationPermission", hasNotif)
                .toString()
        }
    }
}
