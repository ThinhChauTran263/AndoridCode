package dev.androidcode.app.data.preferences

import android.content.Context
import android.content.SharedPreferences
import dev.androidcode.app.core.AutomationWorkScheduler
import dev.androidcode.app.domain.model.PermissionAccessMode
import dev.androidcode.app.domain.model.ReasoningEffortValues
import java.util.UUID

enum class AppThemeMode(val prefValue: String) {
    DARK("dark"),
    LIGHT("light"),
    SYSTEM("system"),
    ;

    companion object {
        fun fromPref(value: String?): AppThemeMode =
            entries.firstOrNull { it.prefValue == value } ?: DARK
    }
}

enum class UiShellMode(val prefValue: String) {
    ZCODE_WEB("zcode_web"),
    ;

    companion object {
        /** Legacy `"native_compose"` values automatically coerce to [ZCODE_WEB]. */
        fun fromPref(value: String?): UiShellMode =
            entries.firstOrNull { it.prefValue == value } ?: ZCODE_WEB
    }
}

/**
 * Stores non-sensitive UI preferences (theme, shell mode, onboarding completion, language tag,
 * builtin plugin toggles, runtime backend preference, and random per-install device ID).
 * NEVER stores API keys, tokens, or secrets.
 */
class AppPreferences internal constructor(
    private val prefs: SharedPreferences,
) {
    constructor(context: Context) : this(
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE),
    )

    fun getThemeMode(): AppThemeMode = AppThemeMode.fromPref(prefs.getString(KEY_THEME, "dark"))

    fun setThemeMode(mode: AppThemeMode) {
        prefs.edit().putString(KEY_THEME, mode.prefValue).apply()
    }

    fun getUiShellMode(): UiShellMode =
        UiShellMode.fromPref(prefs.getString(KEY_UI_SHELL_MODE, UiShellMode.ZCODE_WEB.prefValue))

    fun setUiShellMode(mode: UiShellMode) {
        prefs.edit().putString(KEY_UI_SHELL_MODE, mode.prefValue).apply()
    }

    fun isOnboardingDismissed(): Boolean = prefs.getBoolean(KEY_ONBOARDING_DISMISSED, false)

    fun setOnboardingDismissed(dismissed: Boolean) {
        prefs.edit().putBoolean(KEY_ONBOARDING_DISMISSED, dismissed).apply()
    }

    fun getLanguageTag(): String = prefs.getString(KEY_LANGUAGE, "en") ?: "en"

    fun setLanguageTag(tag: String) {
        prefs.edit().putString(KEY_LANGUAGE, tag).apply()
    }

    fun getPermissionMode(): PermissionAccessMode =
        PermissionAccessMode.fromWire(prefs.getString(KEY_PERMISSION_MODE, PermissionAccessMode.ASK.wireValue))

    fun setPermissionMode(mode: PermissionAccessMode) {
        prefs.edit().putString(KEY_PERMISSION_MODE, mode.wireValue).apply()
    }

    fun getReasoningEffort(): String =
        ReasoningEffortValues.normalize(prefs.getString(KEY_REASONING_EFFORT, ReasoningEffortValues.DEFAULT))

    fun setReasoningEffort(effort: String) {
        prefs.edit().putString(KEY_REASONING_EFFORT, ReasoningEffortValues.normalize(effort)).apply()
    }

    fun getDisabledBuiltinPlugins(): Set<String> =
        prefs.getStringSet(KEY_DISABLED_BUILTIN_PLUGINS, emptySet())
            ?.mapNotNull { it?.trim()?.takeIf(String::isNotEmpty) }
            ?.toSet()
            ?: emptySet()

    fun setDisabledBuiltinPlugins(pluginIds: Set<String>) {
        val cleaned = pluginIds.mapNotNull { it.trim().takeIf(String::isNotEmpty) }.toSet()
        prefs.edit().putStringSet(KEY_DISABLED_BUILTIN_PLUGINS, cleaned).apply()
    }

    fun getPreferredRuntimeBackend(): String =
        prefs.getString(KEY_PREFERRED_RUNTIME_BACKEND, "")?.trim()?.lowercase().orEmpty()

    fun setPreferredRuntimeBackend(backendKind: String) {
        prefs.edit().putString(KEY_PREFERRED_RUNTIME_BACKEND, backendKind.trim().lowercase()).apply()
    }

    fun getOrCreateDeviceId(): String {
        val existing = prefs.getString(KEY_DEVICE_ID, null)?.trim()
        if (!existing.isNullOrEmpty()) return existing
        val generated = "androidcode-${UUID.randomUUID()}"
        prefs.edit().putString(KEY_DEVICE_ID, generated).apply()
        return generated
    }

    fun isAutomationsEnabled(): Boolean = prefs.getBoolean(KEY_AUTOMATIONS_ENABLED, false)

    fun setAutomationsEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_AUTOMATIONS_ENABLED, enabled).apply()
    }

    fun getAutomationIntervalMinutes(): Long =
        AutomationWorkScheduler.clampPeriodicIntervalMinutes(
            prefs.getLong(
                KEY_AUTOMATION_INTERVAL_MINUTES,
                AutomationWorkScheduler.DEFAULT_PERIODIC_INTERVAL_MINUTES,
            ),
        )

    fun setAutomationIntervalMinutes(intervalMinutes: Long) {
        val clamped = AutomationWorkScheduler.clampPeriodicIntervalMinutes(intervalMinutes)
        prefs.edit().putLong(KEY_AUTOMATION_INTERVAL_MINUTES, clamped).apply()
    }

    fun isFloatingPopupEnabled(): Boolean = prefs.getBoolean(KEY_FLOATING_POPUP_ENABLED, false)

    fun setFloatingPopupEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_FLOATING_POPUP_ENABLED, enabled).apply()
    }

    fun isFloatingPopupOnlyWhenActive(): Boolean =
        prefs.getBoolean(KEY_FLOATING_POPUP_ONLY_WHEN_ACTIVE, false)

    fun setFloatingPopupOnlyWhenActive(onlyWhenActive: Boolean) {
        prefs.edit().putBoolean(KEY_FLOATING_POPUP_ONLY_WHEN_ACTIVE, onlyWhenActive).apply()
    }

    fun isTaskNotificationsEnabled(): Boolean =
        prefs.getBoolean(KEY_TASK_NOTIFICATIONS_ENABLED, true)

    fun setTaskNotificationsEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_TASK_NOTIFICATIONS_ENABLED, enabled).apply()
    }

    fun isNotificationSoundEnabled(): Boolean =
        prefs.getBoolean(KEY_NOTIFICATION_SOUND_ENABLED, true)

    fun setNotificationSoundEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_NOTIFICATION_SOUND_ENABLED, enabled).apply()
    }

    fun getFloatingBubbleYFraction(): Float =
        prefs.getFloat(KEY_FLOATING_BUBBLE_Y_FRACTION, 0.28f).coerceIn(0.08f, 0.85f)

    fun setFloatingBubbleYFraction(fraction: Float) {
        prefs.edit().putFloat(KEY_FLOATING_BUBBLE_Y_FRACTION, fraction.coerceIn(0.08f, 0.85f)).apply()
    }

    fun isFloatingBubbleOnRight(): Boolean = prefs.getBoolean(KEY_FLOATING_BUBBLE_ON_RIGHT, true)

    fun setFloatingBubbleOnRight(onRight: Boolean) {
        prefs.edit().putBoolean(KEY_FLOATING_BUBBLE_ON_RIGHT, onRight).apply()
    }

    fun getFloatingPopupWidthFraction(): Float? =
        if (prefs.contains(KEY_FLOATING_POPUP_W_FRAC)) prefs.getFloat(KEY_FLOATING_POPUP_W_FRAC, 0f).takeIf { it > 0.1f } else null

    fun getFloatingPopupHeightFraction(): Float? =
        if (prefs.contains(KEY_FLOATING_POPUP_H_FRAC)) prefs.getFloat(KEY_FLOATING_POPUP_H_FRAC, 0f).takeIf { it > 0.1f } else null

    fun getFloatingPopupXFraction(): Float? =
        if (prefs.contains(KEY_FLOATING_POPUP_X_FRAC)) prefs.getFloat(KEY_FLOATING_POPUP_X_FRAC, 0f).coerceIn(0f, 0.95f) else null

    fun getFloatingPopupYFraction(): Float? =
        if (prefs.contains(KEY_FLOATING_POPUP_Y_FRAC)) prefs.getFloat(KEY_FLOATING_POPUP_Y_FRAC, 0f).coerceIn(0f, 0.95f) else null

    fun setFloatingPopupBoundsFractions(
        widthFraction: Float,
        heightFraction: Float,
        xFraction: Float,
        yFraction: Float,
    ) {
        prefs.edit()
            .putFloat(KEY_FLOATING_POPUP_W_FRAC, widthFraction.coerceIn(0.35f, 1.0f))
            .putFloat(KEY_FLOATING_POPUP_H_FRAC, heightFraction.coerceIn(0.20f, 1.0f))
            .putFloat(KEY_FLOATING_POPUP_X_FRAC, xFraction.coerceIn(0f, 0.95f))
            .putFloat(KEY_FLOATING_POPUP_Y_FRAC, yFraction.coerceIn(0f, 0.95f))
            .apply()
    }

    companion object {
        private const val PREFS_NAME = "androidcode_ui_prefs"
        private const val KEY_THEME = "theme_mode"
        private const val KEY_UI_SHELL_MODE = "ui_shell_mode"
        private const val KEY_ONBOARDING_DISMISSED = "onboarding_dismissed"
        private const val KEY_LANGUAGE = "language_tag"
        private const val KEY_PERMISSION_MODE = "permission_mode"
        private const val KEY_REASONING_EFFORT = "reasoning_effort"
        private const val KEY_DISABLED_BUILTIN_PLUGINS = "disabled_builtin_plugins"
        private const val KEY_PREFERRED_RUNTIME_BACKEND = "preferred_runtime_backend"
        private const val KEY_DEVICE_ID = "device_id"
        private const val KEY_AUTOMATIONS_ENABLED = "automations_enabled"
        private const val KEY_AUTOMATION_INTERVAL_MINUTES = "automation_interval_minutes"
        private const val KEY_FLOATING_POPUP_ENABLED = "floating_popup_enabled"
        private const val KEY_FLOATING_POPUP_ONLY_WHEN_ACTIVE = "floating_popup_only_when_active"
        private const val KEY_TASK_NOTIFICATIONS_ENABLED = "task_notifications_enabled"
        private const val KEY_NOTIFICATION_SOUND_ENABLED = "notification_sound_enabled"
        private const val KEY_FLOATING_BUBBLE_Y_FRACTION = "floating_bubble_y_fraction"
        private const val KEY_FLOATING_BUBBLE_ON_RIGHT = "floating_bubble_on_right"
        private const val KEY_FLOATING_POPUP_W_FRAC = "floating_popup_w_frac"
        private const val KEY_FLOATING_POPUP_H_FRAC = "floating_popup_h_frac"
        private const val KEY_FLOATING_POPUP_X_FRAC = "floating_popup_x_frac"
        private const val KEY_FLOATING_POPUP_Y_FRAC = "floating_popup_y_frac"
    }
}
