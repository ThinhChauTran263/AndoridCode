//! Complete ZCode RPC channel registry and dispatcher covering all 66 ZCode
//! `ServiceChannels` (+ `gen-ui`) and the custom `androidcode-extensions` channel.
//!
//! Local core services route to [`ZCodeBridgeBackend`]; proprietary cloud and desktop-only
//! services return deterministic, crash-free offline defaults so `@zcode/ui` never blocks
//! or throws on missing cloud endpoints.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::backend::{first_arg_json, EventStream, RpcError, ZCodeBridgeBackend};
use crate::rpc_codec::{is_event_name, RpcValue};
use crate::v4_protocol::ClientHello;

/// Exact RPC channel name constants matching ZCode's `ServiceChannels`, `IGenUiService`,
/// and AndroidCode's custom extension channel.
pub mod channel_names {
    // ── Local core channels ──
    pub const ZCODE_AGENT: &str = "zcode-agent";
    pub const ZCODE_SESSION: &str = "zcode-session";
    pub const ZCODE_TASK: &str = "zcode-task";
    pub const PROJECT: &str = "project";
    pub const WINDOW_PROJECT: &str = "window-project";
    pub const WINDOW_PROJECT_CHANGES: &str = "window-project-changes";
    pub const TASK_GROUPS: &str = "task-groups";
    pub const FILE: &str = "file";
    pub const MEDIA_PREVIEW: &str = "media-preview";
    pub const GIT: &str = "git";
    pub const GIT_CHECKPOINT: &str = "git-checkpoint";
    pub const MANAGED_WORKTREES: &str = "managed-worktrees";
    pub const MANAGED_WORKTREE_INVENTORY: &str = "managed-worktree-inventory";
    pub const TERMINAL: &str = "terminal";
    pub const SETTING: &str = "setting";
    pub const PROVIDER_SETTINGS: &str = "provider-settings";
    pub const MODEL_SELECTION: &str = "model-selection";
    pub const CREDENTIAL: &str = "credential";
    pub const USAGE_STATS: &str = "usage-stats";
    pub const SKILLS: &str = "skills";
    pub const PLUGINS: &str = "plugins";
    pub const PLUGIN_MANAGEMENT: &str = "plugin-management";
    pub const SUBAGENTS: &str = "subagents";
    pub const COMMANDS: &str = "commands";
    pub const HOOKS: &str = "hooks";
    pub const MEMORY: &str = "memory";
    pub const OUTPUT_STYLE: &str = "output-style";
    pub const GEN_UI: &str = "gen-ui";
    pub const PLUGIN_UI_BRIDGE: &str = "plugin-ui-bridge";
    pub const FILE_WATCHER: &str = "file-watcher";
    pub const BROADCAST: &str = "broadcast";
    pub const SYSTEM: &str = "system";
    pub const VOICE_INPUT: &str = "voice-input";
    pub const ONBOARDING_RECORD: &str = "onboarding-record";
    pub const CLIENT_CONFIG: &str = "client-config";
    pub const WINDOW_CONTROLLER: &str = "window-controller";
    pub const PROMPT_ATTACHMENT_TRANSFER: &str = "prompt-attachment-transfer";
    pub const ANDROIDCODE_EXTENSIONS: &str = "androidcode-extensions";

    // ── Proprietary cloud / desktop-only channels (offline defaults) ──
    pub const CODING_PLAN_SUBSCRIPTION: &str = "coding-plan-subscription";
    pub const OFF_PEAK_TASK: &str = "off-peak-task";
    pub const HIGHSPEED_CARD: &str = "highspeed-card";
    pub const CLOUD_CONTENT: &str = "cloud-content";
    pub const MARKETING_TOUCH: &str = "marketing-touch";
    pub const CUA_PERMISSION: &str = "cua-permission";
    pub const CUA_PIP_SESSION: &str = "cua-pip-session";
    pub const SOURCE_SERVER_WORKSPACE: &str = "source-server-workspace";
    pub const SOURCE_SERVER_MANAGEMENT: &str = "source-server-management";
    pub const DEVICE_SYNC_STATE: &str = "device-sync-state";
    pub const PROVIDER_PROVISIONING_TARGET: &str = "provider-provisioning-target";
    pub const PROVIDER_PROVISIONING_STATUS: &str = "provider-provisioning-status";
    pub const CONVERSATION_SHARE: &str = "conversation-share";
    pub const FEEDBACK: &str = "feedback";
    pub const CLIENT_SCENES: &str = "client-scenes";
    pub const BOTS: &str = "bots";
    pub const OAUTH: &str = "oauth";
    pub const REMOTE_PROJECTS: &str = "remote-projects";
    pub const WINDOW_REMOTE_PROJECTS: &str = "window-remote-projects";
    pub const SKILL_SYNC: &str = "skill-sync";
    pub const MCP_SYNC: &str = "mcp-sync";
    pub const PLUGIN_SYNC: &str = "plugin-sync";
    pub const USER_CONFIG_SYNC: &str = "user-config-sync";
    pub const SETTINGS_SYNC: &str = "settings-sync";
    pub const EXTENSIONS: &str = "extensions";
    pub const EXTENSION_VIEWS: &str = "extension-views";
    pub const EXTENSION_GRANTS: &str = "extension-grants";
    pub const PLUGIN_UI_SAMPLING: &str = "plugin-ui-sampling";
    pub const PLUGIN_UI_APP_TOOLS: &str = "plugin-ui-app-tools";
}

/// All 38 local core channels backed by [`ZCodeBridgeBackend`].
pub const LOCAL_CORE_CHANNELS: &[&str] = &[
    channel_names::ZCODE_AGENT,
    channel_names::ZCODE_SESSION,
    channel_names::ZCODE_TASK,
    channel_names::PROJECT,
    channel_names::WINDOW_PROJECT,
    channel_names::WINDOW_PROJECT_CHANGES,
    channel_names::TASK_GROUPS,
    channel_names::FILE,
    channel_names::MEDIA_PREVIEW,
    channel_names::GIT,
    channel_names::GIT_CHECKPOINT,
    channel_names::MANAGED_WORKTREES,
    channel_names::MANAGED_WORKTREE_INVENTORY,
    channel_names::TERMINAL,
    channel_names::SETTING,
    channel_names::PROVIDER_SETTINGS,
    channel_names::MODEL_SELECTION,
    channel_names::CREDENTIAL,
    channel_names::USAGE_STATS,
    channel_names::SKILLS,
    channel_names::PLUGINS,
    channel_names::PLUGIN_MANAGEMENT,
    channel_names::SUBAGENTS,
    channel_names::COMMANDS,
    channel_names::HOOKS,
    channel_names::MEMORY,
    channel_names::OUTPUT_STYLE,
    channel_names::GEN_UI,
    channel_names::PLUGIN_UI_BRIDGE,
    channel_names::FILE_WATCHER,
    channel_names::BROADCAST,
    channel_names::SYSTEM,
    channel_names::VOICE_INPUT,
    channel_names::ONBOARDING_RECORD,
    channel_names::CLIENT_CONFIG,
    channel_names::WINDOW_CONTROLLER,
    channel_names::PROMPT_ATTACHMENT_TRANSFER,
    channel_names::ANDROIDCODE_EXTENSIONS,
];

/// All 29 proprietary cloud / desktop-only channels served with clean offline defaults.
pub const OFFLINE_DEFAULT_CHANNELS: &[&str] = &[
    channel_names::CODING_PLAN_SUBSCRIPTION,
    channel_names::OFF_PEAK_TASK,
    channel_names::HIGHSPEED_CARD,
    channel_names::CLOUD_CONTENT,
    channel_names::MARKETING_TOUCH,
    channel_names::CUA_PERMISSION,
    channel_names::CUA_PIP_SESSION,
    channel_names::SOURCE_SERVER_WORKSPACE,
    channel_names::SOURCE_SERVER_MANAGEMENT,
    channel_names::DEVICE_SYNC_STATE,
    channel_names::PROVIDER_PROVISIONING_TARGET,
    channel_names::PROVIDER_PROVISIONING_STATUS,
    channel_names::CONVERSATION_SHARE,
    channel_names::FEEDBACK,
    channel_names::CLIENT_SCENES,
    channel_names::BOTS,
    channel_names::OAUTH,
    channel_names::REMOTE_PROJECTS,
    channel_names::WINDOW_REMOTE_PROJECTS,
    channel_names::SKILL_SYNC,
    channel_names::MCP_SYNC,
    channel_names::PLUGIN_SYNC,
    channel_names::USER_CONFIG_SYNC,
    channel_names::SETTINGS_SYNC,
    channel_names::EXTENSIONS,
    channel_names::EXTENSION_VIEWS,
    channel_names::EXTENSION_GRANTS,
    channel_names::PLUGIN_UI_SAMPLING,
    channel_names::PLUGIN_UI_APP_TOOLS,
];

/// Classification of a registered RPC channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelKind {
    LocalCore,
    OfflineDefault,
}

/// Look up whether `channel_name` is a registered local core or offline-default channel.
pub fn classify_channel(channel_name: &str) -> Option<ChannelKind> {
    if LOCAL_CORE_CHANNELS.contains(&channel_name)
        || channel_name == "task-group"
        || channel_name == "managed-worktree"
    {
        return Some(ChannelKind::LocalCore);
    }
    if OFFLINE_DEFAULT_CHANNELS.contains(&channel_name) {
        return Some(ChannelKind::OfflineDefault);
    }
    None
}

/// Channel dispatcher routing incoming `@zcode/rpc` `Promise` and `EventListen` calls
/// to [`ZCodeBridgeBackend`] or offline-default handlers.
#[derive(Clone)]
pub struct ChannelRouter {
    backend: Arc<dyn ZCodeBridgeBackend>,
}

impl ChannelRouter {
    pub fn new(backend: Arc<dyn ZCodeBridgeBackend>) -> Self {
        Self { backend }
    }

    /// Borrow the underlying [`ZCodeBridgeBackend`] (used by the loopback local-preview HTTP route).
    pub fn backend(&self) -> &Arc<dyn ZCodeBridgeBackend> {
        &self.backend
    }

    /// Dispatch a `RequestType::Promise` call to the target channel.
    pub async fn call(
        &self,
        channel_name: &str,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        match channel_name {
            channel_names::ZCODE_AGENT => self.dispatch_zcode_agent_call(method, args).await,
            channel_names::ZCODE_SESSION => self.backend.call_zcode_session(method, args).await,
            channel_names::ZCODE_TASK => self.backend.call_zcode_task(method, args).await,
            channel_names::PROJECT | channel_names::WINDOW_PROJECT => {
                self.backend.call_project(method, args).await
            }
            channel_names::TASK_GROUPS | "task-group" => {
                self.backend.call_task_groups(method, args).await
            }
            channel_names::FILE => self.backend.call_file(method, args).await,
            channel_names::MEDIA_PREVIEW => self.backend.call_media_preview(method, args).await,
            channel_names::GIT | channel_names::WINDOW_PROJECT_CHANGES => {
                self.backend.call_git(method, args).await
            }
            channel_names::GIT_CHECKPOINT => self.backend.call_git_checkpoint(method, args).await,
            channel_names::MANAGED_WORKTREES | "managed-worktree" => {
                self.backend.call_managed_worktrees(method, args).await
            }
            channel_names::MANAGED_WORKTREE_INVENTORY => {
                self.backend
                    .call_managed_worktree_inventory(method, args)
                    .await
            }
            channel_names::TERMINAL => self.backend.call_terminal(method, args).await,
            channel_names::SETTING => self.backend.call_setting(method, args).await,
            channel_names::PROVIDER_SETTINGS => {
                self.backend.call_provider_settings(method, args).await
            }
            channel_names::MODEL_SELECTION => {
                self.backend.call_model_selection(method, args).await
            }
            channel_names::CREDENTIAL => self.backend.call_credential(method, args).await,
            channel_names::USAGE_STATS => self.backend.call_usage_stats(method, args).await,
            channel_names::SKILLS => self.backend.call_skills(method, args).await,
            channel_names::PLUGINS => self.backend.call_plugins(method, args).await,
            channel_names::PLUGIN_MANAGEMENT => {
                self.backend.call_plugin_management(method, args).await
            }
            channel_names::SUBAGENTS => self.backend.call_subagents(method, args).await,
            channel_names::COMMANDS => self.backend.call_commands(method, args).await,
            channel_names::HOOKS => self.backend.call_hooks(method, args).await,
            channel_names::MEMORY => self.backend.call_memory(method, args).await,
            channel_names::OUTPUT_STYLE => self.backend.call_output_style(method, args).await,
            channel_names::GEN_UI => self.backend.call_gen_ui(method, args).await,
            channel_names::PLUGIN_UI_BRIDGE => {
                self.backend.call_plugin_ui_bridge(method, args).await
            }
            channel_names::FILE_WATCHER => self.backend.call_file_watcher(method, args).await,
            channel_names::BROADCAST => self.backend.call_broadcast(method, args).await,
            channel_names::SYSTEM => self.backend.call_system(method, args).await,
            channel_names::VOICE_INPUT => self.backend.call_voice_input(method, args).await,
            channel_names::ONBOARDING_RECORD => {
                self.backend.call_onboarding_record(method, args).await
            }
            channel_names::CLIENT_CONFIG => self.backend.call_client_config(method, args).await,
            channel_names::WINDOW_CONTROLLER => {
                self.backend.call_window_controller(method, args).await
            }
            channel_names::PROMPT_ATTACHMENT_TRANSFER => {
                self.backend
                    .call_prompt_attachment_transfer(method, args)
                    .await
            }
            channel_names::ANDROIDCODE_EXTENSIONS => {
                self.backend.call_androidcode_extensions(method, args).await
            }
            other if OFFLINE_DEFAULT_CHANNELS.contains(&other) => {
                Ok(dispatch_offline_default_call(other, method, &args))
            }
            unknown => Err(RpcError::unknown_channel(unknown)),
        }
    }

    /// Dispatch a `RequestType::EventListen` subscription to the target channel.
    pub async fn listen(
        &self,
        channel_name: &str,
        event: &str,
        arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        if !is_event_name(event) {
            return Err(RpcError::event_not_found(event));
        }

        match channel_name {
            channel_names::ZCODE_AGENT => self.dispatch_zcode_agent_listen(event, arg).await,
            channel_names::ZCODE_SESSION => self.backend.listen_zcode_session(event, arg).await,
            channel_names::ZCODE_TASK => self.backend.listen_zcode_task(event, arg).await,
            channel_names::PROJECT | channel_names::WINDOW_PROJECT => {
                self.backend.listen_project(event, arg).await
            }
            channel_names::TASK_GROUPS | "task-group" => {
                self.backend.listen_task_groups(event, arg).await
            }
            channel_names::MANAGED_WORKTREES | "managed-worktree" => {
                self.backend.listen_managed_worktrees(event, arg).await
            }
            channel_names::MANAGED_WORKTREE_INVENTORY => {
                self.backend
                    .listen_managed_worktree_inventory(event, arg)
                    .await
            }
            channel_names::TERMINAL => self.backend.listen_terminal(event, arg).await,
            channel_names::SETTING => self.backend.listen_setting(event, arg).await,
            channel_names::PROVIDER_SETTINGS => {
                self.backend.listen_provider_settings(event, arg).await
            }
            channel_names::MODEL_SELECTION => {
                self.backend.listen_model_selection(event, arg).await
            }
            channel_names::SKILLS => self.backend.listen_skills(event, arg).await,
            channel_names::PLUGINS => self.backend.listen_plugins(event, arg).await,
            channel_names::PLUGIN_MANAGEMENT => {
                self.backend.listen_plugin_management(event, arg).await
            }
            channel_names::GEN_UI => self.backend.listen_gen_ui(event, arg).await,
            channel_names::PLUGIN_UI_BRIDGE => {
                self.backend.listen_plugin_ui_bridge(event, arg).await
            }
            channel_names::FILE_WATCHER => self.backend.listen_file_watcher(event, arg).await,
            channel_names::BROADCAST => self.backend.listen_broadcast(event, arg).await,
            channel_names::VOICE_INPUT => self.backend.listen_voice_input(event, arg).await,
            channel_names::WINDOW_CONTROLLER => {
                self.backend.listen_window_controller(event, arg).await
            }
            channel_names::ANDROIDCODE_EXTENSIONS => {
                self.backend
                    .listen_androidcode_extensions(event, arg)
                    .await
            }
            // Local core channels without dedicated dynamic event emitters stay cleanly inert.
            other if LOCAL_CORE_CHANNELS.contains(&other) => Ok(EventStream::inert()),
            // Offline-default cloud/desktop channels never fail event subscriptions.
            other if OFFLINE_DEFAULT_CHANNELS.contains(&other) => Ok(EventStream::inert()),
            unknown => Err(RpcError::unknown_channel(unknown)),
        }
    }

    async fn dispatch_zcode_agent_call(
        &self,
        method: &str,
        args: Vec<RpcValue>,
    ) -> Result<RpcValue, RpcError> {
        let param = first_arg_json(&args);
        match method {
            "helloConversationV4" => {
                let hello = self.backend.agent_hello_v4().await?;
                serialize_to_rpc(&hello)
            }
            "initializeConversationV4" => {
                let client_hello: ClientHello = serde_json::from_value(param)
                    .map_err(|e| RpcError::invalid_params(format!("invalid ClientHello: {e}")))?;
                self.backend.agent_initialize_v4(client_hello).await?;
                Ok(RpcValue::Undefined)
            }
            "subscribeConversationV4" => {
                let res = self.backend.agent_subscribe_conversation_v4(param).await?;
                serialize_to_rpc(&res)
            }
            "resyncConversationV4" => {
                let res = self.backend.agent_resync_conversation_v4(param).await?;
                serialize_to_rpc(&res)
            }
            "unsubscribeConversationV4" => {
                self.backend.agent_unsubscribe_conversation_v4(param).await?;
                Ok(RpcValue::Undefined)
            }
            "sendConversationCommandV4" => {
                let ack = self.backend.agent_send_command_v4(param).await?;
                serialize_to_rpc(&ack)
            }
            "queryConversationCommandsV4" => {
                let res = self.backend.agent_query_commands_v4(param).await?;
                serialize_to_rpc(&res)
            }
            "conversationRowsRangeV4" => {
                let res = self.backend.agent_rows_range_v4(param).await?;
                serialize_to_rpc(&res)
            }
            "conversationFileChangesV4" => {
                let res = self.backend.agent_file_changes_v4(param).await?;
                serialize_to_rpc(&res)
            }
            "subscribeSessionsIndexV4" => {
                let res = self.backend.agent_subscribe_sessions_index_v4(param).await?;
                serialize_to_rpc(&res)
            }
            "subscribeWorkspaceConfigV4" => {
                let res = self
                    .backend
                    .agent_subscribe_workspace_config_v4(param)
                    .await?;
                serialize_to_rpc(&res)
            }
            _ => self.backend.call_zcode_agent(method, args).await,
        }
    }

    async fn dispatch_zcode_agent_listen(
        &self,
        event: &str,
        arg: RpcValue,
    ) -> Result<EventStream, RpcError> {
        match event {
            "onDynamicConversationFrame" => {
                self.backend
                    .agent_listen_conversation_frames(arg.into_json())
                    .await
            }
            "onDynamicSessionsIndexFrame" => {
                self.backend
                    .agent_listen_sessions_index_frames(arg.into_json())
                    .await
            }
            "onDynamicWorkspaceConfigFrame" => {
                self.backend
                    .agent_listen_workspace_config_frames(arg.into_json())
                    .await
            }
            _ => self.backend.listen_zcode_agent(event, arg).await,
        }
    }
}

fn serialize_to_rpc<T: serde::Serialize>(value: &T) -> Result<RpcValue, RpcError> {
    let json_val =
        serde_json::to_value(value).map_err(|e| RpcError::internal(format!("json error: {e}")))?;
    Ok(RpcValue::from_json(json_val))
}

/// Deterministic offline-safe responses for ZCode's proprietary cloud and desktop-only channels.
///
/// Guarantees `@zcode/ui` never hits `Unknown channel`, network timeouts, or undefined property
/// crashes when running 100% locally on Android with BYOK providers.
pub fn dispatch_offline_default_call(
    channel_name: &str,
    method: &str,
    _args: &[RpcValue],
) -> RpcValue {
    let value: Value = match channel_name {
        channel_names::CODING_PLAN_SUBSCRIPTION => match method {
            "getStartPlanPreview"
            | "getRequestVerificationConfig"
            | "getForceUpdateConfig"
            | "getBillingDiscount" => Value::Null,
            "getManualClaimPlanPreviews" => json!({ "items": [], "fetchedAt": 0 }),
            "getOffPeakClientConfig" => json!({ "enabled": false, "mode": "disabled" }),
            "getDynamicWorkflowClientConfig" => json!({
                "mode": "enabled",
                "enabled": true,
                "source": "default",
                "offeredMode": "enabled"
            }),
            "getStaticProducts" | "getStaticTeamProducts" => json!({ "products": [] }),
            "getModelContextBudgetStrategy" => json!({ "strategy": "default" }),
            "getEnterprisePendingOrders" | "queryStripeCards" | "checkPendingOrders" => json!([]),
            "checkPaypalSupport" => json!({ "supported": false }),
            _ => json!({ "available": false, "offline": true }),
        },
        channel_names::OFF_PEAK_TASK => match method {
            "list" | "listTasks" | "getTasks" => json!([]),
            "getConfig" | "getStatus" => json!({ "enabled": false, "tasks": [] }),
            _ => json!({ "available": false }),
        },
        channel_names::HIGHSPEED_CARD => match method {
            "getSnapshot" => json!({
                "card": null,
                "nextDrawAt": null,
                "drawing": false
            }),
            "getCurrentOwnerKey" | "healthy" => Value::Null,
            "invalidateCard" => json!(false),
            "prepareTurn" => json!({ "applied": false }),
            _ => json!({ "available": false }),
        },
        channel_names::CLOUD_CONTENT => match method {
            "release" => return RpcValue::Undefined,
            "readPublishedMedia" => json!(""),
            _ => json!({ "items": [] }),
        },
        channel_names::MARKETING_TOUCH => match method {
            "query" => json!({
                "deliveries": [],
                "rejectedCount": 0,
                "scope": "offline"
            }),
            "report" => return RpcValue::Undefined,
            _ => json!({ "deliveries": [] }),
        },
        channel_names::CUA_PERMISSION => json!({
            "available": false,
            "reason": "unsupported_platform"
        }),
        channel_names::CUA_PIP_SESSION => json!({ "active": false }),
        channel_names::SOURCE_SERVER_WORKSPACE => match method {
            "getFailedPathCount" | "getAbandonedPathCount" => json!(0),
            "listMigrationReports" => json!({ "items": [] }),
            _ => Value::Null,
        },
        channel_names::SOURCE_SERVER_MANAGEMENT => match method {
            "getSnapshot" => json!({ "profiles": [], "sources": [] }),
            "getRecentOperationLogs" => json!([]),
            "getSourceRunningTasks" => json!({ "tasks": [] }),
            "cancelSourceUpdate" => json!({ "canceled": false }),
            _ => json!({ "profiles": [], "sources": [] }),
        },
        channel_names::DEVICE_SYNC_STATE => json!({
            "devices": [],
            "lastSyncedAt": null,
            "enabled": false
        }),
        channel_names::PROVIDER_PROVISIONING_TARGET
        | channel_names::PROVIDER_PROVISIONING_STATUS => {
            json!({ "status": "idle", "items": [] })
        }
        channel_names::CONVERSATION_SHARE => match method {
            "listShares" | "list" => json!([]),
            _ => json!({ "available": false, "offline": true }),
        },
        channel_names::FEEDBACK => match method {
            "listTickets" | "list" => json!([]),
            "cleanupPreparedLogArchive" | "revealLogArchive" => return RpcValue::Undefined,
            _ => json!({ "available": false }),
        },
        channel_names::CLIENT_SCENES => json!({ "scenes": [] }),
        channel_names::BOTS => match method {
            "getStatus" | "getSnapshot" => json!({ "running": false, "bots": [] }),
            "getConfig" => json!({ "bots": [] }),
            "listBots" | "getStorageIssues" | "listWorkspaceRefs" | "getUserConfigOptions"
            | "getBotStates" | "handleInboundMessage" | "handleProviderCallback" => json!([]),
            _ => return RpcValue::Undefined,
        },
        channel_names::OAUTH => match method {
            "getProviders" => json!([]),
            "getActiveProvider"
            | "getWebsiteSession"
            | "restoreCachedSession"
            | "restoreSession"
            | "pollPendingOAuth"
            | "handleCallback" => Value::Null,
            "getAccountAvailability" => json!({
                "loginProvider": null,
                "userId": null,
                "sessionRevision": null,
                "families": []
            }),
            "restoreCachedSessionState" => json!({ "status": "signed-out" }),
            "logout" | "logoutAll" | "cancelPending" | "refreshToken" => {
                return RpcValue::Undefined
            }
            _ => Value::Null,
        },
        channel_names::REMOTE_PROJECTS | channel_names::WINDOW_REMOTE_PROJECTS => match method {
            "list" | "listProjects" | "getProjects" => json!([]),
            _ => Value::Null,
        },
        channel_names::SKILL_SYNC
        | channel_names::MCP_SYNC
        | channel_names::PLUGIN_SYNC
        | channel_names::USER_CONFIG_SYNC => match method {
            "listWorkspaceMcpServerStatuses" => json!([]),
            "loadMcpFromUserDirectory" => json!({ "servers": {} }),
            "saveMcpToUserDirectory" => return RpcValue::Undefined,
            _ => json!({ "items": [], "synced": false }),
        },
        channel_names::SETTINGS_SYNC => match method {
            "getFirstRunPromptState" => json!({ "shouldPrompt": false, "handled": true }),
            "markFirstRunPromptHandled" => return RpcValue::Undefined,
            "getClaudeAgentsFileMigrationStatus" => json!({ "needed": false }),
            "detect" => json!({ "sources": [] }),
            _ => json!({ "imported": false }),
        },
        channel_names::EXTENSIONS => match method {
            "provideMentionItems" => json!({ "items": [] }),
            "getLogs" => json!({ "entries": [] }),
            "executeCommand" | "reload" | "reportWorkbench" | "reportEnv" => {
                return RpcValue::Undefined
            }
            _ => json!({ "status": "disabled", "contributions": [] }),
        },
        channel_names::EXTENSION_VIEWS | channel_names::EXTENSION_GRANTS => {
            json!({ "items": [], "grants": [] })
        }
        channel_names::PLUGIN_UI_SAMPLING => json!({ "cancelled": false }),
        channel_names::PLUGIN_UI_APP_TOOLS => json!({ "accepted": false }),
        _ => Value::Null,
    };

    RpcValue::from_json(value)
}
