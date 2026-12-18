package dev.androidcode.app.core

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings
import android.system.Os
import androidx.core.app.NotificationCompat
import androidx.core.app.RemoteInput
import androidx.core.content.ContextCompat
import dev.androidcode.app.MainActivity
import dev.androidcode.app.R
import java.io.File

/**
 * Renders live, schema-driven Android Heads-up Notifications from `:core` (`CoreForegroundService`)
 * whenever an Agent requests permission, asks a user question, awaits plan approval, or completes/
 * fails a turn while the user is in another app (e.g. TikTok).
 */
class AgentNotificationCenter(
    private val context: Context,
) {
    private val notificationManager: NotificationManager?
        get() = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager

    @Volatile
    private var uiVisible: Boolean = true

    @Volatile
    private var prefs: CrossProcessNotificationPrefs = readPersistedPrefs(context)

    fun setUiVisible(visible: Boolean) {
        uiVisible = visible
    }

    fun isUiVisible(): Boolean = uiVisible

    fun updatePrefs(next: CrossProcessNotificationPrefs) {
        prefs = next
        writePersistedPrefs(context, next)
    }

    fun currentPrefs(): CrossProcessNotificationPrefs = prefs

    fun ensureChannels() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val nm = notificationManager ?: return

        val interactions = NotificationChannel(
            CHANNEL_INTERACTIONS,
            context.getString(R.string.notification_channel_interactions_name),
            NotificationManager.IMPORTANCE_HIGH,
        ).apply {
            description = context.getString(R.string.notification_channel_interactions_desc)
            enableVibration(true)
            setShowBadge(true)
            lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        }

        val updates = NotificationChannel(
            CHANNEL_UPDATES,
            context.getString(R.string.notification_channel_updates_name),
            NotificationManager.IMPORTANCE_HIGH,
        ).apply {
            description = context.getString(R.string.notification_channel_updates_desc)
            enableVibration(true)
            setShowBadge(true)
            lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        }

        nm.createNotificationChannel(interactions)
        nm.createNotificationChannel(updates)
    }

    fun handleEvent(event: CoreNotificationEventPayload) {
        when (event) {
            is CoreNotificationEventPayload.InteractionRequested -> {
                if (!canPostNotifications() || !prefs.taskNotificationsEnabled) return
                if (uiVisible) return
                postInteractionNotification(event)
            }
            is CoreNotificationEventPayload.InteractionResolved -> {
                cancelNotification(AgentNotificationPlanner.interactionNotificationId(event.interactionId))
            }
            is CoreNotificationEventPayload.TaskCompleted -> {
                if (!canPostNotifications() || !prefs.taskNotificationsEnabled) return
                if (uiVisible) return
                postTerminalNotification(
                    sessionId = event.sessionId,
                    title = context.getString(R.string.notification_agent_completed_title),
                    body = event.summary.ifBlank {
                        event.sessionTitle.ifBlank { context.getString(R.string.notification_agent_completed_body) }
                    },
                    subText = event.workspaceName.ifBlank { null },
                )
            }
            is CoreNotificationEventPayload.TaskFailed -> {
                if (!canPostNotifications() || !prefs.taskNotificationsEnabled) return
                if (uiVisible) return
                postTerminalNotification(
                    sessionId = event.sessionId,
                    title = context.getString(R.string.notification_agent_failed_title),
                    body = event.summary.ifBlank {
                        event.sessionTitle.ifBlank { context.getString(R.string.notification_agent_failed_body) }
                    },
                    subText = event.workspaceName.ifBlank { null },
                )
            }
            is CoreNotificationEventPayload.ActiveSessionsChanged -> {
                val snapshot = AgentActivitySnapshot(
                    activeCount = event.activeCount,
                    pendingInteractionCount = event.pendingInteractionCount,
                )
                writePersistedActivity(context, snapshot)
                runCatching {
                    val intent = Intent(ACTION_AGENT_ACTIVITY_CHANGED)
                        .setPackage(context.packageName)
                        .putExtra(EXTRA_ACTIVE_COUNT, snapshot.activeCount)
                        .putExtra(EXTRA_PENDING_COUNT, snapshot.pendingInteractionCount)
                    context.sendBroadcast(intent)
                }
            }
        }
    }

    fun cancelNotification(notificationId: Int) {
        runCatching { notificationManager?.cancel(notificationId) }
    }

    private fun postInteractionNotification(event: CoreNotificationEventPayload.InteractionRequested) {
        ensureChannels()
        val labels = NotificationActionLabels(
            reply = context.getString(R.string.notification_action_reply),
            replyOther = context.getString(R.string.notification_action_reply_other),
            replyHint = context.getString(R.string.notification_action_reply_hint),
            openPopup = context.getString(R.string.notification_action_open_popup),
            openPopupToAnswer = context.getString(R.string.notification_action_open_popup_answer),
        )
        val plan = AgentNotificationPlanner.planInteractionNotification(event, labels)

        val builder = NotificationCompat.Builder(context, CHANNEL_INTERACTIONS)
            .setSmallIcon(R.drawable.ic_core_notification)
            .setContentTitle(plan.title)
            .setContentText(plan.body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(plan.body))
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setDefaults(if (prefs.notificationSoundEnabled) NotificationCompat.DEFAULT_ALL else NotificationCompat.DEFAULT_VIBRATE)
            .setSilent(!prefs.notificationSoundEnabled)
            .setAutoCancel(true)
            .setOnlyAlertOnce(false)
            .setContentIntent(buildOpenTargetPendingIntent(event.sessionId, plan.notificationId, requestSalt = 0))

        if (!plan.subText.isNullOrBlank()) {
            builder.setSubText(plan.subText)
        }
        resolveBotNotificationGroup(event.sessionId)?.let { groupKey ->
            builder.setGroup(groupKey)
        }

        plan.actions.forEachIndexed { idx, spec ->
            val reqCode = (plan.notificationId * 13) + idx + 1
            when (spec) {
                is NotificationActionSpec.OptionButton -> {
                    val intent = Intent(context, AgentNotificationActionReceiver::class.java).apply {
                        action = AgentNotificationActionReceiver.ACTION_OPTION_SELECTED
                        putExtra(EXTRA_SESSION_ID, event.sessionId)
                        putExtra(EXTRA_INTERACTION_ID, event.interactionId)
                        putExtra(EXTRA_INTERACTION_KIND, event.kind)
                        putExtra(EXTRA_OPTION_ID, spec.optionId)
                        putExtra(EXTRA_NOTIFICATION_ID, plan.notificationId)
                    }
                    val pi = PendingIntent.getBroadcast(
                        context,
                        reqCode,
                        intent,
                        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                    )
                    builder.addAction(NotificationCompat.Action.Builder(0, spec.label, pi).build())
                }
                is NotificationActionSpec.DirectReply -> {
                    val remoteInput = RemoteInput.Builder(KEY_DIRECT_REPLY)
                        .setLabel(spec.hint)
                        .build()
                    val intent = Intent(context, AgentNotificationActionReceiver::class.java).apply {
                        action = AgentNotificationActionReceiver.ACTION_DIRECT_REPLY
                        putExtra(EXTRA_SESSION_ID, event.sessionId)
                        putExtra(EXTRA_INTERACTION_ID, event.interactionId)
                        putExtra(EXTRA_INTERACTION_KIND, event.kind)
                        putExtra(EXTRA_NOTIFICATION_ID, plan.notificationId)
                    }
                    val mutableFlag = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                        PendingIntent.FLAG_MUTABLE
                    } else {
                        0
                    }
                    val pi = PendingIntent.getBroadcast(
                        context,
                        reqCode,
                        intent,
                        PendingIntent.FLAG_UPDATE_CURRENT or mutableFlag,
                    )
                    val action = NotificationCompat.Action.Builder(0, spec.label, pi)
                        .addRemoteInput(remoteInput)
                        .setAllowGeneratedReplies(false)
                        .build()
                    builder.addAction(action)
                }
                is NotificationActionSpec.OpenPopup -> {
                    val pi = buildOpenTargetPendingIntent(
                        sessionId = event.sessionId,
                        notificationId = plan.notificationId,
                        requestSalt = idx + 7,
                    )
                    builder.addAction(NotificationCompat.Action.Builder(0, spec.label, pi).build())
                }
            }
        }

        runCatching {
            notificationManager?.notify(plan.notificationId, builder.build())
        }
    }

    private fun postTerminalNotification(
        sessionId: String,
        title: String,
        body: String,
        subText: String?,
    ) {
        ensureChannels()
        val notifId = AgentNotificationPlanner.terminalNotificationId(sessionId)
        val builder = NotificationCompat.Builder(context, CHANNEL_UPDATES)
            .setSmallIcon(R.drawable.ic_core_notification)
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(body))
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setDefaults(if (prefs.notificationSoundEnabled) NotificationCompat.DEFAULT_ALL else NotificationCompat.DEFAULT_VIBRATE)
            .setSilent(!prefs.notificationSoundEnabled)
            .setAutoCancel(true)
            .setContentIntent(buildOpenTargetPendingIntent(sessionId, notifId, requestSalt = 21))

        if (!subText.isNullOrBlank()) {
            builder.setSubText(subText)
        }
        resolveBotNotificationGroup(sessionId)?.let { groupKey ->
            builder.setGroup(groupKey)
        }
        runCatching {
            notificationManager?.notify(notifId, builder.build())
        }
    }

    /**
     * Groups notifications per Bot when [sessionId] carries a `bot:<key>` prefix
     * so mobile alerts stack cleanly per Bot instead of mixing with IDE turns.
     */
    internal fun resolveBotNotificationGroup(sessionId: String): String? {
        if (!sessionId.startsWith("bot:", ignoreCase = true)) return null
        val key = sessionId.substringAfter(':').trim()
            .replace(Regex("[^A-Za-z0-9_-]"), "_")
            .take(48)
        return if (key.isNotEmpty()) "androidcode_bot_$key" else null
    }

    /**
     * When Floating Mini Popup is enabled and overlay permission is granted, routes taps through
     * `AgentNotificationActionReceiver` (`ACTION_OPEN_POPUP`) so the mini popup opens over TikTok
     * WITHOUT launching an Activity (which would pause TikTok playback). Otherwise launches
     * `MainActivity` cleanly with zero trampoline violations on Android 12+.
     */
    private fun buildOpenTargetPendingIntent(
        sessionId: String,
        notificationId: Int,
        requestSalt: Int,
    ): PendingIntent {
        val reqCode = (notificationId * 17) + requestSalt
        val canUseFloatingPopup = prefs.floatingPopupEnabled && canDrawOverlays(context)
        return if (canUseFloatingPopup) {
            val intent = Intent(context, AgentNotificationActionReceiver::class.java).apply {
                action = AgentNotificationActionReceiver.ACTION_OPEN_POPUP
                putExtra(EXTRA_SESSION_ID, sessionId)
                putExtra(EXTRA_NOTIFICATION_ID, notificationId)
            }
            PendingIntent.getBroadcast(
                context,
                reqCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        } else {
            val intent = Intent(context, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
                if (sessionId.isNotBlank()) {
                    putExtra(EXTRA_SESSION_ID, sessionId)
                }
            }
            PendingIntent.getActivity(
                context,
                reqCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
        }
    }

    private fun canPostNotifications(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return true
        return ContextCompat.checkSelfPermission(
            context,
            Manifest.permission.POST_NOTIFICATIONS,
        ) == PackageManager.PERMISSION_GRANTED
    }

    companion object {
        const val CHANNEL_INTERACTIONS: String = "androidcode_agent_interactions"
        const val CHANNEL_UPDATES: String = "androidcode_agent_updates"
        const val KEY_DIRECT_REPLY: String = "androidcode_direct_reply"

        const val EXTRA_SESSION_ID: String = "androidcode_session_id"
        const val EXTRA_INTERACTION_ID: String = "androidcode_interaction_id"
        const val EXTRA_INTERACTION_KIND: String = "androidcode_interaction_kind"
        const val EXTRA_OPTION_ID: String = "androidcode_option_id"
        const val EXTRA_FREE_TEXT: String = "androidcode_free_text"
        const val EXTRA_NOTIFICATION_ID: String = "androidcode_notification_id"

        val ACTION_AGENT_ACTIVITY_CHANGED: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.core.ACTION_AGENT_ACTIVITY_CHANGED"
        const val EXTRA_ACTIVE_COUNT: String = "active_count"
        const val EXTRA_PENDING_COUNT: String = "pending_count"

        private const val PREFS_FILE_NAME: String = "notification-prefs.json"
        private const val ACTIVITY_FILE_NAME: String = "agent-activity.json"

        fun canDrawOverlays(context: Context): Boolean =
            Build.VERSION.SDK_INT < Build.VERSION_CODES.M || Settings.canDrawOverlays(context)

        fun writePersistedPrefs(context: Context, prefs: CrossProcessNotificationPrefs) {
            writeOwnerOnlyJson(
                context = context,
                fileName = PREFS_FILE_NAME,
                content = AgentNotificationPlanner.serializePrefsJson(prefs),
            )
        }

        fun readPersistedPrefs(context: Context): CrossProcessNotificationPrefs {
            val file = File(CoreProcessManager.runDir(context), PREFS_FILE_NAME)
            val raw = runCatching { if (file.isFile) file.readText(Charsets.UTF_8) else null }.getOrNull()
            return AgentNotificationPlanner.parsePrefsJson(raw)
        }

        fun writePersistedActivity(context: Context, snapshot: AgentActivitySnapshot) {
            writeOwnerOnlyJson(
                context = context,
                fileName = ACTIVITY_FILE_NAME,
                content = AgentNotificationPlanner.serializeActivityJson(snapshot),
            )
        }

        fun readPersistedActivity(context: Context): AgentActivitySnapshot {
            val file = File(CoreProcessManager.runDir(context), ACTIVITY_FILE_NAME)
            val raw = runCatching { if (file.isFile) file.readText(Charsets.UTF_8) else null }.getOrNull()
            return AgentNotificationPlanner.parseActivityJson(raw)
        }

        private fun writeOwnerOnlyJson(context: Context, fileName: String, content: String) {
            runCatching {
                val dir = CoreProcessManager.runDir(context)
                if (!dir.exists()) dir.mkdirs()
                runCatching { Os.chmod(dir.absolutePath, 0x1C0) } // 0700
                val tmp = File(dir, "$fileName.tmp")
                val target = File(dir, fileName)
                tmp.writeText(content, Charsets.UTF_8)
                runCatching { Os.chmod(tmp.absolutePath, 0x180) } // 0600
                if (!tmp.renameTo(target)) {
                    target.writeText(content, Charsets.UTF_8)
                    runCatching { Os.chmod(target.absolutePath, 0x180) }
                    tmp.delete()
                }
            }
        }
    }
}
