package dev.androidcode.app.data.ipc

import dev.androidcode.app.domain.gateway.CoreDomainEvent
import dev.androidcode.app.domain.model.AgentMode
import dev.androidcode.app.domain.model.QuestionFormData
import dev.androidcode.app.domain.model.QuestionPromptItem
import dev.androidcode.app.domain.model.ApiFormatOption
import dev.androidcode.app.domain.model.ApprovalChoice
import dev.androidcode.app.domain.model.ApprovalPromptData
import dev.androidcode.app.domain.model.CheckpointCardData
import dev.androidcode.app.domain.model.CompactionNotice
import dev.androidcode.app.domain.model.DevServerEndpoint
import dev.androidcode.app.domain.model.FileDiffStatItem
import dev.androidcode.app.domain.model.FileNodeItem
import dev.androidcode.app.domain.model.GitFileChangeItem
import dev.androidcode.app.domain.model.GitStatusData
import dev.androidcode.app.domain.model.GoalProgressData
import dev.androidcode.app.domain.model.McpServerItem
import dev.androidcode.app.domain.model.MemoryNoteItem
import dev.androidcode.app.domain.model.ModelSpec
import dev.androidcode.app.domain.model.ProviderGroup
import dev.androidcode.app.domain.model.ProviderPresetItem
import dev.androidcode.app.domain.model.ProviderProfileItem
import dev.androidcode.app.domain.model.ProviderTestOutcome
import dev.androidcode.app.domain.model.RiskTier
import dev.androidcode.app.domain.model.RuntimePackItem
import dev.androidcode.app.domain.model.SessionStatus
import dev.androidcode.app.domain.model.SessionSummary
import dev.androidcode.app.domain.model.SkillCatalogItem
import dev.androidcode.app.domain.model.SlashCommandItem
import dev.androidcode.app.domain.model.SubagentStatusItem
import dev.androidcode.app.domain.model.SystemHealthSnapshot
import dev.androidcode.app.domain.model.TerminalTabData
import dev.androidcode.app.domain.model.WorkspaceItem
import dev.androidcode.app.proto.ApiFormat
import dev.androidcode.app.proto.ApprovalDecision
import dev.androidcode.app.proto.AuthMode
import dev.androidcode.app.proto.BackendKind
import dev.androidcode.app.proto.DevServerPortsUpdated
import dev.androidcode.app.proto.FileEntry
import dev.androidcode.app.proto.GitStatusResponse
import dev.androidcode.app.proto.McpServerConfig
import dev.androidcode.app.proto.MemoryEntry
import dev.androidcode.app.proto.ModelConfig
import dev.androidcode.app.proto.PackInstallProgress
import dev.androidcode.app.proto.ProviderPreset
import dev.androidcode.app.proto.ProviderProfile
import dev.androidcode.app.proto.ProviderProfileTestResponse
import dev.androidcode.app.proto.PtyInfo
import dev.androidcode.app.proto.RiskLevel
import dev.androidcode.app.proto.RuntimePackStatus
import dev.androidcode.app.proto.SessionEvent
import dev.androidcode.app.proto.SessionInfo
import dev.androidcode.app.proto.SessionState
import dev.androidcode.app.proto.SkillInfo
import dev.androidcode.app.proto.SlashCommandInfo
import dev.androidcode.app.proto.SystemHealthEvent
import dev.androidcode.app.proto.WorkspaceInfo

private const val HEADER_EXACT_API_FORMAT = "x-androidcode-api-format"

fun ApiFormatOption.toProto(): ApiFormat = when (this) {
    ApiFormatOption.ANTHROPIC_MESSAGES -> ApiFormat.API_FORMAT_ANTHROPIC_MESSAGES
    ApiFormatOption.OPENAI_CHAT_COMPLETIONS -> ApiFormat.API_FORMAT_OPENAI_CHAT
    ApiFormatOption.OPENAI_RESPONSES -> ApiFormat.API_FORMAT_OPENAI_RESPONSES
    ApiFormatOption.GOOGLE_GENERATIVE_AI,
    ApiFormatOption.GOOGLE_INTERACTIONS,
    -> ApiFormat.API_FORMAT_GEMINI_GENERATE
}

fun ApiFormat.toDomain(extraHeaders: Map<String, String> = emptyMap()): ApiFormatOption {
    extraHeaders[HEADER_EXACT_API_FORMAT]?.let { explicit ->
        return ApiFormatOption.fromWireId(explicit)
    }
    return when (this) {
        ApiFormat.API_FORMAT_ANTHROPIC_MESSAGES -> ApiFormatOption.ANTHROPIC_MESSAGES
        ApiFormat.API_FORMAT_OPENAI_CHAT -> ApiFormatOption.OPENAI_CHAT_COMPLETIONS
        ApiFormat.API_FORMAT_OPENAI_RESPONSES -> ApiFormatOption.OPENAI_RESPONSES
        ApiFormat.API_FORMAT_GEMINI_GENERATE -> ApiFormatOption.GOOGLE_GENERATIVE_AI
        ApiFormat.API_FORMAT_UNSPECIFIED -> ApiFormatOption.OPENAI_CHAT_COMPLETIONS
    }
}

fun SessionState.toDomain(): SessionStatus = when (this) {
    SessionState.SESSION_STATE_IDLE -> SessionStatus.IDLE
    SessionState.SESSION_STATE_STREAMING -> SessionStatus.STREAMING
    SessionState.SESSION_STATE_WAITING_APPROVAL -> SessionStatus.WAITING_APPROVAL
    SessionState.SESSION_STATE_EXECUTING_TOOL -> SessionStatus.EXECUTING_TOOL
    SessionState.SESSION_STATE_INTERRUPTED -> SessionStatus.INTERRUPTED
    SessionState.SESSION_STATE_CANCELLED -> SessionStatus.CANCELLED
    SessionState.SESSION_STATE_ERROR -> SessionStatus.ERROR
    SessionState.SESSION_STATE_UNSPECIFIED -> SessionStatus.IDLE
}

fun RiskLevel.toDomain(): RiskTier = when (this) {
    RiskLevel.RISK_LEVEL_HIGH -> RiskTier.HIGH
    RiskLevel.RISK_LEVEL_MEDIUM -> RiskTier.MEDIUM
    RiskLevel.RISK_LEVEL_LOW,
    RiskLevel.RISK_LEVEL_UNSPECIFIED,
    -> RiskTier.LOW
}

fun ApprovalChoice.toProto(): ApprovalDecision = when (this) {
    ApprovalChoice.ALLOW_ONCE -> ApprovalDecision.APPROVAL_DECISION_ALLOW_ONCE
    ApprovalChoice.ALLOW_SESSION -> ApprovalDecision.APPROVAL_DECISION_ALLOW_SESSION
    ApprovalChoice.DENY -> ApprovalDecision.APPROVAL_DECISION_DENY
}

fun ApprovalDecision.toDomain(): ApprovalChoice = when (this) {
    ApprovalDecision.APPROVAL_DECISION_ALLOW_ONCE -> ApprovalChoice.ALLOW_ONCE
    ApprovalDecision.APPROVAL_DECISION_ALLOW_SESSION -> ApprovalChoice.ALLOW_SESSION
    ApprovalDecision.APPROVAL_DECISION_DENY,
    ApprovalDecision.APPROVAL_DECISION_UNSPECIFIED,
    -> ApprovalChoice.DENY
}

fun BackendKind.toDomainKey(): String = when (this) {
    BackendKind.BACKEND_KIND_LOCAL_PACK -> "local_pack"
    BackendKind.BACKEND_KIND_EXTERNAL_TERMUX -> "external_termux"
    BackendKind.BACKEND_KIND_AVF_LINUX -> "avf_linux"
    BackendKind.BACKEND_KIND_REMOTE_SSH -> "remote_ssh"
    BackendKind.BACKEND_KIND_UNSPECIFIED -> "local_pack"
}

fun WorkspaceInfo.toDomain(): WorkspaceItem = WorkspaceItem(
    id = id,
    name = name,
    rootPath = root_path,
    backendKind = backend_kind.toDomainKey(),
    createdAtMs = created_at_ms,
    lastOpenedAtMs = last_opened_at_ms,
)

fun FileEntry.toDomain(): FileNodeItem = FileNodeItem(
    relativePath = relative_path,
    name = name,
    isDir = is_dir,
    sizeBytes = size_bytes,
    gitStatus = git_status,
)

fun ModelConfig.toDomain(): ModelSpec = ModelSpec(
    id = id,
    displayName = display_name.ifBlank { id },
    contextWindow = if (context_window > 0L) context_window else 200_000L,
    maxOutputTokens = if (max_output_tokens > 0L) max_output_tokens else 32_768L,
    supportsVision = supports_vision,
    supportsTools = supports_tools,
    supportsReasoning = supports_reasoning,
    supportsPromptCache = supports_prompt_cache,
    enabled = enabled,
)

fun ModelSpec.toProto(): ModelConfig = ModelConfig(
    id = id,
    display_name = displayName,
    context_window = contextWindow,
    max_output_tokens = maxOutputTokens,
    supports_vision = supportsVision,
    supports_tools = supportsTools,
    supports_reasoning = supportsReasoning,
    supports_prompt_cache = supportsPromptCache,
    enabled = enabled,
)

fun ProviderPreset.toDomain(): ProviderPresetItem = ProviderPresetItem(
    presetId = preset_id,
    displayName = display_name,
    group = ProviderGroup.fromKey(group),
    defaultBaseUrl = default_base_url,
    apiFormat = if (preset_id == "google") {
        ApiFormatOption.GOOGLE_INTERACTIONS
    } else {
        api_format.toDomain()
    },
    docsUrl = docs_url,
    iconKey = icon_key,
    defaultModels = default_models.map { it.toDomain() },
)

fun ProviderProfile.toDomain(): ProviderProfileItem = ProviderProfileItem(
    id = id,
    presetId = preset_id,
    displayName = display_name,
    baseUrl = base_url,
    apiFormat = api_format.toDomain(extra_headers),
    credentialRef = credential_ref,
    selectedModelId = selected_model_id,
    enabled = enabled,
    isDefault = is_default,
    models = models.map { it.toDomain() },
    extraHeaders = extra_headers,
    hasSecretStored = has_secret_stored,
)

fun ProviderProfileItem.toProto(): ProviderProfile {
    val headers = extraHeaders.toMutableMap().apply {
        put(HEADER_EXACT_API_FORMAT, apiFormat.wireId)
    }
    return ProviderProfile(
        id = id,
        preset_id = presetId,
        display_name = displayName,
        base_url = baseUrl,
        api_format = apiFormat.toProto(),
        auth_mode = AuthMode.AUTH_MODE_API_KEY,
        credential_ref = credentialRef,
        selected_model_id = selectedModelId,
        enabled = enabled,
        is_default = isDefault,
        models = models.map { it.toProto() },
        extra_headers = headers,
        has_secret_stored = hasSecretStored,
    )
}

fun ProviderProfileTestResponse.toDomain(): ProviderTestOutcome = ProviderTestOutcome(
    ok = ok,
    latencyMs = latency_ms,
    resolvedModel = resolved_model,
    errorMessage = error_message,
)

fun SessionInfo.toDomain(): SessionSummary = SessionSummary(
    id = id,
    workspaceId = workspace_id,
    providerProfileId = provider_profile_id,
    modelId = model_id,
    title = title,
    status = state.toDomain(),
    lastSeqId = last_seq_id,
    inputTokens = input_tokens_total,
    outputTokens = output_tokens_total,
    cachedTokens = cached_tokens_total,
    savedTokens = saved_tokens_total,
    contextLimit = if (context_window_limit > 0L) context_window_limit else 200_000L,
    autoApproveShell = session_auto_approve_shell,
    updatedAtMs = updated_at_ms,
)

fun PtyInfo.toDomain(): TerminalTabData = TerminalTabData(
    ptyId = pty_id,
    workspaceId = workspace_id,
    title = title,
    cwd = cwd,
    running = running,
    exitCode = exit_code,
    suspectedPhantomKill = suspected_phantom_kill,
)

fun GitStatusResponse.toDomain(): GitStatusData = GitStatusData(
    branch = branch,
    isGitRepo = is_git_repo,
    changes = changes.map {
        GitFileChangeItem(
            relativePath = it.relative_path,
            indexStatus = it.index_status,
            worktreeStatus = it.worktree_status,
        )
    },
)

fun RuntimePackStatus.toDomain(): RuntimePackItem = RuntimePackItem(
    packName = pack_name,
    version = version,
    abi = abi,
    installState = install_state,
    signatureVerified = signature_verified,
    installedBytes = installed_bytes,
)

fun SlashCommandInfo.toDomain(): SlashCommandItem = SlashCommandItem(
    name = if (name.startsWith("/")) name else "/$name",
    description = description,
    source = source,
)

fun SkillInfo.toDomain(): SkillCatalogItem = SkillCatalogItem(
    name = name,
    description = description,
    path = path,
    active = active,
)

fun MemoryEntry.toDomain(): MemoryNoteItem = MemoryNoteItem(
    id = id,
    workspaceId = workspace_id,
    category = category,
    title = title,
    content = content,
    updatedAtMs = updated_at_ms,
)

fun MemoryNoteItem.toProto(): MemoryEntry = MemoryEntry(
    id = id,
    workspace_id = workspaceId,
    category = category,
    title = title,
    content = content,
    updated_at_ms = updatedAtMs,
)

fun McpServerConfig.toDomain(): McpServerItem = McpServerItem(
    id = id,
    name = name,
    transport = transport,
    commandOrUrl = command_or_url,
    args = args,
    enabled = enabled,
    status = status,
)

fun McpServerItem.toProto(): McpServerConfig = McpServerConfig(
    id = id,
    name = name,
    transport = transport,
    command_or_url = commandOrUrl,
    args = args,
    enabled = enabled,
    status = status,
)

fun SessionEvent.toDomainEvent(): CoreDomainEvent? = when {
    state_changed != null -> CoreDomainEvent.SessionStateUpdated(
        sessionId = session_id,
        seqId = seq_id,
        status = state_changed.state.toDomain(),
    )
    user_prompt != null -> CoreDomainEvent.UserPromptEcho(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        text = user_prompt.text,
        mode = AgentMode.fromWire(user_prompt.agent_mode),
        timestampMs = timestamp_ms,
    )
    assistant_delta != null -> CoreDomainEvent.AssistantStreamDelta(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        textChunk = assistant_delta.text_chunk,
        reasoningChunk = assistant_delta.reasoning_chunk,
        isFinal = assistant_delta.is_final,
        timestampMs = timestamp_ms,
    )
    tool_started != null -> CoreDomainEvent.ToolStarted(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        callId = tool_started.call_id,
        toolName = tool_started.tool_name,
        argumentsSummary = tool_started.arguments_summary,
    )
    tool_output != null -> CoreDomainEvent.ToolOutput(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        callId = tool_output.call_id,
        chunk = tool_output.chunk,
    )
    tool_completed != null -> CoreDomainEvent.ToolCompleted(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        callId = tool_completed.call_id,
        toolName = tool_completed.tool_name,
        exitCode = tool_completed.exit_code,
        truncated = tool_completed.truncated,
        tokensSaved = tool_completed.tokens_saved_by_economizer,
        outputSummary = tool_completed.output_summary,
    )
    question_requested != null -> CoreDomainEvent.QuestionAsked(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        form = QuestionFormData(
            requestId = question_requested.request_id,
            callId = question_requested.call_id,
            questions = question_requested.questions.map { q ->
                QuestionPromptItem(
                    question = q.question,
                    header = q.header_,
                    options = q.options,
                    multiple = q.multiple,
                )
            },
        ),
    )
    conversation_truncated != null -> CoreDomainEvent.ConversationTruncated(
        sessionId = session_id,
        seqId = seq_id,
        userPromptIndex = conversation_truncated.user_prompt_index,
    )
    approval_requested != null -> CoreDomainEvent.ApprovalRequested(
        seqId = seq_id,
        prompt = ApprovalPromptData(
            requestId = approval_requested.request_id,
            sessionId = session_id,
            toolName = approval_requested.tool_name,
            summary = approval_requested.summary,
            cwd = approval_requested.cwd,
            riskTier = approval_requested.risk_level.toDomain(),
        ),
    )
    approval_resolved != null -> CoreDomainEvent.ApprovalResolved(
        seqId = seq_id,
        requestId = approval_resolved.request_id,
        choice = approval_resolved.decision.toDomain(),
    )
    checkpoint_created != null -> CoreDomainEvent.CheckpointRecorded(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        checkpoint = CheckpointCardData(
            checkpointId = checkpoint_created.checkpoint_id,
            filesChanged = checkpoint_created.files_changed,
            linesAdded = checkpoint_created.lines_added,
            linesRemoved = checkpoint_created.lines_removed,
            files = checkpoint_created.files.map { f ->
                FileDiffStatItem(
                    relativePath = f.relative_path,
                    status = f.status,
                    linesAdded = f.lines_added,
                    linesRemoved = f.lines_removed,
                )
            },
        ),
    )
    token_usage != null -> CoreDomainEvent.TokenUsageChanged(
        sessionId = session_id,
        seqId = seq_id,
        inputTokens = token_usage.input_tokens,
        outputTokens = token_usage.output_tokens,
        cachedTokens = token_usage.cached_tokens,
        savedTokens = token_usage.saved_tokens,
        contextUsed = token_usage.context_used,
        contextLimit = token_usage.context_limit,
    )
    compaction != null -> CoreDomainEvent.CompactionCompleted(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        notice = CompactionNotice(
            tokensBefore = compaction.tokens_before,
            tokensAfter = compaction.tokens_after,
            summaryPreview = compaction.summary_preview,
        ),
    )
    goal_progress != null -> CoreDomainEvent.GoalProgressed(
        sessionId = session_id,
        seqId = seq_id,
        progress = GoalProgressData(
            iteration = goal_progress.iteration,
            maxIterations = goal_progress.max_iterations,
            status = goal_progress.status,
            verificationSummary = goal_progress.verification_summary,
        ),
    )
    subagent != null -> CoreDomainEvent.SubagentUpdated(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        subagent = SubagentStatusItem(
            subagentId = subagent.subagent_id,
            role = subagent.role,
            status = subagent.status,
            summary = subagent.summary,
        ),
    )
    error != null -> CoreDomainEvent.SessionErrored(
        sessionId = session_id,
        turnId = turn_id,
        seqId = seq_id,
        code = error.code,
        message = error.message,
        retryable = error.retryable,
    )
    else -> null
}

fun DevServerPortsUpdated.toDomainEvent(): CoreDomainEvent.DevServerPortsChanged =
    CoreDomainEvent.DevServerPortsChanged(
        workspaceId = workspace_id,
        ports = ports.map {
            DevServerEndpoint(
                port = it.port,
                url = it.url,
                label = it.label,
                verifiedListening = it.verified_listening,
            )
        },
    )

fun PackInstallProgress.toDomainEvent(): CoreDomainEvent.PackProgressUpdated =
    CoreDomainEvent.PackProgressUpdated(
        packName = pack_name,
        stage = stage,
        bytesDone = bytes_done,
        bytesTotal = bytes_total,
        errorMessage = error_message,
    )

fun SystemHealthEvent.toDomainSnapshot(coreConnected: Boolean, nativeLoaded: Boolean): SystemHealthSnapshot =
    SystemHealthSnapshot(
        coreConnected = coreConnected,
        nativeLoaded = nativeLoaded,
        thermalStatus = thermal_status,
        networkAvailable = network_available,
        availableMemoryMb = available_memory_mb,
        degradedModeActive = degraded_mode_active,
        warningCode = warning_code,
    )
