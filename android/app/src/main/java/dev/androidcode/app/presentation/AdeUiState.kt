package dev.androidcode.app.presentation

import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.data.preferences.UiShellMode
import dev.androidcode.app.domain.catalog.BuiltinPluginsCatalog
import dev.androidcode.app.domain.catalog.ZCodeCatalogDefaults
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.ApprovalPromptData
import dev.androidcode.app.domain.model.BuiltinPluginItem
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
import dev.androidcode.app.domain.model.PermissionAccessMode
import dev.androidcode.app.domain.model.PreviewConsoleEntry
import dev.androidcode.app.domain.model.ProviderPresetItem
import dev.androidcode.app.domain.model.ProviderProfileItem
import dev.androidcode.app.domain.model.ProviderTestOutcome
import dev.androidcode.app.domain.model.ReasoningEffortValues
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
    RUNTIME_ENVIRONMENTS,
    STORAGE,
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
    val uiShellMode: UiShellMode = UiShellMode.ZCODE_WEB,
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
    val permissionMode: PermissionAccessMode = PermissionAccessMode.ASK,
    val selectedReasoningEffort: String = ReasoningEffortValues.DEFAULT,
    val composerDraft: String = "",
    val queuedPrompts: List<String> = emptyList(),
    val pendingApproval: ApprovalPromptData? = null,
    val goalProgress: GoalProgressData? = null,
    val slashCommands: List<SlashCommandItem> = BuiltinPluginsCatalog.defaultSlashCommands,
    val sideChatOpen: Boolean = false,
    val sideChatMessages: List<SideChatMessage> = emptyList(),
    val pendingAttachments: List<PendingImageAttachment> = emptyList(),

    // Built-in Official Plugins & Native On-Device Document Viewer
    val builtinPlugins: List<BuiltinPluginItem> = BuiltinPluginsCatalog.allPlugins,
    val activeDocumentViewerPath: String? = null,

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

    // Preview / In-App Browser
    val devServerPorts: List<DevServerEndpoint> = emptyList(),
    val previewUrl: String = "",
    val previewOpenNonce: Int = 0,
    val previewConsoleEntries: List<PreviewConsoleEntry> = emptyList(),
    val pendingScreenshotRequestId: String? = null,
    val pendingScreenshotMaxWidth: Int = 720,
    val pendingVaultAutofill: VaultBrowserAutofillState? = null,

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

    val officialPlugins: List<BuiltinPluginItem>
        get() = builtinPlugins.filter { !it.isSafetyCore }

    val effectiveSlashCommands: List<SlashCommandItem>
        get() {
            val seen = LinkedHashMap<String, SlashCommandItem>()
            for (cmd in slashCommands) {
                val normalizedName = if (cmd.name.startsWith("/")) cmd.name else "/${cmd.name}"
                seen[normalizedName.lowercase()] = cmd.copy(name = normalizedName)
            }
            for (fallback in BuiltinPluginsCatalog.defaultSlashCommands) {
                seen.putIfAbsent(fallback.name.lowercase(), fallback)
            }
            return seen.values.toList()
        }

    val effectiveSkills: List<SkillCatalogItem>
        get() {
            val disabledPluginSkills = builtinPlugins
                .filter { !it.enabled && !it.isSafetyCore }
                .flatMap { it.bundledSkills }
                .map { it.lowercase() }
                .toSet()
            val seen = LinkedHashMap<String, SkillCatalogItem>()
            for (skill in skills) {
                seen[skill.name.lowercase()] = skill
            }
            for (bundled in BuiltinPluginsCatalog.defaultBundledSkills) {
                val key = bundled.name.lowercase()
                if (key !in disabledPluginSkills) {
                    seen.putIfAbsent(key, bundled)
                }
            }
            return seen.values.toList()
        }
}

sealed interface AdeEffect {
    data class ToastMessage(val message: String) : AdeEffect
    data class OpenExternalUrl(val url: String) : AdeEffect
    data class CopyText(val text: String) : AdeEffect
    data class ApplyLanguage(val languageTag: String) : AdeEffect
}

data class VaultBrowserAutofillState(
    val vaultId: String = "",
    val keystoreRef: String = "",
    val kind: String = "login",
    val label: String = "",
    val allowedDomains: List<String> = emptyList(),
    val targetOrigin: String = "",
    val originApproved: Boolean = true,
    val requiresOriginApproval: Boolean = false,
    val isPunycodeWarning: Boolean = false,
    val visionDuringFill: String = "blocked",
    val username: String = "",
    val cardholderName: String = "",
    val expiry: String = "",
    val contactJson: String = "",
    val orderSummary: String = "",
    val requiresConfirmation: Boolean = false,
    val biometricRequired: Boolean = false,
    val biometricPromptTitle: String = "",
    val autoTriggerBiometric: Boolean = false,
    val maskSensitiveDom: Boolean = true,
    val botName: String = "",
    val nonce: Int = 0,
)
