package dev.androidcode.app.domain.gateway

import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.QuestionFormData
import dev.androidcode.app.domain.model.ApprovalChoice
import dev.androidcode.app.domain.model.ApprovalPromptData
import dev.androidcode.app.domain.model.CheckpointCardData
import dev.androidcode.app.domain.model.CompactionNotice
import dev.androidcode.app.domain.model.DevServerEndpoint
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitStatusData
import dev.androidcode.app.domain.model.GoalProgressData
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.PreviewConsoleEntry
import dev.androidcode.app.domain.model.ProviderPresetItem
import dev.androidcode.app.domain.model.ProviderProfileItem
import dev.androidcode.app.domain.model.ProviderTestOutcome
import dev.androidcode.app.domain.model.RuntimePackItem
import dev.androidcode.app.domain.model.SessionStatus
import dev.androidcode.app.domain.model.SessionSummary
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.domain.model.SlashCommandItem
import dev.androidcode.app.domain.model.SubagentStatusItem
import dev.androidcode.app.domain.model.SystemHealthSnapshot
import dev.androidcode.app.domain.model.TerminalTabData
import dev.androidcode.app.domain.model.WorkspaceItem
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
import java.io.FileDescriptor

/**
 * Domain-level events emitted by `:core` (mapped from Protobuf `ServerEnvelope`).
 */
sealed interface CoreDomainEvent {
    data class SessionStateUpdated(
        val sessionId: String,
        val seqId: Long,
        val status: SessionStatus,
    ) : CoreDomainEvent

    data class UserPromptEcho(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val text: String,
        val mode: AgentMode,
        val timestampMs: Long,
    ) : CoreDomainEvent

    data class AssistantStreamDelta(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val textChunk: String,
        val reasoningChunk: String,
        val isFinal: Boolean,
        val timestampMs: Long,
    ) : CoreDomainEvent

    data class ToolStarted(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val callId: String,
        val toolName: String,
        val argumentsSummary: String,
    ) : CoreDomainEvent

    data class ToolOutput(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val callId: String,
        val chunk: String,
    ) : CoreDomainEvent

    data class ToolCompleted(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val callId: String,
        val toolName: String,
        val exitCode: Int,
        val truncated: Boolean,
        val tokensSaved: Long,
        val outputSummary: String,
    ) : CoreDomainEvent

    data class QuestionAsked(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val form: QuestionFormData,
    ) : CoreDomainEvent

    /** The core cut the conversation back to the user prompt at [userPromptIndex] (prompt edit). */
    data class ConversationTruncated(
        val sessionId: String,
        val seqId: Long,
        val userPromptIndex: Int,
    ) : CoreDomainEvent

    data class ApprovalRequested(
        val seqId: Long,
        val prompt: ApprovalPromptData,
    ) : CoreDomainEvent

    data class ApprovalResolved(
        val seqId: Long,
        val requestId: String,
        val choice: ApprovalChoice,
    ) : CoreDomainEvent

    data class CheckpointRecorded(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val checkpoint: CheckpointCardData,
    ) : CoreDomainEvent

    data class TokenUsageChanged(
        val sessionId: String,
        val seqId: Long,
        val inputTokens: Long,
        val outputTokens: Long,
        val cachedTokens: Long,
        val savedTokens: Long,
        val contextUsed: Long,
        val contextLimit: Long,
    ) : CoreDomainEvent

    data class CompactionCompleted(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val notice: CompactionNotice,
    ) : CoreDomainEvent

    data class GoalProgressed(
        val sessionId: String,
        val seqId: Long,
        val progress: GoalProgressData,
    ) : CoreDomainEvent

    data class SubagentUpdated(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val subagent: SubagentStatusItem,
    ) : CoreDomainEvent

    data class SessionErrored(
        val sessionId: String,
        val turnId: String,
        val seqId: Long,
        val code: String,
        val message: String,
        val retryable: Boolean,
    ) : CoreDomainEvent

    data class DevServerPortsChanged(
        val workspaceId: String,
        val ports: List<DevServerEndpoint>,
    ) : CoreDomainEvent

    data class PreviewScreenshotAsked(
        val requestId: String,
        val workspaceId: String,
        val maxWidthPx: Int,
    ) : CoreDomainEvent

    data class PackProgressUpdated(
        val packName: String,
        val stage: String,
        val bytesDone: Long,
        val bytesTotal: Long,
        val errorMessage: String,
    ) : CoreDomainEvent

    data class SystemHealthUpdated(
        val health: SystemHealthSnapshot,
    ) : CoreDomainEvent
}

data class PtyAttachResult(
    val ptyId: String,
    val historyReplay: ByteArray,
    val fileDescriptor: FileDescriptor?,
)

/**
 * Clean Architecture repository/gateway boundary between `:ui` presentation and `:core` IPC/Keystore.
 */
interface CoreGateway {
    val events: Flow<CoreDomainEvent>
    val health: StateFlow<SystemHealthSnapshot>

    suspend fun connect()
    suspend fun disconnect()

    // Workspaces & Files
    suspend fun listWorkspaces(): Result<List<WorkspaceItem>>
    suspend fun createWorkspace(name: String, rootPath: String = ""): Result<WorkspaceItem>
    suspend fun listFileTree(workspaceId: String, relativeDir: String = "", maxDepth: Int = 5): Result<List<FileNodeItem>>
    suspend fun readFile(workspaceId: String, relativePath: String): Result<String>
    suspend fun writeFile(workspaceId: String, relativePath: String, content: String): Result<Long>

    // Providers & Keystore secrets
    suspend fun listProviderCatalog(): Result<List<ProviderPresetItem>>
    suspend fun listProviderProfiles(): Result<List<ProviderProfileItem>>
    suspend fun upsertProviderProfile(profile: ProviderProfileItem, newApiKey: CharArray? = null): Result<ProviderProfileItem>
    suspend fun deleteProviderProfile(profileId: String, credentialRef: String): Result<Unit>
    suspend fun testProviderProfile(profileId: String, modelId: String): Result<ProviderTestOutcome>

    // Sessions, Agent SQ/EQ, Approvals & Checkpoints
    suspend fun listSessions(workspaceId: String): Result<List<SessionSummary>>
    suspend fun createSession(workspaceId: String, providerProfileId: String, modelId: String, title: String): Result<SessionSummary>
    suspend fun subscribeSession(sessionId: String, afterSeqId: Long): Result<Unit>
    suspend fun submitPrompt(
        sessionId: String,
        text: String,
        modelOverride: String = "",
        mode: AgentMode = AgentMode.BUILD,
        attachments: List<Pair<String, ByteArray>> = emptyList(),
    ): Result<Unit>
    suspend fun cancelTurn(sessionId: String): Result<Unit>
    suspend fun compactSession(sessionId: String, force: Boolean = false): Result<Unit>
    suspend fun startGoal(
        sessionId: String,
        objective: String,
        verificationCommands: List<String>,
        maxIterations: Int = 5,
        maxTokenBudget: Long = 200_000L,
    ): Result<Unit>
    suspend fun respondApproval(requestId: String, choice: ApprovalChoice): Result<Unit>

    /** Answers an `ask_user` form: one list per question, or `null` when the user skipped it. */
    suspend fun answerQuestion(requestId: String, answers: List<List<String>>?): Result<Unit>

    /** Replaces the sent prompt at [promptIndex] (of [promptCount] shown) with [text] and reruns it. */
    suspend fun editPrompt(
        sessionId: String,
        promptIndex: Int,
        promptCount: Int,
        text: String,
        mode: AgentMode,
    ): Result<Unit>
    suspend fun getCheckpointDiff(checkpointId: String): Result<String>
    suspend fun rollbackCheckpoint(checkpointId: String): Result<Int>

    // PTY / Terminal
    suspend fun createPty(workspaceId: String, title: String, cols: Int, rows: Int): Result<TerminalTabData>
    suspend fun attachPty(ptyId: String): Result<PtyAttachResult>
    suspend fun resizePty(ptyId: String, cols: Int, rows: Int): Result<Unit>
    suspend fun signalPty(ptyId: String, signal: Int): Result<Unit>
    suspend fun closePty(ptyId: String): Result<Unit>

    // Git
    suspend fun getGitStatus(workspaceId: String): Result<GitStatusData>
    suspend fun getGitDiff(workspaceId: String, relativePath: String = "", staged: Boolean = false): Result<String>
    suspend fun commitGit(workspaceId: String, message: String, paths: List<String> = emptyList()): Result<String>

    // Preview Bridge
    suspend fun sendPreviewConsoleEvent(workspaceId: String, entry: PreviewConsoleEntry): Result<Unit>
    suspend fun sendPreviewScreenshotReply(
        requestId: String,
        jpegBytes: ByteArray,
        width: Int,
        height: Int,
        errorMessage: String = "",
    ): Result<Unit>

    // Packs, Slash Commands, Skills, Memory, MCP
    suspend fun listRuntimePacks(): Result<List<RuntimePackItem>>
    suspend fun installRuntimePack(packName: String): Result<Unit>
    suspend fun listSlashCommands(workspaceId: String): Result<List<SlashCommandItem>>
    suspend fun listSkills(workspaceId: String): Result<List<SkillCatalogItem>>
    suspend fun queryMemory(workspaceId: String, query: String, limit: Int = 50): Result<List<MemoryNoteItem>>
    suspend fun upsertMemory(entry: MemoryNoteItem): Result<Unit>
    suspend fun listMcpServers(workspaceId: String): Result<List<McpServerItem>>
    suspend fun upsertMcpServer(workspaceId: String, server: McpServerItem): Result<Unit>
}
