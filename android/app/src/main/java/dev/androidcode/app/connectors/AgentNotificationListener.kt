package dev.androidcode.app.connectors

import android.app.Notification
import android.app.RemoteInput
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSessionManager
import android.media.session.PlaybackState
import android.os.Bundle
import android.provider.Settings
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.CopyOnWriteArrayList

/**
 * Runs in `:core` process (matching [dev.androidcode.app.core.CoreForegroundService]) so
 * [DeviceConnectorHost] can query recent non-OTP notifications, reply via `RemoteInput`
 * (Zalo / Messenger / Telegram / SMS), and control active [MediaSessionManager] players
 * directly in memory with zero extra IPC.
 */
class AgentNotificationListener : NotificationListenerService() {

    data class CapturedNotification(
        val key: String,
        val packageName: String,
        val title: String,
        val text: String,
        val postedAtMs: Long,
        val canReply: Boolean,
        val replyAction: Notification.Action?,
        val replyRemoteInput: RemoteInput?,
    )

    override fun onListenerConnected() {
        super.onListenerConnected()
        instance = this
        // Hydrate currently active non-OTP notifications
        runCatching {
            activeNotifications?.forEach { ingest(it) }
        }
    }

    override fun onListenerDisconnected() {
        super.onListenerDisconnected()
        if (instance === this) {
            instance = null
        }
    }

    override fun onNotificationPosted(sbn: StatusBarNotification?) {
        if (sbn == null) return
        ingest(sbn)
    }

    override fun onNotificationRemoved(sbn: StatusBarNotification?) {
        if (sbn == null) return
        recentBuffer.removeAll { it.key == sbn.key }
    }

    private fun ingest(sbn: StatusBarNotification) {
        val pkg = sbn.packageName ?: return
        // Skip our own app notifications and hard-denied banking/password/OTP apps
        if (pkg == packageName || OtpFilter.isHardDeniedPackage(pkg)) return

        val extras = sbn.notification?.extras ?: return
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString()?.trim().orEmpty()
        val text = (extras.getCharSequence(Notification.EXTRA_BIG_TEXT)
            ?: extras.getCharSequence(Notification.EXTRA_TEXT))
            ?.toString()
            ?.trim()
            .orEmpty()
        if (title.isEmpty() && text.isEmpty()) return

        // Hard OTP / 2FA filter: never store or expose verification codes
        if (OtpFilter.containsOtpOrSecurityCode(title, text)) return

        var replyAction: Notification.Action? = null
        var replyInput: RemoteInput? = null
        sbn.notification.actions?.forEach { action ->
            val ri = action.remoteInputs?.firstOrNull()
            if (ri != null && replyAction == null) {
                replyAction = action
                replyInput = ri
            }
        }

        val item = CapturedNotification(
            key = sbn.key,
            packageName = pkg,
            title = title.take(160),
            text = text.take(500),
            postedAtMs = sbn.postTime,
            canReply = replyAction != null && replyInput != null,
            replyAction = replyAction,
            replyRemoteInput = replyInput,
        )
        recentBuffer.removeAll { it.key == sbn.key }
        recentBuffer.add(0, item)
        while (recentBuffer.size > MAX_BUFFER_ITEMS) {
            recentBuffer.removeAt(recentBuffer.size - 1)
        }
    }

    companion object {
        private const val MAX_BUFFER_ITEMS = 100

        @Volatile
        private var instance: AgentNotificationListener? = null
        @Volatile
        private var frozenUntilMs: Long = 0L
        private val recentBuffer = CopyOnWriteArrayList<CapturedNotification>()

        /** FX-G6 (RT-29h): Freeze ALL notification reads for 10 minutes after a payment card fill. */
        fun freezeReadsForDuration(durationMs: Long = 10L * 60L * 1000L) {
            val target = System.currentTimeMillis() + durationMs.coerceIn(60_000L, 60L * 60L * 1000L)
            if (target > frozenUntilMs) {
                frozenUntilMs = target
            }
        }

        fun isReadFrozen(): Boolean = System.currentTimeMillis() < frozenUntilMs

        fun isPermissionGranted(context: Context): Boolean {
            val flat = Settings.Secure.getString(
                context.contentResolver,
                "enabled_notification_listeners",
            ).orEmpty()
            return flat.contains(context.packageName)
        }

        fun listRecentJson(packageFilter: String?, limit: Int): String {
            if (isReadFrozen()) {
                return JSONObject()
                    .put("count", 0)
                    .put("frozen", true)
                    .put("reason", "notification_freeze_active")
                    .put("otpFilterActive", true)
                    .put("notifications", JSONArray())
                    .toString()
            }
            val filter = packageFilter?.trim()?.lowercase().orEmpty()
            val clamped = limit.coerceIn(1, 50)
            val arr = JSONArray()
            for (item in recentBuffer) {
                if (filter.isNotEmpty() && !item.packageName.lowercase().contains(filter)) {
                    continue
                }
                arr.put(
                    JSONObject()
                        .put("key", item.key)
                        .put("packageName", item.packageName)
                        .put("title", item.title)
                        .put("text", item.text)
                        .put("postedAtMs", item.postedAtMs)
                        .put("canReply", item.canReply),
                )
                if (arr.length() >= clamped) break
            }
            return JSONObject()
                .put("count", arr.length())
                .put("otpFilterActive", true)
                .put("notifications", arr)
                .toString()
        }

        fun replyToNotification(context: Context, key: String, replyText: String): Result<String> {
            val target = recentBuffer.firstOrNull { it.key == key }
                ?: return Result.failure(IllegalStateException("Notification '$key' not found or dismissed"))
            val action = target.replyAction
            val ri = target.replyRemoteInput
            if (action == null || ri == null || action.actionIntent == null) {
                return Result.failure(IllegalStateException("Notification '${target.packageName}' does not support direct reply"))
            }
            return runCatching {
                val fillIn = Intent()
                val bundle = Bundle().apply {
                    putCharSequence(ri.resultKey, replyText)
                }
                RemoteInput.addResultsToIntent(arrayOf(ri), fillIn, bundle)
                action.actionIntent.send(context, 0, fillIn)
                JSONObject()
                    .put("replied", true)
                    .put("packageName", target.packageName)
                    .put("key", key)
                    .toString()
            }
        }

        private fun activeControllers(context: Context): List<MediaController> {
            val mgr = context.getSystemService(Context.MEDIA_SESSION_SERVICE) as? MediaSessionManager
                ?: return emptyList()
            val component = ComponentName(context, AgentNotificationListener::class.java)
            return runCatching { mgr.getActiveSessions(component) }.getOrDefault(emptyList())
        }

        fun mediaStatusJson(context: Context): String {
            val controllers = activeControllers(context)
            val arr = JSONArray()
            for (c in controllers) {
                val meta = c.metadata
                val state = c.playbackState
                arr.put(
                    JSONObject()
                        .put("packageName", c.packageName)
                        .put("title", meta?.getString(MediaMetadata.METADATA_KEY_TITLE).orEmpty())
                        .put("artist", meta?.getString(MediaMetadata.METADATA_KEY_ARTIST).orEmpty())
                        .put("album", meta?.getString(MediaMetadata.METADATA_KEY_ALBUM).orEmpty())
                        .put("state", playbackStateName(state?.state ?: PlaybackState.STATE_NONE)),
                )
            }
            return JSONObject()
                .put("activeCount", arr.length())
                .put("sessions", arr)
                .toString()
        }

        fun controlMedia(context: Context, action: String): Result<String> {
            val controller = activeControllers(context).firstOrNull()
                ?: return Result.failure(IllegalStateException("No active Android media session found"))
            val controls = controller.transportControls
            val normalized = action.trim().lowercase()
            when (normalized) {
                "play" -> controls.play()
                "pause" -> controls.pause()
                "play_pause" -> {
                    val st = controller.playbackState?.state
                    if (st == PlaybackState.STATE_PLAYING) controls.pause() else controls.play()
                }
                "next" -> controls.skipToNext()
                "previous" -> controls.skipToPrevious()
                "stop" -> controls.stop()
                else -> return Result.failure(IllegalArgumentException("Unsupported media action: $action"))
            }
            return Result.success(
                JSONObject()
                    .put("ok", true)
                    .put("packageName", controller.packageName)
                    .put("action", normalized)
                    .toString(),
            )
        }

        private fun playbackStateName(state: Int): String = when (state) {
            PlaybackState.STATE_PLAYING -> "playing"
            PlaybackState.STATE_PAUSED -> "paused"
            PlaybackState.STATE_BUFFERING -> "buffering"
            PlaybackState.STATE_STOPPED -> "stopped"
            else -> "idle"
        }
    }
}
