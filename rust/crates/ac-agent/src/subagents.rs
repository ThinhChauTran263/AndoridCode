//! Strictly read-only `ExploreSubagent` for codebase investigation without mutating files or shell.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use ac_backend::ExecutionBackend;
use ac_ported_zcode::ZCodeApiType;
use ac_protocol::v1::{session_event, SubagentEvent};
use ac_providers::{
    AuthStrategy, CanonicalContentBlock, CanonicalMessage, CanonicalRole, FinishReason,
    ProviderRequest, ProviderStreamItem, ToolSchema,
};
use ac_sandbox::{ApprovalPolicy, WorkspaceJail};
use ac_tools::{builtin_tool_definitions, CheckpointStore, PreviewFeedbackStore};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::memory::MemoryStore;
use crate::tools_dispatch::{ApprovalBroker, EventEmitter, ToolDispatcher};
use crate::LlmClient;

pub const EXPLORE_ALLOWED_TOOLS: &[&str] = &[
    "read_file",
    "glob",
    "grep",
    "git_status",
    "git_diff",
    "memory_query",
];

pub const DEFAULT_EXPLORE_MAX_STEPS: usize = 8;

#[derive(Debug, Clone)]
pub struct ExploreSubagentConfig {
    pub preset_id: Option<String>,
    pub api_type: ZCodeApiType,
    pub base_url: String,
    pub model: String,
    pub auth: AuthStrategy,
    pub extra_headers: BTreeMap<String, String>,
    pub max_steps: usize,
}

#[derive(Debug, Clone)]
pub struct ExploreOutcome {
    pub subagent_id: String,
    pub summary: String,
    pub steps_executed: usize,
    pub blocked_mutating_attempts: usize,
}

pub fn explore_tool_schemas() -> Vec<ToolSchema> {
    builtin_tool_definitions()
        .into_iter()
        .filter(|t| EXPLORE_ALLOWED_TOOLS.contains(&t.name.as_str()))
        .map(|t| ToolSchema {
            name: t.name,
            description: t.description,
            input_schema: t.input_schema,
        })
        .collect()
}

pub struct ExploreSubagent {
    workspace_id: String,
    workspace_root: PathBuf,
    forbidden_roots: Vec<PathBuf>,
    backend: Arc<dyn ExecutionBackend>,
    checkpoint_store: Arc<CheckpointStore>,
    preview_store: PreviewFeedbackStore,
    memory_store: MemoryStore,
    llm: Arc<dyn LlmClient>,
    emitter: EventEmitter,
}

impl ExploreSubagent {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        workspace_id: String,
        workspace_root: PathBuf,
        forbidden_roots: Vec<PathBuf>,
        backend: Arc<dyn ExecutionBackend>,
        checkpoint_store: Arc<CheckpointStore>,
        preview_store: PreviewFeedbackStore,
        memory_store: MemoryStore,
        llm: Arc<dyn LlmClient>,
        emitter: EventEmitter,
    ) -> Self {
        Self {
            workspace_id,
            workspace_root,
            forbidden_roots,
            backend,
            checkpoint_store,
            preview_store,
            memory_store,
            llm,
            emitter,
        }
    }

    /// Runs an isolated, strictly read-only exploration loop. Any attempt by the LLM to call a
    /// mutating tool (`write_file`, `apply_patch`, `shell_exec`, etc.) is rejected immediately.
    pub async fn run(
        &self,
        parent_turn_id: &str,
        query: &str,
        cfg: &ExploreSubagentConfig,
        cancel: CancellationToken,
    ) -> Result<ExploreOutcome, String> {
        let subagent_id = format!("explore-{}", Uuid::now_v7());
        let _ = WorkspaceJail::new(self.workspace_root.clone(), self.forbidden_roots.clone())
            .map_err(|e| format!("explore jail init failed: {e}"))?;

        self.emitter.emit(
            parent_turn_id,
            "subagent",
            session_event::Detail::Subagent(SubagentEvent {
                subagent_id: subagent_id.clone(),
                role: "explore".to_string(),
                status: "started".to_string(),
                summary: format!("Exploring: {}", query.chars().take(160).collect::<String>()),
            }),
        );

        let read_only_policy = ApprovalPolicy {
            session_auto_approve_shell: false,
            read_only_mode: true,
        };

        let mut dispatcher = ToolDispatcher::new(
            self.workspace_id.clone(),
            self.workspace_root.clone(),
            self.forbidden_roots.clone(),
            read_only_policy,
            Arc::clone(&self.backend),
            Arc::clone(&self.checkpoint_store),
            ApprovalBroker::default(),
            self.preview_store.clone(),
            self.memory_store.clone(),
            None, // No MCP mutating tools in Explore mode
            None,
            self.emitter.clone(),
        )?;

        let system_prompt = "You are the Explore subagent. You are STRICTLY READ-ONLY. \
            Investigate the codebase using read_file, glob, grep, git_status, git_diff, and memory_query only. \
            Never attempt to write files or execute shell commands. Return a concise factual report with exact file paths."
            .to_string();

        let tools = explore_tool_schemas();
        let mut messages = vec![CanonicalMessage {
            role: CanonicalRole::User,
            blocks: vec![CanonicalContentBlock::Text(query.to_string())],
        }];

        let max_steps = cfg.max_steps.clamp(1, 16);
        let mut steps_executed = 0usize;
        let mut blocked_mutating_attempts = 0usize;
        let mut final_text = String::new();

        for _ in 0..max_steps {
            if cancel.is_cancelled() {
                break;
            }
            steps_executed += 1;

            let req = ProviderRequest {
                preset_id: cfg.preset_id.clone(),
                api_type: cfg.api_type,
                base_url: cfg.base_url.clone(),
                model: cfg.model.clone(),
                auth: cfg.auth.clone(),
                session_id: Some(subagent_id.clone()),
                system_prompt: system_prompt.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
                temperature: Some(0.0),
                max_output_tokens: Some(4096),
                reasoning_effort: None,
                prompt_cache_enabled: true,
                extra_headers: cfg.extra_headers.clone(),
            };

            let mut rx = self.llm.spawn_stream(req, cancel.clone());
            let mut text_buf = String::new();
            let mut tool_accum: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
            let mut finish_reason = FinishReason::Stop;

            while let Some(item_res) = rx.recv().await {
                match item_res {
                    Ok(ProviderStreamItem::TextDelta(t)) => text_buf.push_str(&t),
                    Ok(ProviderStreamItem::ToolCallDelta {
                        index,
                        id,
                        name,
                        arguments_fragment,
                    }) => {
                        let entry = tool_accum
                            .entry(index)
                            .or_insert_with(|| (String::new(), String::new(), String::new()));
                        if let Some(i) = id {
                            entry.0 = i;
                        }
                        if let Some(n) = name {
                            entry.1 = n;
                        }
                        entry.2.push_str(&arguments_fragment);
                    }
                    Ok(ProviderStreamItem::Done { finish_reason: fr }) => {
                        finish_reason = fr;
                        break;
                    }
                    Ok(_) => {}
                    Err(e) => {
                        self.emitter.emit(
                            parent_turn_id,
                            "subagent",
                            session_event::Detail::Subagent(SubagentEvent {
                                subagent_id: subagent_id.clone(),
                                role: "explore".to_string(),
                                status: "failed".to_string(),
                                summary: format!("Explore subagent error: {e}"),
                            }),
                        );
                        return Err(format!("explore LLM error: {e}"));
                    }
                }
            }

            let mut assistant_blocks = Vec::new();
            if !text_buf.is_empty() {
                final_text = text_buf.clone();
                assistant_blocks.push(CanonicalContentBlock::Text(text_buf));
            }
            let tool_calls: Vec<(String, String, String)> = tool_accum
                .into_values()
                .map(|(id, name, args)| {
                    let cid = if id.is_empty() {
                        format!("exp_{}", Uuid::now_v7())
                    } else {
                        id
                    };
                    (cid, name, args)
                })
                .collect();
            for (cid, name, args) in &tool_calls {
                assistant_blocks.push(CanonicalContentBlock::ToolCall {
                    id: cid.clone(),
                    name: name.clone(),
                    arguments: args.clone(),
                });
            }
            messages.push(CanonicalMessage {
                role: CanonicalRole::Assistant,
                blocks: assistant_blocks,
            });

            if tool_calls.is_empty() && finish_reason != FinishReason::ToolUse {
                break;
            }

            let mut result_blocks = Vec::with_capacity(tool_calls.len());
            for (cid, name, args) in tool_calls {
                if !EXPLORE_ALLOWED_TOOLS.contains(&name.as_str()) {
                    blocked_mutating_attempts += 1;
                    result_blocks.push(CanonicalContentBlock::ToolResult {
                        tool_use_id: cid,
                        content: format!(
                            "FORBIDDEN: Tool '{name}' is blocked in strictly read-only Explore subagent mode."
                        ),
                        is_error: true,
                    });
                    continue;
                }
                let out = dispatcher
                    .execute_tool(parent_turn_id, &cid, &name, &args, cancel.clone())
                    .await;
                result_blocks.push(CanonicalContentBlock::ToolResult {
                    tool_use_id: cid,
                    content: out.content,
                    is_error: out.is_error,
                });
            }

            messages.push(CanonicalMessage {
                role: CanonicalRole::User,
                blocks: result_blocks,
            });
        }

        self.emitter.emit(
            parent_turn_id,
            "subagent",
            session_event::Detail::Subagent(SubagentEvent {
                subagent_id: subagent_id.clone(),
                role: "explore".to_string(),
                status: "completed".to_string(),
                summary: final_text.chars().take(240).collect(),
            }),
        );

        Ok(ExploreOutcome {
            subagent_id,
            summary: final_text,
            steps_executed,
            blocked_mutating_attempts,
        })
    }
}
