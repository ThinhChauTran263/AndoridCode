package dev.androidcode.app.presentation

import dev.androidcode.app.domain.catalog.BuiltinPluginsCatalog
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
import dev.androidcode.app.domain.model.QuestionFormData
import dev.androidcode.app.domain.model.QuestionPromptItem
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitStatusData
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.PermissionAccessMode
import dev.androidcode.app.domain.model.PreviewConsoleEntry
import dev.androidcode.app.domain.model.ProviderPresetItem
import dev.androidcode.app.domain.model.ProviderProfileItem
import dev.androidcode.app.domain.model.ProviderTestOutcome
import dev.androidcode.app.domain.model.ReasoningEffortValues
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

        // Slash mode switch & /side (dispatches /side to gateway with no fake stub reply)
        vm.submitPrompt("/plan")
        assertEquals(AgentMode.PLAN, vm.uiState.value.agentMode)
        vm.submitPrompt("/side quick check")
        advanceUntilIdle()
        assertTrue(vm.uiState.value.sideChatOpen)
        assertEquals(1, vm.uiState.value.sideChatMessages.size)
        assertTrue(vm.uiState.value.sideChatMessages.single().isUser)
        assertTrue(fake.submittedPrompts.contains("/side quick check"))
        assertFalse(fake.submittedPrompts.any { it.startsWith("/btw") })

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
        assertTrue(vm.updatePreviewUrl("https://example.com"))
        assertFalse(vm.updatePreviewUrl("file:///etc/passwd"))
        assertFalse(vm.updatePreviewUrl("javascript:alert(1)"))
        assertFalse(AdeViewModel.isLoopbackUrl("https://evil.example.com"))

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

        // 1-tap Terminal Dev Server -> Browser jump (blocks dangerous schemes, allows safe HTTP/HTTPS)
        assertFalse(vm.openPreviewForUrl("javascript:alert(1)"))
        assertFalse(vm.openPreviewForUrl("file:///etc/passwd"))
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

    @Test
    fun `ask_user form attaches to the turn and sends the answers`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        val form = QuestionFormData(
            requestId = "q-1",
            callId = "call-q",
            questions = listOf(QuestionPromptItem("Which DB?", "DB", listOf("SQLite", "Postgres"))),
        )
        fake.emitEvent(CoreDomainEvent.QuestionAsked("sess-1", "t1", 20L, form))
        fake.emitEvent(CoreDomainEvent.QuestionAsked("sess-1", "t1", 20L, form)) // replayed duplicate
        advanceUntilIdle()
        val turn = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.AssistantMessage>().single()
        assertEquals(listOf(form), turn.questionForms)

        vm.answerQuestion("q-1", listOf(listOf("SQLite")))
        advanceUntilIdle()
        assertEquals(listOf("q-1" to listOf(listOf("SQLite"))), fake.answeredQuestions)
        val answered = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.AssistantMessage>().single()
        assertTrue(answered.questionForms.single().answered)
        assertEquals("SQLite", answered.questionForms.single().answerSummary)

        vm.answerQuestion("q-1", null)
        advanceUntilIdle()
        assertEquals(null, fake.answeredQuestions.last().second)
    }

    @Test
    fun `editing a prompt rolls back later checkpoints then truncates on the core event`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        suspend fun turn(seq: Long, prompt: String, turnId: String, checkpoint: String) {
            fake.emitEvent(CoreDomainEvent.UserPromptEcho("sess-1", turnId, seq, prompt, AgentMode.BUILD, seq))
            fake.emitEvent(
                CoreDomainEvent.AssistantStreamDelta("sess-1", turnId, seq + 1, "done $prompt", "", true, seq + 1),
            )
            fake.emitEvent(
                CoreDomainEvent.CheckpointRecorded(
                    "sess-1", turnId, seq + 2, CheckpointCardData(checkpoint, 1, 1, 0),
                ),
            )
        }
        turn(30L, "first", "t1", "cp-a")
        turn(40L, "second", "t2", "cp-b")
        turn(50L, "third", "t3", "cp-c")
        fake.emitEvent(CoreDomainEvent.SessionStateUpdated("sess-1", 60L, SessionStatus.IDLE))
        advanceUntilIdle()

        val second = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.UserMessage>()[1]
        vm.editUserMessage(second.id, "second, edited")
        advanceUntilIdle()

        // Turns after the edited prompt are undone newest first, the edited turn's own too.
        assertEquals(listOf("cp-c", "cp-b"), fake.rolledBackCheckpoints)
        assertEquals(listOf(Triple(1, 3, "second, edited")), fake.editedPrompts)

        fake.emitEvent(CoreDomainEvent.ConversationTruncated("sess-1", 61L, 1))
        advanceUntilIdle()
        val prompts = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.UserMessage>().map { it.text }
        assertEquals(listOf("first"), prompts)
        assertEquals("done first", vm.uiState.value.messages.last().let { (it as ChatMessageItem.AssistantMessage).text })
    }

    @Test
    fun `replayed events after a resubscribe do not duplicate streamed text or tool cards`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        val delta = CoreDomainEvent.AssistantStreamDelta("sess-1", "t9", 70L, "PONG", "", true, 70L)
        val tool = CoreDomainEvent.ToolStarted("sess-1", "t9", 71L, "c9", "read_file", "a.kt")
        repeat(2) {
            fake.emitEvent(delta)
            fake.emitEvent(tool)
        }
        // Local synthetic events (negative seq) are never treated as replays
        fake.emitEvent(CoreDomainEvent.AssistantStreamDelta("sess-1", "t9", -1L, " offline", "", true, 72L))
        advanceUntilIdle()

        val turn = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.AssistantMessage>().single()
        assertEquals("PONG offline", turn.text)
        assertEquals(1, turn.toolCalls.size)
    }

    @Test
    fun `answered chip shows the chosen options from the tool result after a replay`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        val form = QuestionFormData("q-9", "call-9", listOf(QuestionPromptItem("Which DB?")))
        fake.emitEvent(CoreDomainEvent.QuestionAsked("sess-1", "t5", 80L, form))
        fake.emitEvent(
            CoreDomainEvent.ToolCompleted(
                "sess-1", "t5", 81L, "call-9", "ask_user", 0, false, 0L,
                "User answered: \"Which DB?\" = \"SQLite, Room\". Continue with these answers in mind.",
            ),
        )
        advanceUntilIdle()
        val chip = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.AssistantMessage>()
            .single().questionForms.single()
        assertTrue(chip.answered)
        assertEquals("SQLite, Room", chip.answerSummary)
    }

    @Test
    fun `exposes all 11 official plugins plus safety core and supports toggling and viewer launch`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(fake)
        advanceUntilIdle()

        assertEquals(11, vm.uiState.value.officialPlugins.size)
        assertEquals(12, vm.uiState.value.builtinPlugins.size)
        val expectedOfficialIds = listOf(
            "androidcode-guide",
            "pdf",
            "presentations",
            "spreadsheets",
            "documents",
            "browser-use",
            "design",
            "visualize",
            "superpowers",
            "skill-creator",
            "plugin-creator",
        )
        assertEquals(expectedOfficialIds, vm.uiState.value.officialPlugins.map { it.id })

        // Disabling a regular plugin hides its bundled skill; Safety Core remains locked enabled
        vm.toggleBuiltinPlugin("pdf", enabled = false)
        assertFalse(vm.uiState.value.builtinPlugins.first { it.id == "pdf" }.enabled)
        assertFalse(vm.uiState.value.effectiveSkills.any { it.name == "pdf" })

        vm.toggleBuiltinPlugin("safety-core", enabled = false)
        assertTrue(vm.uiState.value.builtinPlugins.first { it.id == "safety-core" }.enabled)

        // Browser Use opens Preview tab; document viewer path opens & closes cleanly
        val browserPlugin = vm.uiState.value.officialPlugins.first { it.id == "browser-use" }
        assertTrue(vm.openViewerForPlugin(browserPlugin))
        assertEquals(PrimaryTab.PREVIEW, vm.uiState.value.activeTab)

        vm.openDocumentViewer("reports/q4.pdf")
        assertEquals("reports/q4.pdf", vm.uiState.value.activeDocumentViewerPath)
        vm.closeDocumentViewer()
        assertNull(vm.uiState.value.activeDocumentViewerPath)
    }

    @Test
    fun `switches permission modes inline reasoning effort model selection and voice composer text`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        val persistedPermissions = mutableListOf<PermissionAccessMode>()
        val persistedEfforts = mutableListOf<String>()
        val vm = AdeViewModel(
            gateway = fake,
            onPersistPermissionMode = { persistedPermissions.add(it) },
            onPersistReasoningEffort = { persistedEfforts.add(it) },
        )
        advanceUntilIdle()

        // Permission switching across all 4 modes
        for (mode in listOf(
            PermissionAccessMode.FULL_ACCESS,
            PermissionAccessMode.SESSION,
            PermissionAccessMode.READ_ONLY,
            PermissionAccessMode.ASK,
        )) {
            vm.setPermissionMode(mode)
            advanceUntilIdle()
            assertEquals(mode, vm.uiState.value.permissionMode)
            assertEquals("/permission ${mode.wireValue}", fake.submittedPrompts.last())
        }
        assertEquals(
            listOf(
                PermissionAccessMode.FULL_ACCESS,
                PermissionAccessMode.SESSION,
                PermissionAccessMode.READ_ONLY,
                PermissionAccessMode.ASK,
            ),
            persistedPermissions,
        )

        // Add provider & switch inline reasoning effort + active model
        val preset = ZCodeCatalogDefaults.presets.first { it.presetId == "anthropic" }
        vm.addProviderFromPreset(preset)
        advanceUntilIdle()
        val profile = vm.uiState.value.providerProfiles.first { it.presetId == "anthropic" }

        vm.setReasoningEffort("extra_high")
        advanceUntilIdle()
        assertEquals(ReasoningEffortValues.EXTRA_HIGH, vm.uiState.value.selectedReasoningEffort)
        assertEquals("extra_high", persistedEfforts.last())
        assertTrue(fake.submittedPrompts.contains("/effort extra_high"))
        assertEquals(
            "extra_high",
            vm.uiState.value.providerProfiles.first { it.id == profile.id }.extraHeaders[ReasoningEffortValues.HEADER_KEY],
        )

        vm.selectActiveModel(profile.id, "claude-haiku-5-5")
        advanceUntilIdle()
        assertEquals("claude-haiku-5-5", vm.uiState.value.activeModelLabel)
        assertTrue(fake.submittedPrompts.contains("/model claude-haiku-5-5"))

        // Voice-to-text composer updates
        vm.updateComposerText("Explain @repo")
        vm.appendComposerText("and add tests")
        assertEquals("Explain @repo and add tests", vm.uiState.value.composerDraft)

        // Slash commands & $ skills include /workflow and bundled skills
        val cmdNames = vm.uiState.value.effectiveSlashCommands.map { it.name }.toSet()
        for (required in listOf(
            "/workflow",
            "/plugins",
            "/hooks",
            "/skill",
            "/permission",
            "/effort",
            "/review",
            "/rewind",
            "/init",
            "/goal",
            "/compact",
            "/mcp",
            "/side",
            "/export",
            "/mode",
            "/model",
            "/new",
            "/help",
        )) {
            assertTrue("Missing slash command $required", required in cmdNames)
        }
        val skillNames = vm.uiState.value.effectiveSkills.map { it.name }.toSet()
        assertTrue("superpowers" in skillNames)
        assertTrue("dynamic-workflows" in skillNames)
        assertTrue("androidcode-guide" in skillNames)
        assertEquals(18, BuiltinPluginsCatalog.defaultSlashCommands.size)
    }

    @Test
    fun `masks user prompt echo secrets and persists builtin plugin runtime backend and shell mode`() = runTest(testDispatcher) {
        val fake = FakeCoreGateway()
        var persistedPlugins: Set<String> = emptySet()
        var persistedBackend = ""
        var persistedShell = dev.androidcode.app.data.preferences.UiShellMode.ZCODE_WEB

        val vm = AdeViewModel(
            gateway = fake,
            initialUiShellMode = dev.androidcode.app.data.preferences.UiShellMode.ZCODE_WEB,
            initialDisabledBuiltinPlugins = setOf("presentations"),
            initialPreferredRuntimeBackend = "avf_kiri",
            onPersistUiShellMode = { persistedShell = it },
            onPersistDisabledBuiltinPlugins = { persistedPlugins = it },
            onPersistPreferredRuntimeBackend = { persistedBackend = it },
        )
        advanceUntilIdle()

        // Restored persisted defaults on startup
        assertEquals(dev.androidcode.app.data.preferences.UiShellMode.ZCODE_WEB, vm.uiState.value.uiShellMode)
        assertFalse(vm.uiState.value.builtinPlugins.first { it.id == "presentations" }.enabled)
        assertEquals("avf_kiri", vm.uiState.value.effectiveRuntimeBackend)

        // Mask secrets in UserPromptEcho AND SideChat user message
        val leakedKey = listOf("sk", "proj", "EchoSecretMask9876543210").joinToString("-")
        fake.emitEvent(
            CoreDomainEvent.UserPromptEcho(
                sessionId = "sess-1",
                turnId = "t-secret",
                seqId = 90L,
                text = "Check key $leakedKey please",
                mode = AgentMode.BUILD,
                timestampMs = 1000L,
            ),
        )
        advanceUntilIdle()
        val echoed = vm.uiState.value.messages.filterIsInstance<ChatMessageItem.UserMessage>().single()
        assertFalse(echoed.text.contains(leakedKey))
        assertTrue(echoed.text.contains(SecretMasker.REDACTED))

        vm.submitSideChat("Using $leakedKey")
        advanceUntilIdle()
        val sideMsg = vm.uiState.value.sideChatMessages.single()
        assertFalse(sideMsg.text.contains(leakedKey))
        assertTrue(sideMsg.text.contains(SecretMasker.REDACTED))
        assertTrue(fake.submittedPrompts.last().startsWith("/side "))

        // Persist builtin plugin toggle, runtime backend, and UI shell mode
        vm.toggleBuiltinPlugin("pdf", enabled = false)
        assertEquals(setOf("presentations", "pdf"), persistedPlugins)

        vm.selectRuntimeBackend("remote_ssh_kiri")
        assertEquals("remote_ssh_kiri", persistedBackend)

        vm.setUiShellMode(dev.androidcode.app.data.preferences.UiShellMode.NATIVE_COMPOSE)
        assertEquals(dev.androidcode.app.data.preferences.UiShellMode.NATIVE_COMPOSE, persistedShell)
        assertEquals(dev.androidcode.app.data.preferences.UiShellMode.NATIVE_COMPOSE, vm.uiState.value.uiShellMode)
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

        val answeredQuestions = mutableListOf<Pair<String, List<List<String>>?>>()
        val editedPrompts = mutableListOf<Triple<Int, Int, String>>()

        override suspend fun answerQuestion(requestId: String, answers: List<List<String>>?): Result<Unit> {
            answeredQuestions.add(requestId to answers)
            return Result.success(Unit)
        }

        override suspend fun editPrompt(
            sessionId: String,
            promptIndex: Int,
            promptCount: Int,
            text: String,
            mode: AgentMode,
        ): Result<Unit> {
            editedPrompts.add(Triple(promptIndex, promptCount, text))
            return Result.success(Unit)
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
