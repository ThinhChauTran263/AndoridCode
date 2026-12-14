package dev.androidcode.app.domain.model

enum class AgentMode(val wireValue: String) {
    BUILD("build"),
    PLAN("plan"),
    EXPLORE("explore"),
    GOAL("goal"),
    ;

    companion object {
        fun fromWire(value: String): AgentMode =
            entries.firstOrNull { it.wireValue.equals(value, ignoreCase = true) } ?: BUILD
    }
}

enum class BusySendAction {
    STEER,
    QUEUE,
    STOP,
}

enum class SessionStatus {
    IDLE,
    STREAMING,
    WAITING_APPROVAL,
    EXECUTING_TOOL,
    INTERRUPTED,
    CANCELLED,
    ERROR,
    ;

    val isBusy: Boolean
        get() = this == STREAMING || this == WAITING_APPROVAL || this == EXECUTING_TOOL
}

enum class RiskTier {
    LOW,
    MEDIUM,
    HIGH,
}

enum class ApprovalChoice {
    ALLOW_ONCE,
    ALLOW_SESSION,
    DENY,
}

enum class ApiFormatOption(val wireId: String) {
    ANTHROPIC_MESSAGES("anthropic-messages"),
    OPENAI_CHAT_COMPLETIONS("openai-chat-completions"),
    OPENAI_RESPONSES("openai-responses"),
    GOOGLE_GENERATIVE_AI("google-generative-ai"),
    GOOGLE_INTERACTIONS("google-interactions"),
    ;

    companion object {
        fun fromWireId(id: String): ApiFormatOption =
            entries.firstOrNull { it.wireId.equals(id, ignoreCase = true) } ?: OPENAI_CHAT_COMPLETIONS
    }
}

enum class ProviderGroup(val key: String) {
    ZHIPU("Zhipu"),
    GLOBAL("Global"),
    OPENCODE("OpenCode"),
    OTHER("Other"),
    ;

    companion object {
        fun fromKey(key: String): ProviderGroup =
            entries.firstOrNull { it.key.equals(key, ignoreCase = true) } ?: OTHER
    }
}

enum class ProviderHealthDot {
    READY,
    MISSING_KEY,
    DISABLED,
}

data class ModelSpec(
    val id: String,
    val displayName: String = id,
    val contextWindow: Long = 200_000L,
    val maxOutputTokens: Long = 32_768L,
    val supportsVision: Boolean = false,
    val supportsTools: Boolean = true,
    val supportsReasoning: Boolean = true,
    val supportsPromptCache: Boolean = true,
    val enabled: Boolean = true,
) {
    fun contextBadgeLabel(): String = when {
        contextWindow >= 1_000_000L -> "${contextWindow / 1_000_000L}M"
        contextWindow >= 1_000L -> "${contextWindow / 1_000L}K"
        else -> contextWindow.toString()
    }
}

data class ProviderPresetItem(
    val presetId: String,
    val displayName: String,
    val group: ProviderGroup,
    val defaultBaseUrl: String,
    val apiFormat: ApiFormatOption,
    val docsUrl: String,
    val iconKey: String,
    val defaultModels: List<ModelSpec>,
)

data class ProviderProfileItem(
    val id: String,
    val presetId: String,
    val displayName: String,
    val baseUrl: String,
    val apiFormat: ApiFormatOption,
    val credentialRef: String,
    val selectedModelId: String,
    val enabled: Boolean = true,
    val isDefault: Boolean = false,
    val models: List<ModelSpec> = emptyList(),
    val extraHeaders: Map<String, String> = emptyMap(),
    val hasSecretStored: Boolean = false,
) {
    val statusDot: ProviderHealthDot
        get() = when {
            !enabled -> ProviderHealthDot.DISABLED
            hasSecretStored -> ProviderHealthDot.READY
            else -> ProviderHealthDot.MISSING_KEY
        }
}

data class ProviderTestOutcome(
    val ok: Boolean,
    val latencyMs: Long,
    val resolvedModel: String,
    val errorMessage: String,
)

data class WorkspaceItem(
    val id: String,
    val name: String,
    val rootPath: String,
    val backendKind: String = "local_pack",
    val createdAtMs: Long = 0L,
    val lastOpenedAtMs: Long = 0L,
)

data class SessionSummary(
    val id: String,
    val workspaceId: String,
    val providerProfileId: String,
    val modelId: String,
    val title: String,
    val status: SessionStatus = SessionStatus.IDLE,
    val lastSeqId: Long = 0L,
    val inputTokens: Long = 0L,
    val outputTokens: Long = 0L,
    val cachedTokens: Long = 0L,
    val savedTokens: Long = 0L,
    val contextUsed: Long = 0L,
    val contextLimit: Long = 200_000L,
    val autoApproveShell: Boolean = false,
    val updatedAtMs: Long = 0L,
)

data class ToolExecutionCard(
    val callId: String,
    val toolName: String,
    val argumentsSummary: String,
    val outputText: String = "",
    val exitCode: Int? = null,
    val completed: Boolean = false,
    val truncated: Boolean = false,
    val tokensSavedByEconomizer: Long = 0L,
    val outputSummary: String = "",
)

data class FileDiffStatItem(
    val relativePath: String,
    val status: String,
    val linesAdded: Int,
    val linesRemoved: Int,
)

/** One question of an agent `ask_user` form. A typed answer is always allowed besides [options]. */
data class QuestionPromptItem(
    val question: String,
    val header: String = "",
    val options: List<String> = emptyList(),
    val multiple: Boolean = false,
)

/** An agent `ask_user` form shown inline in the assistant turn until the user answers or skips it. */
data class QuestionFormData(
    val requestId: String,
    val callId: String,
    val questions: List<QuestionPromptItem>,
    val answered: Boolean = false,
    val answerSummary: String = "",
)

data class CheckpointCardData(
    val checkpointId: String,
    val filesChanged: Int,
    val linesAdded: Int,
    val linesRemoved: Int,
    val files: List<FileDiffStatItem> = emptyList(),
    val unifiedDiff: String? = null,
    val rolledBack: Boolean = false,
)

data class SubagentStatusItem(
    val subagentId: String,
    val role: String,
    val status: String,
    val summary: String,
)

data class CompactionNotice(
    val tokensBefore: Long,
    val tokensAfter: Long,
    val summaryPreview: String,
)

sealed interface ChatMessageItem {
    val id: String
    val timestampMs: Long

    data class UserMessage(
        override val id: String,
        val text: String,
        val agentMode: AgentMode,
        override val timestampMs: Long,
    ) : ChatMessageItem

    data class AssistantMessage(
        override val id: String,
        val turnId: String,
        val text: String = "",
        val reasoning: String = "",
        val isStreaming: Boolean = false,
        val toolCalls: List<ToolExecutionCard> = emptyList(),
        val questionForms: List<QuestionFormData> = emptyList(),
        val checkpoint: CheckpointCardData? = null,
        val subagents: List<SubagentStatusItem> = emptyList(),
        val compaction: CompactionNotice? = null,
        val errorCode: String? = null,
        val errorMessage: String? = null,
        override val timestampMs: Long = 0L,
    ) : ChatMessageItem
}

data class ApprovalPromptData(
    val requestId: String,
    val sessionId: String,
    val toolName: String,
    val summary: String,
    val cwd: String,
    val riskTier: RiskTier,
)

data class GoalProgressData(
    val iteration: Int,
    val maxIterations: Int,
    val status: String,
    val verificationSummary: String,
)

data class FileNodeItem(
    val relativePath: String,
    val name: String,
    val isDir: Boolean,
    val sizeBytes: Long,
    val gitStatus: String,
)

data class GitFileChangeItem(
    val relativePath: String,
    val indexStatus: String,
    val worktreeStatus: String,
)

data class GitStatusData(
    val branch: String,
    val isGitRepo: Boolean,
    val changes: List<GitFileChangeItem>,
)

data class TerminalTabData(
    val ptyId: String,
    val workspaceId: String,
    val title: String,
    val cwd: String,
    val running: Boolean,
    val exitCode: Int = 0,
    val suspectedPhantomKill: Boolean = false,
)

data class DevServerEndpoint(
    val port: Int,
    val url: String,
    val label: String,
    val verifiedListening: Boolean,
)

data class PreviewConsoleEntry(
    val id: String,
    val level: String,
    val message: String,
    val sourceUrl: String,
    val lineNumber: Int,
    val timestampMs: Long,
)

data class RuntimePackItem(
    val packName: String,
    val version: String,
    val abi: String,
    val installState: String,
    val signatureVerified: Boolean,
    val installedBytes: Long,
    val bytesDone: Long = 0L,
    val bytesTotal: Long = 0L,
    val stage: String = "",
    val errorMessage: String = "",
)

data class SlashCommandItem(
    val name: String,
    val description: String,
    val source: String,
)

data class SkillCatalogItem(
    val name: String,
    val description: String,
    val path: String,
    val active: Boolean,
)

data class MemoryNoteItem(
    val id: String,
    val workspaceId: String,
    val category: String,
    val title: String,
    val content: String,
    val updatedAtMs: Long,
)

data class McpServerItem(
    val id: String,
    val name: String,
    val transport: String,
    val commandOrUrl: String,
    val args: List<String>,
    val enabled: Boolean,
    val status: String,
)

data class SystemHealthSnapshot(
    val coreConnected: Boolean = false,
    val nativeLoaded: Boolean = false,
    val thermalStatus: Int = 0,
    val networkAvailable: Boolean = true,
    val availableMemoryMb: Int = 1024,
    val degradedModeActive: Boolean = false,
    val warningCode: String = "",
)

data class SideChatMessage(
    val id: String,
    val isUser: Boolean,
    val text: String,
    val timestampMs: Long,
)

data class OpenFileTab(
    val relativePath: String,
    val content: String,
    val dirty: Boolean = false,
)

data class PendingImageAttachment(
    val id: String,
    val label: String,
    val jpegBytes: ByteArray,
)

enum class PermissionAccessMode(val wireValue: String) {
    ASK("ask"),
    SESSION("session"),
    FULL_ACCESS("full"),
    READ_ONLY("readonly"),
    ;

    companion object {
        fun fromWire(value: String?): PermissionAccessMode = when (value?.trim()?.lowercase()) {
            "session", "allow_session" -> SESSION
            "full", "full_access", "full-access" -> FULL_ACCESS
            "readonly", "read_only", "read-only" -> READ_ONLY
            else -> ASK
        }
    }
}

data class BuiltinPluginItem(
    val id: String,
    val name: String,
    val description: String,
    val iconKey: String,
    val skillCommand: String,
    val bundledSkills: List<String> = emptyList(),
    val viewerExtensions: List<String> = emptyList(),
    val opensPreviewTab: Boolean = false,
    val isSafetyCore: Boolean = false,
    val enabled: Boolean = true,
) {
    val supportsViewer: Boolean
        get() = opensPreviewTab || viewerExtensions.isNotEmpty()
}

object ReasoningEffortValues {
    const val HEADER_KEY: String = "x-androidcode-reasoning-effort"
    const val DEFAULT: String = "default"
    const val OFF: String = "off"
    const val LOW: String = "low"
    const val MEDIUM: String = "medium"
    const val HIGH: String = "high"
    const val EXTRA_HIGH: String = "extra_high"

    val ordered: List<String> = listOf(DEFAULT, OFF, LOW, MEDIUM, HIGH, EXTRA_HIGH)

    fun normalize(raw: String?): String = when (raw?.trim()?.lowercase()) {
        null, "", "default", "auto" -> DEFAULT
        "off", "disabled", "none" -> OFF
        "low" -> LOW
        "medium", "med" -> MEDIUM
        "high" -> HIGH
        "extra_high", "extra-high", "xhigh", "max" -> EXTRA_HIGH
        else -> DEFAULT
    }
}
