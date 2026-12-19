package dev.androidcode.app.core

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.content.pm.ServiceInfo
import android.os.Binder
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.system.Os
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import dev.androidcode.app.BuildConfig
import dev.androidcode.app.MainActivity
import dev.androidcode.app.R
import dev.androidcode.app.connectors.DeviceConnectorHost
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger

/**
 * Pure lifecycle decision helper for [CoreForegroundService] so Android 15+ `dataSync`
 * 6-hour foreground service quota exhaustion never locks users out while the UI is active.
 */
internal object CoreForegroundPolicy {
    fun shouldAttemptForegroundPromotion(
        alreadyPromoted: Boolean,
        fgsTimedOut: Boolean,
    ): Boolean = !alreadyPromoted && !fgsTimedOut

    fun shouldStopOnPromotionFailure(
        requireForeground: Boolean,
        uiBoundCount: Int,
    ): Boolean = requireForeground && uiBoundCount <= 0

    fun shouldBootRuntime(
        promotionSucceeded: Boolean,
        requireForeground: Boolean,
        uiBoundCount: Int,
    ): Boolean = promotionSucceeded || !requireForeground || uiBoundCount > 0
}

/**
 * Isolated background runtime service executing in `android:process=":core"`.
 * Hosts the native Rust runtime (`libandroidcode.so`), manages Keystore secrets + AndroidCAStore
 * export, enforces thermal/RAM telemetry updates, and keeps user dev servers alive across `:ui` kills.
 */
class CoreForegroundService : Service() {

    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    // Secret put/delete must apply in the order the app sent them; a rotation is delete-then-put.
    private val secretDispatcher = Dispatchers.IO.limitedParallelism(1)
    private val runtimeStarted = AtomicBoolean(false)
    private val foregroundPromoted = AtomicBoolean(false)
    private val fgsTimedOut = AtomicBoolean(false)
    private val uiBoundCount = AtomicInteger(0)
    private val coreBinder: IBinder = Binder()

    private lateinit var secretStore: KeystoreSecretStore
    private lateinit var notificationCenter: AgentNotificationCenter
    private var healthMonitor: SystemHealthMonitor? = null
    private var notificationPollJob: Job? = null
    private var wakeLock: PowerManager.WakeLock? = null
    private var idleWakeLockReleaseJob: Job? = null

    override fun onCreate() {
        super.onCreate()
        secretStore = KeystoreSecretStore(this)
        notificationCenter = AgentNotificationCenter(this)
        ensureNotificationChannel()
        notificationCenter.ensureChannels()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            shutdownAndStop()
            return START_NOT_STICKY
        }

        val requireForeground = intent?.getBooleanExtra(EXTRA_REQUIRE_FOREGROUND, true) ?: true
        val promotionSucceeded = if (
            CoreForegroundPolicy.shouldAttemptForegroundPromotion(
                alreadyPromoted = foregroundPromoted.get(),
                fgsTimedOut = fgsTimedOut.get(),
            )
        ) {
            val ok = startForegroundInternal()
            if (ok) {
                foregroundPromoted.set(true)
            }
            ok
        } else {
            foregroundPromoted.get()
        }

        if (!promotionSucceeded &&
            CoreForegroundPolicy.shouldStopOnPromotionFailure(
                requireForeground = requireForeground,
                uiBoundCount = uiBoundCount.get(),
            )
        ) {
            Log.w(LOG_TAG, "Stopping :core because background FGS promotion failed and no UI client is bound")
            stopSelf(startId)
            return START_NOT_STICKY
        }

        if (CoreForegroundPolicy.shouldBootRuntime(
                promotionSucceeded = promotionSucceeded,
                requireForeground = requireForeground,
                uiBoundCount = uiBoundCount.get(),
            )
        ) {
            bootCoreRuntime()
        }

        when (intent?.action) {
            ACTION_PUSH_SECRET -> {
                val ref = intent.getStringExtra(EXTRA_CREDENTIAL_REF)
                if (!ref.isNullOrBlank()) {
                    serviceScope.launch(secretDispatcher) {
                        secretStore.pushSecretToNative(ref)
                    }
                }
                refreshWakeLockIdleTimer()
            }
            ACTION_DELETE_SECRET -> {
                val ref = intent.getStringExtra(EXTRA_CREDENTIAL_REF)
                if (!ref.isNullOrBlank()) {
                    serviceScope.launch(secretDispatcher) {
                        CoreNativeBridge.safeDeleteSecret(ref)
                    }
                }
                refreshWakeLockIdleTimer()
            }
            ACTION_HEARTBEAT -> {
                refreshWakeLockIdleTimer()
            }
            ACTION_AUTOMATION_TICK -> {
                if (!runtimeStarted.get()) {
                    bootCoreRuntime()
                }
                refreshWakeLockIdleTimer()
            }
            ACTION_UI_VISIBILITY_CHANGED -> {
                val visible = intent.getBooleanExtra(EXTRA_UI_VISIBLE, false)
                notificationCenter.setUiVisible(visible)
                if (visible) {
                    refreshWakeLockIdleTimer()
                }
            }
            ACTION_SYNC_NOTIFICATION_PREFS -> {
                val next = CrossProcessNotificationPrefs(
                    taskNotificationsEnabled = intent.getBooleanExtra(EXTRA_TASK_NOTIFICATIONS_ENABLED, true),
                    notificationSoundEnabled = intent.getBooleanExtra(EXTRA_NOTIFICATION_SOUND_ENABLED, true),
                    floatingPopupEnabled = intent.getBooleanExtra(EXTRA_FLOATING_POPUP_ENABLED, false),
                    floatingPopupOnlyWhenActive = intent.getBooleanExtra(EXTRA_FLOATING_POPUP_ONLY_WHEN_ACTIVE, false),
                )
                notificationCenter.updatePrefs(next)
            }
            ACTION_RESPOND_INTERACTION -> {
                val sid = intent.getStringExtra(AgentNotificationCenter.EXTRA_SESSION_ID).orEmpty()
                val iid = intent.getStringExtra(AgentNotificationCenter.EXTRA_INTERACTION_ID).orEmpty()
                val kind = intent.getStringExtra(AgentNotificationCenter.EXTRA_INTERACTION_KIND).orEmpty()
                val optionId = intent.getStringExtra(AgentNotificationCenter.EXTRA_OPTION_ID).orEmpty()
                val freeText = intent.getStringExtra(AgentNotificationCenter.EXTRA_FREE_TEXT).orEmpty()
                if (iid.isNotBlank()) {
                    serviceScope.launch {
                        CoreNativeBridge.safeRespondInteraction(
                            sessionId = sid,
                            interactionId = iid,
                            kind = kind,
                            optionId = optionId,
                            freeText = freeText,
                        )
                    }
                }
                refreshWakeLockIdleTimer()
            }
            else -> {
                if (!runtimeStarted.get()) {
                    bootCoreRuntime()
                }
                refreshWakeLockIdleTimer()
            }
        }
        return START_NOT_STICKY
    }

    override fun onBind(intent: Intent?): IBinder {
        uiBoundCount.incrementAndGet()
        bootCoreRuntime()
        refreshWakeLockIdleTimer()
        return coreBinder
    }

    override fun onRebind(intent: Intent?) {
        super.onRebind(intent)
        uiBoundCount.incrementAndGet()
        bootCoreRuntime()
        refreshWakeLockIdleTimer()
    }

    override fun onUnbind(intent: Intent?): Boolean {
        val remaining = uiBoundCount.decrementAndGet().coerceAtLeast(0)
        if (remaining == 0 && !foregroundPromoted.get() && fgsTimedOut.get()) {
            stopSelf()
        }
        return true
    }

    /**
     * Android 15 (API 35+) invokes `onTimeout` when a `dataSync` foreground service exhausts its
     * 6-hour rolling budget. Drop foreground promotion and call `stopSelf(startId)` promptly to
     * prevent `ForegroundServiceDidNotStopInTimeException`; if `MainActivity` is bound, Android
     * keeps the bound `:core` service alive without interrupting the active foreground session.
     */
    override fun onTimeout(startId: Int, fgsType: Int) {
        Log.w(
            LOG_TAG,
            "Foreground service timeout reached (startId=$startId, fgsType=$fgsType, uiBound=${uiBoundCount.get()}); dropping FGS promotion",
        )
        fgsTimedOut.set(true)
        foregroundPromoted.set(false)
        runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
        if (uiBoundCount.get() <= 0) {
            shutdownAndStop()
        } else {
            stopSelf(startId)
        }
    }

    override fun onDestroy() {
        notificationPollJob?.cancel()
        notificationPollJob = null
        healthMonitor?.stop()
        healthMonitor = null
        releaseWakeLock()
        CoreProcessManager.stopCore(this)
        runtimeStarted.set(false)
        serviceScope.cancel()
        super.onDestroy()
    }

    private fun bootCoreRuntime() {
        if (!runtimeStarted.compareAndSet(false, true)) return
        refreshWakeLockIdleTimer()

        serviceScope.launch {
            val runDir = File(filesDir, RUN_DIR_NAME)
            if (!runDir.exists()) {
                runDir.mkdirs()
            }
            runCatching { Os.chmod(runDir.absolutePath, 0x1C0) } // 0700

            val socketPath = File(runDir, SOCKET_FILE_NAME).absolutePath
            // C14 / P4-01: hand the real Android user id to the daemon before it starts (pack installer, I-11 safe).
            runCatching {
                AndroidUserId.export(android.os.Process.myUid()) { k, v -> Os.setenv(k, v, true) }
            }
            CoreProcessManager.startCore(
                context = this@CoreForegroundService,
                socketPath = socketPath,
            )

            val caCerts = CaCertExporter.exportTrustedDerCertificates()
            if (caCerts.isNotEmpty()) {
                CoreNativeBridge.safePushCaCertsDer(caCerts)
            }
            secretStore.pushAllSecretsToNative()
            VaultPolicyStore.initialize(applicationContext, secretStore)
            val deviceHost = DeviceConnectorHost(applicationContext, secretStore)
            CoreNativeBridge.safeAttachDeviceBridge(deviceHost, BuildConfig.LOCAL_PACKS_ENABLED)
            CoreNativeBridge.safeSyncConnectors()
            startNotificationEventLoop()
        }

        val monitor = SystemHealthMonitor(
            context = this,
            scope = serviceScope,
            onStateChanged = { thermal, networkAvailable, availMemMb ->
                CoreNativeBridge.safeNotifySystemState(thermal, networkAvailable, availMemMb)
            },
        )
        healthMonitor = monitor
        monitor.start()
    }

    private fun startNotificationEventLoop() {
        notificationPollJob?.cancel()
        notificationPollJob = serviceScope.launch {
            while (isActive && runtimeStarted.get()) {
                val raw = CoreNativeBridge.safePollNotificationEvent(1_000)
                if (raw.isNotBlank()) {
                    val parsed = AgentNotificationPlanner.parseEventJson(raw)
                    if (parsed != null) {
                        notificationCenter.handleEvent(parsed)
                        if (parsed is CoreNotificationEventPayload.InteractionRequested ||
                            (parsed is CoreNotificationEventPayload.ActiveSessionsChanged && parsed.activeCount > 0)
                        ) {
                            refreshWakeLockIdleTimer()
                        }
                    }
                }
            }
        }
    }

    private fun shutdownAndStop() {
        notificationPollJob?.cancel()
        notificationPollJob = null
        healthMonitor?.stop()
        releaseWakeLock()
        CoreProcessManager.stopCore(this)
        runtimeStarted.set(false)
        foregroundPromoted.set(false)
        runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
        stopSelf()
    }

    private fun refreshWakeLockIdleTimer() {
        val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
        val lock = wakeLock ?: pm.newWakeLock(
            PowerManager.PARTIAL_WAKE_LOCK,
            WAKELOCK_TAG,
        ).apply {
            setReferenceCounted(false)
            wakeLock = this
        }
        if (!lock.isHeld) {
            lock.acquire(IDLE_WAKELOCK_TIMEOUT_MS)
        }
        idleWakeLockReleaseJob?.cancel()
        idleWakeLockReleaseJob = serviceScope.launch {
            delay(IDLE_WAKELOCK_TIMEOUT_MS)
            releaseWakeLock()
        }
    }

    private fun releaseWakeLock() {
        idleWakeLockReleaseJob?.cancel()
        idleWakeLockReleaseJob = null
        wakeLock?.let { lock ->
            if (lock.isHeld) {
                runCatching { lock.release() }
            }
        }
    }

    private fun ensureNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager ?: return
            val channel = NotificationChannel(
                CHANNEL_ID,
                getString(R.string.notification_channel_core_name),
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = getString(R.string.notification_channel_core_desc)
                setShowBadge(false)
                setSound(null, null)
                enableVibration(false)
                lockscreenVisibility = Notification.VISIBILITY_SECRET
            }
            nm.createNotificationChannel(channel)
        }
    }

    private fun startForegroundInternal(): Boolean {
        return runCatching {
            val notification = buildNotification()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                ServiceCompat.startForeground(
                    this,
                    NOTIFICATION_ID,
                    notification,
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC,
                )
            } else {
                startForeground(NOTIFICATION_ID, notification)
            }
            true
        }.onFailure { err ->
            Log.w(LOG_TAG, "Unable to promote CoreForegroundService to foreground: ${err.javaClass.simpleName}")
        }.getOrDefault(false)
    }

    private fun buildNotification(): Notification {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val openPending = PendingIntent.getActivity(
            this,
            REQ_OPEN,
            openIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        val stopIntent = Intent(this, CoreForegroundService::class.java).apply {
            action = ACTION_STOP
        }
        val stopPending = PendingIntent.getService(
            this,
            REQ_STOP,
            stopIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_core_notification)
            .setContentTitle(getString(R.string.notification_core_title))
            .setContentText(getString(R.string.notification_core_text))
            .setOngoing(true)
            .setSilent(true)
            .setShowWhen(false)
            .setLocalOnly(true)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .setVisibility(NotificationCompat.VISIBILITY_SECRET)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_DEFERRED)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setContentIntent(openPending)
            .addAction(
                0,
                getString(R.string.notification_core_action_stop),
                stopPending,
            )
            .build()
    }

    companion object {
        const val CHANNEL_ID: String = "androidcode_core_runtime"
        const val NOTIFICATION_ID: Int = 1001
        const val RUN_DIR_NAME: String = "run"
        const val SOCKET_FILE_NAME: String = "core.sock"

        val ACTION_START: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_START"
        val ACTION_STOP: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_STOP"
        val ACTION_PUSH_SECRET: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_PUSH_SECRET"
        val ACTION_DELETE_SECRET: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_DELETE_SECRET"
        val ACTION_HEARTBEAT: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_HEARTBEAT"
        val ACTION_AUTOMATION_TICK: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_AUTOMATION_TICK"
        val ACTION_UI_VISIBILITY_CHANGED: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_UI_VISIBILITY_CHANGED"
        val ACTION_SYNC_NOTIFICATION_PREFS: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_SYNC_NOTIFICATION_PREFS"
        val ACTION_RESPOND_INTERACTION: String = "${BuildConfig.APPLICATION_ID}.core.ACTION_RESPOND_INTERACTION"
        const val EXTRA_CREDENTIAL_REF: String = "credential_ref"
        val EXTRA_AUTOMATION_JOB_ID: String = AutomationWorkScheduler.EXTRA_AUTOMATION_JOB_ID
        const val EXTRA_UI_VISIBLE: String = "ui_visible"
        const val EXTRA_TASK_NOTIFICATIONS_ENABLED: String = "task_notifications_enabled"
        const val EXTRA_NOTIFICATION_SOUND_ENABLED: String = "notification_sound_enabled"
        const val EXTRA_FLOATING_POPUP_ENABLED: String = "floating_popup_enabled"
        const val EXTRA_FLOATING_POPUP_ONLY_WHEN_ACTIVE: String = "floating_popup_only_when_active"
        const val EXTRA_REQUIRE_FOREGROUND: String = "require_foreground"

        private const val LOG_TAG: String = "CoreForegroundService"
        private const val REQ_OPEN: Int = 10
        private const val REQ_STOP: Int = 11
        private val WAKELOCK_TAG: String = "${BuildConfig.APPLICATION_ID}:CoreRuntimeWakeLock"
        private const val IDLE_WAKELOCK_TIMEOUT_MS: Long = 15L * 60L * 1000L

        /**
         * Starts `:core` from a visible foreground UI without requiring FGS promotion to succeed.
         * Uses `startService` first so Android 15's 6-hour `dataSync` FGS quota can never lock out
         * a user actively using the app; falls back to `startForegroundService` if needed.
         */
        fun startForForegroundUi(context: Context): Boolean {
            val nonFgsIntent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_REQUIRE_FOREGROUND, false)
            }
            val startedDirectly = runCatching {
                context.startService(nonFgsIntent)
                true
            }.getOrDefault(false)
            if (startedDirectly) return true
            return start(context)
        }

        /**
         * Binds `:ui` to `:core` with `BIND_AUTO_CREATE`, keeping the native engine alive at
         * foreground importance while `MainActivity` is visible even when `dataSync` FGS quota is spent.
         */
        fun bindFromUi(context: Context, connection: ServiceConnection): Boolean {
            val intent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_REQUIRE_FOREGROUND, false)
            }
            return runCatching {
                context.bindService(intent, connection, Context.BIND_AUTO_CREATE)
            }.onFailure { err ->
                Log.w(LOG_TAG, "CoreForegroundService.bindFromUi failed: ${err.javaClass.simpleName}")
            }.getOrDefault(false)
        }

        fun start(context: Context): Boolean {
            val intent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_START
                putExtra(EXTRA_REQUIRE_FOREGROUND, true)
            }
            return runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
                true
            }.onFailure { err ->
                Log.w(LOG_TAG, "CoreForegroundService.start deferred: ${err.javaClass.simpleName}")
            }.getOrDefault(false)
        }

        fun notifySecretUpdated(context: Context, credentialRef: String) {
            val intent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_PUSH_SECRET
                putExtra(EXTRA_CREDENTIAL_REF, credentialRef)
                putExtra(EXTRA_REQUIRE_FOREGROUND, false)
            }
            val ok = runCatching { context.startService(intent); true }.getOrDefault(false)
            if (!ok) {
                intent.putExtra(EXTRA_REQUIRE_FOREGROUND, true)
                runCatching {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        context.startForegroundService(intent)
                    } else {
                        context.startService(intent)
                    }
                }
            }
        }

        fun notifySecretDeleted(context: Context, credentialRef: String) {
            val intent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_DELETE_SECRET
                putExtra(EXTRA_CREDENTIAL_REF, credentialRef)
                putExtra(EXTRA_REQUIRE_FOREGROUND, false)
            }
            val ok = runCatching { context.startService(intent); true }.getOrDefault(false)
            if (!ok) {
                intent.putExtra(EXTRA_REQUIRE_FOREGROUND, true)
                runCatching {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        context.startForegroundService(intent)
                    } else {
                        context.startService(intent)
                    }
                }
            }
        }

        fun notifyAutomationTick(context: Context, jobId: String? = null): Boolean {
            val intent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_AUTOMATION_TICK
                if (!jobId.isNullOrBlank()) {
                    putExtra(EXTRA_AUTOMATION_JOB_ID, jobId)
                }
            }
            return runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
                true
            }.getOrDefault(false)
        }

        fun notifyUiVisibility(context: Context, visible: Boolean) {
            val intent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_UI_VISIBILITY_CHANGED
                putExtra(EXTRA_UI_VISIBLE, visible)
                putExtra(EXTRA_REQUIRE_FOREGROUND, false)
            }
            runCatching { context.startService(intent) }
        }

        fun syncNotificationPrefs(context: Context, prefs: CrossProcessNotificationPrefs) {
            AgentNotificationCenter.writePersistedPrefs(context, prefs)
            val intent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_SYNC_NOTIFICATION_PREFS
                putExtra(EXTRA_TASK_NOTIFICATIONS_ENABLED, prefs.taskNotificationsEnabled)
                putExtra(EXTRA_NOTIFICATION_SOUND_ENABLED, prefs.notificationSoundEnabled)
                putExtra(EXTRA_FLOATING_POPUP_ENABLED, prefs.floatingPopupEnabled)
                putExtra(EXTRA_FLOATING_POPUP_ONLY_WHEN_ACTIVE, prefs.floatingPopupOnlyWhenActive)
                putExtra(EXTRA_REQUIRE_FOREGROUND, false)
            }
            runCatching { context.startService(intent) }
        }

        fun respondInteraction(
            context: Context,
            sessionId: String,
            interactionId: String,
            kind: String,
            optionId: String,
            freeText: String,
        ) {
            val intent = Intent(context, CoreForegroundService::class.java).apply {
                action = ACTION_RESPOND_INTERACTION
                putExtra(AgentNotificationCenter.EXTRA_SESSION_ID, sessionId)
                putExtra(AgentNotificationCenter.EXTRA_INTERACTION_ID, interactionId)
                putExtra(AgentNotificationCenter.EXTRA_INTERACTION_KIND, kind)
                putExtra(AgentNotificationCenter.EXTRA_OPTION_ID, optionId)
                putExtra(AgentNotificationCenter.EXTRA_FREE_TEXT, freeText)
            }
            runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            }
        }

        fun socketFile(context: Context): File =
            File(File(context.filesDir, RUN_DIR_NAME), SOCKET_FILE_NAME)
    }
}
