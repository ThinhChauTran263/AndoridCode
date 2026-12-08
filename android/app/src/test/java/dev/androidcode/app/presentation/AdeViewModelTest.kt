package dev.androidcode.app.presentation

import dev.androidcode.app.domain.catalog.ZCodeCatalogDefaults
import dev.androidcode.app.domain.gateway.CoreDomainEvent
import dev.androidcode.app.domain.gateway.CoreGateway
import dev.androidcode.app.domain.gateway.PtyAttachResult
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.ApprovalChoice
import dev.androidcode.app.domain.model.ApprovalPromptData
import dev.androidcode.app.domain.model.BusySendAction
import dev.androidcode.app.domain.model.ChatMessageItem
import dev.androidcode.app.domain.model.CheckpointCardData
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitStatusData
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.PreviewConsoleEntry
import dev.androidcode.app.domain.model.ProviderPresetItem
import dev.androidcode.app.domain.model.ProviderProfileItem
import dev.androidcode.app.domain.model.ProviderTestOutcome
import dev.androidcode.app.domain.model.RiskTier
import dev.androidcode.app.domain.model.RuntimePackItem
import dev.androidcode.app.domain.model.SessionStatus
import dev.androidcode.app.domain.model.SessionSummary
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.domain.model.SlashCommandItem
import dev.androidcode.app.domain.model.SystemHealthSnapshot
import dev.androidcode.app.domain.model.TerminalTabData
import dev.androidcode.app.domain.model.WorkspaceItem
import dev.androidcode.app.domain.security.SecretMasker
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class AdeViewModelTest {

    private val testDispatcher = StandardTestDispatcher()

    @Before
    fun setUp() {
        Dispatchers.setMain(testDispatcher)
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun `streams assistant turn masks tool secrets and rolls back checkpoint`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        assertEquals(37, vm.uiState.value.providerPresets.size)
        assertEquals("ws-1", vm.uiState.value.activeWorkspaceId)
        assertEquals("sess-1", vm.uiState.value.activeSessionId)

        val leaked = listOf("sk", "ant", "SecretLeakTest1234567890").joinToString("-")
        fake.emitEvent(
            CoreDomainEvent.AssistantStreamDelta(
                sessionId = "sess-1",
                turnId = "t1",
                seqId = 10L,
                textChunk = "Updated index.ts",
                reasoningChunk = "Inspecting project",
                isFinal = false,
                timestampMs = 100L,
            ),
        )
        fake.emitEvent(
            CoreDomainEvent.ToolStarted(
                sessionId = "sess-1",
                turnId = "t1",
                seqId = 11L,
                callId = "call-1",
                toolName = "shell_exec",
                argumentsSummary = "npm test",
            ),
        )
        fake.emitEvent(
            CoreDomainEvent.ToolOutput(
                sessionId = "sess-1",
                turnId = "t1",
                seqId = 12L,
                callId = "call-1",
                chunk = "KEY=$leaked\nTests passed\n",
            ),
        )
        fake.emitEvent(
            CoreDomainEvent.ToolCompleted(
                sessionId = "sess-1",
                turnId = "t1",
                seqId = 13L,
                callId = "call-1",
                toolName = "shell_exec",
                exitCode = 0,
                truncated = false,
                tokensSaved = 1420L,
                outputSummary = "ok",
            ),
        )
        fake.emitEvent(
            CoreDomainEvent.CheckpointRecorded(
                sessionId = "sess-1",
                turnId = "t1",
                seqId = 14L,
                checkpoint = CheckpointCardData(
                    checkpointId = "cp-1",
                    filesChanged = 2,
                    linesAdded = 14,
                    linesRemoved = 3,
                ),
            ),
        )
        advanceUntilIdle()

        val msg = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.AssistantMessage>().single()
        assertEquals("Updated index.ts", msg.text)
        assertEquals("Inspecting project", msg.reasoning)
        assertEquals(1, msg.toolCalls.size)
        assertFalse(msg.toolCalls.single().outputText.contains(leaked))
        assertTrue(msg.toolCalls.single().outputText.contains(SecretMasker.REDACTED))
        assertEquals(1420L, msg.toolCalls.single().tokensSavedByEconomizer)
        assertNotNull(msg.checkpoint)

        vm.rollbackCheckpoint("cp-1")
        advanceUntilIdle()

        assertEquals(listOf("cp-1"), fake.rolledBackCheckpoints)
        val afterRollback = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.AssistantMessage>().single()
        assertTrue(afterRollback.checkpoint?.rolledBack == true)
    }

    @Test
    fun `handles approval sheet busy queue draining and slash commands`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        // Slash mode switch & /side
        vm.submitPrompt("/plan")
        assertEquals(AgentMode.PLAN, vm.uiState.value.agentMode)
        vm.submitPrompt("/side quick check")
        assertTrue(vm.uiState.value.sideChatOpen)
        assertEquals(2, vm.uiState.value.sideChatMessages.size)

        // Approval flow
        fake.emitEvent(
            CoreDomainEvent.ApprovalRequested(
                seqId = 20L,
                prompt = ApprovalPromptData(
                    requestId = "apr-1",
                    sessionId = "sess-1",
                    toolName = "shell_exec",
                    summary = "npm install",
                    cwd = "/workspace",
                    riskTier = RiskTier.MEDIUM,
                ),
            ),
        )
        advanceUntilIdle()
        assertEquals("apr-1", vm.uiState.value.pendingApproval?.requestId)

        vm.respondApproval("apr-1", ApprovalChoice.ALLOW_ONCE)
        advanceUntilIdle()
        assertNull(vm.uiState.value.pendingApproval)
        assertEquals(listOf("apr-1" to ApprovalChoice.ALLOW_ONCE), fake.approvals)

        // Queue while busy, then drain when IDLE
        vm.submitPrompt("queued follow-up", BusySendAction.QUEUE)
        assertEquals(listOf("queued follow-up"), vm.uiState.value.queuedPrompts)

        fake.emitEvent(CoreDomainEvent.SessionStateUpdated("sess-1", 21L, SessionStatus.IDLE))
        advanceUntilIdle()

        assertTrue(vm.uiState.value.queuedPrompts.isEmpty())
        assertTrue(fake.submittedPrompts.contains("queued follow-up"))
    }

    @Test
    fun `validates loopback preview urls and routes runtime error to agent`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        assertTrue(vm.updatePreviewUrl("http://localhost:5173/app"))
        assertTrue(vm.updatePreviewUrl("http://127.0.0.1:8000/api"))
        assertFalse(vm.updatePreviewUrl("file:///etc/passwd"))
        assertFalse(vm.updatePreviewUrl("https://evil.example.com"))

        vm.selectTab(PrimaryTab.PREVIEW)
        vm.recordPreviewConsoleEvent("error", "TypeError: undefined is not a function", "http://localhost:5173/main.tsx", 42)
        advanceUntilIdle()

        val entry = vm.uiState.value.previewConsoleEntries.single()
        vm.sendPreviewErrorToAgent(entry)
        advanceUntilIdle()

        assertEquals(PrimaryTab.AGENT, vm.uiState.value.activeTab)
        assertTrue(fake.submittedPrompts.last().contains("TypeError: undefined is not a function"))
    }

    @Test
    fun `manages zcode provider presets and connection tests`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        val preset = ZCodeCatalogDefaults.presets.first { it.presetId == "anthropic" }
        vm.addProviderFromPreset(preset)
        advanceUntilIdle()

        val added = vm.uiState.value.providerProfiles.first { it.presetId == "anthropic" }
        assertEquals(listOf("claude-sonnet-5-5", "claude-haiku-5-5"), added.models.filter { it.enabled }.map { it.id })
        assertEquals("claude-sonnet-5-5", added.selectedModelId)

        vm.testProviderConnection(added)
        advanceUntilIdle()

        val outcome = vm.uiState.value.providerTestOutcomes[added.id]
        assertNotNull(outcome)
        assertTrue(outcome!!.ok)
        assertEquals(42L, outcome.latencyMs)
        assertEquals("claude-sonnet-5-5", outcome.resolvedModel)

        // Disabling the currently selected model promotes the remaining enabled model before testing
        val disabledSonnet = added.copy(
            baseUrl = "http://127.0.0.1:5581/v1",
            models = added.models.map { m ->
                if (m.id == "claude-sonnet-5-5") m.copy(enabled = false) else m
            },
        )
        vm.saveAndTestProviderConnection(disabledSonnet, "dummy-token".toCharArray())
        advanceUntilIdle()

        val updated = vm.uiState.value.providerProfiles.first { it.id == added.id }
        assertEquals("http://127.0.0.1:5581/v1", updated.baseUrl)
        assertEquals("claude-haiku-5-5", updated.selectedModelId)
        assertEquals("claude-haiku-5-5", vm.uiState.value.providerTestOutcomes[added.id]?.resolvedModel)
    }

    @Test
    fun `navigates 9-tab workspace hub switches kiri runtime backend and connects terminal preview vision`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        // Workspace Hub tab routing & legacy overlay mapping
        vm.openWorkspaceHub(WorkspaceHubTab.PLUGINS)
        advanceUntilIdle()
        assertEquals(OverlayPanel.WORKSPACE_HUB, vm.uiState.value.overlayPanel)
        assertEquals(WorkspaceHubTab.PLUGINS, vm.uiState.value.activeWorkspaceHubTab)

        vm.selectWorkspaceHubTab(WorkspaceHubTab.SUBAGENTS)
        advanceUntilIdle()
        assertEquals(WorkspaceHubTab.SUBAGENTS, vm.uiState.value.activeWorkspaceHubTab)

        vm.openOverlay(OverlayPanel.PACKS)
        advanceUntilIdle()
        assertEquals(WorkspaceHubTab.RUNTIME, vm.uiState.value.activeWorkspaceHubTab)

        // Kiri & multi-backend selection validation
        assertEquals("local_pack", vm.uiState.value.effectiveRuntimeBackend)
        vm.selectRuntimeBackend("avf_kiri")
        assertEquals("avf_kiri", vm.uiState.value.effectiveRuntimeBackend)
        assertEquals("avf_kiri", vm.uiState.value.activeWorkspace?.backendKind)
        vm.selectRuntimeBackend("remote_ssh_kiri")
        assertEquals("remote_ssh_kiri", vm.uiState.value.effectiveRuntimeBackend)
        // Unknown backend string is rejected safely
        vm.selectRuntimeBackend("untrusted_shell")
        assertEquals("remote_ssh_kiri", vm.uiState.value.effectiveRuntimeBackend)

        // Terminal font zoom clamping
        vm.setTerminalFontSizeSp(40f)
        assertEquals(22f, vm.uiState.value.terminalFontSizeSp)
        vm.setTerminalFontSizeSp(4f)
        assertEquals(10f, vm.uiState.value.terminalFontSizeSp)
        vm.setTerminalFontSizeSp(15f)
        assertEquals(15f, vm.uiState.value.terminalFontSizeSp)

        // 1-tap Terminal Dev Server -> Preview jump (loopback-only)
        assertFalse(vm.openPreviewForUrl("https://evil.example.com"))
        assertTrue(vm.openPreviewForUrl("http://localhost:3000"))
        assertEquals(PrimaryTab.PREVIEW, vm.uiState.value.activeTab)
        assertEquals("http://localhost:3000", vm.uiState.value.previewUrl)

        // Preview Vision screenshot attaches directly to Agent Chat
        vm.attachPreviewScreenshotToAgent(byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x09), "preview-vision.jpg")
        assertEquals(PrimaryTab.AGENT, vm.uiState.value.activeTab)
        assertEquals(1, vm.uiState.value.pendingAttachments.size)
        assertEquals("preview-vision.jpg", vm.uiState.value.pendingAttachments.single().label)

        // Running quick command from Workspace Hub closes overlay and submits to Agent
        vm.openWorkspaceHub(WorkspaceHubTab.PLUGINS)
        vm.runCommandInAgent("/hooks")
        advanceUntilIdle()
        assertEquals(OverlayPanel.NONE, vm.uiState.value.overlayPanel)
        assertEquals(PrimaryTab.AGENT, vm.uiState.value.activeTab)
        assertEquals("/hooks", fake.submittedPrompts.last())
    }

    private class FakeCoreGateway : CoreGateway {
        private val _events = MutableSharedFlow<CoreDomainEvent>(extraBufferCapacity = 64)
        override val events: Flow<CoreDomainEvent> = _events

        private val _health = MutableStateFlow(SystemHealthSnapshot(coreConnected = true, nativeLoaded = true))
        override val health: StateFlow<SystemHealthSnapshot> = _health

        val submittedPrompts = mutableListOf<String>()
        val approvals = mutableListOf<Pair<String, ApprovalChoice>>()
        val rolledBackCheckpoints = mutableListOf<String>()
        private val profiles = mutableListOf<ProviderProfileItem>()

        suspend fun emitEvent(event: CoreDomainEvent) {
            _events.emit(event)
        }

        override suspend fun connect() = Unit
        override suspend fun disconnect() = Unit

        override suspend fun listWorkspaces() = Result.success(
            listOf(WorkspaceItem("ws-1", "demo", "/workspace")),
        )

        override suspend fun createWorkspace(name: String, rootPath: String) =
            Result.success(WorkspaceItem("ws-2", name, rootPath))

        override suspend fun listFileTree(workspaceId: String, relativeDir: String, maxDepth: Int) =
            Result.success(listOf(FileNodeItem("index.ts", "index.ts", false, 120L, "M")))

        override suspend fun readFile(workspaceId: String, relativePath: String) =
            Result.success("console.log('hi');")

        override suspend fun writeFile(workspaceId: String, relativePath: String, content: String) =
            Result.success(content.length.toLong())

        override suspend fun listProviderCatalog(): Result<List<ProviderPresetItem>> =
            Result.success(ZCodeCatalogDefaults.presets)

        override suspend fun listProviderProfiles(): Result<List<ProviderProfileItem>> =
            Result.success(profiles.toList())

        override suspend fun upsertProviderProfile(
            profile: ProviderProfileItem,
            newApiKey: CharArray?,
        ): Result<ProviderProfileItem> {
            profiles.removeAll { it.id == profile.id }
            val saved = profile.copy(hasSecretStored = profile.hasSecretStored || (newApiKey != null))
            profiles.add(saved)
            return Result.success(saved)
        }

        override suspend fun deleteProviderProfile(profileId: String, credentialRef: String): Result<Unit> {
            profiles.removeAll { it.id == profileId }
            return Result.success(Unit)
        }

        override suspend fun testProviderProfile(profileId: String, modelId: String) =
            Result.success(ProviderTestOutcome(true, 42L, modelId, ""))

        override suspend fun listSessions(workspaceId: String) = Result.success(
            listOf(SessionSummary("sess-1", "ws-1", "p-1", "GLM-5.4", "Main")),
        )

        override suspend fun createSession(
            workspaceId: String,
            providerProfileId: String,
            modelId: String,
            title: String,
        ) = Result.success(SessionSummary("sess-2", workspaceId, providerProfileId, modelId, title))

        override suspend fun subscribeSession(sessionId: String, afterSeqId: Long) = Result.success(Unit)

        override suspend fun submitPrompt(
            sessionId: String,
            text: String,
            modelOverride: String,
            mode: AgentMode,
            attachments: List<Pair<String, ByteArray>>,
        ): Result<Unit> {
            submittedPrompts.add(text)
            return Result.success(Unit)
        }

        override suspend fun cancelTurn(sessionId: String) = Result.success(Unit)
        override suspend fun compactSession(sessionId: String, force: Boolean) = Result.success(Unit)
        override suspend fun startGoal(
            sessionId: String,
            objective: String,
            verificationCommands: List<String>,
            maxIterations: Int,
            maxTokenBudget: Long,
        ) = Result.success(Unit)

        override suspend fun respondApproval(requestId: String, choice: ApprovalChoice): Result<Unit> {
            approvals.add(requestId to choice)
            return Result.success(Unit)
        }

        override suspend fun getCheckpointDiff(checkpointId: String) =
            Result.success("+added\n-removed")

        override suspend fun rollbackCheckpoint(checkpointId: String): Result<Int> {
            rolledBackCheckpoints.add(checkpointId)
            return Result.success(2)
        }

        override suspend fun createPty(workspaceId: String, title: String, cols: Int, rows: Int) =
            Result.success(TerminalTabData("pty-1", workspaceId, title, "/workspace", true))

        override suspend fun attachPty(ptyId: String) =
            Result.success(PtyAttachResult(ptyId, ByteArray(0), null))

        override suspend fun resizePty(ptyId: String, cols: Int, rows: Int) = Result.success(Unit)
        override suspend fun signalPty(ptyId: String, signal: Int) = Result.success(Unit)
        override suspend fun closePty(ptyId: String) = Result.success(Unit)
        override suspend fun getGitStatus(workspaceId: String) =
            Result.success(GitStatusData("main", true, emptyList()))

        override suspend fun getGitDiff(workspaceId: String, relativePath: String, staged: Boolean) =
            Result.success("")

        override suspend fun commitGit(workspaceId: String, message: String, paths: List<String>) =
            Result.success("abc1234")

        override suspend fun sendPreviewConsoleEvent(workspaceId: String, entry: PreviewConsoleEntry) =
            Result.success(Unit)

        override suspend fun sendPreviewScreenshotReply(
            requestId: String,
            jpegBytes: ByteArray,
            width: Int,
            height: Int,
            errorMessage: String,
        ) = Result.success(Unit)

        override suspend fun listRuntimePacks(): Result<List<RuntimePackItem>> = Result.success(emptyList())
        override suspend fun installRuntimePack(packName: String) = Result.success(Unit)
        override suspend fun listSlashCommands(workspaceId: String): Result<List<SlashCommandItem>> =
            Result.success(emptyList())

        override suspend fun listSkills(workspaceId: String): Result<List<SkillCatalogItem>> =
            Result.success(emptyList())

        override suspend fun queryMemory(workspaceId: String, query: String, limit: Int): Result<List<MemoryNoteItem>> =
            Result.success(emptyList())

        override suspend fun upsertMemory(entry: MemoryNoteItem) = Result.success(Unit)
        override suspend fun listMcpServers(workspaceId: String): Result<List<McpServerItem>> =
            Result.success(emptyList())

        override suspend fun upsertMcpServer(workspaceId: String, server: McpServerItem) = Result.success(Unit)
    }
}
