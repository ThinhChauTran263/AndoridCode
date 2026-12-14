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
    NATIVE_COMPOSE("native_compose"),
    ;

    companion object {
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
    }
}
