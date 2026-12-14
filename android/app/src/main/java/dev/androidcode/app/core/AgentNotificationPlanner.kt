package dev.androidcode.app.core

/**
 * Schema-driven, 100% pure-Kotlin planner (zero Android/org.json stubs — directly JVM unit-testable)
 * converting live Rust `:core` notification JSON events (`ac-daemon/src/notifications.rs`) into
 * Android notification action specs.
 *
 * ZERO hardcoded generic buttons: every action button is dynamically derived from the actual
 * `PendingInteraction` payload emitted by the Agent/runtime, honoring Android's hard 3-action
 * notification limit and routing complex multi-step / multiSelect / sensitive forms straight
 * to the Floating Mini Popup.
 */
data class DynamicInteractionOption(
    val id: String,
    val label: String,
    val kind: String = "option",
)

sealed class CoreNotificationEventPayload {
    data class InteractionRequested(
        val sessionId: String,
        val sessionTitle: String,
        val workspaceName: String,
        val interactionId: String,
        val kind: String,
        val toolName: String,
        val title: String,
        val summary: String,
        val freeText: Boolean,
        val sensitive: Boolean,
        val multiSelect: Boolean,
        val questionCount: Int,
        val options: List<DynamicInteractionOption>,
    ) : CoreNotificationEventPayload()

    data class InteractionResolved(
        val sessionId: String,
        val interactionId: String,
    ) : CoreNotificationEventPayload()

    data class TaskCompleted(
        val sessionId: String,
        val sessionTitle: String,
        val workspaceName: String,
        val summary: String,
    ) : CoreNotificationEventPayload()

    data class TaskFailed(
        val sessionId: String,
        val sessionTitle: String,
        val workspaceName: String,
        val summary: String,
    ) : CoreNotificationEventPayload()

    data class ActiveSessionsChanged(
        val activeCount: Int,
        val pendingInteractionCount: Int,
    ) : CoreNotificationEventPayload()
}

sealed class NotificationActionSpec {
    /** Direct 1-tap response delivering the exact agent-defined `optionId` back to Rust. */
    data class OptionButton(
        val optionId: String,
        val label: String,
    ) : NotificationActionSpec()

    /** Inline `RemoteInput` text field straight on the notification shade. */
    data class DirectReply(
        val label: String,
        val hint: String,
    ) : NotificationActionSpec()

    /** Opens the Floating Mini Popup (or MainActivity fallback) focused on this session. */
    data class OpenPopup(
        val label: String,
    ) : NotificationActionSpec()
}

data class NotificationActionLabels(
    val reply: String = "Reply",
    val replyOther: String = "Reply…",
    val replyHint: String = "Type your answer…",
    val openPopup: String = "Open popup",
    val openPopupToAnswer: String = "Open popup to answer",
)

data class PlannedInteractionNotification(
    val notificationId: Int,
    val title: String,
    val body: String,
    val subText: String?,
    val actions: List<NotificationActionSpec>,
    val isComplexForm: Boolean,
)

data class CrossProcessNotificationPrefs(
    val taskNotificationsEnabled: Boolean = true,
    val notificationSoundEnabled: Boolean = true,
    val floatingPopupEnabled: Boolean = false,
    val floatingPopupOnlyWhenActive: Boolean = false,
)

data class AgentActivitySnapshot(
    val activeCount: Int = 0,
    val pendingInteractionCount: Int = 0,
) {
    val hasActiveWork: Boolean
        get() = activeCount > 0 || pendingInteractionCount > 0
}

object AgentNotificationPlanner {

    const val MAX_ANDROID_NOTIFICATION_ACTIONS: Int = 3
    private const val INTERACTION_NOTIF_ID_BASE: Int = 2100
    private const val TERMINAL_NOTIF_ID_BASE: Int = 6200
    private const val NOTIF_ID_MASK: Int = 0x0FFF

    fun interactionNotificationId(interactionId: String): Int =
        INTERACTION_NOTIF_ID_BASE + (interactionId.hashCode() and NOTIF_ID_MASK)

    fun terminalNotificationId(sessionId: String): Int =
        TERMINAL_NOTIF_ID_BASE + (sessionId.hashCode() and NOTIF_ID_MASK)

    @Suppress("UNCHECKED_CAST")
    fun parseEventJson(rawJson: String): CoreNotificationEventPayload? {
        val obj = MinimalJsonParser.parseObject(rawJson) ?: return null
        return when (obj.str("event")) {
            "interaction_requested" -> {
                val interactionId = obj.str("interactionId")
                if (interactionId.isEmpty()) return null
                val rawOptions = obj["options"] as? List<*> ?: emptyList<Any?>()
                val options = ArrayList<DynamicInteractionOption>(rawOptions.size)
                for (item in rawOptions) {
                    val map = item as? Map<String, Any?> ?: continue
                    val id = map.str("id")
                    val label = map.str("label")
                    if (id.isNotEmpty() && label.isNotEmpty()) {
                        options.add(
                            DynamicInteractionOption(
                                id = id,
                                label = label,
                                kind = map.str("kind").ifEmpty { "option" },
                            ),
                        )
                    }
                }
                CoreNotificationEventPayload.InteractionRequested(
                    sessionId = obj.str("sessionId"),
                    sessionTitle = obj.str("sessionTitle"),
                    workspaceName = obj.str("workspaceName"),
                    interactionId = interactionId,
                    kind = obj.str("kind").ifEmpty { "permission" },
                    toolName = obj.str("toolName"),
                    title = obj.str("title"),
                    summary = obj.str("summary"),
                    freeText = obj.bool("freeText", false),
                    sensitive = obj.bool("sensitive", false),
                    multiSelect = obj.bool("multiSelect", false),
                    questionCount = obj.int("questionCount", 1).coerceAtLeast(1),
                    options = options,
                )
            }
            "interaction_resolved" -> {
                val interactionId = obj.str("interactionId")
                if (interactionId.isEmpty()) return null
                CoreNotificationEventPayload.InteractionResolved(
                    sessionId = obj.str("sessionId"),
                    interactionId = interactionId,
                )
            }
            "task_completed" -> {
                val sessionId = obj.str("sessionId")
                if (sessionId.isEmpty()) return null
                CoreNotificationEventPayload.TaskCompleted(
                    sessionId = sessionId,
                    sessionTitle = obj.str("sessionTitle"),
                    workspaceName = obj.str("workspaceName"),
                    summary = obj.str("summary"),
                )
            }
            "task_failed" -> {
                val sessionId = obj.str("sessionId")
                if (sessionId.isEmpty()) return null
                CoreNotificationEventPayload.TaskFailed(
                    sessionId = sessionId,
                    sessionTitle = obj.str("sessionTitle"),
                    workspaceName = obj.str("workspaceName"),
                    summary = obj.str("summary"),
                )
            }
            "active_sessions_changed" -> CoreNotificationEventPayload.ActiveSessionsChanged(
                activeCount = obj.int("activeCount", 0).coerceAtLeast(0),
                pendingInteractionCount = obj.int("pendingInteractionCount", 0).coerceAtLeast(0),
            )
            else -> null
        }
    }

    /**
     * Dynamically builds the exact set of Android notification actions (never > 3) straight from
     * the live `InteractionRequested` payload.
     */
    fun planInteractionNotification(
        event: CoreNotificationEventPayload.InteractionRequested,
        labels: NotificationActionLabels = NotificationActionLabels(),
    ): PlannedInteractionNotification {
        val actions = ArrayList<NotificationActionSpec>(MAX_ANDROID_NOTIFICATION_ACTIONS)
        var isComplex = false

        when (event.kind) {
            "permission" -> {
                val opts = event.options
                when {
                    opts.isEmpty() -> {
                        actions.add(NotificationActionSpec.OpenPopup(labels.openPopup))
                    }
                    opts.size <= MAX_ANDROID_NOTIFICATION_ACTIONS -> {
                        opts.forEach { opt ->
                            actions.add(NotificationActionSpec.OptionButton(opt.id, opt.label))
                        }
                    }
                    else -> {
                        isComplex = true
                        opts.take(2).forEach { opt ->
                            actions.add(NotificationActionSpec.OptionButton(opt.id, opt.label))
                        }
                        actions.add(NotificationActionSpec.OpenPopup(labels.openPopup))
                    }
                }
            }
            else -> {
                val complexForm = event.questionCount > 1 ||
                    event.multiSelect ||
                    event.sensitive ||
                    event.options.size > MAX_ANDROID_NOTIFICATION_ACTIONS
                isComplex = complexForm

                if (complexForm) {
                    actions.add(NotificationActionSpec.OpenPopup(labels.openPopupToAnswer))
                } else {
                    val opts = event.options
                    when {
                        opts.isEmpty() && event.freeText -> {
                            actions.add(
                                NotificationActionSpec.DirectReply(
                                    label = labels.reply,
                                    hint = labels.replyHint,
                                ),
                            )
                            actions.add(NotificationActionSpec.OpenPopup(labels.openPopup))
                        }
                        opts.size in 1..2 && event.freeText -> {
                            opts.forEach { opt ->
                                actions.add(NotificationActionSpec.OptionButton(opt.id, opt.label))
                            }
                            actions.add(
                                NotificationActionSpec.DirectReply(
                                    label = labels.replyOther,
                                    hint = labels.replyHint,
                                ),
                            )
                        }
                        opts.size in 1..MAX_ANDROID_NOTIFICATION_ACTIONS -> {
                            opts.forEach { opt ->
                                actions.add(NotificationActionSpec.OptionButton(opt.id, opt.label))
                            }
                        }
                        else -> {
                            actions.add(NotificationActionSpec.OpenPopup(labels.openPopup))
                        }
                    }
                }
            }
        }

        val resolvedTitle = when {
            event.title.isNotBlank() && event.kind != "permission" -> event.title
            event.toolName.isNotBlank() -> event.toolName
            event.sessionTitle.isNotBlank() -> event.sessionTitle
            else -> "AndroidCode"
        }
        val resolvedBody = event.summary.ifBlank {
            event.sessionTitle.ifBlank { resolvedTitle }
        }
        val subText = listOf(event.workspaceName, event.sessionTitle)
            .map { it.trim() }
            .filter { it.isNotEmpty() && !it.equals(resolvedTitle, ignoreCase = true) }
            .distinct()
            .joinToString(" · ")
            .ifBlank { null }

        return PlannedInteractionNotification(
            notificationId = interactionNotificationId(event.interactionId),
            title = resolvedTitle,
            body = resolvedBody,
            subText = subText,
            actions = actions.take(MAX_ANDROID_NOTIFICATION_ACTIONS),
            isComplexForm = isComplex,
        )
    }

    fun serializePrefsJson(prefs: CrossProcessNotificationPrefs): String =
        "{\"taskNotificationsEnabled\":${prefs.taskNotificationsEnabled}," +
            "\"notificationSoundEnabled\":${prefs.notificationSoundEnabled}," +
            "\"floatingPopupEnabled\":${prefs.floatingPopupEnabled}," +
            "\"floatingPopupOnlyWhenActive\":${prefs.floatingPopupOnlyWhenActive}}"

    fun parsePrefsJson(raw: String?): CrossProcessNotificationPrefs {
        val obj = MinimalJsonParser.parseObject(raw ?: return CrossProcessNotificationPrefs())
            ?: return CrossProcessNotificationPrefs()
        return CrossProcessNotificationPrefs(
            taskNotificationsEnabled = obj.bool("taskNotificationsEnabled", true),
            notificationSoundEnabled = obj.bool("notificationSoundEnabled", true),
            floatingPopupEnabled = obj.bool("floatingPopupEnabled", false),
            floatingPopupOnlyWhenActive = obj.bool("floatingPopupOnlyWhenActive", false),
        )
    }

    fun serializeActivityJson(snapshot: AgentActivitySnapshot): String =
        "{\"activeCount\":${snapshot.activeCount.coerceAtLeast(0)}," +
            "\"pendingInteractionCount\":${snapshot.pendingInteractionCount.coerceAtLeast(0)}}"

    fun parseActivityJson(raw: String?): AgentActivitySnapshot {
        val obj = MinimalJsonParser.parseObject(raw ?: return AgentActivitySnapshot())
            ?: return AgentActivitySnapshot()
        return AgentActivitySnapshot(
            activeCount = obj.int("activeCount", 0).coerceAtLeast(0),
            pendingInteractionCount = obj.int("pendingInteractionCount", 0).coerceAtLeast(0),
        )
    }

    private fun Map<String, Any?>.str(key: String): String =
        (this[key] as? String)?.trim().orEmpty()

    private fun Map<String, Any?>.bool(key: String, default: Boolean): Boolean =
        when (val v = this[key]) {
            is Boolean -> v
            else -> default
        }

    private fun Map<String, Any?>.int(key: String, default: Int): Int =
        when (val v = this[key]) {
            is Number -> v.toInt()
            else -> default
        }
}

/**
 * Compact RFC-8259 JSON parser in pure Kotlin (handles nested objects, arrays, string escapes,
 * unicode `\uXXXX`, booleans, numbers, nulls) so unit tests run identically on JVM and Android.
 */
internal object MinimalJsonParser {

    @Suppress("UNCHECKED_CAST")
    fun parseObject(raw: String): Map<String, Any?>? {
        val trimmed = raw.trim()
        if (trimmed.isEmpty() || trimmed[0] != '{') return null
        return runCatching {
            val state = Cursor(trimmed)
            val result = state.readValue()
            result as? Map<String, Any?>
        }.getOrNull()
    }

    private class Cursor(private val src: String) {
        private var pos = 0

        fun readValue(): Any? {
            skipWs()
            if (pos >= src.length) return null
            return when (src[pos]) {
                '{' -> readObject()
                '[' -> readArray()
                '"' -> readString()
                't' -> { expect("true"); true }
                'f' -> { expect("false"); false }
                'n' -> { expect("null"); null }
                else -> readNumber()
            }
        }

        private fun readObject(): Map<String, Any?> {
            pos++ // '{'
            val map = LinkedHashMap<String, Any?>()
            skipWs()
            if (pos < src.length && src[pos] == '}') {
                pos++
                return map
            }
            while (pos < src.length) {
                skipWs()
                val key = readString()
                skipWs()
                if (pos >= src.length || src[pos] != ':') throw IllegalArgumentException("Expected ':'")
                pos++
                val value = readValue()
                map[key] = value
                skipWs()
                if (pos < src.length && src[pos] == ',') {
                    pos++
                    continue
                }
                if (pos < src.length && src[pos] == '}') {
                    pos++
                    return map
                }
                throw IllegalArgumentException("Expected ',' or '}'")
            }
            return map
        }

        private fun readArray(): List<Any?> {
            pos++ // '['
            val list = ArrayList<Any?>()
            skipWs()
            if (pos < src.length && src[pos] == ']') {
                pos++
                return list
            }
            while (pos < src.length) {
                list.add(readValue())
                skipWs()
                if (pos < src.length && src[pos] == ',') {
                    pos++
                    continue
                }
                if (pos < src.length && src[pos] == ']') {
                    pos++
                    return list
                }
                throw IllegalArgumentException("Expected ',' or ']'")
            }
            return list
        }

        private fun readString(): String {
            if (pos >= src.length || src[pos] != '"') throw IllegalArgumentException("Expected '\"'")
            pos++
            val sb = StringBuilder()
            while (pos < src.length) {
                val ch = src[pos++]
                when (ch) {
                    '"' -> return sb.toString()
                    '\\' -> {
                        if (pos >= src.length) break
                        when (val esc = src[pos++]) {
                            '"' -> sb.append('"')
                            '\\' -> sb.append('\\')
                            '/' -> sb.append('/')
                            'b' -> sb.append('\b')
                            'f' -> sb.append('\u000C')
                            'n' -> sb.append('\n')
                            'r' -> sb.append('\r')
                            't' -> sb.append('\t')
                            'u' -> {
                                if (pos + 4 <= src.length) {
                                    val hex = src.substring(pos, pos + 4)
                                    pos += 4
                                    sb.append(hex.toInt(16).toChar())
                                }
                            }
                            else -> sb.append(esc)
                        }
                    }
                    else -> sb.append(ch)
                }
            }
            throw IllegalArgumentException("Unterminated string")
        }

        private fun readNumber(): Number {
            val start = pos
            if (pos < src.length && src[pos] == '-') pos++
            while (pos < src.length && (src[pos].isDigit() || src[pos] == '.' || src[pos] == 'e' || src[pos] == 'E' || src[pos] == '+' || src[pos] == '-')) {
                if ((src[pos] == '+' || src[pos] == '-') && pos > start && src[pos - 1] != 'e' && src[pos - 1] != 'E') {
                    break
                }
                pos++
            }
            val token = src.substring(start, pos)
            return token.toLongOrNull() ?: token.toDouble()
        }

        private fun expect(literal: String) {
            if (!src.startsWith(literal, pos)) {
                throw IllegalArgumentException("Expected '$literal'")
            }
            pos += literal.length
        }

        private fun skipWs() {
            while (pos < src.length && src[pos].isWhitespace()) {
                pos++
            }
        }
    }
}
