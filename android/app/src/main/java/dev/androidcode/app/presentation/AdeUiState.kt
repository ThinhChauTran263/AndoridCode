package dev.androidcode.app.presentation

import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.domain.catalog.ZCodeCatalogDefaults
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.ApprovalPromptData
import dev.androidcode.app.domain.model.ChatMessageItem
import dev.androidcode.app.domain.model.CheckpointCardData
import dev.androidcode.app.domain.model.DevServerEndpoint
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitStatusData
import dev.androidcode.app.domain.model.GoalProgressData
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.OpenFileTab
import dev.androidcode.app.domain.model.PendingImageAttachment
import dev.androidcode.app.domain.model.PreviewConsoleEntry
import dev.androidcode.app.domain.model.ProviderPresetItem
import dev.androidcode.app.domain.model.ProviderProfileItem
import dev.androidcode.app.domain.model.ProviderTestOutcome
import dev.androidcode.app.domain.model.RuntimePackItem
import dev.androidcode.app.domain.model.SessionStatus
import dev.androidcode.app.domain.model.SessionSummary
import dev.androidcode.app.domain.model.SideChatMessage
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.domain.model.SlashCommandItem
import dev.androidcode.app.domain.model.SubagentStatusItem
import dev.androidcode.app.domain.model.SystemHealthSnapshot
import dev.androidcode.app.domain.model.TerminalTabData
import dev.androidcode.app.domain.model.WorkspaceItem

enum class PrimaryTab {
    AGENT,
    CODE,
    TERMINAL,
    PREVIEW,
}

enum class OverlayPanel {
    NONE,
    PROVIDERS,
    WORKSPACE_HUB,
    PACKS,
    SKILLS,
    MCP,
    MEMORY,
    LICENSES,
    ONBOARDING,
}

enum class WorkspaceHubTab {
    FILES,
    GIT,
    CHECKPOINTS,
    SKILLS,
    MCP,
    PLUGINS,
    SUBAGENTS,
    MEMORY,
    RUNTIME,
}

data class AdeUiState(
    val activeTab: PrimaryTab = PrimaryTab.AGENT,
    val splitSecondaryTab: PrimaryTab = PrimaryTab.CODE,
    val splitPaneEnabled: Boolean = true,
    val overlayPanel: OverlayPanel = OverlayPanel.NONE,
    val activeWorkspaceHubTab: WorkspaceHubTab = WorkspaceHubTab.FILES,
    val showOnboardingBanner: Boolean = false,
    val themeMode: AppThemeMode = AppThemeMode.DARK,
    val languageTag: String = "en",
    val health: SystemHealthSnapshot = SystemHealthSnapshot(),
    val preferredRuntimeBackend: String = "",
    val terminalFontSizeSp: Float = 13.5f,

    // Workspaces & Sessions
    val workspaces: List<WorkspaceItem> = emptyList(),
    val activeWorkspaceId: String = "",
    val sessions: List<SessionSummary> = emptyList(),
    val activeSessionId: String = "",

    // Agent Chat
    val messages: List<ChatMessageItem> = emptyList(),
    val sessionStatus: SessionStatus = SessionStatus.IDLE,
    val agentMode: AgentMode = AgentMode.BUILD,
    val queuedPrompts: List<String> = emptyList(),
    val pendingApproval: ApprovalPromptData? = null,
    val goalProgress: GoalProgressData? = null,
    val slashCommands: List<SlashCommandItem> = emptyList(),
    val sideChatOpen: Boolean = false,
    val sideChatMessages: List<SideChatMessage> = emptyList(),
    val pendingAttachments: List<PendingImageAttachment> = emptyList(),

    // Providers (ZCode BYOK)
    val providerPresets: List<ProviderPresetItem> = ZCodeCatalogDefaults.presets,
    val providerProfiles: List<ProviderProfileItem> = emptyList(),
    val selectedProviderId: String? = null,
    val testingProviderId: String? = null,
    val providerTestOutcomes: Map<String, ProviderTestOutcome> = emptyMap(),

    // Code Editor & Git
    val fileTree: List<FileNodeItem> = emptyList(),
    val openFiles: List<OpenFileTab> = emptyList(),
    val activeFilePath: String? = null,
    val editorContent: String = "",
    val editorDirty: Boolean = false,
    val gitStatus: GitStatusData = GitStatusData("main", false, emptyList()),
    val activeGitDiff: String = "",
    val gitSheetOpen: Boolean = false,

    // Terminal
    val terminalTabs: List<TerminalTabData> = emptyList(),
    val activePtyId: String? = null,

    // Preview
    val devServerPorts: List<DevServerEndpoint> = emptyList(),
    val previewUrl: String = "http://localhost:5173",
    val previewConsoleEntries: List<PreviewConsoleEntry> = emptyList(),
    val pendingScreenshotRequestId: String? = null,
    val pendingScreenshotMaxWidth: Int = 720,

    // Packs, Skills, MCP, Memory
    val runtimePacks: List<RuntimePackItem> = emptyList(),
    val skills: List<SkillCatalogItem> = emptyList(),
    val memoryNotes: List<MemoryNoteItem> = emptyList(),
    val mcpServers: List<McpServerItem> = emptyList(),
) {
    val activeWorkspace: WorkspaceItem?
        get() = workspaces.firstOrNull { it.id == activeWorkspaceId } ?: workspaces.firstOrNull()

    val activeSession: SessionSummary?
        get() = sessions.firstOrNull { it.id == activeSessionId } ?: sessions.firstOrNull()

    val activeProviderProfile: ProviderProfileItem?
        get() = providerProfiles.firstOrNull { it.id == activeSession?.providerProfileId }
            ?: providerProfiles.firstOrNull { it.isDefault }
            ?: providerProfiles.firstOrNull()

    val activeModelLabel: String
        get() = activeSession?.modelId?.takeIf { it.isNotBlank() }
            ?: activeProviderProfile?.selectedModelId.orEmpty()

    val effectiveRuntimeBackend: String
        get() = preferredRuntimeBackend.takeIf { it.isNotBlank() }
            ?: activeWorkspace?.backendKind?.takeIf { it.isNotBlank() }
            ?: "local_pack"

    val checkpoints: List<CheckpointCardData>
        get() = messages
            .filterIsInstance<ChatMessageItem.AssistantMessage>()
            .mapNotNull { it.checkpoint }
            .asReversed()

    val subagentRuns: List<SubagentStatusItem>
        get() = messages
            .filterIsInstance<ChatMessageItem.AssistantMessage>()
            .flatMap { it.subagents }
            .associateBy { it.subagentId }
            .values
            .toList()

    val discoveredPluginFiles: List<FileNodeItem>
        get() = fileTree.filter { node ->
            !node.isDir && (
                node.relativePath.contains(".androidcode/plugins/") ||
                    node.relativePath.endsWith(".androidcode/hooks.json")
                )
        }

    val discoveredSubagentFiles: List<FileNodeItem>
        get() = fileTree.filter { node ->
            !node.isDir && node.relativePath.contains(".androidcode/agents/")
        }
}

sealed interface AdeEffect {
    data class ToastMessage(val message: String) : AdeEffect
    data class OpenExternalUrl(val url: String) : AdeEffect
    data class CopyText(val text: String) : AdeEffect
    data class ApplyLanguage(val languageTag: String) : AdeEffect
}
