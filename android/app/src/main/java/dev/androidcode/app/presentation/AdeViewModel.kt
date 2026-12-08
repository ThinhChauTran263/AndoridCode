package dev.androidcode.app.presentation

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dev.androidcode.app.data.preferences.AppThemeMode
import dev.androidcode.app.domain.gateway.CoreDomainEvent
import dev.androidcode.app.domain.gateway.CoreGateway
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.ApprovalChoice
import dev.androidcode.app.domain.model.BusySendAction
import dev.androidcode.app.domain.model.ChatMessageItem
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.ModelSpec
import dev.androidcode.app.domain.model.OpenFileTab
import dev.androidcode.app.domain.model.PendingImageAttachment
import dev.androidcode.app.domain.model.PreviewConsoleEntry
import dev.androidcode.app.domain.model.ProviderPresetItem
import dev.androidcode.app.domain.model.ProviderProfileItem
import dev.androidcode.app.domain.model.ProviderTestOutcome
import dev.androidcode.app.domain.model.SessionStatus
import dev.androidcode.app.domain.model.SideChatMessage
import dev.androidcode.app.domain.model.ToolExecutionCard
import dev.androidcode.app.domain.security.SecretMasker
import dev.androidcode.terminal.ExternalFdTerminalSession
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.net.URI
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/**
 * Unidirectional StateFlow ViewModel coordinating all ADE panes (Agent, Code, Terminal, Preview,
 * ZCode Provider Settings, Packs, Skills, MCP, Memory). Holds [ExternalFdTerminalSession]s and
 * streaming buffers safely across window resizes and split-pane transitions.
 */
class AdeViewModel(
    private val gateway: CoreGateway,
    initialThemeMode: AppThemeMode = AppThemeMode.DARK,
    initialLanguageTag: String = "en",
    showInitialOnboarding: Boolean = false,
    private val onPersistTheme: (AppThemeMode) -> Unit = {},
    private val onPersistLanguage: (String) -> Unit = {},
    private val onPersistOnboardingDismissed: () -> Unit = {},
) : ViewModel() {

    private val _uiState = MutableStateFlow(
        AdeUiState(
            themeMode = initialThemeMode,
            languageTag = initialLanguageTag,
            showOnboardingBanner = showInitialOnboarding,
        ),
    )
    val uiState: StateFlow<AdeUiState> = _uiState.asStateFlow()

    private val _effects = MutableSharedFlow<AdeEffect>(extraBufferCapacity = 32)
    val effects: SharedFlow<AdeEffect> = _effects.asSharedFlow()

    private val terminalSessions = ConcurrentHashMap<String, ExternalFdTerminalSession>()
    private val lastSeqBySession = ConcurrentHashMap<String, Long>()

    init {
        observeCoreStreams()
        bootstrap()
    }

    fun getTerminalSession(ptyId: String): ExternalFdTerminalSession? = terminalSessions[ptyId]

    private fun bootstrap() {
        viewModelScope.launch {
            gateway.connect()
            hydrateFromCore()
        }
    }

    private suspend fun hydrateFromCore() {
        val catalog = gateway.listProviderCatalog().getOrDefault(_uiState.value.providerPresets)
        val profiles = gateway.listProviderProfiles().getOrDefault(emptyList())
        val workspaces = gateway.listWorkspaces().getOrDefault(emptyList())
        val activeWsId = workspaces.firstOrNull()?.id.orEmpty()
        val sessions = if (activeWsId.isNotEmpty()) {
            gateway.listSessions(activeWsId).getOrDefault(emptyList())
        } else {
            emptyList()
        }
        val activeSessId = sessions.firstOrNull()?.id.orEmpty()
        val packs = gateway.listRuntimePacks().getOrDefault(emptyList())

        _uiState.update { state ->
            val validWsId = state.activeWorkspaceId.takeIf { cur ->
                cur.isNotBlank() && workspaces.any { it.id == cur }
            } ?: activeWsId
            val validSessId = state.activeSessionId.takeIf { cur ->
                cur.isNotBlank() && sessions.any { it.id == cur }
            } ?: activeSessId
            val validProviderId = state.selectedProviderId?.takeIf { cur ->
                profiles.any { it.id == cur }
            } ?: profiles.firstOrNull()?.id
            state.copy(
                providerPresets = catalog,
                providerProfiles = profiles,
                selectedProviderId = validProviderId,
                workspaces = workspaces,
                activeWorkspaceId = validWsId,
                sessions = sessions,
                activeSessionId = validSessId,
                runtimePacks = packs,
            )
        }

        val resolvedSessionId = _uiState.value.activeSessionId
        if (resolvedSessionId.isNotEmpty()) {
            gateway.subscribeSession(resolvedSessionId, lastSeqBySession[resolvedSessionId] ?: 0L)
        }
        val resolvedWsId = _uiState.value.activeWorkspaceId
        if (resolvedWsId.isNotEmpty()) {
            refreshWorkspaceAuxiliaryData(resolvedWsId)
        }
    }

    private fun refreshWorkspaceAuxiliaryData(workspaceId: String) {
        viewModelScope.launch {
            val files = gateway.listFileTree(workspaceId).getOrDefault(emptyList())
            val git = gateway.getGitStatus(workspaceId).getOrNull()
            val commands = gateway.listSlashCommands(workspaceId).getOrDefault(emptyList())
            val skills = gateway.listSkills(workspaceId).getOrDefault(emptyList())
            val memory = gateway.queryMemory(workspaceId, "").getOrDefault(emptyList())
            val mcp = gateway.listMcpServers(workspaceId).getOrDefault(emptyList())
            _uiState.update { state ->
                state.copy(
                    fileTree = files,
                    gitStatus = git ?: state.gitStatus,
                    slashCommands = commands,
                    skills = skills,
                    memoryNotes = memory,
                    mcpServers = mcp,
                )
            }
            if (_uiState.value.activeFilePath == null) {
                val starter = files.firstOrNull { !it.isDir && it.relativePath.endsWith("index.ts") }
                    ?: files.firstOrNull { !it.isDir && (it.relativePath.endsWith(".kt") || it.relativePath.endsWith(".ts") || it.relativePath.endsWith(".py") || it.relativePath.endsWith(".rs")) }
                    ?: files.firstOrNull { !it.isDir }
                if (starter != null) {
                    openFile(starter.relativePath)
                }
            }
        }
    }

    private fun observeCoreStreams() {
        viewModelScope.launch {
            var wasConnected = false
            gateway.health.collect { snap ->
                _uiState.update { it.copy(health = snap) }
                if (snap.coreConnected && !wasConnected) {
                    wasConnected = true
                    launch { hydrateFromCore() }
                } else if (!snap.coreConnected) {
                    wasConnected = false
                }
            }
        }
        viewModelScope.launch {
            gateway.events.collect { event ->
                handleCoreEvent(event)
            }
        }
    }

    private fun handleCoreEvent(event: CoreDomainEvent) {
        when (event) {
            is CoreDomainEvent.SessionStateUpdated -> {
                lastSeqBySession[event.sessionId] = maxOf(lastSeqBySession[event.sessionId] ?: 0L, event.seqId)
                _uiState.update { state ->
                    val updatedSessions = state.sessions.map { s ->
                        if (s.id == event.sessionId) s.copy(status = event.status, lastSeqId = event.seqId) else s
                    }
                    state.copy(
                        sessions = updatedSessions,
                        sessionStatus = if (state.activeSessionId == event.sessionId) event.status else state.sessionStatus,
                    )
                }
                if (event.status == SessionStatus.IDLE && event.sessionId == _uiState.value.activeSessionId) {
                    drainNextQueuedPrompt()
                }
            }

            is CoreDomainEvent.UserPromptEcho -> {
                lastSeqBySession[event.sessionId] = maxOf(lastSeqBySession[event.sessionId] ?: 0L, event.seqId)
                if (event.sessionId != _uiState.value.activeSessionId) return
                _uiState.update { state ->
                    val msgId = "user-${event.seqId}"
                    if (state.messages.any { it.id == msgId }) return@update state
                    state.copy(
                        messages = state.messages + ChatMessageItem.UserMessage(
                            id = msgId,
                            text = event.text,
                            agentMode = event.mode,
                            timestampMs = event.timestampMs,
                        ),
                    )
                }
            }

            is CoreDomainEvent.AssistantStreamDelta -> {
                lastSeqBySession[event.sessionId] = maxOf(lastSeqBySession[event.sessionId] ?: 0L, event.seqId)
                if (event.sessionId != _uiState.value.activeSessionId) return
                val safeText = SecretMasker.mask(event.textChunk)
                val safeReasoning = SecretMasker.mask(event.reasoningChunk)
                updateOrCreateAssistantTurn(event.turnId, event.timestampMs) { existing ->
                    existing.copy(
                        text = existing.text + safeText,
                        reasoning = existing.reasoning + safeReasoning,
                        isStreaming = !event.isFinal,
                    )
                }
            }

            is CoreDomainEvent.ToolStarted -> {
                lastSeqBySession[event.sessionId] = maxOf(lastSeqBySession[event.sessionId] ?: 0L, event.seqId)
                if (event.sessionId != _uiState.value.activeSessionId) return
                updateOrCreateAssistantTurn(event.turnId, System.currentTimeMillis()) { existing ->
                    val card = ToolExecutionCard(
                        callId = event.callId,
                        toolName = event.toolName,
                        argumentsSummary = SecretMasker.mask(event.argumentsSummary),
                    )
                    existing.copy(toolCalls = existing.toolCalls + card)
                }
            }

            is CoreDomainEvent.ToolOutput -> {
                lastSeqBySession[event.sessionId] = maxOf(lastSeqBySession[event.sessionId] ?: 0L, event.seqId)
                if (event.sessionId != _uiState.value.activeSessionId) return
                val maskedChunk = SecretMasker.mask(event.chunk)
                updateOrCreateAssistantTurn(event.turnId, System.currentTimeMillis()) { existing ->
                    existing.copy(
                        toolCalls = existing.toolCalls.map { tc ->
                            if (tc.callId == event.callId) {
                                tc.copy(outputText = tc.outputText + maskedChunk)
                            } else {
                                tc
                            }
                        },
                    )
                }
            }

            is CoreDomainEvent.ToolCompleted -> {
                lastSeqBySession[event.sessionId] = maxOf(lastSeqBySession[event.sessionId] ?: 0L, event.seqId)
                if (event.sessionId != _uiState.value.activeSessionId) return
                val maskedSummary = SecretMasker.mask(event.outputSummary)
                updateOrCreateAssistantTurn(event.turnId, System.currentTimeMillis()) { existing ->
                    existing.copy(
                        toolCalls = existing.toolCalls.map { tc ->
                            if (tc.callId == event.callId) {
                                tc.copy(
                                    exitCode = event.exitCode,
                                    completed = true,
                                    truncated = event.truncated,
                                    tokensSavedByEconomizer = event.tokensSaved,
                                    outputSummary = maskedSummary,
                                )
                            } else {
                                tc
                            }
                        },
                    )
                }
            }

            is CoreDomainEvent.ApprovalRequested -> {
                _uiState.update {
                    it.copy(
                        pendingApproval = event.prompt.copy(
                            summary = SecretMasker.mask(event.prompt.summary),
                        ),
                        sessionStatus = SessionStatus.WAITING_APPROVAL,
                    )
                }
            }

            is CoreDomainEvent.ApprovalResolved -> {
                _uiState.update { state ->
                    val remaining = if (state.pendingApproval?.requestId == event.requestId) {
                        null
                    } else {
                        state.pendingApproval
                    }
                    state.copy(pendingApproval = remaining)
                }
            }

            is CoreDomainEvent.CheckpointRecorded -> {
                lastSeqBySession[event.sessionId] = maxOf(lastSeqBySession[event.sessionId] ?: 0L, event.seqId)
                if (event.sessionId != _uiState.value.activeSessionId) return
                updateOrCreateAssistantTurn(event.turnId, System.currentTimeMillis()) { existing ->
                    existing.copy(checkpoint = event.checkpoint)
                }
            }

            is CoreDomainEvent.TokenUsageChanged -> {
                _uiState.update { state ->
                    state.copy(
                        sessions = state.sessions.map { s ->
                            if (s.id == event.sessionId) {
                                s.copy(
                                    inputTokens = event.inputTokens,
                                    outputTokens = event.outputTokens,
                                    cachedTokens = event.cachedTokens,
                                    savedTokens = event.savedTokens,
                                    contextUsed = event.contextUsed.takeIf { it > 0L } ?: (event.inputTokens + event.outputTokens),
                                    contextLimit = event.contextLimit.takeIf { it > 0L } ?: s.contextLimit,
                                )
                            } else {
                                s
                            }
                        },
                    )
                }
            }

            is CoreDomainEvent.CompactionCompleted -> {
                if (event.sessionId != _uiState.value.activeSessionId) return
                updateOrCreateAssistantTurn(event.turnId, System.currentTimeMillis()) { existing ->
                    existing.copy(compaction = event.notice)
                }
            }

            is CoreDomainEvent.GoalProgressed -> {
                if (event.sessionId != _uiState.value.activeSessionId) return
                _uiState.update { it.copy(goalProgress = event.progress) }
            }

            is CoreDomainEvent.SubagentUpdated -> {
                if (event.sessionId != _uiState.value.activeSessionId) return
                updateOrCreateAssistantTurn(event.turnId, System.currentTimeMillis()) { existing ->
                    val others = existing.subagents.filterNot { it.subagentId == event.subagent.subagentId }
                    existing.copy(subagents = others + event.subagent)
                }
            }

            is CoreDomainEvent.SessionErrored -> {
                if (event.sessionId != _uiState.value.activeSessionId) return
                val masked = SecretMasker.mask(event.message)
                updateOrCreateAssistantTurn(event.turnId, System.currentTimeMillis()) { existing ->
                    existing.copy(
                        isStreaming = false,
                        errorCode = event.code,
                        errorMessage = masked,
                    )
                }
                _uiState.update { it.copy(sessionStatus = SessionStatus.ERROR) }
            }

            is CoreDomainEvent.DevServerPortsChanged -> {
                _uiState.update { state ->
                    val firstUrl = event.ports.firstOrNull()?.url
                    state.copy(
                        devServerPorts = event.ports,
                        previewUrl = firstUrl ?: state.previewUrl,
                    )
                }
            }

            is CoreDomainEvent.PreviewScreenshotAsked -> {
                _uiState.update {
                    it.copy(
                        pendingScreenshotRequestId = event.requestId,
                        pendingScreenshotMaxWidth = event.maxWidthPx.coerceIn(240, 1280),
                    )
                }
            }

            is CoreDomainEvent.PackProgressUpdated -> {
                _uiState.update { state ->
                    state.copy(
                        runtimePacks = state.runtimePacks.map { pack ->
                            if (pack.packName == event.packName) {
                                pack.copy(
                                    stage = event.stage,
                                    bytesDone = event.bytesDone,
                                    bytesTotal = event.bytesTotal,
                                    errorMessage = event.errorMessage,
                                    installState = when (event.stage) {
                                        "installed", "done" -> "installed"
                                        "error" -> "error"
                                        else -> "installing"
                                    },
                                    signatureVerified = pack.signatureVerified || event.stage == "verified" || event.stage == "installed",
                                )
                            } else {
                                pack
                            }
                        },
                    )
                }
            }

            is CoreDomainEvent.SystemHealthUpdated -> {
                _uiState.update { it.copy(health = event.health) }
            }
        }
    }

    private fun updateOrCreateAssistantTurn(
        turnId: String,
        timestampMs: Long,
        transform: (ChatMessageItem.AssistantMessage) -> ChatMessageItem.AssistantMessage,
    ) {
        val id = "assistant-$turnId"
        _uiState.update { state ->
            val index = state.messages.indexOfFirst { it.id == id }
            val updated = if (index >= 0) {
                val existing = state.messages[index] as ChatMessageItem.AssistantMessage
                state.messages.toMutableList().apply { this[index] = transform(existing) }
            } else {
                val fresh = ChatMessageItem.AssistantMessage(
                    id = id,
                    turnId = turnId,
                    isStreaming = true,
                    timestampMs = timestampMs,
                )
                state.messages + transform(fresh)
            }
            state.copy(messages = updated)
        }
    }

    // =========================================================================
    // Navigation & Workspace / Session Switching
    // =========================================================================

    fun selectTab(tab: PrimaryTab) {
        _uiState.update { state ->
            val secondary = if (tab != PrimaryTab.AGENT) tab else state.splitSecondaryTab
            state.copy(
                activeTab = tab,
                splitSecondaryTab = secondary,
                overlayPanel = OverlayPanel.NONE,
            )
        }
    }

    fun selectSplitSecondaryTab(tab: PrimaryTab) {
        if (tab == PrimaryTab.AGENT) return
        _uiState.update { it.copy(splitSecondaryTab = tab) }
    }

    fun toggleSplitPane() {
        _uiState.update { it.copy(splitPaneEnabled = !it.splitPaneEnabled) }
    }

    fun openOverlay(panel: OverlayPanel) {
        val mappedHubTab = when (panel) {
            OverlayPanel.PACKS -> WorkspaceHubTab.RUNTIME
            OverlayPanel.SKILLS -> WorkspaceHubTab.SKILLS
            OverlayPanel.MCP -> WorkspaceHubTab.MCP
            OverlayPanel.MEMORY -> WorkspaceHubTab.MEMORY
            else -> null
        }
        _uiState.update { state ->
            state.copy(
                overlayPanel = panel,
                activeWorkspaceHubTab = mappedHubTab ?: state.activeWorkspaceHubTab,
            )
        }
        if (mappedHubTab != null) {
            refreshHubTabData(mappedHubTab)
        }
    }

    fun openWorkspaceHub(tab: WorkspaceHubTab) {
        _uiState.update {
            it.copy(
                overlayPanel = OverlayPanel.WORKSPACE_HUB,
                activeWorkspaceHubTab = tab,
            )
        }
        refreshHubTabData(tab)
    }

    fun selectWorkspaceHubTab(tab: WorkspaceHubTab) {
        _uiState.update { it.copy(activeWorkspaceHubTab = tab) }
        refreshHubTabData(tab)
    }

    private fun refreshHubTabData(tab: WorkspaceHubTab) {
        val wsId = _uiState.value.activeWorkspaceId
        when (tab) {
            WorkspaceHubTab.FILES, WorkspaceHubTab.PLUGINS, WorkspaceHubTab.SUBAGENTS -> {
                if (wsId.isNotEmpty()) refreshFileTree()
            }
            WorkspaceHubTab.GIT -> if (wsId.isNotEmpty()) refreshGitStatus()
            WorkspaceHubTab.RUNTIME -> viewModelScope.launch {
                val packs = gateway.listRuntimePacks().getOrDefault(_uiState.value.runtimePacks)
                _uiState.update { it.copy(runtimePacks = packs) }
            }
            WorkspaceHubTab.SKILLS -> if (wsId.isNotEmpty()) viewModelScope.launch {
                val skills = gateway.listSkills(wsId).getOrDefault(emptyList())
                _uiState.update { it.copy(skills = skills) }
            }
            WorkspaceHubTab.MCP -> if (wsId.isNotEmpty()) viewModelScope.launch {
                val servers = gateway.listMcpServers(wsId).getOrDefault(emptyList())
                _uiState.update { it.copy(mcpServers = servers) }
            }
            WorkspaceHubTab.MEMORY -> if (wsId.isNotEmpty()) viewModelScope.launch {
                val notes = gateway.queryMemory(wsId, "").getOrDefault(emptyList())
                _uiState.update { it.copy(memoryNotes = notes) }
            }
            WorkspaceHubTab.CHECKPOINTS -> Unit
        }
    }

    fun selectRuntimeBackend(backendKind: String) {
        val normalized = backendKind.trim().lowercase()
        if (normalized !in KNOWN_RUNTIME_BACKENDS) return
        _uiState.update { state ->
            val updatedWorkspaces = state.workspaces.map { ws ->
                if (ws.id == state.activeWorkspaceId) ws.copy(backendKind = normalized) else ws
            }
            state.copy(
                preferredRuntimeBackend = normalized,
                workspaces = updatedWorkspaces,
            )
        }
    }

    fun setTerminalFontSizeSp(sizeSp: Float) {
        val clamped = sizeSp.coerceIn(10f, 22f)
        _uiState.update { it.copy(terminalFontSizeSp = clamped) }
    }

    fun openPreviewForUrl(url: String): Boolean {
        val valid = updatePreviewUrl(url)
        if (!valid) return false
        _uiState.update { state ->
            state.copy(
                activeTab = PrimaryTab.PREVIEW,
                splitSecondaryTab = PrimaryTab.PREVIEW,
                overlayPanel = OverlayPanel.NONE,
            )
        }
        return true
    }

    fun attachPreviewScreenshotToAgent(jpegBytes: ByteArray, label: String = "preview-capture.jpg") {
        if (jpegBytes.isEmpty()) return
        addImageAttachment(label, jpegBytes)
        selectTab(PrimaryTab.AGENT)
    }

    fun runCommandInAgent(commandText: String) {
        val trimmed = commandText.trim()
        if (trimmed.isEmpty()) return
        selectTab(PrimaryTab.AGENT)
        submitPrompt(trimmed)
    }

    fun closeOverlay() {
        if (_uiState.value.overlayPanel == OverlayPanel.ONBOARDING) {
            onPersistOnboardingDismissed()
            _uiState.update { it.copy(overlayPanel = OverlayPanel.NONE, showOnboardingBanner = false) }
        } else {
            _uiState.update { it.copy(overlayPanel = OverlayPanel.NONE) }
        }
    }

    fun dismissOnboardingBanner() {
        onPersistOnboardingDismissed()
        _uiState.update { it.copy(showOnboardingBanner = false) }
    }

    fun setThemeMode(mode: AppThemeMode) {
        onPersistTheme(mode)
        _uiState.update { it.copy(themeMode = mode) }
    }

    fun setLanguageTag(tag: String) {
        onPersistLanguage(tag)
        _uiState.update { it.copy(languageTag = tag) }
        _effects.tryEmit(AdeEffect.ApplyLanguage(tag))
    }

    fun selectWorkspace(workspaceId: String) {
        viewModelScope.launch {
            val sessions = gateway.listSessions(workspaceId).getOrDefault(emptyList())
            val sessId = sessions.firstOrNull()?.id.orEmpty()
            _uiState.update {
                it.copy(
                    activeWorkspaceId = workspaceId,
                    sessions = sessions,
                    activeSessionId = sessId,
                    messages = emptyList(),
                    openFiles = emptyList(),
                    activeFilePath = null,
                    editorContent = "",
                    editorDirty = false,
                )
            }
            if (sessId.isNotEmpty()) {
                gateway.subscribeSession(sessId, lastSeqBySession[sessId] ?: 0L)
            }
            refreshWorkspaceAuxiliaryData(workspaceId)
        }
    }

    fun createWorkspace(name: String, rootPath: String = "") {
        viewModelScope.launch {
            gateway.createWorkspace(name, rootPath).onSuccess { ws ->
                val list = gateway.listWorkspaces().getOrDefault(_uiState.value.workspaces + ws)
                _uiState.update { it.copy(workspaces = list) }
                selectWorkspace(ws.id)
            }
        }
    }

    fun selectSession(sessionId: String) {
        viewModelScope.launch {
            _uiState.update {
                it.copy(
                    activeSessionId = sessionId,
                    messages = emptyList(),
                    pendingApproval = null,
                )
            }
            gateway.subscribeSession(sessionId, 0L)
        }
    }

    fun createNewSession(title: String = "") {
        val state = _uiState.value
        val wsId = state.activeWorkspaceId.ifBlank { return }
        val profile = state.activeProviderProfile
        viewModelScope.launch {
            gateway.createSession(
                workspaceId = wsId,
                providerProfileId = profile?.id.orEmpty(),
                modelId = profile?.selectedModelId.orEmpty(),
                title = title.ifBlank { "Session ${state.sessions.size + 1}" },
            ).onSuccess { sess ->
                _uiState.update { s ->
                    s.copy(
                        sessions = listOf(sess) + s.sessions.filterNot { it.id == sess.id },
                        activeSessionId = sess.id,
                        messages = emptyList(),
                        sessionStatus = SessionStatus.IDLE,
                        goalProgress = null,
                    )
                }
                gateway.subscribeSession(sess.id, 0L)
            }
        }
    }

    // =========================================================================
    // Agent Chat, Modes, Slash Commands, Busy-Send, Approvals & Checkpoints
    // =========================================================================

    fun setAgentMode(mode: AgentMode) {
        _uiState.update { it.copy(agentMode = mode) }
    }

    fun addImageAttachment(label: String, jpegBytes: ByteArray) {
        if (jpegBytes.isEmpty()) return
        val item = PendingImageAttachment(
            id = "att-${UUID.randomUUID().toString().take(8)}",
            label = label.ifBlank { "image.jpg" },
            jpegBytes = jpegBytes,
        )
        _uiState.update { state ->
            state.copy(pendingAttachments = (state.pendingAttachments + item).takeLast(4))
        }
    }

    fun removeImageAttachment(attachmentId: String) {
        _uiState.update { state ->
            state.copy(pendingAttachments = state.pendingAttachments.filterNot { it.id == attachmentId })
        }
    }

    fun compactActiveSession() {
        val sid = _uiState.value.activeSessionId.ifBlank { return }
        viewModelScope.launch {
            gateway.compactSession(sid, force = true)
        }
    }

    fun submitPrompt(rawText: String, busyAction: BusySendAction = BusySendAction.STEER) {
        val text = rawText.trim()
        if (text.isEmpty() && _uiState.value.pendingAttachments.isEmpty()) return

        // Handle built-in slash commands locally before dispatching
        when {
            text == "/side" || text.startsWith("/side ") -> {
                _uiState.update { it.copy(sideChatOpen = true) }
                val question = text.removePrefix("/side").trim()
                if (question.isNotEmpty()) submitSideChat(question)
                return
            }
            text == "/compact" -> {
                compactActiveSession()
                return
            }
            text == "/undo" -> {
                val latestCheckpoint = _uiState.value.messages
                    .filterIsInstance<ChatMessageItem.AssistantMessage>()
                    .lastOrNull { it.checkpoint != null && !it.checkpoint.rolledBack }
                    ?.checkpoint
                if (latestCheckpoint != null) {
                    rollbackCheckpoint(latestCheckpoint.checkpointId)
                }
                return
            }
            text == "/plan" -> {
                setAgentMode(AgentMode.PLAN)
                return
            }
            text == "/build" -> {
                setAgentMode(AgentMode.BUILD)
                return
            }
            text == "/explore" -> {
                setAgentMode(AgentMode.EXPLORE)
                return
            }
            text == "/clear" -> {
                createNewSession()
                return
            }
            text.startsWith("/goal ") -> {
                val objective = text.removePrefix("/goal ").trim()
                if (objective.isNotEmpty()) {
                    startGoalLoop(objective)
                    return
                }
            }
        }

        val state = _uiState.value
        val sessionId = state.activeSessionId.takeIf { cur ->
            cur.isNotBlank() && state.sessions.any { it.id == cur }
        }.orEmpty()
        if (sessionId.isBlank()) {
            val wsId = state.activeWorkspaceId
            val profile = state.activeProviderProfile
            if (wsId.isNotBlank() && profile != null) {
                viewModelScope.launch {
                    gateway.createSession(
                        workspaceId = wsId,
                        providerProfileId = profile.id,
                        modelId = profile.selectedModelId,
                        title = "Session ${state.sessions.size + 1}",
                    ).onSuccess { sess ->
                        _uiState.update { s ->
                            s.copy(
                                sessions = listOf(sess) + s.sessions.filterNot { it.id == sess.id },
                                activeSessionId = sess.id,
                                sessionStatus = SessionStatus.IDLE,
                            )
                        }
                        gateway.subscribeSession(sess.id, 0L)
                        dispatchPrompt(sess.id, text)
                    }
                }
            } else {
                openOverlay(OverlayPanel.PROVIDERS)
            }
            return
        }

        if (state.sessionStatus.isBusy) {
            when (busyAction) {
                BusySendAction.STOP -> {
                    cancelActiveTurn()
                    return
                }
                BusySendAction.QUEUE -> {
                    _uiState.update { it.copy(queuedPrompts = it.queuedPrompts + text) }
                    return
                }
                BusySendAction.STEER -> {
                    viewModelScope.launch {
                        gateway.cancelTurn(sessionId)
                        dispatchPrompt(sessionId, text)
                    }
                    return
                }
            }
        }

        if (state.agentMode == AgentMode.GOAL) {
            startGoalLoop(text)
        } else {
            viewModelScope.launch { dispatchPrompt(sessionId, text) }
        }
    }

    private suspend fun dispatchPrompt(sessionId: String, text: String) {
        val state = _uiState.value
        val attachments = state.pendingAttachments.map { att ->
            "image_jpeg:${att.label}" to att.jpegBytes
        }
        _uiState.update {
            it.copy(
                sessionStatus = SessionStatus.STREAMING,
                pendingAttachments = emptyList(),
            )
        }
        gateway.submitPrompt(
            sessionId = sessionId,
            text = text,
            modelOverride = state.activeModelLabel,
            mode = state.agentMode,
            attachments = attachments,
        )
    }

    private fun drainNextQueuedPrompt() {
        val next = _uiState.value.queuedPrompts.firstOrNull() ?: return
        val sessionId = _uiState.value.activeSessionId.ifBlank { return }
        _uiState.update { it.copy(queuedPrompts = it.queuedPrompts.drop(1)) }
        viewModelScope.launch {
            dispatchPrompt(sessionId, next)
        }
    }

    fun cancelActiveTurn() {
        val sessionId = _uiState.value.activeSessionId.ifBlank { return }
        viewModelScope.launch {
            gateway.cancelTurn(sessionId)
            _uiState.update { it.copy(sessionStatus = SessionStatus.CANCELLED) }
        }
    }

    private fun startGoalLoop(objective: String) {
        val sessionId = _uiState.value.activeSessionId.ifBlank { return }
        viewModelScope.launch {
            _uiState.update { it.copy(agentMode = AgentMode.GOAL, sessionStatus = SessionStatus.STREAMING) }
            gateway.startGoal(
                sessionId = sessionId,
                objective = objective,
                verificationCommands = listOf("npm test", "pytest"),
            )
        }
    }

    fun respondApproval(requestId: String, choice: ApprovalChoice) {
        viewModelScope.launch {
            gateway.respondApproval(requestId, choice)
            _uiState.update {
                it.copy(
                    pendingApproval = null,
                    sessionStatus = SessionStatus.EXECUTING_TOOL,
                )
            }
        }
    }

    fun loadCheckpointDiff(checkpointId: String) {
        viewModelScope.launch {
            gateway.getCheckpointDiff(checkpointId).onSuccess { diff ->
                _uiState.update { state ->
                    state.copy(
                        messages = state.messages.map { msg ->
                            if (msg is ChatMessageItem.AssistantMessage && msg.checkpoint?.checkpointId == checkpointId) {
                                msg.copy(checkpoint = msg.checkpoint.copy(unifiedDiff = SecretMasker.mask(diff)))
                            } else {
                                msg
                            }
                        },
                    )
                }
            }
        }
    }

    fun rollbackCheckpoint(checkpointId: String) {
        viewModelScope.launch {
            gateway.rollbackCheckpoint(checkpointId).onSuccess {
                _uiState.update { state ->
                    state.copy(
                        messages = state.messages.map { msg ->
                            if (msg is ChatMessageItem.AssistantMessage && msg.checkpoint?.checkpointId == checkpointId) {
                                msg.copy(checkpoint = msg.checkpoint.copy(rolledBack = true))
                            } else {
                                msg
                            }
                        },
                    )
                }
                val wsId = _uiState.value.activeWorkspaceId
                if (wsId.isNotEmpty()) refreshWorkspaceAuxiliaryData(wsId)
            }
        }
    }

    fun toggleSideChat(open: Boolean) {
        _uiState.update { it.copy(sideChatOpen = open) }
    }

    fun submitSideChat(question: String) {
        val trimmed = question.trim()
        if (trimmed.isEmpty()) return
        val now = System.currentTimeMillis()
        val userMsg = SideChatMessage("side-u-$now", isUser = true, text = trimmed, timestampMs = now)
        val sid = _uiState.value.activeSessionId
        val replyMsg = if (sid.isNotBlank()) {
            SideChatMessage(
                id = "side-a-${now + 1}",
                isUser = false,
                text = "Dispatched ephemeral `/btw` query to `${_uiState.value.activeWorkspace?.name.orEmpty()}`. Main session history remains untouched.",
                timestampMs = now + 1,
            )
        } else {
            SideChatMessage(
                id = "side-a-${now + 1}",
                isUser = false,
                text = "Configure a model provider in Settings to ask ephemeral side questions.",
                timestampMs = now + 1,
            )
        }
        _uiState.update { it.copy(sideChatMessages = it.sideChatMessages + userMsg + replyMsg) }

        if (sid.isNotBlank()) {
            viewModelScope.launch {
                gateway.submitPrompt(
                    sessionId = sid,
                    text = "/btw $trimmed",
                    modelOverride = _uiState.value.activeModelLabel,
                    mode = AgentMode.PLAN,
                )
            }
        }
    }

    fun clearSideChat() {
        _uiState.update { it.copy(sideChatMessages = emptyList()) }
    }

    // =========================================================================
    // ZCode Provider & Model Settings
    // =========================================================================

    fun selectProviderForEditing(profileId: String?) {
        _uiState.update { it.copy(selectedProviderId = profileId) }
    }

    private fun normalizeSelectedModel(profile: ProviderProfileItem): ProviderProfileItem {
        val enabledModels = profile.models.filter { it.enabled }
        val validSelection = profile.selectedModelId.takeIf { sel ->
            sel.isNotBlank() && (enabledModels.isEmpty() || enabledModels.any { it.id == sel })
        } ?: enabledModels.firstOrNull()?.id
            ?: profile.models.firstOrNull()?.id.orEmpty()
        return if (validSelection == profile.selectedModelId) {
            profile
        } else {
            profile.copy(selectedModelId = validSelection)
        }
    }

    fun addProviderFromPreset(preset: ProviderPresetItem) {
        val profileId = "profile-${preset.presetId}-${UUID.randomUUID().toString().take(6)}"
        val defaultModelId = preset.defaultModels.firstOrNull { it.enabled }?.id
            ?: preset.defaultModels.firstOrNull()?.id.orEmpty()
        val profile = ProviderProfileItem(
            id = profileId,
            presetId = preset.presetId,
            displayName = preset.displayName,
            baseUrl = preset.defaultBaseUrl,
            apiFormat = preset.apiFormat,
            credentialRef = "provider_$profileId",
            selectedModelId = defaultModelId,
            enabled = true,
            isDefault = _uiState.value.providerProfiles.isEmpty(),
            models = preset.defaultModels,
            hasSecretStored = false,
        )
        saveProviderProfile(profile, newApiKey = null)
        _uiState.update { it.copy(selectedProviderId = profileId) }
    }

    fun addCustomProvider(displayName: String) {
        val profileId = "profile-custom-${UUID.randomUUID().toString().take(6)}"
        val profile = ProviderProfileItem(
            id = profileId,
            presetId = "custom",
            displayName = displayName.ifBlank { "Custom Provider" },
            baseUrl = "https://api.openai.com/v1",
            apiFormat = dev.androidcode.app.domain.model.ApiFormatOption.OPENAI_CHAT_COMPLETIONS,
            credentialRef = "provider_$profileId",
            selectedModelId = "custom-model",
            enabled = true,
            isDefault = _uiState.value.providerProfiles.isEmpty(),
            models = listOf(ModelSpec(id = "custom-model", displayName = "custom-model")),
            hasSecretStored = false,
        )
        saveProviderProfile(profile, newApiKey = null)
        _uiState.update { it.copy(selectedProviderId = profileId) }
    }

    fun saveProviderProfile(profile: ProviderProfileItem, newApiKey: CharArray?) {
        val normalized = normalizeSelectedModel(profile)
        viewModelScope.launch {
            gateway.upsertProviderProfile(normalized, newApiKey).onSuccess(::applySavedProviderProfile)
        }
    }

    /** Stores a saved profile, selects it, and opens a first session if the workspace has none yet. */
    private fun applySavedProviderProfile(saved: ProviderProfileItem) {
        _uiState.update { state ->
            val existingIdx = state.providerProfiles.indexOfFirst { it.id == saved.id }
            val updatedList = if (existingIdx >= 0) {
                state.providerProfiles.toMutableList().apply { this[existingIdx] = saved }
            } else {
                state.providerProfiles + saved
            }
            state.copy(
                providerProfiles = updatedList,
                selectedProviderId = saved.id,
            )
        }
        if (_uiState.value.activeSessionId.isBlank() && _uiState.value.activeWorkspaceId.isNotBlank()) {
            createNewSession("Session 1")
        }
    }

    fun deleteProviderProfile(profile: ProviderProfileItem) {
        viewModelScope.launch {
            gateway.deleteProviderProfile(profile.id, profile.credentialRef).onSuccess {
                _uiState.update { state ->
                    val remaining = state.providerProfiles.filterNot { it.id == profile.id }
                    state.copy(
                        providerProfiles = remaining,
                        selectedProviderId = remaining.firstOrNull()?.id,
                    )
                }
            }
        }
    }

    fun testProviderConnection(profile: ProviderProfileItem) {
        saveAndTestProviderConnection(profile, newApiKey = null)
    }

    fun saveAndTestProviderConnection(profile: ProviderProfileItem, newApiKey: CharArray?) {
        val normalized = normalizeSelectedModel(profile)
        viewModelScope.launch {
            _uiState.update { it.copy(testingProviderId = normalized.id) }
            val savedResult = gateway.upsertProviderProfile(normalized, newApiKey)
            val savedProfile = savedResult.getOrElse { err ->
                _uiState.update { state ->
                    val outcomes = state.providerTestOutcomes.toMutableMap()
                    outcomes[normalized.id] = ProviderTestOutcome(
                        ok = false,
                        latencyMs = 0L,
                        resolvedModel = normalized.selectedModelId,
                        errorMessage = SecretMasker.mask(err.message ?: "Failed to save provider profile before testing"),
                    )
                    state.copy(
                        testingProviderId = null,
                        providerTestOutcomes = outcomes,
                    )
                }
                return@launch
            }

            applySavedProviderProfile(savedProfile)

            val modelId = normalizeSelectedModel(savedProfile).selectedModelId
            val result = gateway.testProviderProfile(savedProfile.id, modelId)
            _uiState.update { state ->
                val outcomes = state.providerTestOutcomes.toMutableMap()
                result
                    .onSuccess { outcome -> outcomes[savedProfile.id] = outcome }
                    .onFailure { err ->
                        outcomes[savedProfile.id] = ProviderTestOutcome(
                            ok = false,
                            latencyMs = 0L,
                            resolvedModel = modelId,
                            errorMessage = SecretMasker.mask(err.message ?: "Connection test failed"),
                        )
                    }
                state.copy(
                    testingProviderId = null,
                    providerTestOutcomes = outcomes,
                )
            }
        }
    }

    // =========================================================================
    // Code Editor & Git
    // =========================================================================

    fun refreshFileTree() {
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        viewModelScope.launch {
            val tree = gateway.listFileTree(wsId).getOrDefault(emptyList())
            _uiState.update { it.copy(fileTree = tree) }
        }
    }

    fun openFile(relativePath: String) {
        val existingTab = _uiState.value.openFiles.firstOrNull { it.relativePath == relativePath }
        if (existingTab != null) {
            _uiState.update {
                it.copy(
                    activeFilePath = existingTab.relativePath,
                    editorContent = existingTab.content,
                    editorDirty = existingTab.dirty,
                )
            }
            return
        }
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        viewModelScope.launch {
            gateway.readFile(wsId, relativePath).onSuccess { content ->
                _uiState.update { state ->
                    val newTab = OpenFileTab(relativePath = relativePath, content = content, dirty = false)
                    val tabs = state.openFiles.filterNot { it.relativePath == relativePath } + newTab
                    state.copy(
                        openFiles = tabs,
                        activeFilePath = relativePath,
                        editorContent = content,
                        editorDirty = false,
                    )
                }
            }
        }
    }

    fun closeFileTab(relativePath: String) {
        _uiState.update { state ->
            val remaining = state.openFiles.filterNot { it.relativePath == relativePath }
            if (state.activeFilePath == relativePath) {
                val next = remaining.lastOrNull()
                state.copy(
                    openFiles = remaining,
                    activeFilePath = next?.relativePath,
                    editorContent = next?.content.orEmpty(),
                    editorDirty = next?.dirty ?: false,
                )
            } else {
                state.copy(openFiles = remaining)
            }
        }
    }

    fun createNewFile(relativePath: String) {
        val cleaned = relativePath.trim().trimStart('/')
        if (cleaned.isEmpty() || cleaned.contains("..")) return
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        viewModelScope.launch {
            gateway.writeFile(wsId, cleaned, "").onSuccess {
                refreshFileTree()
                openFile(cleaned)
            }
        }
    }

    fun onEditorContentChanged(newContent: String) {
        _uiState.update { state ->
            if (state.editorContent == newContent) return@update state
            val activePath = state.activeFilePath
            val updatedTabs = if (activePath != null) {
                state.openFiles.map { tab ->
                    if (tab.relativePath == activePath) tab.copy(content = newContent, dirty = true) else tab
                }
            } else {
                state.openFiles
            }
            state.copy(openFiles = updatedTabs, editorContent = newContent, editorDirty = true)
        }
    }

    fun saveActiveFile() {
        val state = _uiState.value
        val wsId = state.activeWorkspaceId.ifBlank { return }
        val path = state.activeFilePath ?: return
        val contentToSave = state.editorContent
        viewModelScope.launch {
            gateway.writeFile(wsId, path, contentToSave).onSuccess {
                _uiState.update { s ->
                    s.copy(
                        editorDirty = false,
                        openFiles = s.openFiles.map { tab ->
                            if (tab.relativePath == path) tab.copy(content = contentToSave, dirty = false) else tab
                        },
                    )
                }
                refreshGitStatus()
            }
        }
    }

    fun openGitSheet(open: Boolean) {
        _uiState.update { it.copy(gitSheetOpen = open) }
        if (open) refreshGitStatus()
    }

    fun refreshGitStatus() {
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        viewModelScope.launch {
            gateway.getGitStatus(wsId).onSuccess { status ->
                _uiState.update { it.copy(gitStatus = status) }
            }
        }
    }

    fun loadGitDiff(relativePath: String = "") {
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        viewModelScope.launch {
            gateway.getGitDiff(wsId, relativePath).onSuccess { diff ->
                _uiState.update { it.copy(activeGitDiff = SecretMasker.mask(diff)) }
            }
        }
    }

    fun commitGitChanges(message: String) {
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        val trimmed = message.trim()
        if (trimmed.isEmpty()) return
        viewModelScope.launch {
            gateway.commitGit(wsId, trimmed).onSuccess {
                refreshGitStatus()
                refreshFileTree()
            }
        }
    }

    // =========================================================================
    // Terminal PTY Tabs (SCM_RIGHTS FD adoption)
    // =========================================================================

    fun createTerminalTab() {
        val state = _uiState.value
        val wsId = state.activeWorkspaceId.ifBlank { return }
        val wsName = state.activeWorkspace?.name ?: "shell"
        val title = "$wsName-${state.terminalTabs.size + 1}"
        viewModelScope.launch {
            gateway.createPty(wsId, title, cols = 80, rows = 24).onSuccess { tab ->
                val session = ExternalFdTerminalSession(
                    ptyId = tab.ptyId,
                    initialCols = 80,
                    initialRows = 24,
                    onResizeCallback = { cols, rows ->
                        viewModelScope.launch { gateway.resizePty(tab.ptyId, cols, rows) }
                    },
                )
                terminalSessions[tab.ptyId] = session

                val attached = gateway.attachPty(tab.ptyId).getOrNull()
                if (attached != null) {
                    session.replayHistory(attached.historyReplay)
                    val fd = attached.fileDescriptor
                    if (fd != null && fd.valid()) {
                        session.attachFileDescriptor(fd)
                    } else {
                        session.attachLocalPreview(
                            bannerText = "\u001B[1;36mAndroidCode Terminal\u001B[0m · ${tab.cwd}\r\n",
                            workspaceLabel = wsName,
                        )
                    }
                } else {
                    session.attachLocalPreview(
                        bannerText = "\u001B[1;36mAndroidCode Terminal\u001B[0m · ${tab.cwd}\r\n",
                        workspaceLabel = wsName,
                    )
                }

                _uiState.update { s ->
                    s.copy(
                        terminalTabs = s.terminalTabs + tab,
                        activePtyId = tab.ptyId,
                    )
                }
            }
        }
    }

    fun selectTerminalTab(ptyId: String) {
        _uiState.update { it.copy(activePtyId = ptyId) }
    }

    fun closeTerminalTab(ptyId: String) {
        terminalSessions.remove(ptyId)?.close()
        viewModelScope.launch { gateway.closePty(ptyId) }
        _uiState.update { state ->
            val remaining = state.terminalTabs.filterNot { it.ptyId == ptyId }
            val nextActive = if (state.activePtyId == ptyId) remaining.lastOrNull()?.ptyId else state.activePtyId
            state.copy(terminalTabs = remaining, activePtyId = nextActive)
        }
    }

    fun sendTerminalSignal(ptyId: String, signal: Int) {
        viewModelScope.launch { gateway.signalPty(ptyId, signal) }
    }

    // =========================================================================
    // Live WebView Preview
    // =========================================================================

    fun updatePreviewUrl(url: String): Boolean {
        if (!isLoopbackUrl(url)) return false
        _uiState.update { it.copy(previewUrl = url.trim()) }
        return true
    }

    fun recordPreviewConsoleEvent(level: String, message: String, sourceUrl: String, lineNumber: Int) {
        val masked = SecretMasker.mask(message)
        val entry = PreviewConsoleEntry(
            id = "log-${UUID.randomUUID().toString().take(8)}",
            level = level,
            message = masked,
            sourceUrl = sourceUrl,
            lineNumber = lineNumber,
            timestampMs = System.currentTimeMillis(),
        )
        _uiState.update { state ->
            val trimmed = (state.previewConsoleEntries + entry).takeLast(MAX_PREVIEW_CONSOLE_ENTRIES)
            state.copy(previewConsoleEntries = trimmed)
        }
        val wsId = _uiState.value.activeWorkspaceId
        if (wsId.isNotEmpty()) {
            viewModelScope.launch { gateway.sendPreviewConsoleEvent(wsId, entry) }
        }
    }

    fun clearPreviewConsole() {
        _uiState.update { it.copy(previewConsoleEntries = emptyList()) }
    }

    fun sendPreviewErrorToAgent(entry: PreviewConsoleEntry) {
        val prompt = buildString {
            append("Fix this runtime error captured from the live WebView preview:\n")
            append("- Level: ").append(entry.level).append('\n')
            if (entry.sourceUrl.isNotBlank()) {
                append("- Source: ").append(entry.sourceUrl).append(':').append(entry.lineNumber).append('\n')
            }
            append("- Message: ").append(entry.message)
        }
        selectTab(PrimaryTab.AGENT)
        submitPrompt(prompt)
    }

    fun submitPreviewScreenshotReply(requestId: String, jpegBytes: ByteArray, width: Int, height: Int, errorMessage: String = "") {
        _uiState.update {
            if (it.pendingScreenshotRequestId == requestId) it.copy(pendingScreenshotRequestId = null) else it
        }
        viewModelScope.launch {
            gateway.sendPreviewScreenshotReply(requestId, jpegBytes, width, height, errorMessage)
        }
    }

    // =========================================================================
    // Packs, Memory & MCP
    // =========================================================================

    fun installRuntimePack(packName: String) {
        viewModelScope.launch { gateway.installRuntimePack(packName) }
    }

    fun searchMemory(query: String) {
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        viewModelScope.launch {
            val notes = gateway.queryMemory(wsId, query).getOrDefault(emptyList())
            _uiState.update { it.copy(memoryNotes = notes) }
        }
    }

    fun saveMemoryNote(category: String, title: String, content: String) {
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        viewModelScope.launch {
            val entry = MemoryNoteItem(
                id = "",
                workspaceId = wsId,
                category = category,
                title = title.trim(),
                content = SecretMasker.mask(content.trim()),
                updatedAtMs = System.currentTimeMillis(),
            )
            gateway.upsertMemory(entry)
            val refreshed = gateway.queryMemory(wsId, "").getOrDefault(emptyList())
            _uiState.update { it.copy(memoryNotes = refreshed) }
        }
    }

    fun saveMcpServer(server: McpServerItem) {
        val wsId = _uiState.value.activeWorkspaceId.ifBlank { return }
        viewModelScope.launch {
            gateway.upsertMcpServer(wsId, server)
            val refreshed = gateway.listMcpServers(wsId).getOrDefault(emptyList())
            _uiState.update { it.copy(mcpServers = refreshed) }
        }
    }

    override fun onCleared() {
        for (session in terminalSessions.values) {
            session.close()
        }
        terminalSessions.clear()
        super.onCleared()
    }

    companion object {
        private const val MAX_PREVIEW_CONSOLE_ENTRIES: Int = 200
        val KNOWN_RUNTIME_BACKENDS: Set<String> = setOf(
            "local_pack",
            "avf_kiri",
            "external_termux",
            "remote_ssh_kiri",
        )

        /**
         * Strictly enforces loopback-only URLs (`http://localhost...` or `http://127.0.0.1...`)
         * for the hardened in-app WebView preview.
         */
        fun isLoopbackUrl(rawUrl: String): Boolean {
            return try {
                val uri = URI(rawUrl.trim())
                val scheme = uri.scheme?.lowercase() ?: return false
                val host = uri.host?.lowercase() ?: return false
                (scheme == "http" || scheme == "https") && (host == "localhost" || host == "127.0.0.1")
            } catch (_: Exception) {
                false
            }
        }
    }
}
