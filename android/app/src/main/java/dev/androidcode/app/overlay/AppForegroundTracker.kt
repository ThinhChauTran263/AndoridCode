package dev.androidcode.app.overlay

import android.app.Activity
import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Bundle
import androidx.core.content.ContextCompat
import dev.androidcode.app.core.AgentNotificationCenter
import dev.androidcode.app.core.CoreForegroundService
import dev.androidcode.app.data.preferences.AppPreferences

/**
 * Tracks `:ui` foreground vs background transitions (`MainActivity` minimized into multitasking
 * vs brought back to foreground) to coordinate [FloatingPopupService] and `:core` notification
 * suppression seamlessly.
 */
class AppForegroundTracker(
    private val app: Application,
) : Application.ActivityLifecycleCallbacks {

    private var startedActivities: Int = 0
    private var isChangingConfigurations: Boolean = false
    private val preferences = AppPreferences(app)

    fun register() {
        app.registerActivityLifecycleCallbacks(this)
        FloatingPopupService.syncAllPrefsToCore(app, preferences)

        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context?, intent: Intent?) {
                if (intent?.action != AgentNotificationCenter.ACTION_AGENT_ACTIVITY_CHANGED) return
                val activeCount = intent.getIntExtra(AgentNotificationCenter.EXTRA_ACTIVE_COUNT, 0)
                val pendingCount = intent.getIntExtra(AgentNotificationCenter.EXTRA_PENDING_COUNT, 0)
                // If user chose "Only when Agent is active" and a background task becomes active
                // while app is minimized, reveal the clean floating icon right away.
                if (startedActivities == 0 &&
                    preferences.isFloatingPopupEnabled() &&
                    preferences.isFloatingPopupOnlyWhenActive() &&
                    (activeCount > 0 || pendingCount > 0) &&
                    AgentNotificationCenter.canDrawOverlays(app)
                ) {
                    FloatingPopupService.showBubble(app)
                }
            }
        }
        runCatching {
            ContextCompat.registerReceiver(
                app,
                receiver,
                IntentFilter(AgentNotificationCenter.ACTION_AGENT_ACTIVITY_CHANGED),
                ContextCompat.RECEIVER_NOT_EXPORTED,
            )
        }
    }

    override fun onActivityStarted(activity: Activity) {
        val wasBackground = startedActivities == 0 && !isChangingConfigurations
        startedActivities += 1
        isChangingConfigurations = false
        if (wasBackground) {
            CoreForegroundService.notifyUiVisibility(app, visible = true)
            FloatingPopupService.hideAll(app)
        }
    }

    override fun onActivityStopped(activity: Activity) {
        isChangingConfigurations = activity.isChangingConfigurations
        startedActivities = (startedActivities - 1).coerceAtLeast(0)
        if (startedActivities == 0 && !isChangingConfigurations) {
            CoreForegroundService.notifyUiVisibility(app, visible = false)
            maybeShowFloatingIconOnBackground()
        }
    }

    private fun maybeShowFloatingIconOnBackground() {
        if (suppressNextBackgroundBubble) {
            suppressNextBackgroundBubble = false
            return
        }
        if (!preferences.isFloatingPopupEnabled()) return
        if (!AgentNotificationCenter.canDrawOverlays(app)) return
        if (preferences.isFloatingPopupOnlyWhenActive()) {
            val activity = AgentNotificationCenter.readPersistedActivity(app)
            if (!activity.hasActiveWork) return
        }
        FloatingPopupService.showBubble(app)
    }

    override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {}
    override fun onActivityResumed(activity: Activity) {
        suppressNextBackgroundBubble = false
    }
    override fun onActivityPaused(activity: Activity) {}
    override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
    override fun onActivityDestroyed(activity: Activity) {}

    companion object {
        @Volatile
        private var suppressNextBackgroundBubble: Boolean = false

        fun suppressNextBackgroundBubble() {
            suppressNextBackgroundBubble = true
        }
    }
}
