package dev.androidcode.app

import android.app.Application
import android.os.Build
import dev.androidcode.app.core.AutomationRuleStore
import dev.androidcode.app.core.AutomationWorkScheduler
import dev.androidcode.app.data.preferences.AppPreferences
import dev.androidcode.app.overlay.AppForegroundTracker

class AndroidCodeApplication : Application() {

    private var foregroundTracker: AppForegroundTracker? = null

    override fun onCreate() {
        super.onCreate()
        if (isMainProcess()) {
            AutomationWorkScheduler.ensureNotificationChannel(this)
            foregroundTracker = AppForegroundTracker(this).also { it.register() }
            val prefs = AppPreferences(this)
            val hasPersistedRules = runCatching {
                AutomationRuleStore(this).listRules().any { it.enabled && !it.paused }
            }.getOrDefault(false)
            if (prefs.isAutomationsEnabled() || hasPersistedRules) {
                AutomationWorkScheduler.schedulePeriodicTick(
                    context = this,
                    intervalMinutes = prefs.getAutomationIntervalMinutes(),
                )
            }
        }
    }

    private fun isMainProcess(): Boolean {
        val currentProcess = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            runCatching { getProcessName() }.getOrNull()
        } else {
            null
        }
        return currentProcess.isNullOrBlank() || currentProcess == packageName
    }
}
