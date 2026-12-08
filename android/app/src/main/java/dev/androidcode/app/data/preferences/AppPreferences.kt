package dev.androidcode.app.data.preferences

import android.content.Context
import android.content.SharedPreferences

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

/**
 * Stores non-sensitive UI preferences (theme, onboarding completion, language tag).
 * NEVER stores API keys, tokens, or secrets.
 */
class AppPreferences(context: Context) {
    private val prefs: SharedPreferences =
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun getThemeMode(): AppThemeMode = AppThemeMode.fromPref(prefs.getString(KEY_THEME, "dark"))

    fun setThemeMode(mode: AppThemeMode) {
        prefs.edit().putString(KEY_THEME, mode.prefValue).apply()
    }

    fun isOnboardingDismissed(): Boolean = prefs.getBoolean(KEY_ONBOARDING_DISMISSED, false)

    fun setOnboardingDismissed(dismissed: Boolean) {
        prefs.edit().putBoolean(KEY_ONBOARDING_DISMISSED, dismissed).apply()
    }

    fun getLanguageTag(): String = prefs.getString(KEY_LANGUAGE, "en") ?: "en"

    fun setLanguageTag(tag: String) {
        prefs.edit().putString(KEY_LANGUAGE, tag).apply()
    }

    companion object {
        private const val PREFS_NAME = "androidcode_ui_prefs"
        private const val KEY_THEME = "theme_mode"
        private const val KEY_ONBOARDING_DISMISSED = "onboarding_dismissed"
        private const val KEY_LANGUAGE = "language_tag"
    }
}
