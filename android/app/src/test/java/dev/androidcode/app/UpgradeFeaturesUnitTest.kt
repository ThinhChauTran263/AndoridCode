package dev.androidcode.app

import dev.androidcode.app.domain.gateway.CoreDomainEvent
import dev.androidcode.app.domain.gateway.CoreGateway
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.ApprovalChoice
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
import dev.androidcode.app.domain.model.RuntimePackItem
import dev.androidcode.app.domain.model.SessionSummary
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.domain.model.SlashCommandItem
import dev.androidcode.app.domain.model.SubagentStatusItem
import dev.androidcode.app.domain.model.SystemHealthSnapshot
import dev.androidcode.app.domain.model.TerminalTabData
import dev.androidcode.app.domain.model.WorkspaceItem
import dev.androidcode.app.presentation.AdeUiState
import dev.androidcode.app.presentation.AdeViewModel
import dev.androidcode.app.presentation.WorkspaceHubTab
import dev.androidcode.app.presentation.editor.CodeSyntaxHighlighter
import dev.androidcode.app.presentation.editor.SyntaxTokenType
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class UpgradeFeaturesUnitTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun syntaxHighlighterTokenizesKotlinTsRustPythonJsonAndBlockComments() {
        assertEquals("kotlin", CodeSyntaxHighlighter.detectLanguage("src/MainActivity.kt"))
        assertEquals("ts", CodeSyntaxHighlighter.detectLanguage("src/index.ts"))
        assertEquals("rust", CodeSyntaxHighlighter.detectLanguage("crates/ac-agent/src/lib.rs"))
        assertEquals("python", CodeSyntaxHighlighter.detectLanguage("main.py"))
        assertEquals("json", CodeSyntaxHighlighter.detectLanguage("package.json"))

        val (ktSpans, inBlock1) = CodeSyntaxHighlighter.tokenizeLine(
            "@Composable fun render(count: Int) = \"ok\" // note",
            "kotlin",
        )
        assertFalse(inBlock1)
        assertTrue(ktSpans.any { it.type == SyntaxTokenType.ANNOTATION })
        assertTrue(ktSpans.any { it.type == SyntaxTokenType.KEYWORD })
        assertTrue(ktSpans.any { it.type == SyntaxTokenType.FUNCTION_NAME })
        assertTrue(ktSpans.any { it.type == SyntaxTokenType.TYPE_NAME })
        assertTrue(ktSpans.any { it.type == SyntaxTokenType.STRING })
        assertTrue(ktSpans.any { it.type == SyntaxTokenType.COMMENT })

        val (jsonSpans, _) = CodeSyntaxHighlighter.tokenizeLine("  \"name\": \"androidcode\",", "json")
        assertTrue(jsonSpans.any { it.type == SyntaxTokenType.PROPERTY })
        assertTrue(jsonSpans.any { it.type == SyntaxTokenType.STRING })

        // Multi-line block comment propagation
        val (_, openComment) = CodeSyntaxHighlighter.tokenizeLine("/* start of comment", "ts", false)
        assertTrue(openComment)
        val (midSpans, stillOpen) = CodeSyntaxHighlighter.tokenizeLine("const notKeyword = 1;", "ts", openComment)
        assertTrue(stillOpen)
        assertTrue(midSpans.all { it.type == SyntaxTokenType.COMMENT })
        val (_, closedComment) = CodeSyntaxHighlighter.tokenizeLine("end */ const x = 2;", "ts", stillOpen)
        assertFalse(closedComment)

        val annotated = CodeSyntaxHighlighter.highlightToAnnotatedString(
            code = "export function hello(): string {\n  return 'hi';\n}",
            languageHint = "ts",
            isDark = true,
        )
        assertTrue(annotated.spanStyles.isNotEmpty())
    }

    @Test
    fun viewModelMultiTabEditorPreservesDirtyTabsAndVisionAttachmentsAndContextUsed() = runTest(dispatcher) {
        val fake = FakeCoreGateway()
        val vm = AdeViewModel(gateway = fake)
        advanceUntilIdle()

        // Starter file src/index.ts auto-opened on hydration
        assertEquals("src/index.ts", vm.uiState.value.activeFilePath)
        assertEquals(1, vm.uiState.value.openFiles.size)

        // Edit tab 1 -> dirty
        vm.onEditorContentChanged("export const x = 42;")
        assertTrue(vm.uiState.value.editorDirty)

        // Open second file -> tab 2 active, tab 1 preserves unsaved edits!
        vm.openFile("src/main.py")
        advanceUntilIdle()
        assertEquals("src/main.py", vm.uiState.value.activeFilePath)
        assertEquals(2, vm.uiState.value.openFiles.size)
        assertFalse(vm.uiState.value.editorDirty)

        // Switch back to tab 1 -> unsaved content restored
        vm.openFile("src/index.ts")
        assertEquals("export const x = 42;", vm.uiState.value.editorContent)
        assertTrue(vm.uiState.value.editorDirty)

        // Save clears dirty flag
        vm.saveActiveFile()
        advanceUntilIdle()
        assertFalse(vm.uiState.value.editorDirty)

        // Close active tab switches cleanly to remaining tab
        vm.closeFileTab("src/index.ts")
        assertEquals("src/main.py", vm.uiState.value.activeFilePath)
        assertEquals(1, vm.uiState.value.openFiles.size)

        // Vision attachment added, sent with image_jpeg: prefix, and cleared on submit
        vm.addImageAttachment("shot.jpg", byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0x01))
        assertEquals(1, vm.uiState.value.pendingAttachments.size)
        vm.submitPrompt("Inspect screenshot")
        advanceUntilIdle()
        assertEquals(0, vm.uiState.value.pendingAttachments.size)
        assertEquals(1, fake.lastSubmittedAttachments.size)
        assertTrue(fake.lastSubmittedAttachments[0].first.startsWith("image_jpeg:"))

        // TokenUsageChanged updates contextUsed accurately
        fake.emitEvent(
            CoreDomainEvent.TokenUsageChanged(
                sessionId = "sess-1",
                seqId = 99L,
                inputTokens = 12_000L,
                outputTokens = 1_500L,
                cachedTokens = 4_000L,
                savedTokens = 3_200L,
                contextUsed = 48_000L,
                contextLimit = 200_000L,
            ),
        )
        advanceUntilIdle()
        assertEquals(48_000L, vm.uiState.value.activeSession?.contextUsed)
        assertEquals(200_000L, vm.uiState.value.activeSession?.contextLimit)
    }

    @Test
    fun uiStateExposesAll9WorkspaceHubTabsCheckpointsPluginsAndSubagents() {
        assertEquals(9, WorkspaceHubTab.entries.size)
        val state = AdeUiState(
            fileTree = listOf(
                FileNodeItem("src/index.ts", "index.ts", false, 100L, ""),
                FileNodeItem(".androidcode/plugins/lint/plugin.json", "plugin.json", false, 80L, ""),
                FileNodeItem(".androidcode/hooks.json", "hooks.json", false, 64L, ""),
                FileNodeItem(".androidcode/agents/security-reviewer.md", "security-reviewer.md", false, 200L, ""),
            ),
            messages = listOf(
                ChatMessageItem.AssistantMessage(
                    id = "a1",
                    turnId = "t1",
                    checkpoint = CheckpointCardData("cp-1", 1, 10, 2),
                    subagents = listOf(SubagentStatusItem("sub-1", "explore", "running", "Scanning src/")),
                ),
                ChatMessageItem.AssistantMessage(
                    id = "a2",
                    turnId = "t2",
                    checkpoint = CheckpointCardData("cp-2", 2, 24, 5),
                    subagents = listOf(SubagentStatusItem("sub-1", "explore", "done", "Mapped 12 files")),
                ),
            ),
        )

        assertEquals(2, state.discoveredPluginFiles.size)
        assertEquals(1, state.discoveredSubagentFiles.size)
        assertEquals(listOf("cp-2", "cp-1"), state.checkpoints.map { it.checkpointId })
        assertEquals(1, state.subagentRuns.size)
        assertEquals("done", state.subagentRuns.single().status)
    }

    private class FakeCoreGateway : CoreGateway {
        private val _events = MutableSharedFlow<CoreDomainEvent>(extraBufferCapacity = 32)
        override val events = _events
        override val health = MutableStateFlow(SystemHealthSnapshot(coreConnected = true, nativeLoaded = true))
        val files = mutableMapOf(
            "src/index.ts" to "export const x = 1;",
            "src/main.py" to "print('hi')",
        )
        var lastSubmittedAttachments: List<Pair<String, ByteArray>> = emptyList()

        suspend fun emitEvent(ev: CoreDomainEvent) = _events.emit(ev)

        override suspend fun connect() = Unit
        override suspend fun disconnect() = Unit
        override suspend fun listWorkspaces() = Result.success(listOf(WorkspaceItem("ws-1", "sample", "/tmp/sample")))
        override suspend fun createWorkspace(name: String, rootPath: String) = Result.success(WorkspaceItem("ws-2", name, rootPath))
        override suspend fun listFileTree(workspaceId: String, relativeDir: String, maxDepth: Int) = Result.success(
            files.keys.map { FileNodeItem(it, it.substringAfterLast('/'), false, 16L, "") },
        )
        override suspend fun readFile(workspaceId: String, relativePath: String) = Result.success(files[relativePath].orEmpty())
        override suspend fun writeFile(workspaceId: String, relativePath: String, content: String): Result<Long> {
            files[relativePath] = content
            return Result.success(content.length.toLong())
        }
        override suspend fun listProviderCatalog() = Result.success(emptyList<ProviderPresetItem>())
        override suspend fun listProviderProfiles() = Result.success(emptyList<ProviderProfileItem>())
        override suspend fun upsertProviderProfile(profile: ProviderProfileItem, newApiKey: CharArray?) = Result.success(profile)
        override suspend fun deleteProviderProfile(profileId: String, credentialRef: String) = Result.success(Unit)
        override suspend fun testProviderProfile(profileId: String, modelId: String) = Result.success(ProviderTestOutcome(true, 10, modelId, ""))
        override suspend fun listSessions(workspaceId: String) = Result.success(
            listOf(SessionSummary("sess-1", workspaceId, "p1", "claude-sonnet-5-5", "Session 1")),
        )
        override suspend fun createSession(workspaceId: String, providerProfileId: String, modelId: String, title: String) =
            Result.success(SessionSummary("sess-new", workspaceId, providerProfileId, modelId, title))
        override suspend fun subscribeSession(sessionId: String, afterSeqId: Long) = Result.success(Unit)
        override suspend fun submitPrompt(
            sessionId: String,
            text: String,
            modelOverride: String,
            mode: AgentMode,
            attachments: List<Pair<String, ByteArray>>,
        ): Result<Unit> {
            lastSubmittedAttachments = attachments
            return Result.success(Unit)
        }
        override suspend fun cancelTurn(sessionId: String) = Result.success(Unit)
        override suspend fun compactSession(sessionId: String, force: Boolean) = Result.success(Unit)
        override suspend fun startGoal(sessionId: String, objective: String, verificationCommands: List<String>, maxIterations: Int, maxTokenBudget: Long) = Result.success(Unit)
        override suspend fun respondApproval(requestId: String, choice: ApprovalChoice) = Result.success(Unit)
        override suspend fun getCheckpointDiff(checkpointId: String) = Result.success("")
        override suspend fun rollbackCheckpoint(checkpointId: String) = Result.success(0)
        override suspend fun createPty(workspaceId: String, title: String, cols: Int, rows: Int) =
            Result.success(TerminalTabData("pty-1", workspaceId, title, "/tmp", true))
        override suspend fun attachPty(ptyId: String) = Result.failure<dev.androidcode.app.domain.gateway.PtyAttachResult>(IllegalStateException("unused"))
        override suspend fun resizePty(ptyId: String, cols: Int, rows: Int) = Result.success(Unit)
        override suspend fun signalPty(ptyId: String, signal: Int) = Result.success(Unit)
        override suspend fun closePty(ptyId: String) = Result.success(Unit)
        override suspend fun getGitStatus(workspaceId: String) = Result.success(GitStatusData("main", false, emptyList()))
        override suspend fun getGitDiff(workspaceId: String, relativePath: String, staged: Boolean) = Result.success("")
        override suspend fun commitGit(workspaceId: String, message: String, paths: List<String>) = Result.success("abc")
        override suspend fun sendPreviewConsoleEvent(workspaceId: String, entry: PreviewConsoleEntry) = Result.success(Unit)
        override suspend fun sendPreviewScreenshotReply(requestId: String, jpegBytes: ByteArray, width: Int, height: Int, errorMessage: String) = Result.success(Unit)
        override suspend fun listRuntimePacks() = Result.success(emptyList<RuntimePackItem>())
        override suspend fun installRuntimePack(packName: String) = Result.success(Unit)
        override suspend fun listSlashCommands(workspaceId: String) = Result.success(emptyList<SlashCommandItem>())
        override suspend fun listSkills(workspaceId: String) = Result.success(emptyList<SkillCatalogItem>())
        override suspend fun queryMemory(workspaceId: String, query: String, limit: Int) = Result.success(emptyList<MemoryNoteItem>())
        override suspend fun upsertMemory(entry: MemoryNoteItem) = Result.success(Unit)
        override suspend fun listMcpServers(workspaceId: String) = Result.success(emptyList<McpServerItem>())
        override suspend fun upsertMcpServer(workspaceId: String, server: McpServerItem) = Result.success(Unit)
    }
}
