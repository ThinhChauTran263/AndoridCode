package dev.androidcode.app.core

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequest
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequest
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import dev.androidcode.app.MainActivity
import dev.androidcode.app.R
import dev.androidcode.app.domain.security.SecretMasker
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.util.Locale
import java.util.concurrent.TimeUnit

/**
 * Category of a user-configured background automation rule handled by [AutomationWorkScheduler].
 */
enum class AutomationRuleKind(val wireValue: String) {
    CRON("cron"),
    RRULE("rrule"),
    AUTO_NUDGE("autonudge"),
    PR_MONITOR("pr_monitor"),
    ;

    companion object {
        fun fromWire(raw: String?): AutomationRuleKind {
            val normalized = raw?.trim()?.lowercase(Locale.ROOT).orEmpty()
            return when (normalized) {
                "rrule" -> RRULE
                "autonudge", "auto_nudge", "nudge" -> AUTO_NUDGE
                "pr_monitor", "pr-monitor", "pr" -> PR_MONITOR
                else -> CRON
            }
        }

        fun inferFromJobId(jobId: String): AutomationRuleKind {
            val lower = jobId.lowercase(Locale.ROOT)
            return when {
                "nudge" in lower -> AUTO_NUDGE
                lower.startsWith("pr") ||
                    "pr-" in lower ||
                    "pr_" in lower ||
                    "pr:" in lower ||
                    "pull" in lower ||
                    "review" in lower -> PR_MONITOR
                "rrule" in lower -> RRULE
                else -> CRON
            }
        }
    }
}

/**
 * Persisted automation rule evaluated by [AutomationTickWorker] when scheduled jobs become due.
 */
data class ScheduledAutomationRule(
    val jobId: String,
    val title: String,
    val kind: AutomationRuleKind = AutomationRuleKind.CRON,
    val enabled: Boolean = true,
    val paused: Boolean = false,
    val nextRunAtMs: Long = 0L,
    val intervalSeconds: Long = 0L,
    val lastFiredAtMs: Long = 0L,
    val summary: String = "",
) {
    fun isDue(nowMs: Long): Boolean =
        enabled &&
            !paused &&
            nextRunAtMs > 0L &&
            nextRunAtMs <= nowMs &&
            lastFiredAtMs < nextRunAtMs

    fun afterFired(nowMs: Long): ScheduledAutomationRule {
        val next = if (intervalSeconds > 0L) {
            nowMs + intervalSeconds * 1_000L
        } else {
            0L
        }
        return copy(
            lastFiredAtMs = nowMs,
            nextRunAtMs = next,
        )
    }
}

/**
 * Lightweight, 100% JVM unit-testable store for scheduled automation rules backed by
 * [SharedPreferences] (with optional read-only merge from daemon-persisted `automations.json`).
 */
class AutomationRuleStore internal constructor(
    private val prefs: SharedPreferences,
) {
    constructor(context: Context) : this(
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE),
    )

    fun listRules(): List<ScheduledAutomationRule> {
        val rawSet = prefs.getStringSet(KEY_RULES, emptySet()).orEmpty()
        return rawSet.mapNotNull(::deserializeRule).sortedBy { it.jobId }
    }

    fun getRule(jobId: String): ScheduledAutomationRule? {
        val normalized = AutomationWorkScheduler.normalizeJobId(jobId) ?: return null
        return listRules().firstOrNull { it.jobId == normalized }
    }

    fun upsertRule(rule: ScheduledAutomationRule): Boolean {
        val normalizedId = AutomationWorkScheduler.normalizeJobId(rule.jobId) ?: return false
        val cleaned = rule.copy(
            jobId = normalizedId,
            title = rule.title.trim().ifEmpty { normalizedId },
            intervalSeconds = rule.intervalSeconds.coerceAtLeast(0L),
            nextRunAtMs = rule.nextRunAtMs.coerceAtLeast(0L),
            lastFiredAtMs = rule.lastFiredAtMs.coerceAtLeast(0L),
            summary = rule.summary.trim(),
        )
        val updated = listRules()
            .filterNot { it.jobId == normalizedId }
            .plus(cleaned)
            .map(::serializeRule)
            .toSet()
        prefs.edit().putStringSet(KEY_RULES, updated).apply()
        return true
    }

    fun removeRule(jobId: String): Boolean {
        val normalizedId = AutomationWorkScheduler.normalizeJobId(jobId) ?: return false
        val current = listRules()
        val remaining = current.filterNot { it.jobId == normalizedId }
        if (remaining.size == current.size) return false
        prefs.edit().putStringSet(KEY_RULES, remaining.map(::serializeRule).toSet()).apply()
        return true
    }

    fun clearAll() {
        prefs.edit().remove(KEY_RULES).apply()
    }

    /**
     * Loads rules stored in [SharedPreferences] merged with any user automation rules exported
     * by the `:core` daemon under `filesDir/run/automations.json` or `filesDir/automations.json`.
     */
    fun loadRulesIncludingDaemonFile(filesDir: File?): List<ScheduledAutomationRule> {
        val byId = LinkedHashMap<String, ScheduledAutomationRule>()
        for (rule in listRules()) {
            byId[rule.jobId] = rule
        }
        if (filesDir != null) {
            val candidates = listOf(
                File(File(filesDir, CoreForegroundService.RUN_DIR_NAME), DAEMON_AUTOMATIONS_FILE),
                File(filesDir, DAEMON_AUTOMATIONS_FILE),
            )
            for (file in candidates) {
                if (!file.exists() || !file.isFile) continue
                val parsed = runCatching {
                    parseDaemonAutomationsJson(file.readText(Charsets.UTF_8))
                }.getOrDefault(emptyList())
                for (daemonRule in parsed) {
                    val existing = byId[daemonRule.jobId]
                    if (existing == null) {
                        byId[daemonRule.jobId] = daemonRule
                    } else {
                        byId[daemonRule.jobId] = daemonRule.copy(
                            lastFiredAtMs = maxOf(existing.lastFiredAtMs, daemonRule.lastFiredAtMs),
                        )
                    }
                }
            }
        }
        return byId.values.sortedBy { it.jobId }
    }

    companion object {
        private const val PREFS_NAME: String = "androidcode_automations_prefs"
        private const val KEY_RULES: String = "scheduled_rules_v1"
        private const val DAEMON_AUTOMATIONS_FILE: String = "automations.json"
        private const val FIELD_SEPARATOR: Char = '\u001F'

        internal fun serializeRule(rule: ScheduledAutomationRule): String {
            return listOf(
                escapeField(rule.jobId),
                escapeField(rule.title),
                escapeField(rule.kind.wireValue),
                if (rule.enabled) "1" else "0",
                if (rule.paused) "1" else "0",
                rule.nextRunAtMs.toString(),
                rule.intervalSeconds.toString(),
                rule.lastFiredAtMs.toString(),
                escapeField(rule.summary),
            ).joinToString(FIELD_SEPARATOR.toString())
        }

        internal fun deserializeRule(raw: String): ScheduledAutomationRule? {
            val parts = raw.split(FIELD_SEPARATOR)
            if (parts.size < 8) return null
            val jobId = AutomationWorkScheduler.normalizeJobId(unescapeField(parts[0])) ?: return null
            val title = unescapeField(parts[1]).ifBlank { jobId }
            val kind = AutomationRuleKind.fromWire(unescapeField(parts[2]))
            val enabled = parts[3] == "1"
            val paused = parts[4] == "1"
            val nextRunAtMs = parts[5].toLongOrNull()?.coerceAtLeast(0L) ?: 0L
            val intervalSeconds = parts[6].toLongOrNull()?.coerceAtLeast(0L) ?: 0L
            val lastFiredAtMs = parts[7].toLongOrNull()?.coerceAtLeast(0L) ?: 0L
            val summary = if (parts.size >= 9) unescapeField(parts[8]) else ""
            return ScheduledAutomationRule(
                jobId = jobId,
                title = title,
                kind = kind,
                enabled = enabled,
                paused = paused,
                nextRunAtMs = nextRunAtMs,
                intervalSeconds = intervalSeconds,
                lastFiredAtMs = lastFiredAtMs,
                summary = summary,
            )
        }

        /**
         * Pure-Kotlin parser for flat JSON arrays of daemon automation job objects so it works
         * identically on Android and JVM unit tests without `org.json` stubs.
         */
        internal fun parseDaemonAutomationsJson(raw: String): List<ScheduledAutomationRule> {
            val trimmed = raw.trim()
            if (trimmed.isEmpty()) return emptyList()
            val objectRegex = Regex("\\{[^{}]*\\}")
            val results = mutableListOf<ScheduledAutomationRule>()
            for (match in objectRegex.findAll(trimmed)) {
                val obj = match.value
                val rawId = extractJsonString(obj, "id") ?: extractJsonString(obj, "jobId") ?: continue
                val jobId = AutomationWorkScheduler.normalizeJobId(rawId) ?: continue
                val title = extractJsonString(obj, "name")
                    ?: extractJsonString(obj, "title")
                    ?: jobId
                val kindWire = extractJsonString(obj, "scheduleKind")
                    ?: extractJsonString(obj, "kind")
                val kind = if (kindWire != null) {
                    AutomationRuleKind.fromWire(kindWire)
                } else {
                    AutomationRuleKind.inferFromJobId(jobId)
                }
                val enabled = extractJsonBoolean(obj, "enabled") ?: true
                val paused = extractJsonBoolean(obj, "paused") ?: false
                val nextRunAtMs = extractJsonLong(obj, "nextRunAtMs") ?: 0L
                val intervalSeconds = extractJsonLong(obj, "intervalSeconds") ?: 0L
                val lastFiredAtMs = extractJsonLong(obj, "lastRunAtMs")
                    ?: extractJsonLong(obj, "lastFiredAtMs")
                    ?: 0L
                val summary = extractJsonString(obj, "summary")
                    ?: extractJsonString(obj, "commandOrPrompt")
                    ?: ""
                results.add(
                    ScheduledAutomationRule(
                        jobId = jobId,
                        title = title,
                        kind = kind,
                        enabled = enabled,
                        paused = paused,
                        nextRunAtMs = nextRunAtMs.coerceAtLeast(0L),
                        intervalSeconds = intervalSeconds.coerceAtLeast(0L),
                        lastFiredAtMs = lastFiredAtMs.coerceAtLeast(0L),
                        summary = summary,
                    ),
                )
            }
            return results
        }

        private fun extractJsonString(obj: String, key: String): String? {
            val regex = Regex("\"${Regex.escape(key)}\"\\s*:\\s*\"((?:\\\\.|[^\"\\\\])*)\"")
            val raw = regex.find(obj)?.groupValues?.get(1) ?: return null
            return unescapeJson(raw).trim().takeIf { it.isNotEmpty() }
        }

        private fun extractJsonLong(obj: String, key: String): Long? {
            val regex = Regex("\"${Regex.escape(key)}\"\\s*:\\s*(-?\\d+)")
            return regex.find(obj)?.groupValues?.get(1)?.toLongOrNull()
        }

        private fun extractJsonBoolean(obj: String, key: String): Boolean? {
            val regex = Regex("\"${Regex.escape(key)}\"\\s*:\\s*(true|false)")
            return regex.find(obj)?.groupValues?.get(1)?.toBooleanStrictOrNull()
        }

        private fun escapeField(raw: String): String = buildString(raw.length + 4) {
            for (ch in raw) {
                when (ch) {
                    '\\' -> append("\\\\")
                    FIELD_SEPARATOR -> append("\\u")
                    '\n' -> append("\\n")
                    '\r' -> append("\\r")
                    else -> append(ch)
                }
            }
        }

        private fun unescapeField(raw: String): String = buildString(raw.length) {
            var i = 0
            while (i < raw.length) {
                val ch = raw[i]
                if (ch == '\\' && i + 1 < raw.length) {
                    when (val next = raw[i + 1]) {
                        '\\' -> append('\\')
                        'u' -> append(FIELD_SEPARATOR)
                        'n' -> append('\n')
                        'r' -> append('\r')
                        else -> append(next)
                    }
                    i += 2
                } else {
                    append(ch)
                    i++
                }
            }
        }

        private fun unescapeJson(raw: String): String = buildString(raw.length) {
            var i = 0
            while (i < raw.length) {
                val ch = raw[i]
                if (ch == '\\' && i + 1 < raw.length) {
                    when (val next = raw[i + 1]) {
                        '\\' -> append('\\')
                        '"' -> append('"')
                        'n' -> append('\n')
                        'r' -> append('\r')
                        't' -> append('\t')
                        '/' -> append('/')
                        else -> append(next)
                    }
                    i += 2
                } else {
                    append(ch)
                    i++
                }
            }
        }
    }
}

/**
 * Background [CoroutineWorker] executed by AndroidX WorkManager for both periodic automation
 * ticks and one-shot scheduled jobs.
 *
 * When a scheduled job, AutoNudge loop, or PR monitor becomes due, this worker:
 * 1. Ensures [CoreForegroundService] is running or receives an automation tick signal safely
 *    (respecting Android 12+ background foreground-service restrictions).
 * 2. Evaluates persisted automation rules via [AutomationRuleStore].
 * 3. Fires a secret-redacted local notification on the dedicated `androidcode_automations` channel.
 */
class AutomationTickWorker(
    appContext: Context,
    params: WorkerParameters,
) : CoroutineWorker(appContext, params) {

    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        runCatching {
            val nowMs = System.currentTimeMillis()
            val explicitJobId = inputData.getString(AutomationWorkScheduler.KEY_JOB_ID)
            val store = AutomationRuleStore(applicationContext)
            val allRules = store.loadRulesIncludingDaemonFile(applicationContext.filesDir)
            val dueRules = AutomationWorkScheduler.selectDueRules(
                rules = allRules,
                nowMs = nowMs,
                explicitJobId = explicitJobId,
            )

            var daemonNotified = false
            if (dueRules.isNotEmpty()) {
                daemonNotified = AutomationWorkScheduler.notifyCoreDaemon(applicationContext, dueRules)
                AutomationWorkScheduler.ensureNotificationChannel(applicationContext)

                dueRules.take(AutomationWorkScheduler.MAX_NOTIFICATIONS_PER_TICK).forEach { rule ->
                    AutomationWorkScheduler.postAutomationNotification(applicationContext, rule)
                }

                dueRules.forEach { rule ->
                    store.upsertRule(rule.afterFired(nowMs))
                }
            } else {
                // Keep daemon heartbeat fresh if :core is already active without cold-starting from background.
                val bridgeActive = CoreProcessManager.refreshWsBridgeEndpoint(applicationContext)?.isValid == true
                if (bridgeActive) {
                    daemonNotified = CoreForegroundService.notifyAutomationTick(applicationContext, jobId = null)
                }
            }

            Result.success(
                workDataOf(
                    AutomationWorkScheduler.KEY_FIRED_COUNT to dueRules.size,
                    AutomationWorkScheduler.KEY_DAEMON_NOTIFIED to daemonNotified,
                    AutomationWorkScheduler.KEY_FIRED_JOB_IDS to dueRules.map { it.jobId }.toTypedArray(),
                ),
            )
        }.getOrElse {
            if (runAttemptCount < MAX_RETRY_ATTEMPTS) Result.retry() else Result.failure()
        }
    }

    companion object {
        private const val MAX_RETRY_ATTEMPTS: Int = 3
    }
}

/**
 * Android WorkManager Cron / Automation scheduler coordinating periodic background checks,
 * one-shot delayed triggers, cancellation, and `androidcode_automations` local notifications.
 */
object AutomationWorkScheduler {

    const val CHANNEL_ID: String = "androidcode_automations"
    const val PERIODIC_WORK_NAME: String = "androidcode_automation_periodic_tick"
    const val ONE_SHOT_WORK_PREFIX: String = "androidcode_automation_job_"
    const val TAG_AUTOMATION_WORK: String = "androidcode_automation"
    const val TAG_PERIODIC_TICK: String = "androidcode_automation_periodic"
    const val TAG_JOB_PREFIX: String = "androidcode_automation_job_tag_"

    const val MIN_PERIODIC_INTERVAL_MINUTES: Long = 15L
    const val DEFAULT_PERIODIC_INTERVAL_MINUTES: Long = 15L
    const val MAX_PERIODIC_INTERVAL_MINUTES: Long = 24L * 60L

    const val MIN_ONE_SHOT_DELAY_SECONDS: Long = 0L
    const val MAX_ONE_SHOT_DELAY_SECONDS: Long = 30L * 24L * 60L * 60L

    const val MAX_JOB_ID_LENGTH: Int = 96
    const val NOTIFICATION_ID_BASE: Int = 2000
    const val MAX_NOTIFICATIONS_PER_TICK: Int = 5

    val EXTRA_AUTOMATION_JOB_ID: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.extra.AUTOMATION_JOB_ID"
    val EXTRA_AUTOMATION_JOB_IDS: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.extra.AUTOMATION_JOB_IDS"
    val ACTION_AUTOMATION_FIRED: String = "${dev.androidcode.app.BuildConfig.APPLICATION_ID}.core.ACTION_AUTOMATION_FIRED"

    const val KEY_TRIGGER_TYPE: String = "trigger_type"
    const val TRIGGER_PERIODIC: String = "periodic"
    const val TRIGGER_ONE_SHOT: String = "one_shot"
    const val KEY_JOB_ID: String = "job_id"
    const val KEY_INTERVAL_MINUTES: String = "interval_minutes"
    const val KEY_SCHEDULED_AT_MS: String = "scheduled_at_ms"
    const val KEY_FIRED_COUNT: String = "fired_count"
    const val KEY_FIRED_JOB_IDS: String = "fired_job_ids"
    const val KEY_DAEMON_NOTIFIED: String = "daemon_notified"

    private val VALID_JOB_ID_REGEX = Regex("^[A-Za-z0-9_][A-Za-z0-9._:-]*$")

    /**
     * Strictly validates and normalizes an automation job ID from native or JS callers.
     * Rejects blanks, JS literal `"null"`/`"undefined"`, control characters, path traversal (`..`),
     * overly long identifiers, and non-allowlisted characters.
     */
    fun normalizeJobId(rawJobId: String?): String? {
        val trimmed = rawJobId?.trim() ?: return null
        if (trimmed.isEmpty()) return null
        if (trimmed == "undefined" || trimmed == "null") return null
        if (trimmed.length > MAX_JOB_ID_LENGTH) return null
        if (trimmed.contains("..")) return null
        if (trimmed.any { it.code < 0x20 || it.code == 0x7F }) return null
        if (!VALID_JOB_ID_REGEX.matches(trimmed)) return null
        return trimmed
    }

    fun isValidJobId(rawJobId: String?): Boolean = normalizeJobId(rawJobId) != null

    /**
     * Clamps periodic tick intervals to Android WorkManager's 15-minute minimum and a 24-hour cap.
     */
    fun clampPeriodicIntervalMinutes(intervalMinutes: Long): Long =
        intervalMinutes.coerceIn(MIN_PERIODIC_INTERVAL_MINUTES, MAX_PERIODIC_INTERVAL_MINUTES)

    /**
     * Clamps one-shot scheduling delays to `[0, 30 days]` in seconds.
     */
    fun clampOneShotDelaySeconds(delaySeconds: Long): Long =
        delaySeconds.coerceIn(MIN_ONE_SHOT_DELAY_SECONDS, MAX_ONE_SHOT_DELAY_SECONDS)

    fun uniquePeriodicWorkName(): String = PERIODIC_WORK_NAME

    fun uniqueOneShotWorkName(jobId: String): String {
        val normalized = normalizeJobId(jobId)
            ?: throw IllegalArgumentException("Invalid automation jobId")
        return "$ONE_SHOT_WORK_PREFIX$normalized"
    }

    fun jobTag(jobId: String): String {
        val normalized = normalizeJobId(jobId)
            ?: throw IllegalArgumentException("Invalid automation jobId")
        return "$TAG_JOB_PREFIX$normalized"
    }

    fun notificationIdForJob(jobId: String): Int {
        val key = normalizeJobId(jobId) ?: jobId
        return NOTIFICATION_ID_BASE + (key.hashCode() and 0x7FFF)
    }

    /**
     * Pure rule selection evaluated by [AutomationTickWorker] to decide which rules should fire.
     */
    fun selectDueRules(
        rules: List<ScheduledAutomationRule>,
        nowMs: Long,
        explicitJobId: String? = null,
    ): List<ScheduledAutomationRule> {
        if (explicitJobId != null) {
            val normalized = normalizeJobId(explicitJobId) ?: return emptyList()
            val matched = rules.firstOrNull { it.jobId == normalized }
            if (matched != null) {
                return if (matched.enabled && !matched.paused) listOf(matched) else emptyList()
            }
            return listOf(
                ScheduledAutomationRule(
                    jobId = normalized,
                    title = normalized,
                    kind = AutomationRuleKind.inferFromJobId(normalized),
                    enabled = true,
                    paused = false,
                    nextRunAtMs = nowMs,
                ),
            )
        }
        return rules.filter { it.isDue(nowMs) }.sortedBy { it.nextRunAtMs }
    }

    internal fun buildPeriodicWorkRequest(
        intervalMinutes: Long = DEFAULT_PERIODIC_INTERVAL_MINUTES,
    ): PeriodicWorkRequest {
        val clampedMinutes = clampPeriodicIntervalMinutes(intervalMinutes)
        return PeriodicWorkRequestBuilder<AutomationTickWorker>(clampedMinutes, TimeUnit.MINUTES)
            .setInputData(
                workDataOf(
                    KEY_TRIGGER_TYPE to TRIGGER_PERIODIC,
                    KEY_INTERVAL_MINUTES to clampedMinutes,
                ),
            )
            .addTag(TAG_AUTOMATION_WORK)
            .addTag(TAG_PERIODIC_TICK)
            .build()
    }

    internal fun buildOneShotWorkRequest(
        jobId: String,
        delaySeconds: Long,
        nowMs: Long = System.currentTimeMillis(),
    ): OneTimeWorkRequest {
        val normalizedId = normalizeJobId(jobId)
            ?: throw IllegalArgumentException("Invalid automation jobId")
        val clampedDelay = clampOneShotDelaySeconds(delaySeconds)
        return OneTimeWorkRequestBuilder<AutomationTickWorker>()
            .setInitialDelay(clampedDelay, TimeUnit.SECONDS)
            .setInputData(
                workDataOf(
                    KEY_TRIGGER_TYPE to TRIGGER_ONE_SHOT,
                    KEY_JOB_ID to normalizedId,
                    KEY_SCHEDULED_AT_MS to nowMs,
                ),
            )
            .addTag(TAG_AUTOMATION_WORK)
            .addTag(jobTag(normalizedId))
            .build()
    }

    /**
     * Enqueues or updates the unique periodic automation tick using
     * [ExistingPeriodicWorkPolicy.UPDATE].
     */
    @JvmOverloads
    fun schedulePeriodicTick(
        context: Context,
        intervalMinutes: Long = DEFAULT_PERIODIC_INTERVAL_MINUTES,
    ): Boolean {
        val appContext = context.applicationContext
        ensureNotificationChannel(appContext)
        val request = buildPeriodicWorkRequest(intervalMinutes)
        return runCatching {
            WorkManager.getInstance(appContext).enqueueUniquePeriodicWork(
                PERIODIC_WORK_NAME,
                ExistingPeriodicWorkPolicy.UPDATE,
                request,
            )
            true
        }.getOrDefault(false)
    }

    /**
     * Schedules (or replaces) a one-shot automation trigger for [jobId] after [delaySeconds] and
     * persists its metadata in [AutomationRuleStore] so periodic checks stay consistent.
     */
    @JvmOverloads
    fun scheduleOneShot(
        context: Context,
        jobId: String,
        delaySeconds: Long,
        title: String? = null,
        kind: AutomationRuleKind? = null,
    ): Boolean {
        val normalizedId = normalizeJobId(jobId) ?: return false
        val clampedDelay = clampOneShotDelaySeconds(delaySeconds)
        val appContext = context.applicationContext
        val nowMs = System.currentTimeMillis()

        ensureNotificationChannel(appContext)
        val store = AutomationRuleStore(appContext)
        val existing = store.getRule(normalizedId)
        store.upsertRule(
            ScheduledAutomationRule(
                jobId = normalizedId,
                title = title?.trim()?.takeIf { it.isNotEmpty() } ?: existing?.title ?: normalizedId,
                kind = kind ?: existing?.kind ?: AutomationRuleKind.inferFromJobId(normalizedId),
                enabled = true,
                paused = false,
                nextRunAtMs = nowMs + clampedDelay * 1_000L,
                intervalSeconds = existing?.intervalSeconds ?: 0L,
                lastFiredAtMs = existing?.lastFiredAtMs ?: 0L,
                summary = existing?.summary.orEmpty(),
            ),
        )

        val request = buildOneShotWorkRequest(normalizedId, clampedDelay, nowMs)
        return runCatching {
            WorkManager.getInstance(appContext).enqueueUniqueWork(
                uniqueOneShotWorkName(normalizedId),
                ExistingWorkPolicy.REPLACE,
                request,
            )
            true
        }.getOrDefault(false)
    }

    /**
     * Cancels a specific scheduled automation job and removes it from persisted local rules.
     */
    fun cancelJob(context: Context, jobId: String): Boolean {
        val normalizedId = normalizeJobId(jobId) ?: return false
        val appContext = context.applicationContext
        runCatching { AutomationRuleStore(appContext).removeRule(normalizedId) }
        return runCatching {
            val wm = WorkManager.getInstance(appContext)
            wm.cancelUniqueWork(uniqueOneShotWorkName(normalizedId))
            wm.cancelAllWorkByTag(jobTag(normalizedId))
            true
        }.getOrDefault(false)
    }

    /**
     * Cancels the periodic automation tick, every scheduled one-shot job, and clears local rules.
     */
    fun cancelAll(context: Context): Boolean {
        val appContext = context.applicationContext
        runCatching { AutomationRuleStore(appContext).clearAll() }
        return runCatching {
            val wm = WorkManager.getInstance(appContext)
            wm.cancelUniqueWork(PERIODIC_WORK_NAME)
            wm.cancelAllWorkByTag(TAG_AUTOMATION_WORK)
            true
        }.getOrDefault(false)
    }

    /**
     * Safely synchronizes the periodic WorkManager tick with the user's automations toggle.
     */
    fun syncPeriodicSchedule(
        context: Context,
        enabled: Boolean,
        intervalMinutes: Long = DEFAULT_PERIODIC_INTERVAL_MINUTES,
    ): Boolean {
        return if (enabled) {
            schedulePeriodicTick(context, intervalMinutes)
        } else {
            runCatching {
                WorkManager.getInstance(context.applicationContext).cancelUniqueWork(PERIODIC_WORK_NAME)
                true
            }.getOrDefault(false)
        }
    }

    /**
     * Creates (or updates) the dedicated `androidcode_automations` Android notification channel.
     */
    fun ensureNotificationChannel(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        runCatching {
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                ?: return
            val channel = NotificationChannel(
                CHANNEL_ID,
                context.getString(R.string.notification_channel_automations_name),
                NotificationManager.IMPORTANCE_DEFAULT,
            ).apply {
                description = context.getString(R.string.notification_channel_automations_desc)
                setShowBadge(true)
            }
            nm.createNotificationChannel(channel)
        }
    }

    internal fun notifyCoreDaemon(
        context: Context,
        dueRules: List<ScheduledAutomationRule>,
    ): Boolean {
        val primaryJobId = dueRules.firstOrNull()?.jobId
        val serviceNotified = CoreForegroundService.notifyAutomationTick(context, primaryJobId)
        val broadcastSent = runCatching {
            val intent = Intent(ACTION_AUTOMATION_FIRED).apply {
                setPackage(context.packageName)
                if (primaryJobId != null) {
                    putExtra(EXTRA_AUTOMATION_JOB_ID, primaryJobId)
                }
                putExtra(EXTRA_AUTOMATION_JOB_IDS, dueRules.map { it.jobId }.toTypedArray())
            }
            context.sendBroadcast(intent)
            true
        }.getOrDefault(false)
        return serviceNotified || broadcastSent
    }

    internal fun postAutomationNotification(
        context: Context,
        rule: ScheduledAutomationRule,
    ): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val granted = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.POST_NOTIFICATIONS,
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) return false
        }
        return runCatching {
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
                ?: return false
            val notificationId = notificationIdForJob(rule.jobId)
            val openIntent = Intent(context, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
                putExtra(EXTRA_AUTOMATION_JOB_ID, rule.jobId)
            }
            val openPending = PendingIntent.getActivity(
                context,
                notificationId,
                openIntent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )

            val safeTitle = SecretMasker.mask(buildNotificationTitle(context, rule))
            val safeBody = SecretMasker.mask(buildNotificationBody(context, rule))

            val notification = NotificationCompat.Builder(context, CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_core_notification)
                .setContentTitle(safeTitle)
                .setContentText(safeBody)
                .setStyle(NotificationCompat.BigTextStyle().bigText(safeBody))
                .setAutoCancel(true)
                .setPriority(NotificationCompat.PRIORITY_DEFAULT)
                .setCategory(NotificationCompat.CATEGORY_REMINDER)
                .setContentIntent(openPending)
                .build()

            nm.notify(notificationId, notification)
            true
        }.getOrDefault(false)
    }

    internal fun buildNotificationTitle(
        context: Context,
        rule: ScheduledAutomationRule,
    ): String {
        val label = rule.title.ifBlank { rule.jobId }
        return when (rule.kind) {
            AutomationRuleKind.AUTO_NUDGE ->
                context.getString(R.string.notification_automation_title_autonudge, label)
            AutomationRuleKind.PR_MONITOR ->
                context.getString(R.string.notification_automation_title_pr_monitor, label)
            AutomationRuleKind.CRON, AutomationRuleKind.RRULE ->
                context.getString(R.string.notification_automation_title_cron, label)
        }
    }

    internal fun buildNotificationBody(
        context: Context,
        rule: ScheduledAutomationRule,
    ): String {
        val custom = rule.summary.trim()
        return if (custom.isNotEmpty()) {
            custom
        } else {
            context.getString(R.string.notification_automation_body_default)
        }
    }
}
