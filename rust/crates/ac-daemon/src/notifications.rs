//! Dynamic, schema-driven background notification hub for `:core` (`CoreForegroundService`).
//!
//! Emits structured JSON events whenever a live Agent session requests a blocking interaction
//! (`permission`, `userInput` / `AskUserQuestion`, `planApproval`, `pluginInstall`), resolves one,
//! completes/fails a turn, or changes active-agent count. Zero hardcoded action labels: every
//! option is projected straight from the live `PendingInteraction` / `QuestionRequested` payload.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use ac_protocol::v1::{
    session_event, ApprovalDecision, SessionEvent, SessionState as ProtoSessionState,
};
use ac_zcode_bridge::{PendingInteraction, PendingInteractionPayload};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::zcode_bridge_adapter::canonical_v4_tool_name;
use crate::CoreDaemon;

const MAX_NOTIFICATION_QUEUE_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationActionOption {
    pub id: String,
    pub label: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum CoreNotificationEvent {
    #[serde(rename_all = "camelCase")]
    InteractionRequested {
        session_id: String,
        session_title: String,
        workspace_name: String,
        interaction_id: String,
        kind: String,
        tool_name: String,
        title: String,
        summary: String,
        free_text: bool,
        sensitive: bool,
        multi_select: bool,
        question_count: usize,
        options: Vec<NotificationActionOption>,
    },
    #[serde(rename_all = "camelCase")]
    InteractionResolved {
        session_id: String,
        interaction_id: String,
    },
    #[serde(rename_all = "camelCase")]
    TaskCompleted {
        session_id: String,
        session_title: String,
        workspace_name: String,
        summary: String,
    },
    #[serde(rename_all = "camelCase")]
    TaskFailed {
        session_id: String,
        session_title: String,
        workspace_name: String,
        summary: String,
    },
    #[serde(rename_all = "camelCase")]
    ActiveSessionsChanged {
        active_count: usize,
        pending_interaction_count: usize,
    },
}

#[derive(Default)]
struct NotificationHubState {
    queue: VecDeque<CoreNotificationEvent>,
    active_sessions: HashSet<String>,
    /// Maps `interaction_id` -> `session_id` for all currently pending blocking prompts.
    pending_interactions: HashMap<String, String>,
    closed: bool,
}

pub struct NotificationHub {
    state: Mutex<NotificationHubState>,
    cvar: Condvar,
    listener_started: AtomicBool,
}

impl Default for NotificationHub {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationHub {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(NotificationHubState::default()),
            cvar: Condvar::new(),
            listener_started: AtomicBool::new(false),
        }
    }

    pub fn try_mark_listener_started(&self) -> bool {
        !self.listener_started.swap(true, Ordering::SeqCst)
    }

    pub fn push(&self, event: CoreNotificationEvent) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if guard.closed {
            return;
        }
        Self::push_locked(&mut guard, event);
        self.cvar.notify_one();
    }

    fn push_locked(guard: &mut NotificationHubState, event: CoreNotificationEvent) {
        if guard.queue.len() >= MAX_NOTIFICATION_QUEUE_LEN {
            guard.queue.pop_front();
        }
        guard.queue.push_back(event);
    }

    /// Blocks up to `timeout` waiting for the next event and returns its JSON serialization,
    /// or `None` on timeout / shutdown. Safe for direct JNI polling without Tokio upcalls.
    pub fn poll_json(&self, timeout: Duration) -> Option<String> {
        let Ok(mut guard) = self.state.lock() else {
            return None;
        };
        if guard.queue.is_empty() && !guard.closed {
            let Ok((g, _)) = self.cvar.wait_timeout(guard, timeout) else {
                return None;
            };
            guard = g;
        }
        let event = guard.queue.pop_front()?;
        serde_json::to_string(&event).ok()
    }

    pub fn register_interaction(&self, event: CoreNotificationEvent) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if guard.closed {
            return;
        }
        if let CoreNotificationEvent::InteractionRequested {
            ref session_id,
            ref interaction_id,
            ..
        } = event
        {
            guard
                .pending_interactions
                .insert(interaction_id.clone(), session_id.clone());
        }
        let active_count = guard.active_sessions.len();
        let pending_count = guard.pending_interactions.len();
        Self::push_locked(&mut guard, event);
        Self::push_locked(
            &mut guard,
            CoreNotificationEvent::ActiveSessionsChanged {
                active_count,
                pending_interaction_count: pending_count,
            },
        );
        self.cvar.notify_all();
    }

    pub fn mark_interaction_resolved(&self, interaction_id: &str, session_id_hint: Option<&str>) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if guard.closed {
            return;
        }
        let removed_sid = guard.pending_interactions.remove(interaction_id);
        let Some(session_id) = removed_sid.or_else(|| session_id_hint.map(str::to_string)) else {
            return;
        };
        let active_count = guard.active_sessions.len();
        let pending_count = guard.pending_interactions.len();
        Self::push_locked(
            &mut guard,
            CoreNotificationEvent::InteractionResolved {
                session_id,
                interaction_id: interaction_id.to_string(),
            },
        );
        Self::push_locked(
            &mut guard,
            CoreNotificationEvent::ActiveSessionsChanged {
                active_count,
                pending_interaction_count: pending_count,
            },
        );
        self.cvar.notify_all();
    }

    pub fn resolve_all_for_session(&self, session_id: &str) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if guard.closed {
            return;
        }
        let ids: Vec<String> = guard
            .pending_interactions
            .iter()
            .filter_map(|(iid, sid)| (sid == session_id).then_some(iid.clone()))
            .collect();
        if ids.is_empty() {
            return;
        }
        for iid in ids {
            guard.pending_interactions.remove(&iid);
            Self::push_locked(
                &mut guard,
                CoreNotificationEvent::InteractionResolved {
                    session_id: session_id.to_string(),
                    interaction_id: iid,
                },
            );
        }
        let active_count = guard.active_sessions.len();
        let pending_count = guard.pending_interactions.len();
        Self::push_locked(
            &mut guard,
            CoreNotificationEvent::ActiveSessionsChanged {
                active_count,
                pending_interaction_count: pending_count,
            },
        );
        self.cvar.notify_all();
    }

    /// Marks `session_id` active or inactive. Returns `true` if it WAS previously active.
    pub fn set_session_active(&self, session_id: &str, active: bool) -> bool {
        let Ok(mut guard) = self.state.lock() else {
            return false;
        };
        if guard.closed {
            return false;
        }
        let was_active = guard.active_sessions.contains(session_id);
        let changed = if active {
            guard.active_sessions.insert(session_id.to_string())
        } else {
            guard.active_sessions.remove(session_id)
        };
        if changed {
            let active_count = guard.active_sessions.len();
            let pending_count = guard.pending_interactions.len();
            Self::push_locked(
                &mut guard,
                CoreNotificationEvent::ActiveSessionsChanged {
                    active_count,
                    pending_interaction_count: pending_count,
                },
            );
            self.cvar.notify_all();
        }
        was_active
    }

    pub fn active_count(&self) -> usize {
        self.state
            .lock()
            .map(|g| g.active_sessions.len().max(g.pending_interactions.len()))
            .unwrap_or(0)
    }

    pub fn pending_interaction_count(&self) -> usize {
        self.state
            .lock()
            .map(|g| g.pending_interactions.len())
            .unwrap_or(0)
    }

    pub fn close(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.closed = true;
            self.cvar.notify_all();
        }
    }
}

/// Projects any `PendingInteraction` directly into a schema-driven `CoreNotificationEvent`.
pub fn notification_event_from_pending_interaction(
    session_id: &str,
    session_title: &str,
    workspace_name: &str,
    interaction: &PendingInteraction,
) -> Option<CoreNotificationEvent> {
    match &interaction.payload {
        PendingInteractionPayload::Permission(perm) => {
            let options = perm
                .options
                .iter()
                .map(|o| NotificationActionOption {
                    id: o.option_id.clone(),
                    label: o.label.clone(),
                    kind: serde_json::to_value(o.kind)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_else(|| "custom".to_string()),
                })
                .collect();
            Some(CoreNotificationEvent::InteractionRequested {
                session_id: session_id.to_string(),
                session_title: session_title.to_string(),
                workspace_name: workspace_name.to_string(),
                interaction_id: interaction.interaction_id.clone(),
                kind: "permission".to_string(),
                tool_name: perm.tool_name.clone(),
                title: perm.tool_name.clone(),
                summary: perm.summary.clone(),
                free_text: perm.free_text.unwrap_or(false),
                sensitive: false,
                multi_select: false,
                question_count: 1,
                options,
            })
        }
        PendingInteractionPayload::UserInput(ui) => {
            let is_plan = ui.tool_name.as_deref() == Some("ExitPlanMode")
                || ui.kind == "planApproval"
                || ui.kind == "plan_approval";
            let questions = ui.questions.as_deref().unwrap_or(&[]);
            let first_q = questions.first();
            let question_count = questions.len().max(1);
            let multi_select = first_q.and_then(|q| q.multi_select).unwrap_or(false);
            let options: Vec<NotificationActionOption> = if let Some(q) = first_q {
                q.options
                    .iter()
                    .map(|opt| NotificationActionOption {
                        id: opt.value.clone(),
                        label: opt.label.clone(),
                        kind: "option".to_string(),
                    })
                    .collect()
            } else if let Some(simple) = &ui.options {
                simple
                    .iter()
                    .map(|opt| NotificationActionOption {
                        id: opt.option_id.clone(),
                        label: opt.label.clone(),
                        kind: "option".to_string(),
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let title = first_q
                .map(|q| q.header.trim())
                .filter(|h| !h.is_empty())
                .map(str::to_string)
                .or_else(|| {
                    (!session_title.trim().is_empty()).then_some(session_title.trim().to_string())
                })
                .unwrap_or_else(|| "Agent question".to_string());
            let summary = first_q
                .map(|q| q.question.trim())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| ui.prompt.trim())
                .to_string();
            Some(CoreNotificationEvent::InteractionRequested {
                session_id: session_id.to_string(),
                session_title: session_title.to_string(),
                workspace_name: workspace_name.to_string(),
                interaction_id: interaction.interaction_id.clone(),
                kind: if is_plan {
                    "planApproval".to_string()
                } else {
                    "userInput".to_string()
                },
                tool_name: ui
                    .tool_name
                    .clone()
                    .unwrap_or_else(|| "AskUserQuestion".to_string()),
                title,
                summary,
                free_text: ui.free_text,
                sensitive: ui.sensitive.unwrap_or(false),
                multi_select,
                question_count,
                options,
            })
        }
        PendingInteractionPayload::WorkspaceHookReview(_) => None,
    }
}

impl CoreDaemon {
    /// Spawns a single idempotent listener forwarding live `session_events_tx` interaction and
    /// lifecycle events into `self.notification_hub` so Android `CoreForegroundService` stays
    /// informed even while the WebView is backgrounded or frozen.
    pub fn ensure_notification_listener(self: &Arc<Self>) {
        if !self.notification_hub.try_mark_listener_started() {
            return;
        }
        let daemon = Arc::clone(self);
        let mut rx = self.session_events_tx.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => daemon.handle_session_event_for_notifications(ev),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    fn resolve_session_labels(&self, session_id: &str) -> (String, String) {
        let sess = self.storage.get_session(session_id).ok().flatten();
        let title = sess
            .as_ref()
            .map(|s| s.title.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "AndroidCode".to_string());
        let workspace_name = sess
            .as_ref()
            .and_then(|s| self.storage.get_workspace(&s.workspace_id).ok().flatten())
            .map(|w| w.name)
            .unwrap_or_default();
        (title, workspace_name)
    }

    fn handle_session_event_for_notifications(&self, ev: SessionEvent) {
        let session_id = ev.session_id.clone();
        let Some(detail) = ev.detail else {
            return;
        };
        match detail {
            session_event::Detail::ApprovalRequested(ar) => {
                let (session_title, workspace_name) = self.resolve_session_labels(&session_id);
                let pi = PendingInteraction::permission_approval(
                    ar.request_id.clone(),
                    None,
                    ev.timestamp_ms,
                    ar.request_id.clone(),
                    canonical_v4_tool_name(&ar.tool_name),
                    ar.summary.clone(),
                    json!({ "cwd": ar.cwd, "riskLevel": ar.risk_level }),
                );
                if let Some(notif) = notification_event_from_pending_interaction(
                    &session_id,
                    &session_title,
                    &workspace_name,
                    &pi,
                ) {
                    self.notification_hub.register_interaction(notif);
                }
            }
            session_event::Detail::ApprovalResolved(ar) => {
                self.notification_hub
                    .mark_interaction_resolved(&ar.request_id, Some(&session_id));
            }
            session_event::Detail::QuestionRequested(qr) => {
                let (session_title, workspace_name) = self.resolve_session_labels(&session_id);
                let questions = qr
                    .questions
                    .into_iter()
                    .map(|q| ac_zcode_bridge::UserInputQuestionPayload {
                        question: q.question,
                        header: q.header,
                        options: q
                            .options
                            .into_iter()
                            .map(|opt| ac_zcode_bridge::UserInputOptionPayload {
                                value: opt.clone(),
                                label: opt,
                                description: None,
                                preview: None,
                            })
                            .collect(),
                        multi_select: Some(q.multiple),
                    })
                    .collect::<Vec<_>>();
                let prompt_text = questions
                    .first()
                    .map(|q| q.question.clone())
                    .unwrap_or_else(|| "Question from assistant".to_string());
                let pi = PendingInteraction::ask_user_question(
                    qr.request_id,
                    None,
                    ev.timestamp_ms,
                    (!qr.call_id.is_empty()).then_some(qr.call_id),
                    prompt_text,
                    questions,
                );
                if let Some(notif) = notification_event_from_pending_interaction(
                    &session_id,
                    &session_title,
                    &workspace_name,
                    &pi,
                ) {
                    self.notification_hub.register_interaction(notif);
                }
            }
            session_event::Detail::ToolCompleted(tc) => {
                let lower = tc.tool_name.to_ascii_lowercase();
                if lower == "ask_user" || lower == "askuserquestion" || lower == "exitplanmode" {
                    self.notification_hub.resolve_all_for_session(&session_id);
                }
            }
            session_event::Detail::StateChanged(sc) => {
                let Ok(st) = ProtoSessionState::try_from(sc.state) else {
                    return;
                };
                match st {
                    ProtoSessionState::Streaming
                    | ProtoSessionState::ExecutingTool
                    | ProtoSessionState::WaitingApproval => {
                        self.notification_hub.set_session_active(&session_id, true);
                    }
                    ProtoSessionState::Idle => {
                        let was_active =
                            self.notification_hub.set_session_active(&session_id, false);
                        self.notification_hub.resolve_all_for_session(&session_id);
                        if was_active {
                            let (session_title, workspace_name) =
                                self.resolve_session_labels(&session_id);
                            self.notification_hub
                                .push(CoreNotificationEvent::TaskCompleted {
                                    session_id,
                                    session_title: session_title.clone(),
                                    workspace_name,
                                    summary: session_title,
                                });
                        }
                    }
                    ProtoSessionState::Error => {
                        let was_active =
                            self.notification_hub.set_session_active(&session_id, false);
                        self.notification_hub.resolve_all_for_session(&session_id);
                        if was_active {
                            let (session_title, workspace_name) =
                                self.resolve_session_labels(&session_id);
                            self.notification_hub
                                .push(CoreNotificationEvent::TaskFailed {
                                    session_id,
                                    session_title: session_title.clone(),
                                    workspace_name,
                                    summary: session_title,
                                });
                        }
                    }
                    ProtoSessionState::Interrupted | ProtoSessionState::Cancelled => {
                        self.notification_hub.set_session_active(&session_id, false);
                        self.notification_hub.resolve_all_for_session(&session_id);
                    }
                    ProtoSessionState::Unspecified => {}
                }
            }
            session_event::Detail::Error(err) => {
                let was_active = self.notification_hub.set_session_active(&session_id, false);
                self.notification_hub.resolve_all_for_session(&session_id);
                if was_active {
                    let (session_title, workspace_name) = self.resolve_session_labels(&session_id);
                    self.notification_hub
                        .push(CoreNotificationEvent::TaskFailed {
                            session_id,
                            session_title,
                            workspace_name,
                            summary: err.message,
                        });
                }
            }
            _ => {}
        }
    }

    /// Resolves a pending permission or question directly from an Android notification action or
    /// `RemoteInput` reply, immediately synchronizing `session_projections` and emitting a V4
    /// `StateUpdated` delta so any open WebView or Mini Popup clears the interaction card live.
    pub fn resolve_notification_interaction(
        &self,
        session_id: &str,
        interaction_id: &str,
        kind: &str,
        option_id: &str,
        free_text: &str,
    ) -> bool {
        let trimmed_opt = option_id.trim();
        let trimmed_text = free_text.trim();

        let resolved = if kind == "permission" {
            let decision = match trimmed_opt {
                "allowOnce" | "allow_once" | "allow" | "accept" => ApprovalDecision::AllowOnce,
                "allowAlways" | "allow_always" | "allow_session" | "fullAccess" => {
                    ApprovalDecision::AllowSession
                }
                _ => ApprovalDecision::Deny,
            };
            self.approval_broker.resolve(interaction_id, decision)
        } else {
            // Try question broker first; fall back to permission broker if kind was inferred loosely.
            let dismissed = matches!(trimmed_opt, "__dismiss__" | "cancel" | "decline");
            let answers = if dismissed {
                None
            } else if !trimmed_text.is_empty() {
                Some(vec![vec![trimmed_text.to_string()]])
            } else if !trimmed_opt.is_empty() {
                Some(vec![vec![trimmed_opt.to_string()]])
            } else {
                None
            };
            if self.approval_broker.answer_question(interaction_id, answers) {
                true
            } else {
                let decision = match trimmed_opt {
                    "allowOnce" | "allow_once" | "allow" | "accept" => ApprovalDecision::AllowOnce,
                    "allowAlways" | "allow_always" | "allow_session" => {
                        ApprovalDecision::AllowSession
                    }
                    _ => ApprovalDecision::Deny,
                };
                self.approval_broker.resolve(interaction_id, decision)
            }
        };

        // Prune projection pending_interactions & push live V4 delta so WebView/Mini Popup stays synced.
        if !session_id.trim().is_empty() {
            self.prune_pending_interaction_and_emit(session_id, interaction_id);
        }

        self.notification_hub.mark_interaction_resolved(
            interaction_id,
            (!session_id.trim().is_empty()).then_some(session_id),
        );
        resolved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_backend::AndroidRuntimePaths;
    use ac_protocol::v1::{
        ApprovalRequested, QuestionPrompt as ProtoQuestionPrompt, QuestionRequested, RiskLevel,
        SessionStateChanged,
    };
    use tempfile::TempDir;

    fn test_daemon(tmp: &TempDir) -> Arc<CoreDaemon> {
        let paths = AndroidRuntimePaths {
            app_id: "dev.androidcode.app".to_string(),
            files_dir: tmp.path().join("files"),
            cache_dir: tmp.path().join("cache"),
            native_lib_dir: tmp.path().join("lib"),
        };
        CoreDaemon::new(paths).expect("daemon")
    }

    #[test]
    fn permission_and_question_events_project_dynamic_options_and_resolve() {
        let tmp = TempDir::new().expect("tempdir");
        let daemon = test_daemon(&tmp);

        // 1. Permission request projects exact options from PendingInteraction::permission_approval
        let perm_rx = daemon.approval_broker.register("perm-1".to_string());
        daemon.handle_session_event_for_notifications(SessionEvent {
            session_id: "sess-1".to_string(),
            seq_id: 1,
            turn_id: "turn-1".to_string(),
            timestamp_ms: 1000,
            detail: Some(session_event::Detail::ApprovalRequested(
                ApprovalRequested {
                    request_id: "perm-1".to_string(),
                    tool_name: "bash".to_string(),
                    summary: "Run cargo test".to_string(),
                    cwd: "/tmp".to_string(),
                    risk_level: RiskLevel::Medium as i32,
                },
            )),
        });

        let raw = daemon
            .notification_hub
            .poll_json(Duration::from_millis(50))
            .expect("permission event");
        let parsed: CoreNotificationEvent = serde_json::from_str(&raw).expect("parse");
        match parsed {
            CoreNotificationEvent::InteractionRequested {
                kind,
                tool_name,
                options,
                ..
            } => {
                assert_eq!(kind, "permission");
                assert_eq!(tool_name, "bash");
                assert_eq!(options.len(), 3);
                assert_eq!(options[0].id, "allowOnce");
                assert_eq!(options[1].id, "allowAlways");
                assert_eq!(options[2].id, "deny");
            }
            other => panic!("unexpected event: {other:?}"),
        }
        // Drain ActiveSessionsChanged
        let _ = daemon.notification_hub.poll_json(Duration::from_millis(20));

        // Resolve via native notification callback
        assert!(daemon.resolve_notification_interaction(
            "sess-1",
            "perm-1",
            "permission",
            "allowAlways",
            "",
        ));
        assert_eq!(
            perm_rx.blocking_recv().expect("decision"),
            ApprovalDecision::AllowSession
        );

        let resolved_raw = daemon
            .notification_hub
            .poll_json(Duration::from_millis(50))
            .expect("resolved event");
        let resolved_ev: CoreNotificationEvent = serde_json::from_str(&resolved_raw).expect("parse");
        assert!(matches!(
            resolved_ev,
            CoreNotificationEvent::InteractionResolved { ref interaction_id, .. }
                if interaction_id == "perm-1"
        ));
        let _ = daemon.notification_hub.poll_json(Duration::from_millis(20));

        // 2. AskUserQuestion projects exact agent-provided options and freeText reply
        let q_rx = daemon.approval_broker.register_question("q-1".to_string());
        daemon.handle_session_event_for_notifications(SessionEvent {
            session_id: "sess-1".to_string(),
            seq_id: 2,
            turn_id: "turn-1".to_string(),
            timestamp_ms: 2000,
            detail: Some(session_event::Detail::QuestionRequested(
                QuestionRequested {
                    request_id: "q-1".to_string(),
                    call_id: "tc-q1".to_string(),
                    questions: vec![ProtoQuestionPrompt {
                        header: "Database".to_string(),
                        question: "Which database should we use?".to_string(),
                        options: vec!["PostgreSQL".to_string(), "SQLite".to_string()],
                        multiple: false,
                    }],
                },
            )),
        });

        let q_raw = daemon
            .notification_hub
            .poll_json(Duration::from_millis(50))
            .expect("question event");
        let q_ev: CoreNotificationEvent = serde_json::from_str(&q_raw).expect("parse");
        match q_ev {
            CoreNotificationEvent::InteractionRequested {
                kind,
                title,
                summary,
                options,
                free_text,
                multi_select,
                question_count,
                ..
            } => {
                assert_eq!(kind, "userInput");
                assert_eq!(title, "Database");
                assert_eq!(summary, "Which database should we use?");
                assert!(free_text);
                assert!(!multi_select);
                assert_eq!(question_count, 1);
                assert_eq!(options.len(), 2);
                assert_eq!(options[0].label, "PostgreSQL");
                assert_eq!(options[1].label, "SQLite");
            }
            other => panic!("unexpected event: {other:?}"),
        }
        let _ = daemon.notification_hub.poll_json(Duration::from_millis(20));

        assert!(daemon.resolve_notification_interaction(
            "sess-1",
            "q-1",
            "userInput",
            "",
            "Use DuckDB instead",
        ));
        assert_eq!(
            q_rx.blocking_recv().expect("answers"),
            Some(vec![vec!["Use DuckDB instead".to_string()]])
        );

        // 3. StateChanged Streaming -> Idle emits TaskCompleted
        daemon.handle_session_event_for_notifications(SessionEvent {
            session_id: "sess-1".to_string(),
            seq_id: 3,
            turn_id: "turn-2".to_string(),
            timestamp_ms: 3000,
            detail: Some(session_event::Detail::StateChanged(
                SessionStateChanged {
                    state: ProtoSessionState::Streaming as i32,
                },
            )),
        });
        assert_eq!(daemon.notification_hub.active_count(), 1);
        daemon.handle_session_event_for_notifications(SessionEvent {
            session_id: "sess-1".to_string(),
            seq_id: 4,
            turn_id: "turn-2".to_string(),
            timestamp_ms: 4000,
            detail: Some(session_event::Detail::StateChanged(
                SessionStateChanged {
                    state: ProtoSessionState::Idle as i32,
                },
            )),
        });
        assert_eq!(daemon.notification_hub.active_count(), 0);
        let mut saw_completed = false;
        while let Some(ev_json) = daemon.notification_hub.poll_json(Duration::from_millis(20)) {
            if ev_json.contains("\"task_completed\"") {
                saw_completed = true;
            }
        }
        assert!(saw_completed, "expected TaskCompleted event");
    }
}
