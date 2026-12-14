package dev.androidcode.app.core

import android.content.SharedPreferences
import android.webkit.JavascriptInterface
import dev.androidcode.app.data.preferences.AppPreferences
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.presentation.web.AndroidCodeBridgeHost
import dev.androidcode.app.presentation.web.AndroidCodeJsBridge
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.concurrent.TimeUnit

class AutomationWorkSchedulerTest {

    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun `validates and normalizes automation job ids strictly`() {
        assertEquals("cron-nightly_1", AutomationWorkScheduler.normalizeJobId("  cron-nightly_1  "))
        assertEquals("pr:monitor.42", AutomationWorkScheduler.normalizeJobId("pr:monitor.42"))
        assertEquals("_autonudge-loop", AutomationWorkScheduler.normalizeJobId("_autonudge-loop"))
        assertTrue(AutomationWorkScheduler.isValidJobId("job-01"))

        assertNull(AutomationWorkScheduler.normalizeJobId(null))
        assertNull(AutomationWorkScheduler.normalizeJobId(""))
        assertNull(AutomationWorkScheduler.normalizeJobId("   "))
        assertNull(AutomationWorkScheduler.normalizeJobId("null"))
        assertNull(AutomationWorkScheduler.normalizeJobId("undefined"))
        assertNull(AutomationWorkScheduler.normalizeJobId("../escape"))
        assertNull(AutomationWorkScheduler.normalizeJobId("job..double"))
        assertNull(AutomationWorkScheduler.normalizeJobId("job/with/slash"))
        assertNull(AutomationWorkScheduler.normalizeJobId("job with spaces"))
        assertNull(AutomationWorkScheduler.normalizeJobId("job\nnewline"))
        assertNull(AutomationWorkScheduler.normalizeJobId("job\u0000null"))
        assertNull(AutomationWorkScheduler.normalizeJobId("-starts-with-dash"))
        assertNull(AutomationWorkScheduler.normalizeJobId("a".repeat(AutomationWorkScheduler.MAX_JOB_ID_LENGTH + 1)))
        assertEquals(
            "a".repeat(AutomationWorkScheduler.MAX_JOB_ID_LENGTH),
            AutomationWorkScheduler.normalizeJobId("a".repeat(AutomationWorkScheduler.MAX_JOB_ID_LENGTH)),
        )
        assertFalse(AutomationWorkScheduler.isValidJobId("../bad"))
    }

    @Test
    fun `clamps periodic interval minutes and one-shot delay seconds to safe bounds`() {
        assertEquals(
            AutomationWorkScheduler.MIN_PERIODIC_INTERVAL_MINUTES,
            AutomationWorkScheduler.clampPeriodicIntervalMinutes(-60L),
        )
        assertEquals(
            AutomationWorkScheduler.MIN_PERIODIC_INTERVAL_MINUTES,
            AutomationWorkScheduler.clampPeriodicIntervalMinutes(0L),
        )
        assertEquals(
            AutomationWorkScheduler.MIN_PERIODIC_INTERVAL_MINUTES,
            AutomationWorkScheduler.clampPeriodicIntervalMinutes(5L),
        )
        assertEquals(15L, AutomationWorkScheduler.clampPeriodicIntervalMinutes(15L))
        assertEquals(120L, AutomationWorkScheduler.clampPeriodicIntervalMinutes(120L))
        assertEquals(
            AutomationWorkScheduler.MAX_PERIODIC_INTERVAL_MINUTES,
            AutomationWorkScheduler.clampPeriodicIntervalMinutes(99_999L),
        )

        assertEquals(
            AutomationWorkScheduler.MIN_ONE_SHOT_DELAY_SECONDS,
            AutomationWorkScheduler.clampOneShotDelaySeconds(-120L),
        )
        assertEquals(0L, AutomationWorkScheduler.clampOneShotDelaySeconds(0L))
        assertEquals(300L, AutomationWorkScheduler.clampOneShotDelaySeconds(300L))
        assertEquals(
            AutomationWorkScheduler.MAX_ONE_SHOT_DELAY_SECONDS,
            AutomationWorkScheduler.clampOneShotDelaySeconds(Long.MAX_VALUE),
        )
    }

    @Test
    fun `builds deterministic unique work names, tags, and notification ids`() {
        assertEquals(
            AutomationWorkScheduler.PERIODIC_WORK_NAME,
            AutomationWorkScheduler.uniquePeriodicWorkName(),
        )
        assertEquals(
            "androidcode_automation_job_pr-monitor-7",
            AutomationWorkScheduler.uniqueOneShotWorkName("  pr-monitor-7 "),
        )
        assertEquals(
            "androidcode_automation_job_tag_pr-monitor-7",
            AutomationWorkScheduler.jobTag("pr-monitor-7"),
        )

        assertThrows(IllegalArgumentException::class.java) {
            AutomationWorkScheduler.uniqueOneShotWorkName("../invalid")
        }
        assertThrows(IllegalArgumentException::class.java) {
            AutomationWorkScheduler.jobTag("   ")
        }

        val notifId1 = AutomationWorkScheduler.notificationIdForJob("pr-monitor-7")
        val notifId2 = AutomationWorkScheduler.notificationIdForJob("pr-monitor-7")
        val notifIdOther = AutomationWorkScheduler.notificationIdForJob("autonudge-main")
        assertEquals(notifId1, notifId2)
        assertTrue(notifId1 >= AutomationWorkScheduler.NOTIFICATION_ID_BASE)
        assertNotEquals(CoreForegroundService.NOTIFICATION_ID, notifId1)
        assertNotEquals(notifId1, notifIdOther)
    }

    @Test
    fun `builds WorkManager periodic and one-shot requests with clamped timing and tags`() {
        val periodic = AutomationWorkScheduler.buildPeriodicWorkRequest(intervalMinutes = 3L)
        assertEquals(
            TimeUnit.MINUTES.toMillis(AutomationWorkScheduler.MIN_PERIODIC_INTERVAL_MINUTES),
            periodic.workSpec.intervalDuration,
        )
        assertEquals(
            AutomationWorkScheduler.TRIGGER_PERIODIC,
            periodic.workSpec.input.getString(AutomationWorkScheduler.KEY_TRIGGER_TYPE),
        )
        assertEquals(
            AutomationWorkScheduler.MIN_PERIODIC_INTERVAL_MINUTES,
            periodic.workSpec.input.getLong(AutomationWorkScheduler.KEY_INTERVAL_MINUTES, -1L),
        )
        assertTrue(periodic.tags.contains(AutomationWorkScheduler.TAG_AUTOMATION_WORK))
        assertTrue(periodic.tags.contains(AutomationWorkScheduler.TAG_PERIODIC_TICK))

        val oneShot = AutomationWorkScheduler.buildOneShotWorkRequest(
            jobId = "autonudge-build",
            delaySeconds = -10L,
            nowMs = 1_700_000_000_000L,
        )
        assertEquals(0L, oneShot.workSpec.initialDelay)
        assertEquals(
            AutomationWorkScheduler.TRIGGER_ONE_SHOT,
            oneShot.workSpec.input.getString(AutomationWorkScheduler.KEY_TRIGGER_TYPE),
        )
        assertEquals(
            "autonudge-build",
            oneShot.workSpec.input.getString(AutomationWorkScheduler.KEY_JOB_ID),
        )
        assertTrue(oneShot.tags.contains(AutomationWorkScheduler.TAG_AUTOMATION_WORK))
        assertTrue(oneShot.tags.contains(AutomationWorkScheduler.jobTag("autonudge-build")))

        val cappedOneShot = AutomationWorkScheduler.buildOneShotWorkRequest(
            jobId = "cron-monthly",
            delaySeconds = 99_999_999L,
            nowMs = 1_700_000_000_000L,
        )
        assertEquals(
            TimeUnit.SECONDS.toMillis(AutomationWorkScheduler.MAX_ONE_SHOT_DELAY_SECONDS),
            cappedOneShot.workSpec.initialDelay,
        )
    }

    @Test
    fun `selects due rules accurately and advances fired schedules`() {
        val now = 10_000_000L
        val dueCron = ScheduledAutomationRule(
            jobId = "cron-lint",
            title = "Nightly Lint",
            kind = AutomationRuleKind.CRON,
            enabled = true,
            paused = false,
            nextRunAtMs = now - 5_000L,
            intervalSeconds = 3600L,
            lastFiredAtMs = now - 3_700_000L,
        )
        val futureRule = ScheduledAutomationRule(
            jobId = "cron-future",
            title = "Future Job",
            enabled = true,
            nextRunAtMs = now + 60_000L,
        )
        val pausedRule = ScheduledAutomationRule(
            jobId = "autonudge-paused",
            title = "Paused AutoNudge",
            kind = AutomationRuleKind.AUTO_NUDGE,
            enabled = true,
            paused = true,
            nextRunAtMs = now - 1_000L,
        )
        val alreadyFiredRule = ScheduledAutomationRule(
            jobId = "cron-done",
            title = "Already Fired",
            enabled = true,
            nextRunAtMs = now - 10_000L,
            lastFiredAtMs = now - 5_000L,
        )

        val periodicDue = AutomationWorkScheduler.selectDueRules(
            rules = listOf(dueCron, futureRule, pausedRule, alreadyFiredRule),
            nowMs = now,
            explicitJobId = null,
        )
        assertEquals(listOf("cron-lint"), periodicDue.map { it.jobId })

        val afterRecurring = dueCron.afterFired(now)
        assertEquals(now, afterRecurring.lastFiredAtMs)
        assertEquals(now + 3_600_000L, afterRecurring.nextRunAtMs)
        assertFalse(afterRecurring.isDue(now))

        // Explicit one-shot trigger respects paused status when rule exists
        val pausedExplicit = AutomationWorkScheduler.selectDueRules(
            rules = listOf(pausedRule),
            nowMs = now,
            explicitJobId = "autonudge-paused",
        )
        assertTrue(pausedExplicit.isEmpty())

        // Explicit one-shot trigger synthesizes rule kind when no persisted metadata exists
        val synthesizedPr = AutomationWorkScheduler.selectDueRules(
            rules = emptyList(),
            nowMs = now,
            explicitJobId = "pr-monitor-128",
        )
        assertEquals(1, synthesizedPr.size)
        assertEquals(AutomationRuleKind.PR_MONITOR, synthesizedPr.single().kind)

        val synthesizedNudge = AutomationWorkScheduler.selectDueRules(
            rules = emptyList(),
            nowMs = now,
            explicitJobId = "autonudge_session_3",
        )
        assertEquals(AutomationRuleKind.AUTO_NUDGE, synthesizedNudge.single().kind)
    }

    @Test
    fun `rule store persists schedules and merges daemon automations json safely`() {
        val store = AutomationRuleStore(InMemorySharedPreferences())
        val rule = ScheduledAutomationRule(
            jobId = "cron-tests",
            title = "Run Unit Tests",
            kind = AutomationRuleKind.CRON,
            enabled = true,
            paused = false,
            nextRunAtMs = 5_000_000L,
            intervalSeconds = 900L,
            lastFiredAtMs = 4_000_000L,
            summary = "Verify Kotlin & Rust suites",
        )
        assertTrue(store.upsertRule(rule))
        val loaded = store.getRule("cron-tests")
        assertNotNull(loaded)
        assertEquals(rule, loaded)

        val filesDir = tempFolder.newFolder("files")
        val runDir = File(filesDir, CoreForegroundService.RUN_DIR_NAME).apply { mkdirs() }
        File(runDir, "automations.json").writeText(
            """
            [
              {
                "id": "pr-watch-99",
                "name": "Watch PR #99",
                "scheduleKind": "pr_monitor",
                "enabled": true,
                "paused": false,
                "nextRunAtMs": 5000000,
                "commandOrPrompt": "Check CI status"
              }
            ]
            """.trimIndent(),
        )

        val merged = store.loadRulesIncludingDaemonFile(filesDir)
        assertEquals(2, merged.size)
        val daemonPr = merged.first { it.jobId == "pr-watch-99" }
        assertEquals("Watch PR #99", daemonPr.title)
        assertEquals(AutomationRuleKind.PR_MONITOR, daemonPr.kind)
        assertEquals("Check CI status", daemonPr.summary)

        assertTrue(store.removeRule("cron-tests"))
        assertNull(store.getRule("cron-tests"))
        store.clearAll()
        assertTrue(store.listRules().isEmpty())
    }

    @Test
    fun `app preferences persists automation enablement and clamps interval minutes`() {
        val prefs = AppPreferences(InMemorySharedPreferences())
        assertFalse(prefs.isAutomationsEnabled())
        assertEquals(
            AutomationWorkScheduler.DEFAULT_PERIODIC_INTERVAL_MINUTES,
            prefs.getAutomationIntervalMinutes(),
        )

        prefs.setAutomationsEnabled(true)
        assertTrue(prefs.isAutomationsEnabled())

        prefs.setAutomationIntervalMinutes(2L)
        assertEquals(
            AutomationWorkScheduler.MIN_PERIODIC_INTERVAL_MINUTES,
            prefs.getAutomationIntervalMinutes(),
        )

        prefs.setAutomationIntervalMinutes(45L)
        assertEquals(45L, prefs.getAutomationIntervalMinutes())

        prefs.setAutomationIntervalMinutes(99_999L)
        assertEquals(
            AutomationWorkScheduler.MAX_PERIODIC_INTERVAL_MINUTES,
            prefs.getAutomationIntervalMinutes(),
        )
    }

    @Test
    fun `js bridge validates and dispatches scheduleAutomation and cancelAutomation methods`() {
        val host = RecordingAutomationHost()
        val bridge = AndroidCodeJsBridge(host = host, runOnMain = { it() })

        // Verify @JavascriptInterface annotations exist for Chromium WebView JavaBridge
        val scheduleTwoArg = AndroidCodeJsBridge::class.java.getMethod(
            "scheduleAutomation",
            String::class.java,
            Long::class.javaPrimitiveType,
        )
        assertNotNull(scheduleTwoArg.getAnnotation(JavascriptInterface::class.java))

        val scheduleOneArg = AndroidCodeJsBridge::class.java.getMethod(
            "scheduleAutomation",
            String::class.java,
        )
        assertNotNull(scheduleOneArg.getAnnotation(JavascriptInterface::class.java))

        val cancelMethod = AndroidCodeJsBridge::class.java.getMethod(
            "cancelAutomation",
            String::class.java,
        )
        assertNotNull(cancelMethod.getAnnotation(JavascriptInterface::class.java))

        // Invalid job IDs rejected without invoking host
        assertFalse(bridge.scheduleAutomation(null, 30L))
        assertFalse(bridge.scheduleAutomation("undefined", 30L))
        assertFalse(bridge.scheduleAutomation("../evil", 30L))
        assertFalse(bridge.cancelAutomation("   "))
        assertFalse(bridge.cancelAutomation("null"))
        assertTrue(host.scheduledJobs.isEmpty())
        assertTrue(host.cancelledJobs.isEmpty())

        // Valid calls normalize IDs and clamp negative/excessive delays
        assertTrue(bridge.scheduleAutomation("  pr-monitor-12  ", -5L))
        assertTrue(bridge.scheduleAutomation("autonudge-main"))
        assertTrue(bridge.scheduleAutomation("cron-digest", 99_999_999L))
        assertEquals(
            listOf(
                "pr-monitor-12" to 0L,
                "autonudge-main" to 0L,
                "cron-digest" to AutomationWorkScheduler.MAX_ONE_SHOT_DELAY_SECONDS,
            ),
            host.scheduledJobs,
        )

        assertTrue(bridge.cancelAutomation("  pr-monitor-12 "))
        assertEquals(listOf("pr-monitor-12"), host.cancelledJobs)

        assertTrue(bridge.schedulePeriodicAutomation(5L))
        assertEquals(
            listOf(AutomationWorkScheduler.MIN_PERIODIC_INTERVAL_MINUTES),
            host.periodicIntervals,
        )

        assertTrue(bridge.cancelAllAutomations())
        assertEquals(1, host.cancelAllCount)
    }

    private class RecordingAutomationHost : AndroidCodeBridgeHost {
        val scheduledJobs = mutableListOf<Pair<String, Long>>()
        val cancelledJobs = mutableListOf<String>()
        val periodicIntervals = mutableListOf<Long>()
        var cancelAllCount = 0

        override fun onSelectDirectoryAsync(callbackId: String) = Unit
        override fun onSelectFileAsync(callbackId: String, mimeTypes: Array<String>) = Unit
        override fun onOpenExternal(url: String) = Unit
        override fun onOpenNativeTerminal(workspacePath: String?, initialCommand: String?) = Unit
        override fun onOpenNativePreview(url: String?) = Unit
        override fun onShareFile(filePath: String, mimeType: String?) = Unit
        override fun onImportWorkspaceSaf() = Unit
        override fun onExportWorkspaceSaf(workspacePath: String?) = Unit
        override fun onVoiceInput(callbackId: String, locale: String?) = Unit
        override fun onSpeakText(text: String, locale: String?) = Unit
        override fun onStopSpeaking() = Unit
        override fun onCopyClipboard(text: String): Boolean = false
        override fun onReadClipboard(): String? = null
        override fun onNotifyReady() = Unit
        override fun onSetTheme(mode: AppThemeMode) = Unit
        override fun getDeviceId(): String = "androidcode-test"
        override fun onShowToast(message: String) = Unit

        override fun onScheduleAutomation(jobId: String, delaySeconds: Long): Boolean {
            scheduledJobs.add(jobId to delaySeconds)
            return true
        }

        override fun onCancelAutomation(jobId: String): Boolean {
            cancelledJobs.add(jobId)
            return true
        }

        override fun onSchedulePeriodicAutomation(intervalMinutes: Long): Boolean {
            periodicIntervals.add(intervalMinutes)
            return true
        }

        override fun onCancelAllAutomations(): Boolean {
            cancelAllCount++
            return true
        }
    }

    private class InMemorySharedPreferences : SharedPreferences {
        private val data = LinkedHashMap<String, Any?>()

        override fun getAll(): MutableMap<String, *> = LinkedHashMap(data)
        override fun getString(key: String?, defValue: String?): String? =
            (data[key] as? String) ?: defValue

        @Suppress("UNCHECKED_CAST")
        override fun getStringSet(key: String?, defValues: MutableSet<String>?): MutableSet<String>? =
            (data[key] as? Set<String>)?.toMutableSet() ?: defValues

        override fun getInt(key: String?, defValue: Int): Int = (data[key] as? Int) ?: defValue
        override fun getLong(key: String?, defValue: Long): Long = (data[key] as? Long) ?: defValue
        override fun getFloat(key: String?, defValue: Float): Float = (data[key] as? Float) ?: defValue
        override fun getBoolean(key: String?, defValue: Boolean): Boolean = (data[key] as? Boolean) ?: defValue
        override fun contains(key: String?): Boolean = data.containsKey(key)
        override fun registerOnSharedPreferenceChangeListener(listener: SharedPreferences.OnSharedPreferenceChangeListener?) = Unit
        override fun unregisterOnSharedPreferenceChangeListener(listener: SharedPreferences.OnSharedPreferenceChangeListener?) = Unit

        override fun edit(): SharedPreferences.Editor = object : SharedPreferences.Editor {
            private val pending = LinkedHashMap<String, Any?>()
            private var clearAll = false

            override fun putString(key: String?, value: String?): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun putStringSet(key: String?, values: MutableSet<String>?): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = values?.toSet()
            }

            override fun putInt(key: String?, value: Int): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun putLong(key: String?, value: Long): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun putFloat(key: String?, value: Float): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun putBoolean(key: String?, value: Boolean): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = value
            }

            override fun remove(key: String?): SharedPreferences.Editor = apply {
                if (key != null) pending[key] = null
            }

            override fun clear(): SharedPreferences.Editor = apply { clearAll = true }

            override fun commit(): Boolean {
                apply()
                return true
            }

            override fun apply() {
                if (clearAll) data.clear()
                for ((k, v) in pending) {
                    if (v == null) data.remove(k) else data[k] = v
                }
            }
        }
    }
}
