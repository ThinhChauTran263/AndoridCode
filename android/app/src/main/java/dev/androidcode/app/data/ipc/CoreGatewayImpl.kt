package dev.androidcode.app.data.ipc

import android.content.Context
import dev.androidcode.app.core.CoreForegroundService
import dev.androidcode.app.core.CoreNativeBridge
import dev.androidcode.app.core.KeystoreSecretStore
import dev.androidcode.app.data.storage.SafProjectTransfer
import dev.androidcode.app.domain.catalog.BuiltinPluginsCatalog
import dev.androidcode.app.domain.catalog.ZCodeCatalogDefaults
import dev.androidcode.app.domain.gateway.CoreDomainEvent
import dev.androidcode.app.domain.gateway.CoreGateway
import dev.androidcode.app.domain.gateway.PtyAttachResult
import dev.androidcode.app.domain.gateway.RuntimeSettingsGateway
import dev.androidcode.app.domain.runtime.RuntimeBackendInfo
import dev.androidcode.app.domain.runtime.RuntimeState
import dev.androidcode.app.domain.runtime.RuntimeStatusSnapshot
import dev.androidcode.app.domain.runtime.StorageGroupUsage
import dev.androidcode.app.domain.runtime.StorageUsage
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.ApprovalChoice
import dev.androidcode.app.domain.model.DevServerEndpoint
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitStatusData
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
import dev.androidcode.app.domain.model.SystemHealthSnapshot
import dev.androidcode.app.domain.model.TerminalTabData
import dev.androidcode.app.domain.model.WorkspaceItem
import dev.androidcode.app.domain.security.SecretMasker
import dev.androidcode.app.proto.ApprovalRespondRequest
import dev.androidcode.app.proto.PromptEditRequest
import dev.androidcode.app.proto.RuntimeStatusRequest
import dev.androidcode.app.proto.StorageClearRequest
import dev.androidcode.app.proto.StorageUsageRequest
import dev.androidcode.app.proto.QuestionAnswer
import dev.androidcode.app.proto.QuestionAnswerRequest
import dev.androidcode.app.proto.BackendKind
import dev.androidcode.app.proto.CheckpointDiffRequest
import dev.androidcode.app.proto.CheckpointRollbackRequest
import dev.androidcode.app.proto.ClientEnvelope
import dev.androidcode.app.proto.FileReadRequest
import dev.androidcode.app.proto.FileTreeRequest
import dev.androidcode.app.proto.FileWriteRequest
import dev.androidcode.app.proto.GitCommitRequest
import dev.androidcode.app.proto.GitDiffRequest
import dev.androidcode.app.proto.GitStatusRequest
import dev.androidcode.app.proto.GoalStartRequest
import dev.androidcode.app.proto.McpServerListRequest
import dev.androidcode.app.proto.McpServerUpsertRequest
import dev.androidcode.app.proto.MemoryQueryRequest
import dev.androidcode.app.proto.MemoryUpsertRequest
import dev.androidcode.app.proto.PackInstallRequest
import dev.androidcode.app.proto.PackStatusListRequest
import dev.androidcode.app.proto.PreviewConsoleEvent
import dev.androidcode.app.proto.PreviewScreenshotReply
import dev.androidcode.app.proto.PromptAttachment
import dev.androidcode.app.proto.PromptSubmitRequest
import dev.androidcode.app.proto.ProviderCatalogRequest
import dev.androidcode.app.proto.ProviderProfileDeleteRequest
import dev.androidcode.app.proto.ProviderProfileListRequest
import dev.androidcode.app.proto.ProviderProfileTestRequest
import dev.androidcode.app.proto.ProviderProfileUpsertRequest
import dev.androidcode.app.proto.PtyCloseRequest
import dev.androidcode.app.proto.PtyCreateRequest
import dev.androidcode.app.proto.PtyResizeRequest
import dev.androidcode.app.proto.PtySignalRequest
import dev.androidcode.app.proto.SessionCompactRequest
import dev.androidcode.app.proto.SessionCreateRequest
import dev.androidcode.app.proto.SessionListRequest
import dev.androidcode.app.proto.SkillListRequest
import dev.androidcode.app.proto.SlashCommandListRequest
import dev.androidcode.app.proto.TurnCancelRequest
import dev.androidcode.app.proto.WorkspaceCreateRequest
import dev.androidcode.app.proto.WorkspaceListRequest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okio.ByteString.Companion.toByteString
import java.io.File
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

/**
 * Production [CoreGateway] bridging `:ui` to `:core` over [CoreIpcClient] and Android Keystore.
 * Falls back gracefully to local private workspace storage and embedded ZCode catalog when the
 * native `:core` runtime is starting or unavailable.
 */
class CoreGatewayImpl(
    private val context: Context,
    private val ipcClient: CoreIpcClient = CoreIpcClient { CoreForegroundService.socketFile(context) },
    private val secretStore: KeystoreSecretStore = KeystoreSecretStore(context),
) : CoreGateway, RuntimeSettingsGateway {

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val _events = MutableSharedFlow<CoreDomainEvent>(extraBufferCapacity = 256)
    override val events: Flow<CoreDomainEvent> = _events.asSharedFlow()

    private val _health = MutableStateFlow(SystemHealthSnapshot())
    override val health: StateFlow<SystemHealthSnapshot> = _health.asStateFlow()

    // Local fallback state when native `:core` daemon is starting/offline
    private val localWorkspaces = ConcurrentHashMap<String, WorkspaceItem>()
    private val localProfiles = ConcurrentHashMap<String, ProviderProfileItem>()
    private val localSessions = ConcurrentHashMap<String, SessionSummary>()
    private val localMemory = ConcurrentHashMap<String, MemoryNoteItem>()
    private val localMcpServers = ConcurrentHashMap<String, McpServerItem>()
    private val localPacks = ConcurrentHashMap<String, RuntimePackItem>()
    // Negative ids keep local synthetic events clear of the core's positive, persisted seq ids.
    private val localSeq = AtomicLong(-1L)

    init {
        seedLocalDefaults()
        observeIpcStreams()
    }

    private fun seedLocalDefaults() {
        val zaiPreset = ZCodeCatalogDefaults.presets.first()
        val credRef = "provider_${zaiPreset.presetId}"
        val defaultProfile = ProviderProfileItem(
            id = "profile-zai-default",
            presetId = zaiPreset.presetId,
            displayName = zaiPreset.displayName,
            baseUrl = zaiPreset.defaultBaseUrl,
            apiFormat = zaiPreset.apiFormat,
            credentialRef = credRef,
            selectedModelId = zaiPreset.defaultModels.first().id,
            enabled = true,
            isDefault = true,
            models = zaiPreset.defaultModels,
            hasSecretStored = false,
        )
        localProfiles[defaultProfile.id] = defaultProfile

        listOf(
            RuntimePackItem("base", "1.0.0", "arm64-v8a", "not_installed", false, 0L),
            RuntimePackItem("node", "22.14.0", "arm64-v8a", "not_installed", false, 0L),
            RuntimePackItem("python", "3.12.9", "arm64-v8a", "not_installed", false, 0L),
        ).forEach { localPacks[it.packName] = it }

        // Defer Keystore existence check off the Main thread so ViewModel construction
        // never stalls Activity frame 0. Do NOT seed hardcoded sample projects/sessions.
        scope.launch {
            val hasStored = runCatching { secretStore.hasSecret(credRef) }.getOrDefault(false)
            if (hasStored) {
                localProfiles.computeIfPresent(defaultProfile.id) { _, existing ->
                    existing.copy(hasSecretStored = true)
                }
            }
        }
    }

    private fun observeIpcStreams() {
        scope.launch {
            ipcClient.connected.collect { isConn ->
                _health.update {
                    it.copy(
                        coreConnected = isConn,
                        nativeLoaded = isConn || CoreNativeBridge.isNativeLoaded,
                    )
                }
            }
        }
        scope.launch {
            ipcClient.unsolicitedEvents.collect { envelope ->
                envelope.session_event?.toDomainEvent()?.let { _events.emit(it) }
                envelope.dev_server_ports?.toDomainEvent()?.let { _events.emit(it) }
                envelope.pack_install_progress?.toDomainEvent()?.let { _events.emit(it) }
                envelope.preview_screenshot_request?.let { req ->
                    _events.emit(
                        CoreDomainEvent.PreviewScreenshotAsked(
                            requestId = req.request_id,
                            workspaceId = req.workspace_id,
                            maxWidthPx = req.max_width_px.takeIf { it > 0 } ?: 720,
                        ),
                    )
                }
                envelope.system_health?.let { sh ->
                    val snap = sh.toDomainSnapshot(
                        coreConnected = ipcClient.connected.value,
                        nativeLoaded = true,
                    )
                    _health.value = snap
                    _events.emit(CoreDomainEvent.SystemHealthUpdated(snap))
                }
            }
        }
    }

    override suspend fun connect() {
        runCatching { CoreForegroundService.startForForegroundUi(context) }
        ipcClient.start()
    }

    override suspend fun disconnect() {
        ipcClient.stop()
    }

    override suspend fun listWorkspaces(): Result<List<WorkspaceItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(request_id = reqId, workspace_list = WorkspaceListRequest())
        }
        return remote.mapCatching { env ->
            env.workspace_list?.workspaces?.map { it.toDomain() } ?: localWorkspaces.values.toList()
        }.recover {
            localWorkspaces.values.sortedByDescending { it.lastOpenedAtMs }
        }
    }

    override suspend fun createWorkspace(name: String, rootPath: String): Result<WorkspaceItem> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                workspace_create = WorkspaceCreateRequest(
                    name = name,
                    root_path = rootPath,
                    backend_kind = BackendKind.BACKEND_KIND_LOCAL_PACK,
                ),
            )
        }
        return remote.mapCatching { env ->
            env.workspace_info?.toDomain() ?: error("Missing WorkspaceInfo")
        }.recoverCatching {
            val slug = SafProjectTransfer.sanitizeWorkspaceSlug(name)
            val dir = if (rootPath.isNotBlank()) {
                File(rootPath).apply { mkdirs() }
            } else {
                File(File(File(context.filesDir, "home"), "projects"), slug).apply { mkdirs() }
            }
            val now = System.currentTimeMillis()
            val ws = WorkspaceItem(
                id = "ws-${UUID.randomUUID().toString().take(8)}",
                name = name.ifBlank { slug },
                rootPath = dir.absolutePath,
                backendKind = "local_pack",
                createdAtMs = now,
                lastOpenedAtMs = now,
            )
            localWorkspaces[ws.id] = ws
            ws
        }
    }

    override suspend fun listFileTree(
        workspaceId: String,
        relativeDir: String,
        maxDepth: Int,
    ): Result<List<FileNodeItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                file_tree = FileTreeRequest(
                    workspace_id = workspaceId,
                    relative_dir = relativeDir,
                    max_depth = maxDepth,
                ),
            )
        }
        return remote.mapCatching { env ->
            env.file_tree?.entries?.map { it.toDomain() } ?: emptyList()
        }.recoverCatching {
            withContext(Dispatchers.IO) {
                val rootPath = localWorkspaces[workspaceId]?.rootPath ?: return@withContext emptyList()
                val rootDir = File(rootPath)
                if (!rootDir.exists()) return@withContext emptyList()
                val items = mutableListOf<FileNodeItem>()
                fun walk(dir: File, prefix: String, depth: Int) {
                    if (depth > maxDepth) return
                    val children = dir.listFiles()?.sortedWith(
                        compareBy<File> { !it.isDirectory }.thenBy { it.name.lowercase() },
                    ) ?: return
                    for (child in children) {
                        if (child.name == ".git" || child.name == "node_modules") continue
                        val rel = if (prefix.isEmpty()) child.name else "$prefix/${child.name}"
                        items.add(
                            FileNodeItem(
                                relativePath = rel,
                                name = child.name,
                                isDir = child.isDirectory,
                                sizeBytes = if (child.isFile) child.length() else 0L,
                                gitStatus = "",
                            ),
                        )
                        if (child.isDirectory) {
                            walk(child, rel, depth + 1)
                        }
                    }
                }
                walk(rootDir, "", 0)
                items
            }
        }
    }

    override suspend fun readFile(workspaceId: String, relativePath: String): Result<String> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                file_read = FileReadRequest(
                    workspace_id = workspaceId,
                    relative_path = relativePath,
                ),
            )
        }
        return remote.mapCatching { env ->
            env.file_read?.content ?: ""
        }.recoverCatching {
            withContext(Dispatchers.IO) {
                val rootPath = localWorkspaces[workspaceId]?.rootPath ?: error("Unknown workspace")
                val target = SafProjectTransfer.resolveSafeChild(File(rootPath), relativePath)
                if (target.exists() && target.isFile) target.readText() else ""
            }
        }
    }

    override suspend fun writeFile(
        workspaceId: String,
        relativePath: String,
        content: String,
    ): Result<Long> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                file_write = FileWriteRequest(
                    workspace_id = workspaceId,
                    relative_path = relativePath,
                    content = content,
                ),
            )
        }
        return remote.mapCatching { env ->
            env.file_write?.bytes_written ?: content.toByteArray().size.toLong()
        }.recoverCatching {
            withContext(Dispatchers.IO) {
                val rootPath = localWorkspaces[workspaceId]?.rootPath ?: error("Unknown workspace")
                val target = SafProjectTransfer.resolveSafeChild(File(rootPath), relativePath)
                target.parentFile?.mkdirs()
                val bytes = content.toByteArray(Charsets.UTF_8)
                target.writeBytes(bytes)
                bytes.size.toLong()
            }
        }
    }

    override suspend fun listProviderCatalog(): Result<List<ProviderPresetItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(request_id = reqId, provider_catalog = ProviderCatalogRequest())
        }
        return remote.mapCatching { env ->
            val fromCore = env.provider_catalog?.presets?.map { it.toDomain() }.orEmpty()
            if (fromCore.size >= ZCodeCatalogDefaults.presets.size) fromCore else ZCodeCatalogDefaults.presets
        }.recover {
            ZCodeCatalogDefaults.presets
        }
    }

    override suspend fun listProviderProfiles(): Result<List<ProviderProfileItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(request_id = reqId, provider_profile_list = ProviderProfileListRequest())
        }
        return remote.mapCatching { env ->
            val profiles = env.provider_profile_list?.profiles?.map { it.toDomain() }.orEmpty()
            profiles.map { p ->
                p.copy(hasSecretStored = p.hasSecretStored || secretStore.hasSecret(p.credentialRef))
            }
        }.recover {
            localProfiles.values.map { p ->
                p.copy(hasSecretStored = secretStore.hasSecret(p.credentialRef))
            }.sortedBy { it.displayName }
        }
    }

    override suspend fun upsertProviderProfile(
        profile: ProviderProfileItem,
        newApiKey: CharArray?,
    ): Result<ProviderProfileItem> {
        val ref = profile.credentialRef.ifBlank { "provider_${profile.id}" }
        var hasSecret = profile.hasSecretStored || secretStore.hasSecret(ref)
        var secretPushed = false
        if (newApiKey != null && newApiKey.isNotEmpty()) {
            val saved = secretStore.putSecret(ref, newApiKey)
            if (saved) {
                hasSecret = true
                secretPushed = true
            }
        }
        val updated = profile.copy(credentialRef = ref, hasSecretStored = hasSecret)
        localProfiles[updated.id] = updated

        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                provider_profile_upsert = ProviderProfileUpsertRequest(profile = updated.toProto()),
            )
        }
        if (secretPushed) {
            pushSecretAndAwaitAck(ref)
        }
        return Result.success(updated)
    }

    /**
     * Pushes the Keystore secret for [ref] into `:core` and waits until the daemon confirms it holds it,
     * so a connection test right after saving never races the push. On key rotation the stale daemon copy is
     * cleared first; otherwise the presence check would match the old key.
     */
    private suspend fun pushSecretAndAwaitAck(ref: String) {
        if (daemonHasSecret(ref) == true) {
            CoreForegroundService.notifySecretDeleted(context, ref)
            awaitCondition(SECRET_ACK_TIMEOUT_MS, SECRET_ACK_POLL_MS) { daemonHasSecret(ref)?.not() }
        }
        CoreForegroundService.notifySecretUpdated(context, ref)
        awaitCondition(SECRET_ACK_TIMEOUT_MS, SECRET_ACK_POLL_MS) { daemonHasSecret(ref) }
    }

    /** Daemon-side secret presence for [ref], or `null` when `:core` is unreachable. */
    private suspend fun daemonHasSecret(ref: String): Boolean? {
        val env = ipcClient.request { reqId ->
            ClientEnvelope(request_id = reqId, provider_profile_list = ProviderProfileListRequest())
        }.getOrNull() ?: return null
        return env.provider_profile_list?.profiles.orEmpty()
            .any { it.credential_ref == ref && it.has_secret_stored }
    }

    override suspend fun deleteProviderProfile(profileId: String, credentialRef: String): Result<Unit> {
        localProfiles.remove(profileId)
        if (credentialRef.isNotBlank()) {
            secretStore.deleteSecret(credentialRef)
            CoreForegroundService.notifySecretDeleted(context, credentialRef)
        }
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                provider_profile_delete = ProviderProfileDeleteRequest(profile_id = profileId),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun testProviderProfile(
        profileId: String,
        modelId: String,
    ): Result<ProviderTestOutcome> {
        val remote = ipcClient.request(timeoutMs = 20_000L) { reqId ->
            ClientEnvelope(
                request_id = reqId,
                provider_profile_test = ProviderProfileTestRequest(
                    profile_id = profileId,
                    model_id = modelId,
                ),
            )
        }
        return remote.mapCatching { env ->
            env.provider_profile_test?.toDomain() ?: error("Missing test response")
        }.recover {
            val profile = localProfiles[profileId]
            val start = System.currentTimeMillis()
            val hasKey = profile != null && secretStore.hasSecret(profile.credentialRef)
            val elapsed = (System.currentTimeMillis() - start).coerceAtLeast(1L)
            if (!hasKey) {
                ProviderTestOutcome(
                    ok = false,
                    latencyMs = elapsed,
                    resolvedModel = modelId,
                    errorMessage = "API key not stored in Android Keystore",
                )
            } else {
                ProviderTestOutcome(
                    ok = false,
                    latencyMs = elapsed,
                    resolvedModel = modelId.ifBlank { profile?.selectedModelId.orEmpty() },
                    errorMessage = "Core daemon offline; start :core runtime for live endpoint probe",
                )
            }
        }
    }

    override suspend fun listSessions(workspaceId: String): Result<List<SessionSummary>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                session_list = SessionListRequest(workspace_id = workspaceId),
            )
        }
        return remote.mapCatching { env ->
            env.session_list?.sessions?.map { it.toDomain() } ?: emptyList()
        }.recover {
            localSessions.values
                .filter { it.workspaceId == workspaceId || workspaceId.isBlank() }
                .sortedByDescending { it.updatedAtMs }
        }
    }

    override suspend fun createSession(
        workspaceId: String,
        providerProfileId: String,
        modelId: String,
        title: String,
    ): Result<SessionSummary> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                session_create = SessionCreateRequest(
                    workspace_id = workspaceId,
                    provider_profile_id = providerProfileId,
                    model_id = modelId,
                    title = title,
                ),
            )
        }
        return remote.mapCatching { env ->
            env.session_info?.toDomain() ?: error("Missing SessionInfo")
        }.recover {
            val session = SessionSummary(
                id = "sess-${UUID.randomUUID().toString().take(8)}",
                workspaceId = workspaceId,
                providerProfileId = providerProfileId,
                modelId = modelId,
                title = title.ifBlank { "Session" },
                status = SessionStatus.IDLE,
                updatedAtMs = System.currentTimeMillis(),
            )
            localSessions[session.id] = session
            session
        }
    }

    override suspend fun subscribeSession(sessionId: String, afterSeqId: Long): Result<Unit> {
        ipcClient.subscribe(sessionId, afterSeqId)
        return Result.success(Unit)
    }

    override suspend fun submitPrompt(
        sessionId: String,
        text: String,
        modelOverride: String,
        mode: AgentMode,
        attachments: List<Pair<String, ByteArray>>,
    ): Result<Unit> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                prompt_submit = PromptSubmitRequest(
                    session_id = sessionId,
                    text = text,
                    model_override = modelOverride,
                    agent_mode = mode.wireValue,
                    attachments = attachments.map { (label, data) ->
                        val lower = label.lowercase()
                        val kind = when {
                            lower.startsWith("image_jpeg:") || lower.endsWith(".jpg") || lower.endsWith(".jpeg") -> "image_jpeg"
                            lower.startsWith("image_png:") || lower.endsWith(".png") -> "image_png"
                            else -> "context"
                        }
                        PromptAttachment(
                            kind = kind,
                            label = label.removePrefix("image_jpeg:").removePrefix("image_png:"),
                            data_ = data.toByteString(),
                        )
                    },
                ),
            )
        }
        if (remote.isSuccess) return Result.success(Unit)

        val errMsg = remote.exceptionOrNull()?.message.orEmpty()
        val isCoreConnected = ipcClient.connected.value
        val displayError = if (isCoreConnected && errMsg.isNotBlank() && !errMsg.contains("not connected", ignoreCase = true)) {
            "Agent error: ${SecretMasker.mask(errMsg)}"
        } else {
            "`:core` runtime is currently disconnected. Configure an API provider key in Settings and ensure `libandroidcode.so` is loaded for live agent streaming."
        }

        // Emit structured error/offline response so the UI never hangs in STREAMING state
        val turnId = "turn-${UUID.randomUUID().toString().take(8)}"
        val now = System.currentTimeMillis()
        _events.emit(
            CoreDomainEvent.UserPromptEcho(
                sessionId = sessionId,
                turnId = turnId,
                seqId = localSeq.getAndDecrement(),
                text = text,
                mode = mode,
                timestampMs = now,
            ),
        )
        _events.emit(
            CoreDomainEvent.AssistantStreamDelta(
                sessionId = sessionId,
                turnId = turnId,
                seqId = localSeq.getAndDecrement(),
                textChunk = "",
                reasoningChunk = "Checking `:core` runtime connection and configured provider credentials.",
                isFinal = false,
                timestampMs = now,
            ),
        )
        _events.emit(
            CoreDomainEvent.AssistantStreamDelta(
                sessionId = sessionId,
                turnId = turnId,
                seqId = localSeq.getAndDecrement(),
                textChunk = displayError,
                reasoningChunk = "",
                isFinal = true,
                timestampMs = System.currentTimeMillis(),
            ),
        )
        _events.emit(
            CoreDomainEvent.SessionStateUpdated(
                sessionId = sessionId,
                seqId = localSeq.getAndDecrement(),
                status = SessionStatus.IDLE,
            ),
        )
        return Result.success(Unit)
    }

    override suspend fun cancelTurn(sessionId: String): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                turn_cancel = TurnCancelRequest(session_id = sessionId),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun compactSession(sessionId: String, force: Boolean): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                session_compact = SessionCompactRequest(session_id = sessionId, force = force),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun startGoal(
        sessionId: String,
        objective: String,
        verificationCommands: List<String>,
        maxIterations: Int,
        maxTokenBudget: Long,
    ): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                goal_start = GoalStartRequest(
                    session_id = sessionId,
                    objective = objective,
                    verification_commands = verificationCommands,
                    max_iterations = maxIterations,
                    max_token_budget = maxTokenBudget,
                ),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun respondApproval(requestId: String, choice: ApprovalChoice): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                approval_respond = ApprovalRespondRequest(
                    request_id = requestId,
                    decision = choice.toProto(),
                ),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun answerQuestion(requestId: String, answers: List<List<String>>?): Result<Unit> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                question_answer = QuestionAnswerRequest(
                    request_id = requestId,
                    answers = answers.orEmpty().map { QuestionAnswer(selected = it) },
                    dismissed = answers == null,
                ),
            )
        }
        // The core acks ok=false when the question is gone (e.g. :core restarted while it was open).
        return remote.mapCatching { env ->
            if (env.ack?.ok == false) error(env.ack.detail.ifBlank { "question no longer active" })
        }
    }

    override suspend fun editPrompt(
        sessionId: String,
        promptIndex: Int,
        promptCount: Int,
        text: String,
        mode: AgentMode,
    ): Result<Unit> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                prompt_edit = PromptEditRequest(
                    session_id = sessionId,
                    user_prompt_index = promptIndex,
                    user_prompt_count = promptCount,
                    text = text,
                    agent_mode = mode.wireValue,
                ),
            )
        }
        return remote.map { }
    }

    override suspend fun getCheckpointDiff(checkpointId: String): Result<String> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                checkpoint_diff = CheckpointDiffRequest(checkpoint_id = checkpointId),
            )
        }
        return remote.mapCatching { it.checkpoint_diff?.unified_diff.orEmpty() }
    }

    override suspend fun rollbackCheckpoint(checkpointId: String): Result<Int> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                checkpoint_rollback = CheckpointRollbackRequest(checkpoint_id = checkpointId),
            )
        }
        return remote.mapCatching { it.checkpoint_rollback?.files_restored ?: 0 }
    }

    override suspend fun createPty(
        workspaceId: String,
        title: String,
        cols: Int,
        rows: Int,
    ): Result<TerminalTabData> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                pty_create = PtyCreateRequest(
                    workspace_id = workspaceId,
                    title = title,
                    cols = cols,
                    rows = rows,
                ),
            )
        }
        return remote.mapCatching { env ->
            env.pty_info?.toDomain() ?: error("Missing PtyInfo")
        }.recover {
            val wsPath = localWorkspaces[workspaceId]?.rootPath ?: "~/workspace"
            TerminalTabData(
                ptyId = "pty-${UUID.randomUUID().toString().take(8)}",
                workspaceId = workspaceId,
                title = title.ifBlank { "bash" },
                cwd = wsPath,
                running = true,
            )
        }
    }

    override suspend fun attachPty(ptyId: String): Result<PtyAttachResult> =
        ipcClient.attachPtyWithScmRights(ptyId)

    override suspend fun resizePty(ptyId: String, cols: Int, rows: Int): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                pty_resize = PtyResizeRequest(pty_id = ptyId, cols = cols, rows = rows),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun signalPty(ptyId: String, signal: Int): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                pty_signal = PtySignalRequest(pty_id = ptyId, signal = signal),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun closePty(ptyId: String): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                pty_close = PtyCloseRequest(pty_id = ptyId),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun getGitStatus(workspaceId: String): Result<GitStatusData> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                git_status = GitStatusRequest(workspace_id = workspaceId),
            )
        }
        return remote.mapCatching { env ->
            env.git_status?.toDomain() ?: GitStatusData("main", false, emptyList())
        }.recover {
            GitStatusData(branch = "main", isGitRepo = false, changes = emptyList())
        }
    }

    override suspend fun getGitDiff(
        workspaceId: String,
        relativePath: String,
        staged: Boolean,
    ): Result<String> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                git_diff = GitDiffRequest(
                    workspace_id = workspaceId,
                    relative_path = relativePath,
                    staged = staged,
                ),
            )
        }
        return remote.mapCatching { it.git_diff?.unified_diff.orEmpty() }.recover { "" }
    }

    override suspend fun commitGit(
        workspaceId: String,
        message: String,
        paths: List<String>,
    ): Result<String> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                git_commit = GitCommitRequest(
                    workspace_id = workspaceId,
                    message = message,
                    paths = paths,
                ),
            )
        }
        return remote.mapCatching { env ->
            val resp = env.git_commit ?: error("Missing GitCommitResponse")
            if (!resp.ok) error(resp.summary.ifBlank { "Commit failed" })
            resp.commit_oid.ifBlank { resp.summary }
        }
    }

    override suspend fun sendPreviewConsoleEvent(
        workspaceId: String,
        entry: PreviewConsoleEntry,
    ): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                preview_console_event = PreviewConsoleEvent(
                    workspace_id = workspaceId,
                    level = entry.level,
                    message = entry.message,
                    source_url = entry.sourceUrl,
                    line_number = entry.lineNumber,
                    timestamp_ms = entry.timestampMs,
                ),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun sendPreviewScreenshotReply(
        requestId: String,
        jpegBytes: ByteArray,
        width: Int,
        height: Int,
        errorMessage: String,
    ): Result<Unit> {
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                preview_screenshot_reply = PreviewScreenshotReply(
                    request_id = requestId,
                    jpeg_bytes = jpegBytes.toByteString(),
                    width = width,
                    height = height,
                    error_message = errorMessage,
                ),
            )
        }
        return Result.success(Unit)
    }

    override suspend fun listRuntimePacks(): Result<List<RuntimePackItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(request_id = reqId, pack_status_list = PackStatusListRequest())
        }
        return remote.mapCatching { env ->
            env.pack_status_list?.packs?.map { it.toDomain() } ?: localPacks.values.toList()
        }.recover {
            listOf("base", "node", "python").mapNotNull { localPacks[it] }
        }
    }

    override suspend fun installRuntimePack(packName: String): Result<Unit> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                pack_install = PackInstallRequest(pack_name = packName),
            )
        }
        if (remote.isSuccess) return Result.success(Unit)

        // Emit explicit offline status so UI displays clear feedback without fabricating verification
        scope.launch {
            _events.emit(
                CoreDomainEvent.PackProgressUpdated(
                    packName = packName,
                    stage = "error",
                    bytesDone = 0L,
                    bytesTotal = 0L,
                    errorMessage = "Core runtime daemon offline; pack installation requires :core service",
                ),
            )
            delay(50)
        }
        return Result.success(Unit)
    }

    override suspend fun listSlashCommands(workspaceId: String): Result<List<SlashCommandItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                slash_command_list = SlashCommandListRequest(workspace_id = workspaceId),
            )
        }
        return remote.mapCatching { env ->
            val fromCore = env.slash_command_list?.commands?.map { it.toDomain() }.orEmpty()
            if (fromCore.isNotEmpty()) fromCore else defaultSlashCommands()
        }.recover {
            defaultSlashCommands()
        }
    }

    override suspend fun listSkills(workspaceId: String): Result<List<SkillCatalogItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                skill_list = SkillListRequest(workspace_id = workspaceId),
            )
        }
        return remote.mapCatching { env ->
            val fromCore = env.skill_list?.skills?.map { it.toDomain() }.orEmpty()
            if (fromCore.isNotEmpty()) fromCore else BuiltinPluginsCatalog.defaultBundledSkills
        }.recover {
            BuiltinPluginsCatalog.defaultBundledSkills
        }
    }

    override suspend fun queryMemory(
        workspaceId: String,
        query: String,
        limit: Int,
    ): Result<List<MemoryNoteItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                memory_query = MemoryQueryRequest(
                    workspace_id = workspaceId,
                    query = query,
                    limit = limit,
                ),
            )
        }
        return remote.mapCatching { env ->
            env.memory_query?.entries?.map { it.toDomain() } ?: emptyList()
        }.recover {
            val q = query.trim().lowercase()
            localMemory.values
                .filter { q.isEmpty() || it.title.lowercase().contains(q) || it.content.lowercase().contains(q) }
                .sortedByDescending { it.updatedAtMs }
                .take(limit)
        }
    }

    override suspend fun upsertMemory(entry: MemoryNoteItem): Result<Unit> {
        val normalized = if (entry.id.isBlank()) {
            entry.copy(
                id = "mem-${UUID.randomUUID().toString().take(8)}",
                updatedAtMs = System.currentTimeMillis(),
            )
        } else {
            entry.copy(updatedAtMs = System.currentTimeMillis())
        }
        localMemory[normalized.id] = normalized
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                memory_upsert = MemoryUpsertRequest(entry = normalized.toProto()),
            )
        }
        return Result.success(Unit)
    }

    // P2-09: trang thai backend + dung luong that tu daemon. Khong co fallback gia: loi thi tra Result.failure.
    override suspend fun getRuntimeStatus(flavor: String): Result<RuntimeStatusSnapshot> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(request_id = reqId, runtime_status = RuntimeStatusRequest(flavor = flavor))
        }
        return remote.mapCatching { env ->
            val resp = env.runtime_status ?: error("Missing RuntimeStatusResponse")
            RuntimeStatusSnapshot(
                backends = resp.backends.map {
                    RuntimeBackendInfo(
                        kind = it.kind,
                        state = RuntimeState.parse(it.state),
                        detail = it.detail,
                        steps = it.steps,
                        stage = it.stage,
                        progress = it.progress,
                    )
                },
                uidProcessCount = resp.uid_process_count,
                processWarnThreshold = resp.process_warn_threshold,
                processBlockThreshold = resp.process_block_threshold,
                externalKillCount = resp.external_kill_count,
            )
        }
    }

    override suspend fun getStorageUsage(): Result<StorageUsage> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(request_id = reqId, storage_usage = StorageUsageRequest())
        }
        return remote.mapCatching { env ->
            val resp = env.storage_usage ?: error("Missing StorageUsageResponse")
            StorageUsage(
                groups = resp.groups.map {
                    StorageGroupUsage(it.group_id, it.bytes, it.exists, it.clearable)
                },
                freeBytes = resp.free_bytes,
                totalBytes = resp.total_bytes,
                freeKnown = resp.free_known,
            )
        }
    }

    override suspend fun clearStorageGroup(groupId: String): Result<Unit> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(request_id = reqId, storage_clear = StorageClearRequest(group_id = groupId))
        }
        return remote.mapCatching { env ->
            val ack = env.ack ?: error("Missing AckResponse")
            if (!ack.ok) error(ack.detail.ifBlank { "clear rejected" })
        }
    }

    override suspend fun listMcpServers(workspaceId: String): Result<List<McpServerItem>> {
        val remote = ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                mcp_server_list = McpServerListRequest(workspace_id = workspaceId),
            )
        }
        return remote.mapCatching { env ->
            env.mcp_server_list?.servers?.map { it.toDomain() } ?: emptyList()
        }.recover {
            localMcpServers.values.sortedBy { it.name }
        }
    }

    override suspend fun upsertMcpServer(workspaceId: String, server: McpServerItem): Result<Unit> {
        val normalized = if (server.id.isBlank()) {
            server.copy(id = "mcp-${UUID.randomUUID().toString().take(8)}")
        } else {
            server
        }
        localMcpServers[normalized.id] = normalized
        ipcClient.request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                mcp_server_upsert = McpServerUpsertRequest(
                    workspace_id = workspaceId,
                    server = normalized.toProto(),
                ),
            )
        }
        return Result.success(Unit)
    }

    private fun defaultSlashCommands(): List<SlashCommandItem> =
        BuiltinPluginsCatalog.defaultSlashCommands
}

// Generous upper bound for Keystore decrypt + JNI push on slow devices; the wait ends as soon as `:core` confirms.
private const val SECRET_ACK_TIMEOUT_MS = 3_000L
private const val SECRET_ACK_POLL_MS = 50L
