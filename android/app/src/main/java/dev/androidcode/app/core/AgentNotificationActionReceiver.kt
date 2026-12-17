package dev.androidcode.app.core

import android.app.NotificationManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.core.app.RemoteInput
import dev.androidcode.app.overlay.FloatingPopupService

/**
 * Handles direct notification action clicks (exact dynamic options from Rust), inline `RemoteInput`
 * replies, and non-pausing Floating Mini Popup expansion without launching an Activity trampoline.
 */
class AgentNotificationActionReceiver : BroadcastReceiver() {

    override fun onReceive(context: Context, intent: Intent?) {
        val action = intent?.action ?: return
        val sessionId = intent.getStringExtra(AgentNotificationCenter.EXTRA_SESSION_ID).orEmpty()
        val interactionId = intent.getStringExtra(AgentNotificationCenter.EXTRA_INTERACTION_ID).orEmpty()
        val kind = intent.getStringExtra(AgentNotificationCenter.EXTRA_INTERACTION_KIND).orEmpty()
        val notificationId = intent.getIntExtra(AgentNotificationCenter.EXTRA_NOTIFICATION_ID, -1)

        if (notificationId >= 0) {
            runCatching {
                val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                nm?.cancel(notificationId)
            }
        }

        when (action) {
            ACTION_OPTION_SELECTED -> {
                val optionId = intent.getStringExtra(AgentNotificationCenter.EXTRA_OPTION_ID).orEmpty()
                if (interactionId.isNotBlank()) {
                    CoreForegroundService.respondInteraction(
                        context = context,
                        sessionId = sessionId,
                        interactionId = interactionId,
                        kind = kind,
                        optionId = optionId,
                        freeText = "",
                    )
                }
            }
            ACTION_DIRECT_REPLY -> {
                val replyText = RemoteInput.getResultsFromIntent(intent)
                    ?.getCharSequence(AgentNotificationCenter.KEY_DIRECT_REPLY)
                    ?.toString()
                    ?.trim()
                    .orEmpty()
                if (interactionId.isNotBlank() && replyText.isNotEmpty()) {
                    CoreForegroundService.respondInteraction(
                        context = context,
                        sessionId = sessionId,
                        interactionId = interactionId,
                        kind = kind,
                        optionId = "",
                        freeText = replyText,
                    )
                }
            }
            ACTION_OPEN_POPUP -> {
                runCatching {
                    FloatingPopupService.openPopup(context, sessionId = sessionId.ifBlank { null })
                }.onFailure { err ->
                    Log.w(LOG_TAG, "Unable to expand floating popup from notification: ${err.message}")
                }
            }
        }
    }

    companion object {
        val ACTION_OPTION_SELECTED: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.core.ACTION_NOTIFICATION_OPTION"
        val ACTION_DIRECT_REPLY: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.core.ACTION_NOTIFICATION_REPLY"
        val ACTION_OPEN_POPUP: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.core.ACTION_NOTIFICATION_OPEN_POPUP"
        private const val LOG_TAG: String = "AgentNotifReceiver"
    }
}
