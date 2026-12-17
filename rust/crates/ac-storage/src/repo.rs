use std::path::Path;
use std::sync::{Arc, Mutex};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::migrations::apply_migrations;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("lock poisoned")]
    LockPoisoned,
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error("record not found: {0}")]
    NotFound(String),
}

pub type StorageResult<T> = Result<T, StorageError>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceRecord {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub backend_kind: String,
    pub created_at_ms: i64,
    pub last_opened_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProviderProfileRecord {
    pub id: String,
    pub preset_id: String,
    pub display_name: String,
    pub provider_kind: String,
    pub api_format: String,
    pub base_url: String,
    pub auth_mode: String,
    pub credential_ref: String,
    pub default_model: String,
    pub models_json: String,
    pub extra_headers_json: String,
    pub extra_config_json: String,
    pub enabled: bool,
    pub is_default: bool,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionRecord {
    pub id: String,
    pub workspace_id: String,
    pub provider_profile_id: String,
    pub model_id: String,
    pub title: String,
    pub state: String,
    pub last_seq_id: u64,
    pub input_tokens_total: u64,
    pub output_tokens_total: u64,
    pub cached_tokens_total: u64,
    pub saved_tokens_total: u64,
    pub context_window_limit: u64,
    pub session_auto_approve_shell: bool,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEventRecord {
    pub seq_id: u64,
    pub session_id: String,
    pub turn_id: String,
    pub event_kind: String,
    pub payload_proto: Vec<u8>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApprovalRecord {
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    pub tool_name: String,
    pub summary: String,
    pub cwd: String,
    pub risk_level: String,
    pub decision: String,
    pub created_at_ms: i64,
    pub resolved_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConnectorConfigRecord {
    pub connector_id: String,
    pub enabled: bool,
    pub auth_status: String,
    pub account_label: String,
    pub endpoint_url: String,
    pub client_id: String,
    pub policy_json: String,
    pub scopes_json: String,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolAuditRecord {
    pub id: i64,
    pub ts_ms: i64,
    pub session_id: String,
    pub connector_id: String,
    pub tool_name: String,
    pub risk: String,
    pub tainted: bool,
    pub args_redacted: String,
    pub args_sha256: String,
    pub decision: String,
    pub result: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckpointRecord {
    pub id: String,
    pub session_id: String,
    pub turn_id: String,
    pub tree_oid: String,
    pub files_changed_count: u32,
    pub lines_added: u32,
    pub lines_removed: u32,
    pub diff_summary_json: String,
    pub status: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimePackRecord {
    pub pack_name: String,
    pub version: String,
    pub abi: String,
    pub sha256: String,
    pub signature_verified: bool,
    pub install_state: String,
    pub installed_bytes: u64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TerminalTabRecord {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub cwd: String,
    pub status: String,
    pub detected_ports_json: String,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryRecord {
    pub id: String,
    pub workspace_id: String,
    pub category: String,
    pub title: String,
    pub content: String,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct McpServerRecord {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub transport: String,
    pub command_or_url: String,
    pub args_json: String,
    pub env_json: String,
    pub enabled: bool,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionMetadataRecord {
    pub session_id: String,
    pub title: String,
    pub pinned: bool,
    pub archived_at_ms: Option<i64>,
    pub parent_session_id: Option<String>,
    pub fork_turn_id: Option<String>,
    pub memory_mode: String,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionTodoRecord {
    pub session_id: String,
    pub todo_id: String,
    pub content: String,
    pub status: String,
    pub priority: String,
    pub position: i32,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedPermissionRuleRecord {
    pub id: String,
    pub workspace_id: String,
    pub permission: String,
    pub pattern: String,
    pub effect: String,
    pub source: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EconomizerLedgerRecord {
    pub id: String,
    pub session_id: String,
    pub workspace_id: String,
    pub kind: String,
    pub model_id: String,
    pub effective_tokens: f64,
    pub raw_input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub saved_tokens: u64,
    pub requests: u64,
    pub turns: u64,
    pub nudges: u64,
    pub injected_chars: u64,
    pub priced_by: String,
    pub imported: bool,
    pub payload_json: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EconomizerLedgerSummary {
    pub sessions: u64,
    pub imported_sessions: u64,
    pub effective_tokens: f64,
    pub raw_input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub saved_tokens: u64,
    pub requests: u64,
    pub turns: u64,
    pub nudges: u64,
    pub injected_chars: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UsageEventRecord {
    pub id: String,
    pub session_id: String,
    pub workspace_id: String,
    pub provider_profile_id: String,
    pub model_id: String,
    pub fresh_input_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub cache_write_1h_tokens: u64,
    pub output_tokens: u64,
    pub effective_tokens: f64,
    pub saved_tokens: u64,
    pub estimated_cost_usd: f64,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskGroupRecord {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub goal: String,
    pub status: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskGroupMemberRecord {
    pub group_id: String,
    pub session_id: String,
    pub role: String,
    pub status: String,
    pub added_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorktreeRecord {
    pub id: String,
    pub workspace_id: String,
    pub session_id: Option<String>,
    pub branch_name: String,
    pub worktree_path: String,
    pub base_ref: String,
    pub status: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutomationRecord {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub cron_expr: String,
    pub prompt: String,
    pub provider_profile_id: String,
    pub model_id: String,
    pub enabled: bool,
    pub last_run_at_ms: Option<i64>,
    pub next_run_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AutomationRunRecord {
    pub id: String,
    pub automation_id: String,
    pub session_id: Option<String>,
    pub status: String,
    pub summary: String,
    pub error_message: Option<String>,
    pub started_at_ms: i64,
    pub finished_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionSearchHit {
    pub session_id: String,
    pub workspace_id: String,
    pub title: String,
    pub turn_id: String,
    pub event_kind: String,
    pub snippet: String,
    pub updated_at_ms: i64,
}

#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
}

/// Ergonomic alias for `Storage` used by daemon and agent repository callers.
pub type StorageRepo = Storage;

fn extract_searchable_text(payload: &[u8]) -> Option<String> {
    if payload.is_empty() {
        return None;
    }
    if let Ok(s) = std::str::from_utf8(payload) {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
        return None;
    }
    let mut parts = Vec::new();
    let mut run = String::new();
    for &b in payload {
        if (0x20..=0x7E).contains(&b) {
            run.push(b as char);
        } else {
            if run.trim().len() >= 3 {
                parts.push(run.trim().to_string());
            }
            run.clear();
        }
    }
    if run.trim().len() >= 3 {
        parts.push(run.trim().to_string());
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

fn sanitize_fts5_query(raw: &str) -> Option<String> {
    let terms: Vec<String> = raw
        .split_whitespace()
        .filter_map(|tok| {
            let cleaned: String = tok
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            let trimmed = cleaned.trim_matches('-');
            if trimmed.is_empty() {
                None
            } else {
                let escaped = trimmed.replace('"', "\"\"");
                Some(format!("\"{escaped}\"*"))
            }
        })
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

impl Storage {
    pub fn open(path: &Path) -> StorageResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| StorageError::InvalidArgument(format!("create db dir: {e}")))?;
        }
        let conn = Connection::open(path)?;
        apply_migrations(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> StorageResult<Self> {
        let conn = Connection::open_in_memory()?;
        apply_migrations(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub(crate) fn lock(&self) -> StorageResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| StorageError::LockPoisoned)
    }

    /// Stable process-local identity for this `Storage` connection pool (used by `ac-daemon`
    /// to bind authoritative in-RAM security state to a specific live daemon instance).
    pub fn instance_id(&self) -> usize {
        Arc::as_ptr(&self.conn) as usize
    }

    pub fn now_ms() -> i64 {
        Utc::now().timestamp_millis()
    }

    pub fn new_id() -> String {
        Uuid::now_v7().to_string()
    }

    pub fn create_workspace(&self, rec: &WorkspaceRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO workspaces (id, name, root_path, backend_kind, created_at_ms, last_opened_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                rec.id,
                rec.name,
                rec.root_path,
                rec.backend_kind,
                rec.created_at_ms,
                rec.last_opened_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn list_workspaces(&self) -> StorageResult<Vec<WorkspaceRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, root_path, backend_kind, created_at_ms, last_opened_at_ms
             FROM workspaces ORDER BY last_opened_at_ms DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(WorkspaceRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                root_path: r.get(2)?,
                backend_kind: r.get(3)?,
                created_at_ms: r.get(4)?,
                last_opened_at_ms: r.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_workspace(&self, id: &str) -> StorageResult<Option<WorkspaceRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, name, root_path, backend_kind, created_at_ms, last_opened_at_ms
             FROM workspaces WHERE id = ?1",
            [id],
            |r| {
                Ok(WorkspaceRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    root_path: r.get(2)?,
                    backend_kind: r.get(3)?,
                    created_at_ms: r.get(4)?,
                    last_opened_at_ms: r.get(5)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn upsert_provider_profile(&self, rec: &ProviderProfileRecord) -> StorageResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        if rec.is_default {
            tx.execute("UPDATE provider_profiles SET is_default = 0", [])?;
        }
        tx.execute(
            "INSERT INTO provider_profiles (
                id, preset_id, display_name, provider_kind, api_format, base_url, auth_mode,
                credential_ref, default_model, models_json, extra_headers_json, extra_config_json,
                enabled, is_default, updated_at_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
            ON CONFLICT(id) DO UPDATE SET
                preset_id = excluded.preset_id,
                display_name = excluded.display_name,
                provider_kind = excluded.provider_kind,
                api_format = excluded.api_format,
                base_url = excluded.base_url,
                auth_mode = excluded.auth_mode,
                credential_ref = excluded.credential_ref,
                default_model = excluded.default_model,
                models_json = excluded.models_json,
                extra_headers_json = excluded.extra_headers_json,
                extra_config_json = excluded.extra_config_json,
                enabled = excluded.enabled,
                is_default = excluded.is_default,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.preset_id,
                rec.display_name,
                rec.provider_kind,
                rec.api_format,
                rec.base_url,
                rec.auth_mode,
                rec.credential_ref,
                rec.default_model,
                rec.models_json,
                rec.extra_headers_json,
                rec.extra_config_json,
                i32::from(rec.enabled),
                i32::from(rec.is_default),
                rec.updated_at_ms
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_provider_profiles(&self) -> StorageResult<Vec<ProviderProfileRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, preset_id, display_name, provider_kind, api_format, base_url, auth_mode,
                    credential_ref, default_model, models_json, extra_headers_json, extra_config_json,
                    enabled, is_default, updated_at_ms
             FROM provider_profiles ORDER BY is_default DESC, updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ProviderProfileRecord {
                id: r.get(0)?,
                preset_id: r.get(1)?,
                display_name: r.get(2)?,
                provider_kind: r.get(3)?,
                api_format: r.get(4)?,
                base_url: r.get(5)?,
                auth_mode: r.get(6)?,
                credential_ref: r.get(7)?,
                default_model: r.get(8)?,
                models_json: r.get(9)?,
                extra_headers_json: r.get(10)?,
                extra_config_json: r.get(11)?,
                enabled: r.get::<_, i32>(12)? != 0,
                is_default: r.get::<_, i32>(13)? != 0,
                updated_at_ms: r.get(14)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_provider_profile(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let was_default: bool = conn
            .query_row(
                "SELECT is_default FROM provider_profiles WHERE id = ?1",
                [id],
                |r| r.get::<_, i32>(0),
            )
            .optional()?
            .map(|v| v != 0)
            .unwrap_or(false);

        let fallback_id: Option<String> = conn
            .query_row(
                "SELECT id FROM provider_profiles
                 WHERE id != ?1
                 ORDER BY is_default DESC, enabled DESC, id ASC
                 LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()?;

        // Clear references from automations (non-FK column) first.
        let _ = conn.execute(
            "UPDATE automations SET provider_profile_id = '' WHERE provider_profile_id = ?1",
            [id],
        );

        let deleted = if let Some(ref fb) = fallback_id {
            // Reassign historical sessions so deleting a provider never fails with
            // `FOREIGN KEY constraint failed` on `agent_sessions.provider_profile_id`.
            conn.execute(
                "UPDATE agent_sessions SET provider_profile_id = ?1 WHERE provider_profile_id = ?2",
                params![fb, id],
            )?;
            let n = conn.execute("DELETE FROM provider_profiles WHERE id = ?1", [id])?;
            if n > 0 && was_default {
                let _ = conn.execute(
                    "UPDATE provider_profiles SET is_default = 1 WHERE id = ?1",
                    [fb],
                );
            }
            n > 0
        } else {
            // Deleting the very last provider profile: detach historical session FK cleanly
            // and unconditionally restore `PRAGMA foreign_keys = ON`.
            let _ = conn.execute_batch("PRAGMA foreign_keys = OFF;");
            let res = (|| -> StorageResult<bool> {
                let _ = conn.execute(
                    "UPDATE agent_sessions SET provider_profile_id = '' WHERE provider_profile_id = ?1",
                    [id],
                );
                let n = conn.execute("DELETE FROM provider_profiles WHERE id = ?1", [id])?;
                Ok(n > 0)
            })();
            let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
            res?
        };
        Ok(deleted)
    }

    pub fn create_session(&self, rec: &SessionRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO agent_sessions (
                id, workspace_id, provider_profile_id, model_id, title, state, last_seq_id,
                input_tokens_total, output_tokens_total, cached_tokens_total, saved_tokens_total,
                context_window_limit, session_auto_approve_shell, updated_at_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                rec.id,
                rec.workspace_id,
                rec.provider_profile_id,
                rec.model_id,
                rec.title,
                rec.state,
                rec.last_seq_id as i64,
                rec.input_tokens_total as i64,
                rec.output_tokens_total as i64,
                rec.cached_tokens_total as i64,
                rec.saved_tokens_total as i64,
                rec.context_window_limit as i64,
                i32::from(rec.session_auto_approve_shell),
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn list_sessions(&self, workspace_id: &str) -> StorageResult<Vec<SessionRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, provider_profile_id, model_id, title, state, last_seq_id,
                    input_tokens_total, output_tokens_total, cached_tokens_total, saved_tokens_total,
                    context_window_limit, session_auto_approve_shell, updated_at_ms
             FROM agent_sessions WHERE workspace_id = ?1 ORDER BY updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([workspace_id], |r| {
            Ok(SessionRecord {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                provider_profile_id: r.get(2)?,
                model_id: r.get(3)?,
                title: r.get(4)?,
                state: r.get(5)?,
                last_seq_id: r.get::<_, i64>(6)? as u64,
                input_tokens_total: r.get::<_, i64>(7)? as u64,
                output_tokens_total: r.get::<_, i64>(8)? as u64,
                cached_tokens_total: r.get::<_, i64>(9)? as u64,
                saved_tokens_total: r.get::<_, i64>(10)? as u64,
                context_window_limit: r.get::<_, i64>(11)? as u64,
                session_auto_approve_shell: r.get::<_, i32>(12)? != 0,
                updated_at_ms: r.get(13)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_session(&self, session_id: &str) -> StorageResult<Option<SessionRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, workspace_id, provider_profile_id, model_id, title, state, last_seq_id,
                    input_tokens_total, output_tokens_total, cached_tokens_total, saved_tokens_total,
                    context_window_limit, session_auto_approve_shell, updated_at_ms
             FROM agent_sessions WHERE id = ?1",
            [session_id],
            |r| {
                Ok(SessionRecord {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    provider_profile_id: r.get(2)?,
                    model_id: r.get(3)?,
                    title: r.get(4)?,
                    state: r.get(5)?,
                    last_seq_id: r.get::<_, i64>(6)? as u64,
                    input_tokens_total: r.get::<_, i64>(7)? as u64,
                    output_tokens_total: r.get::<_, i64>(8)? as u64,
                    cached_tokens_total: r.get::<_, i64>(9)? as u64,
                    saved_tokens_total: r.get::<_, i64>(10)? as u64,
                    context_window_limit: r.get::<_, i64>(11)? as u64,
                    session_auto_approve_shell: r.get::<_, i32>(12)? != 0,
                    updated_at_ms: r.get(13)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn update_session_state(&self, session_id: &str, state: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE agent_sessions SET state = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, state, Self::now_ms()],
        )?;
        Ok(())
    }

    pub fn update_session_provider_and_model(
        &self,
        session_id: &str,
        provider_profile_id: &str,
        model_id: &str,
        context_window_limit: u64,
    ) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE agent_sessions
             SET provider_profile_id = ?2, model_id = ?3, context_window_limit = ?4, updated_at_ms = ?5
             WHERE id = ?1",
            params![
                session_id,
                provider_profile_id,
                model_id,
                context_window_limit as i64,
                Self::now_ms(),
            ],
        )?;
        Ok(n > 0)
    }

    pub fn set_session_auto_approve(&self, session_id: &str, enabled: bool) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE agent_sessions SET session_auto_approve_shell = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, i32::from(enabled), Self::now_ms()],
        )?;
        Ok(())
    }

    pub fn add_session_tokens(
        &self,
        session_id: &str,
        input_delta: u64,
        output_delta: u64,
        cached_delta: u64,
        saved_delta: u64,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE agent_sessions
             SET input_tokens_total = input_tokens_total + ?2,
                 output_tokens_total = output_tokens_total + ?3,
                 cached_tokens_total = cached_tokens_total + ?4,
                 saved_tokens_total = saved_tokens_total + ?5,
                 updated_at_ms = ?6
             WHERE id = ?1",
            params![
                session_id,
                input_delta as i64,
                output_delta as i64,
                cached_delta as i64,
                saved_delta as i64,
                Self::now_ms()
            ],
        )?;
        Ok(())
    }

    pub fn append_event(
        &self,
        session_id: &str,
        turn_id: &str,
        event_kind: &str,
        payload_proto: &[u8],
    ) -> StorageResult<u64> {
        let mut conn = self.lock()?;
        let now = Self::now_ms();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO session_events (session_id, turn_id, event_kind, payload_proto, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![session_id, turn_id, event_kind, payload_proto, now],
        )?;
        let seq_id = tx.last_insert_rowid() as u64;
        if let Some(text) = extract_searchable_text(payload_proto) {
            tx.execute(
                "INSERT INTO session_events_fts (session_id, turn_id, event_kind, content)
                 VALUES (?1, ?2, ?3, ?4)",
                params![session_id, turn_id, event_kind, text],
            )?;
        }
        tx.execute(
            "UPDATE agent_sessions SET last_seq_id = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, seq_id as i64, now],
        )?;
        tx.commit()?;
        Ok(seq_id)
    }

    pub fn replay_events(
        &self,
        session_id: &str,
        after_seq_id: u64,
    ) -> StorageResult<Vec<SessionEventRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT seq_id, session_id, turn_id, event_kind, payload_proto, created_at_ms
             FROM session_events
             WHERE session_id = ?1 AND seq_id > ?2
             ORDER BY seq_id ASC",
        )?;
        let rows = stmt.query_map(params![session_id, after_seq_id as i64], |r| {
            Ok(SessionEventRecord {
                seq_id: r.get::<_, i64>(0)? as u64,
                session_id: r.get(1)?,
                turn_id: r.get(2)?,
                event_kind: r.get(3)?,
                payload_proto: r.get(4)?,
                created_at_ms: r.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn mark_inflight_sessions_interrupted(&self) -> StorageResult<usize> {
        let conn = self.lock()?;
        let updated = conn.execute(
            "UPDATE agent_sessions
             SET state = 'interrupted', updated_at_ms = ?1
             WHERE state IN ('streaming', 'executing_tool', 'waiting_approval')",
            [Self::now_ms()],
        )?;
        Ok(updated)
    }

    pub fn insert_approval(&self, rec: &ApprovalRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO approval_requests (
                id, session_id, turn_id, tool_name, summary, cwd, risk_level, decision, created_at_ms, resolved_at_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                rec.id,
                rec.session_id,
                rec.turn_id,
                rec.tool_name,
                rec.summary,
                rec.cwd,
                rec.risk_level,
                rec.decision,
                rec.created_at_ms,
                rec.resolved_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn resolve_approval(&self, id: &str, decision: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE approval_requests SET decision = ?2, resolved_at_ms = ?3 WHERE id = ?1",
            params![id, decision, Self::now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn insert_checkpoint(&self, rec: &CheckpointRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO turn_checkpoints (
                id, session_id, turn_id, tree_oid, files_changed_count, lines_added, lines_removed,
                diff_summary_json, status, created_at_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                rec.id,
                rec.session_id,
                rec.turn_id,
                rec.tree_oid,
                rec.files_changed_count,
                rec.lines_added,
                rec.lines_removed,
                rec.diff_summary_json,
                rec.status,
                rec.created_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn get_checkpoint(&self, id: &str) -> StorageResult<Option<CheckpointRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, session_id, turn_id, tree_oid, files_changed_count, lines_added, lines_removed,
                    diff_summary_json, status, created_at_ms
             FROM turn_checkpoints WHERE id = ?1",
            [id],
            |r| {
                Ok(CheckpointRecord {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    turn_id: r.get(2)?,
                    tree_oid: r.get(3)?,
                    files_changed_count: r.get(4)?,
                    lines_added: r.get(5)?,
                    lines_removed: r.get(6)?,
                    diff_summary_json: r.get(7)?,
                    status: r.get(8)?,
                    created_at_ms: r.get(9)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn update_checkpoint_status(&self, id: &str, status: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE turn_checkpoints SET status = ?2 WHERE id = ?1",
            params![id, status],
        )?;
        Ok(n > 0)
    }

    pub fn upsert_runtime_pack(&self, rec: &RuntimePackRecord) -> StorageResult<()> {
        if rec.install_state == "installed" && !rec.signature_verified {
            return Err(StorageError::InvalidArgument(
                "cannot mark pack installed without verified Ed25519 signature".to_string(),
            ));
        }
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO runtime_packs (
                pack_name, version, abi, sha256, signature_verified, install_state, installed_bytes, updated_at_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            ON CONFLICT(pack_name) DO UPDATE SET
                version = excluded.version,
                abi = excluded.abi,
                sha256 = excluded.sha256,
                signature_verified = excluded.signature_verified,
                install_state = excluded.install_state,
                installed_bytes = excluded.installed_bytes,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.pack_name,
                rec.version,
                rec.abi,
                rec.sha256,
                i32::from(rec.signature_verified),
                rec.install_state,
                rec.installed_bytes as i64,
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn list_runtime_packs(&self) -> StorageResult<Vec<RuntimePackRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT pack_name, version, abi, sha256, signature_verified, install_state, installed_bytes, updated_at_ms
             FROM runtime_packs ORDER BY pack_name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(RuntimePackRecord {
                pack_name: r.get(0)?,
                version: r.get(1)?,
                abi: r.get(2)?,
                sha256: r.get(3)?,
                signature_verified: r.get::<_, i32>(4)? != 0,
                install_state: r.get(5)?,
                installed_bytes: r.get::<_, i64>(6)? as u64,
                updated_at_ms: r.get(7)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn upsert_memory(&self, rec: &MemoryRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO memory_entries (id, workspace_id, category, title, content, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                 category = excluded.category,
                 title = excluded.title,
                 content = excluded.content,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.workspace_id,
                rec.category,
                rec.title,
                rec.content,
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn query_memory(
        &self,
        workspace_id: &str,
        query: &str,
        limit: u32,
    ) -> StorageResult<Vec<MemoryRecord>> {
        let conn = self.lock()?;
        let pattern = format!("%{}%", query.trim());
        let lim = limit.clamp(1, 500) as i64;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, category, title, content, updated_at_ms
             FROM memory_entries
             WHERE (workspace_id = ?1 OR workspace_id = '*')
               AND (?2 = '%%' OR title LIKE ?2 OR content LIKE ?2)
             ORDER BY updated_at_ms DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![workspace_id, pattern, lim], |r| {
            Ok(MemoryRecord {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                category: r.get(2)?,
                title: r.get(3)?,
                content: r.get(4)?,
                updated_at_ms: r.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_memory(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM memory_entries WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    pub fn upsert_mcp_server(&self, rec: &McpServerRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO mcp_servers (id, workspace_id, name, transport, command_or_url, args_json, env_json, enabled, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                 name = excluded.name,
                 transport = excluded.transport,
                 command_or_url = excluded.command_or_url,
                 args_json = excluded.args_json,
                 env_json = excluded.env_json,
                 enabled = excluded.enabled,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.workspace_id,
                rec.name,
                rec.transport,
                rec.command_or_url,
                rec.args_json,
                rec.env_json,
                i32::from(rec.enabled),
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn list_mcp_servers(&self, workspace_id: &str) -> StorageResult<Vec<McpServerRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, name, transport, command_or_url, args_json, env_json, enabled, updated_at_ms
             FROM mcp_servers WHERE workspace_id = ?1 OR workspace_id = '*' ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([workspace_id], |r| {
            Ok(McpServerRecord {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                name: r.get(2)?,
                transport: r.get(3)?,
                command_or_url: r.get(4)?,
                args_json: r.get(5)?,
                env_json: r.get(6)?,
                enabled: r.get::<_, i32>(7)? != 0,
                updated_at_ms: r.get(8)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn list_all_mcp_servers(&self) -> StorageResult<Vec<McpServerRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, name, transport, command_or_url, args_json, env_json, enabled, updated_at_ms
             FROM mcp_servers ORDER BY name ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(McpServerRecord {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                name: r.get(2)?,
                transport: r.get(3)?,
                command_or_url: r.get(4)?,
                args_json: r.get(5)?,
                env_json: r.get(6)?,
                enabled: r.get::<_, i32>(7)? != 0,
                updated_at_ms: r.get(8)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_mcp_server(&self, id_or_name: &str) -> StorageResult<usize> {
        let needle = id_or_name.trim();
        if needle.is_empty() {
            return Ok(0);
        }
        let conn = self.lock()?;
        let affected = conn.execute(
            "DELETE FROM mcp_servers WHERE lower(id) = lower(?1) OR lower(name) = lower(?1)",
            [needle],
        )?;
        Ok(affected)
    }

    pub fn set_mcp_server_enabled(
        &self,
        id_or_name: &str,
        enabled: bool,
        updated_at_ms: i64,
    ) -> StorageResult<usize> {
        let needle = id_or_name.trim();
        if needle.is_empty() {
            return Ok(0);
        }
        let conn = self.lock()?;
        let affected = conn.execute(
            "UPDATE mcp_servers SET enabled = ?1, updated_at_ms = ?2
             WHERE lower(id) = lower(?3) OR lower(name) = lower(?3)",
            params![i32::from(enabled), updated_at_ms, needle],
        )?;
        Ok(affected)
    }

    // =========================================================================
    // Session Metadata & Lifecycle (rename, pin, archive, delete, fork, memory)
    // =========================================================================

    pub fn get_session_metadata(
        &self,
        session_id: &str,
    ) -> StorageResult<Option<SessionMetadataRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, title, pinned, archived_at_ms, parent_session_id, fork_turn_id, memory_mode, updated_at_ms
             FROM agent_sessions WHERE id = ?1",
            [session_id],
            |r| {
                Ok(SessionMetadataRecord {
                    session_id: r.get(0)?,
                    title: r.get(1)?,
                    pinned: r.get::<_, i32>(2)? != 0,
                    archived_at_ms: r.get(3)?,
                    parent_session_id: r.get(4)?,
                    fork_turn_id: r.get(5)?,
                    memory_mode: r.get(6)?,
                    updated_at_ms: r.get(7)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn rename_session(&self, session_id: &str, title: &str) -> StorageResult<bool> {
        let trimmed = title.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 200 {
            return Err(StorageError::InvalidArgument(
                "session title must be 1..=200 chars".to_string(),
            ));
        }
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE agent_sessions SET title = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, trimmed, Self::now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn pin_session(&self, session_id: &str, pinned: bool) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE agent_sessions SET pinned = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, i32::from(pinned), Self::now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn archive_session(&self, session_id: &str, archived: bool) -> StorageResult<bool> {
        let conn = self.lock()?;
        let now = Self::now_ms();
        let archived_ts = if archived { Some(now) } else { None };
        let n = conn.execute(
            "UPDATE agent_sessions SET archived_at_ms = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, archived_ts, now],
        )?;
        Ok(n > 0)
    }

    pub fn set_session_memory_mode(
        &self,
        session_id: &str,
        memory_mode: &str,
    ) -> StorageResult<bool> {
        if !matches!(
            memory_mode,
            "persistent" | "incognito" | "temporary" | "subagent" | "side_chat"
        ) {
            return Err(StorageError::InvalidArgument(format!(
                "invalid memory_mode '{memory_mode}'"
            )));
        }
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE agent_sessions SET memory_mode = ?2, updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, memory_mode, Self::now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn mark_session_as_subagent(
        &self,
        session_id: &str,
        parent_session_id: &str,
    ) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE agent_sessions SET parent_session_id = ?2, memory_mode = 'subagent', updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, parent_session_id, Self::now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn mark_session_as_side_chat(
        &self,
        session_id: &str,
        parent_session_id: &str,
    ) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE agent_sessions SET parent_session_id = ?2, memory_mode = 'side_chat', updated_at_ms = ?3 WHERE id = ?1",
            params![session_id, parent_session_id, Self::now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn delete_session(&self, session_id: &str) -> StorageResult<bool> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM session_events_fts WHERE session_id = ?1",
            [session_id],
        )?;
        let n = tx.execute("DELETE FROM agent_sessions WHERE id = ?1", [session_id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    pub fn fork_session(
        &self,
        parent_session_id: &str,
        fork_turn_id: Option<&str>,
        new_title: Option<&str>,
    ) -> StorageResult<SessionRecord> {
        let mut conn = self.lock()?;
        let parent = conn
            .query_row(
                "SELECT id, workspace_id, provider_profile_id, model_id, title, state, last_seq_id,
                        input_tokens_total, output_tokens_total, cached_tokens_total, saved_tokens_total,
                        context_window_limit, session_auto_approve_shell, updated_at_ms, memory_mode
                 FROM agent_sessions WHERE id = ?1",
                [parent_session_id],
                |r| {
                    Ok((
                        SessionRecord {
                            id: r.get(0)?,
                            workspace_id: r.get(1)?,
                            provider_profile_id: r.get(2)?,
                            model_id: r.get(3)?,
                            title: r.get(4)?,
                            state: r.get(5)?,
                            last_seq_id: r.get::<_, i64>(6)? as u64,
                            input_tokens_total: r.get::<_, i64>(7)? as u64,
                            output_tokens_total: r.get::<_, i64>(8)? as u64,
                            cached_tokens_total: r.get::<_, i64>(9)? as u64,
                            saved_tokens_total: r.get::<_, i64>(10)? as u64,
                            context_window_limit: r.get::<_, i64>(11)? as u64,
                            session_auto_approve_shell: r.get::<_, i32>(12)? != 0,
                            updated_at_ms: r.get(13)?,
                        },
                        r.get::<_, String>(14)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| StorageError::NotFound(format!("session '{parent_session_id}'")))?;

        let (parent_rec, memory_mode) = parent;
        let now = Self::now_ms();
        let new_id = Self::new_id();
        let raw_title = new_title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} (fork)", parent_rec.title));
        let title: String = raw_title.chars().take(200).collect();

        let tx = conn.transaction()?;

        let max_seq_to_copy: Option<i64> = if let Some(turn) = fork_turn_id {
            tx.query_row(
                "SELECT MAX(seq_id) FROM session_events WHERE session_id = ?1 AND turn_id = ?2",
                params![parent_session_id, turn],
                |r| r.get(0),
            )?
        } else {
            tx.query_row(
                "SELECT MAX(seq_id) FROM session_events WHERE session_id = ?1",
                [parent_session_id],
                |r| r.get(0),
            )?
        };

        tx.execute(
            "INSERT INTO agent_sessions (
                id, workspace_id, provider_profile_id, model_id, title, state, last_seq_id,
                input_tokens_total, output_tokens_total, cached_tokens_total, saved_tokens_total,
                context_window_limit, session_auto_approve_shell, updated_at_ms,
                pinned, archived_at_ms, parent_session_id, fork_turn_id, memory_mode
            ) VALUES (?1, ?2, ?3, ?4, ?5, 'idle', 0, 0, 0, 0, 0, ?6, ?7, ?8, 0, NULL, ?9, ?10, ?11)",
            params![
                new_id,
                parent_rec.workspace_id,
                parent_rec.provider_profile_id,
                parent_rec.model_id,
                title,
                parent_rec.context_window_limit as i64,
                i32::from(parent_rec.session_auto_approve_shell),
                now,
                parent_session_id,
                fork_turn_id,
                memory_mode
            ],
        )?;

        let mut last_seq_id = 0u64;
        if let Some(cutoff) = max_seq_to_copy {
            let mut stmt = tx.prepare(
                "SELECT turn_id, event_kind, payload_proto, created_at_ms
                 FROM session_events
                 WHERE session_id = ?1 AND seq_id <= ?2
                 ORDER BY seq_id ASC",
            )?;
            let events: Vec<(String, String, Vec<u8>, i64)> = stmt
                .query_map(params![parent_session_id, cutoff], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            for (turn_id, event_kind, payload_proto, created_at_ms) in events {
                tx.execute(
                    "INSERT INTO session_events (session_id, turn_id, event_kind, payload_proto, created_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![new_id, turn_id, event_kind, payload_proto, created_at_ms],
                )?;
                last_seq_id = tx.last_insert_rowid() as u64;
                if let Some(text) = extract_searchable_text(&payload_proto) {
                    tx.execute(
                        "INSERT INTO session_events_fts (session_id, turn_id, event_kind, content)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![new_id, turn_id, event_kind, text],
                    )?;
                }
            }
            tx.execute(
                "UPDATE agent_sessions SET last_seq_id = ?2 WHERE id = ?1",
                params![new_id, last_seq_id as i64],
            )?;
        }

        // Copy session todos to the forked session
        tx.execute(
            "INSERT INTO session_todos (session_id, todo_id, content, status, priority, position, updated_at_ms)
             SELECT ?1, todo_id, content, status, priority, position, ?2
             FROM session_todos WHERE session_id = ?3",
            params![new_id, now, parent_session_id],
        )?;

        tx.commit()?;

        Ok(SessionRecord {
            id: new_id,
            workspace_id: parent_rec.workspace_id,
            provider_profile_id: parent_rec.provider_profile_id,
            model_id: parent_rec.model_id,
            title,
            state: "idle".to_string(),
            last_seq_id,
            input_tokens_total: 0,
            output_tokens_total: 0,
            cached_tokens_total: 0,
            saved_tokens_total: 0,
            context_window_limit: parent_rec.context_window_limit,
            session_auto_approve_shell: parent_rec.session_auto_approve_shell,
            updated_at_ms: now,
        })
    }

    // =========================================================================
    // Session Todos
    // =========================================================================

    pub fn upsert_session_todo(&self, rec: &SessionTodoRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO session_todos (session_id, todo_id, content, status, priority, position, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(session_id, todo_id) DO UPDATE SET
                 content = excluded.content,
                 status = excluded.status,
                 priority = excluded.priority,
                 position = excluded.position,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                rec.session_id,
                rec.todo_id,
                rec.content,
                rec.status,
                rec.priority,
                rec.position,
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn replace_session_todos(
        &self,
        session_id: &str,
        todos: &[SessionTodoRecord],
    ) -> StorageResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM session_todos WHERE session_id = ?1",
            [session_id],
        )?;
        for (idx, rec) in todos.iter().enumerate() {
            tx.execute(
                "INSERT INTO session_todos (session_id, todo_id, content, status, priority, position, updated_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    session_id,
                    rec.todo_id,
                    rec.content,
                    rec.status,
                    rec.priority,
                    if rec.position == 0 { idx as i32 } else { rec.position },
                    rec.updated_at_ms
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_session_todos(&self, session_id: &str) -> StorageResult<Vec<SessionTodoRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT session_id, todo_id, content, status, priority, position, updated_at_ms
             FROM session_todos WHERE session_id = ?1 ORDER BY position ASC, todo_id ASC",
        )?;
        let rows = stmt.query_map([session_id], |r| {
            Ok(SessionTodoRecord {
                session_id: r.get(0)?,
                todo_id: r.get(1)?,
                content: r.get(2)?,
                status: r.get(3)?,
                priority: r.get(4)?,
                position: r.get(5)?,
                updated_at_ms: r.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_session_todo(&self, session_id: &str, todo_id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "DELETE FROM session_todos WHERE session_id = ?1 AND todo_id = ?2",
            params![session_id, todo_id],
        )?;
        Ok(n > 0)
    }

    // =========================================================================
    // Saved Permission Rules
    // =========================================================================

    pub fn upsert_saved_permission_rule(
        &self,
        rec: &SavedPermissionRuleRecord,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO saved_permission_rules (id, workspace_id, permission, pattern, effect, source, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                 workspace_id = excluded.workspace_id,
                 permission = excluded.permission,
                 pattern = excluded.pattern,
                 effect = excluded.effect,
                 source = excluded.source,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.workspace_id,
                rec.permission,
                rec.pattern,
                rec.effect,
                rec.source,
                rec.created_at_ms,
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn list_saved_permission_rules(
        &self,
        workspace_id: &str,
    ) -> StorageResult<Vec<SavedPermissionRuleRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, permission, pattern, effect, source, created_at_ms, updated_at_ms
             FROM saved_permission_rules
             WHERE workspace_id = ?1 OR workspace_id = '*'
             ORDER BY updated_at_ms ASC",
        )?;
        let rows = stmt.query_map([workspace_id], |r| {
            Ok(SavedPermissionRuleRecord {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                permission: r.get(2)?,
                pattern: r.get(3)?,
                effect: r.get(4)?,
                source: r.get(5)?,
                created_at_ms: r.get(6)?,
                updated_at_ms: r.get(7)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_saved_permission_rule(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM saved_permission_rules WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    // =========================================================================
    // Economizer Ledger
    // =========================================================================

    pub fn insert_economizer_ledger(&self, rec: &EconomizerLedgerRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO economizer_ledger (
                id, session_id, workspace_id, kind, model_id, effective_tokens, raw_input_tokens,
                output_tokens, cache_read_tokens, cache_write_tokens, saved_tokens, requests,
                turns, nudges, injected_chars, priced_by, imported, payload_json, created_at_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            params![
                rec.id,
                rec.session_id,
                rec.workspace_id,
                rec.kind,
                rec.model_id,
                rec.effective_tokens,
                rec.raw_input_tokens as i64,
                rec.output_tokens as i64,
                rec.cache_read_tokens as i64,
                rec.cache_write_tokens as i64,
                rec.saved_tokens as i64,
                rec.requests as i64,
                rec.turns as i64,
                rec.nudges as i64,
                rec.injected_chars as i64,
                rec.priced_by,
                i32::from(rec.imported),
                rec.payload_json,
                rec.created_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn list_economizer_ledger(
        &self,
        workspace_id: Option<&str>,
        limit: u32,
    ) -> StorageResult<Vec<EconomizerLedgerRecord>> {
        let conn = self.lock()?;
        let lim = limit.clamp(1, 2000) as i64;
        let mut stmt = conn.prepare(
            "SELECT id, session_id, workspace_id, kind, model_id, effective_tokens, raw_input_tokens,
                    output_tokens, cache_read_tokens, cache_write_tokens, saved_tokens, requests,
                    turns, nudges, injected_chars, priced_by, imported, payload_json, created_at_ms
             FROM economizer_ledger
             WHERE (?1 IS NULL OR workspace_id = ?1)
             ORDER BY created_at_ms DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![workspace_id, lim], |r| {
            Ok(EconomizerLedgerRecord {
                id: r.get(0)?,
                session_id: r.get(1)?,
                workspace_id: r.get(2)?,
                kind: r.get(3)?,
                model_id: r.get(4)?,
                effective_tokens: r.get(5)?,
                raw_input_tokens: r.get::<_, i64>(6)? as u64,
                output_tokens: r.get::<_, i64>(7)? as u64,
                cache_read_tokens: r.get::<_, i64>(8)? as u64,
                cache_write_tokens: r.get::<_, i64>(9)? as u64,
                saved_tokens: r.get::<_, i64>(10)? as u64,
                requests: r.get::<_, i64>(11)? as u64,
                turns: r.get::<_, i64>(12)? as u64,
                nudges: r.get::<_, i64>(13)? as u64,
                injected_chars: r.get::<_, i64>(14)? as u64,
                priced_by: r.get(15)?,
                imported: r.get::<_, i32>(16)? != 0,
                payload_json: r.get(17)?,
                created_at_ms: r.get(18)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn summarize_economizer_ledger(
        &self,
        workspace_id: Option<&str>,
    ) -> StorageResult<EconomizerLedgerSummary> {
        let conn = self.lock()?;
        let mut summary = EconomizerLedgerSummary::default();
        let mut stmt = conn.prepare(
            "SELECT imported, effective_tokens, raw_input_tokens, output_tokens, cache_read_tokens,
                    cache_write_tokens, saved_tokens, requests, turns, nudges, injected_chars
             FROM economizer_ledger
             WHERE (?1 IS NULL OR workspace_id = ?1)",
        )?;
        let mut rows = stmt.query([workspace_id])?;
        while let Some(r) = rows.next()? {
            let imported = r.get::<_, i32>(0)? != 0;
            if imported {
                summary.imported_sessions += 1;
                continue;
            }
            summary.sessions += 1;
            summary.effective_tokens += r.get::<_, f64>(1)?;
            summary.raw_input_tokens += r.get::<_, i64>(2)? as u64;
            summary.output_tokens += r.get::<_, i64>(3)? as u64;
            summary.cache_read_tokens += r.get::<_, i64>(4)? as u64;
            summary.cache_write_tokens += r.get::<_, i64>(5)? as u64;
            summary.saved_tokens += r.get::<_, i64>(6)? as u64;
            summary.requests += r.get::<_, i64>(7)? as u64;
            summary.turns += r.get::<_, i64>(8)? as u64;
            summary.nudges += r.get::<_, i64>(9)? as u64;
            summary.injected_chars += r.get::<_, i64>(10)? as u64;
        }
        Ok(summary)
    }

    // =========================================================================
    // Usage Events
    // =========================================================================

    pub fn insert_usage_event(&self, rec: &UsageEventRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO usage_events (
                id, session_id, workspace_id, provider_profile_id, model_id,
                fresh_input_tokens, cache_read_tokens, cache_write_tokens, cache_write_1h_tokens,
                output_tokens, effective_tokens, saved_tokens, estimated_cost_usd, created_at_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                rec.id,
                rec.session_id,
                rec.workspace_id,
                rec.provider_profile_id,
                rec.model_id,
                rec.fresh_input_tokens as i64,
                rec.cache_read_tokens as i64,
                rec.cache_write_tokens as i64,
                rec.cache_write_1h_tokens as i64,
                rec.output_tokens as i64,
                rec.effective_tokens,
                rec.saved_tokens as i64,
                rec.estimated_cost_usd,
                rec.created_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn query_usage_events(
        &self,
        workspace_id: Option<&str>,
        start_ms: Option<i64>,
        end_ms: Option<i64>,
        limit: u32,
    ) -> StorageResult<Vec<UsageEventRecord>> {
        let conn = self.lock()?;
        let lim = limit.clamp(1, 5000) as i64;
        let mut stmt = conn.prepare(
            "SELECT id, session_id, workspace_id, provider_profile_id, model_id,
                    fresh_input_tokens, cache_read_tokens, cache_write_tokens, cache_write_1h_tokens,
                    output_tokens, effective_tokens, saved_tokens, estimated_cost_usd, created_at_ms
             FROM usage_events
             WHERE (?1 IS NULL OR workspace_id = ?1)
               AND (?2 IS NULL OR created_at_ms >= ?2)
               AND (?3 IS NULL OR created_at_ms <= ?3)
             ORDER BY created_at_ms DESC LIMIT ?4",
        )?;
        let rows = stmt.query_map(params![workspace_id, start_ms, end_ms, lim], |r| {
            Ok(UsageEventRecord {
                id: r.get(0)?,
                session_id: r.get(1)?,
                workspace_id: r.get(2)?,
                provider_profile_id: r.get(3)?,
                model_id: r.get(4)?,
                fresh_input_tokens: r.get::<_, i64>(5)? as u64,
                cache_read_tokens: r.get::<_, i64>(6)? as u64,
                cache_write_tokens: r.get::<_, i64>(7)? as u64,
                cache_write_1h_tokens: r.get::<_, i64>(8)? as u64,
                output_tokens: r.get::<_, i64>(9)? as u64,
                effective_tokens: r.get(10)?,
                saved_tokens: r.get::<_, i64>(11)? as u64,
                estimated_cost_usd: r.get(12)?,
                created_at_ms: r.get(13)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    // =========================================================================
    // Task Groups CRUD
    // =========================================================================

    pub fn upsert_task_group(&self, rec: &TaskGroupRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO task_groups (id, workspace_id, name, goal, status, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET
                 name = excluded.name,
                 goal = excluded.goal,
                 status = excluded.status,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.workspace_id,
                rec.name,
                rec.goal,
                rec.status,
                rec.created_at_ms,
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn get_task_group(&self, id: &str) -> StorageResult<Option<TaskGroupRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, workspace_id, name, goal, status, created_at_ms, updated_at_ms
             FROM task_groups WHERE id = ?1",
            [id],
            |r| {
                Ok(TaskGroupRecord {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    name: r.get(2)?,
                    goal: r.get(3)?,
                    status: r.get(4)?,
                    created_at_ms: r.get(5)?,
                    updated_at_ms: r.get(6)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_task_groups(&self, workspace_id: &str) -> StorageResult<Vec<TaskGroupRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, name, goal, status, created_at_ms, updated_at_ms
             FROM task_groups WHERE workspace_id = ?1 ORDER BY updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([workspace_id], |r| {
            Ok(TaskGroupRecord {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                name: r.get(2)?,
                goal: r.get(3)?,
                status: r.get(4)?,
                created_at_ms: r.get(5)?,
                updated_at_ms: r.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_task_group(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM task_groups WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    pub fn upsert_task_group_member(&self, rec: &TaskGroupMemberRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO task_group_members (group_id, session_id, role, status, added_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(group_id, session_id) DO UPDATE SET
                 role = excluded.role,
                 status = excluded.status",
            params![
                rec.group_id,
                rec.session_id,
                rec.role,
                rec.status,
                rec.added_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn list_task_group_members(
        &self,
        group_id: &str,
    ) -> StorageResult<Vec<TaskGroupMemberRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT group_id, session_id, role, status, added_at_ms
             FROM task_group_members WHERE group_id = ?1 ORDER BY added_at_ms ASC",
        )?;
        let rows = stmt.query_map([group_id], |r| {
            Ok(TaskGroupMemberRecord {
                group_id: r.get(0)?,
                session_id: r.get(1)?,
                role: r.get(2)?,
                status: r.get(3)?,
                added_at_ms: r.get(4)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn remove_task_group_member(&self, group_id: &str, session_id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "DELETE FROM task_group_members WHERE group_id = ?1 AND session_id = ?2",
            params![group_id, session_id],
        )?;
        Ok(n > 0)
    }

    // =========================================================================
    // Worktrees CRUD
    // =========================================================================

    pub fn upsert_worktree(&self, rec: &WorktreeRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO worktrees (id, workspace_id, session_id, branch_name, worktree_path, base_ref, status, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                 session_id = excluded.session_id,
                 branch_name = excluded.branch_name,
                 worktree_path = excluded.worktree_path,
                 base_ref = excluded.base_ref,
                 status = excluded.status,
                 updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.workspace_id,
                rec.session_id,
                rec.branch_name,
                rec.worktree_path,
                rec.base_ref,
                rec.status,
                rec.created_at_ms,
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn get_worktree(&self, id: &str) -> StorageResult<Option<WorktreeRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, workspace_id, session_id, branch_name, worktree_path, base_ref, status, created_at_ms, updated_at_ms
             FROM worktrees WHERE id = ?1",
            [id],
            |r| {
                Ok(WorktreeRecord {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    session_id: r.get(2)?,
                    branch_name: r.get(3)?,
                    worktree_path: r.get(4)?,
                    base_ref: r.get(5)?,
                    status: r.get(6)?,
                    created_at_ms: r.get(7)?,
                    updated_at_ms: r.get(8)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_worktrees(&self, workspace_id: &str) -> StorageResult<Vec<WorktreeRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, session_id, branch_name, worktree_path, base_ref, status, created_at_ms, updated_at_ms
             FROM worktrees WHERE workspace_id = ?1 ORDER BY updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([workspace_id], |r| {
            Ok(WorktreeRecord {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                session_id: r.get(2)?,
                branch_name: r.get(3)?,
                worktree_path: r.get(4)?,
                base_ref: r.get(5)?,
                status: r.get(6)?,
                created_at_ms: r.get(7)?,
                updated_at_ms: r.get(8)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_worktree(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM worktrees WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    // =========================================================================
    // Automations & Automation Runs CRUD
    // =========================================================================

    pub fn upsert_automation(&self, rec: &AutomationRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO automations (
                id, workspace_id, name, cron_expr, prompt, provider_profile_id, model_id,
                enabled, last_run_at_ms, next_run_at_ms, created_at_ms, updated_at_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                cron_expr = excluded.cron_expr,
                prompt = excluded.prompt,
                provider_profile_id = excluded.provider_profile_id,
                model_id = excluded.model_id,
                enabled = excluded.enabled,
                last_run_at_ms = excluded.last_run_at_ms,
                next_run_at_ms = excluded.next_run_at_ms,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.workspace_id,
                rec.name,
                rec.cron_expr,
                rec.prompt,
                rec.provider_profile_id,
                rec.model_id,
                i32::from(rec.enabled),
                rec.last_run_at_ms,
                rec.next_run_at_ms,
                rec.created_at_ms,
                rec.updated_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn get_automation(&self, id: &str) -> StorageResult<Option<AutomationRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, workspace_id, name, cron_expr, prompt, provider_profile_id, model_id,
                    enabled, last_run_at_ms, next_run_at_ms, created_at_ms, updated_at_ms
             FROM automations WHERE id = ?1",
            [id],
            |r| {
                Ok(AutomationRecord {
                    id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    name: r.get(2)?,
                    cron_expr: r.get(3)?,
                    prompt: r.get(4)?,
                    provider_profile_id: r.get(5)?,
                    model_id: r.get(6)?,
                    enabled: r.get::<_, i32>(7)? != 0,
                    last_run_at_ms: r.get(8)?,
                    next_run_at_ms: r.get(9)?,
                    created_at_ms: r.get(10)?,
                    updated_at_ms: r.get(11)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_automations(&self, workspace_id: &str) -> StorageResult<Vec<AutomationRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, workspace_id, name, cron_expr, prompt, provider_profile_id, model_id,
                    enabled, last_run_at_ms, next_run_at_ms, created_at_ms, updated_at_ms
             FROM automations WHERE workspace_id = ?1 ORDER BY updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([workspace_id], |r| {
            Ok(AutomationRecord {
                id: r.get(0)?,
                workspace_id: r.get(1)?,
                name: r.get(2)?,
                cron_expr: r.get(3)?,
                prompt: r.get(4)?,
                provider_profile_id: r.get(5)?,
                model_id: r.get(6)?,
                enabled: r.get::<_, i32>(7)? != 0,
                last_run_at_ms: r.get(8)?,
                next_run_at_ms: r.get(9)?,
                created_at_ms: r.get(10)?,
                updated_at_ms: r.get(11)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_automation(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM automations WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    pub fn insert_automation_run(&self, rec: &AutomationRunRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO automation_runs (id, automation_id, session_id, status, summary, error_message, started_at_ms, finished_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                rec.id,
                rec.automation_id,
                rec.session_id,
                rec.status,
                rec.summary,
                rec.error_message,
                rec.started_at_ms,
                rec.finished_at_ms
            ],
        )?;
        Ok(())
    }

    pub fn update_automation_run(
        &self,
        id: &str,
        status: &str,
        summary: &str,
        error_message: Option<&str>,
        finished_at_ms: Option<i64>,
    ) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "UPDATE automation_runs
             SET status = ?2, summary = ?3, error_message = ?4, finished_at_ms = ?5
             WHERE id = ?1",
            params![id, status, summary, error_message, finished_at_ms],
        )?;
        Ok(n > 0)
    }

    pub fn list_automation_runs(
        &self,
        automation_id: &str,
        limit: u32,
    ) -> StorageResult<Vec<AutomationRunRecord>> {
        let conn = self.lock()?;
        let lim = limit.clamp(1, 500) as i64;
        let mut stmt = conn.prepare(
            "SELECT id, automation_id, session_id, status, summary, error_message, started_at_ms, finished_at_ms
             FROM automation_runs WHERE automation_id = ?1 ORDER BY started_at_ms DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![automation_id, lim], |r| {
            Ok(AutomationRunRecord {
                id: r.get(0)?,
                automation_id: r.get(1)?,
                session_id: r.get(2)?,
                status: r.get(3)?,
                summary: r.get(4)?,
                error_message: r.get(5)?,
                started_at_ms: r.get(6)?,
                finished_at_ms: r.get(7)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_automation_run(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM automation_runs WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    // =========================================================================
    // FTS5 Session Search
    // =========================================================================

    pub fn index_session_event_text(
        &self,
        session_id: &str,
        turn_id: &str,
        event_kind: &str,
        text: &str,
    ) -> StorageResult<()> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO session_events_fts (session_id, turn_id, event_kind, content)
             VALUES (?1, ?2, ?3, ?4)",
            params![session_id, turn_id, event_kind, trimmed],
        )?;
        Ok(())
    }

    pub fn search_sessions(&self, query: &str, limit: u32) -> StorageResult<Vec<SessionSearchHit>> {
        let Some(fts_query) = sanitize_fts5_query(query) else {
            return Ok(Vec::new());
        };
        let lim = limit.clamp(1, 200) as i64;
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT f.session_id, s.workspace_id, s.title, f.turn_id, f.event_kind,
                    snippet(session_events_fts, 3, '[', ']', '...', 18) AS snip,
                    s.updated_at_ms
             FROM session_events_fts f
             JOIN agent_sessions s ON s.id = f.session_id
             WHERE session_events_fts MATCH ?1
             ORDER BY bm25(session_events_fts), s.updated_at_ms DESC
             LIMIT ?2",
        )?;
        let mut hits: Vec<SessionSearchHit> = stmt
            .query_map(params![fts_query, lim], |r| {
                Ok(SessionSearchHit {
                    session_id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    title: r.get(2)?,
                    turn_id: r.get(3)?,
                    event_kind: r.get(4)?,
                    snippet: r.get(5)?,
                    updated_at_ms: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        if (hits.len() as i64) < lim {
            let pattern = format!("%{}%", query.trim());
            let mut title_stmt = conn.prepare(
                "SELECT id, workspace_id, title, updated_at_ms
                 FROM agent_sessions
                 WHERE title LIKE ?1
                 ORDER BY updated_at_ms DESC
                 LIMIT ?2",
            )?;
            let title_rows = title_stmt.query_map(params![pattern, lim], |r| {
                Ok(SessionSearchHit {
                    session_id: r.get(0)?,
                    workspace_id: r.get(1)?,
                    title: r.get::<_, String>(2)?,
                    turn_id: String::new(),
                    event_kind: "session_title".to_string(),
                    snippet: r.get(2)?,
                    updated_at_ms: r.get(3)?,
                })
            })?;
            for hit in title_rows {
                let hit = hit?;
                if !hits.iter().any(|h| h.session_id == hit.session_id) {
                    hits.push(hit);
                    if (hits.len() as i64) >= lim {
                        break;
                    }
                }
            }
        }

        Ok(hits)
    }

    // =========================================================================
    // App Connectors & Tool Audit Log (V3)
    // =========================================================================

    pub fn upsert_connector_config(
        &self,
        rec: &ConnectorConfigRecord,
    ) -> StorageResult<ConnectorConfigRecord> {
        let now = if rec.updated_at_ms > 0 {
            rec.updated_at_ms
        } else {
            Utc::now().timestamp_millis()
        };
        let auth_status = match rec.auth_status.as_str() {
            "disconnected" | "connected" | "needs_auth" | "error" => rec.auth_status.as_str(),
            _ => "disconnected",
        };
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO connector_configs
                (connector_id, enabled, auth_status, account_label, endpoint_url, client_id, policy_json, scopes_json, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(connector_id) DO UPDATE SET
                enabled = excluded.enabled,
                auth_status = excluded.auth_status,
                account_label = excluded.account_label,
                endpoint_url = excluded.endpoint_url,
                client_id = excluded.client_id,
                policy_json = excluded.policy_json,
                scopes_json = excluded.scopes_json,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.connector_id,
                if rec.enabled { 1 } else { 0 },
                auth_status,
                rec.account_label,
                rec.endpoint_url,
                rec.client_id,
                if rec.policy_json.trim().is_empty() { "{}" } else { rec.policy_json.as_str() },
                if rec.scopes_json.trim().is_empty() { "[]" } else { rec.scopes_json.as_str() },
                now,
            ],
        )?;
        let mut saved = rec.clone();
        saved.auth_status = auth_status.to_string();
        saved.updated_at_ms = now;
        Ok(saved)
    }

    pub fn get_connector_config(
        &self,
        connector_id: &str,
    ) -> StorageResult<Option<ConnectorConfigRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT connector_id, enabled, auth_status, account_label, endpoint_url, client_id, policy_json, scopes_json, updated_at_ms
                 FROM connector_configs WHERE connector_id = ?1",
                [connector_id],
                |r| {
                    Ok(ConnectorConfigRecord {
                        connector_id: r.get(0)?,
                        enabled: r.get::<_, i64>(1)? != 0,
                        auth_status: r.get(2)?,
                        account_label: r.get(3)?,
                        endpoint_url: r.get(4)?,
                        client_id: r.get(5)?,
                        policy_json: r.get(6)?,
                        scopes_json: r.get(7)?,
                        updated_at_ms: r.get(8)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_connector_configs(&self) -> StorageResult<Vec<ConnectorConfigRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT connector_id, enabled, auth_status, account_label, endpoint_url, client_id, policy_json, scopes_json, updated_at_ms
             FROM connector_configs ORDER BY connector_id ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ConnectorConfigRecord {
                    connector_id: r.get(0)?,
                    enabled: r.get::<_, i64>(1)? != 0,
                    auth_status: r.get(2)?,
                    account_label: r.get(3)?,
                    endpoint_url: r.get(4)?,
                    client_id: r.get(5)?,
                    policy_json: r.get(6)?,
                    scopes_json: r.get(7)?,
                    updated_at_ms: r.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_connector_config(&self, connector_id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "DELETE FROM connector_configs WHERE connector_id = ?1",
            [connector_id],
        )?;
        Ok(n > 0)
    }

    pub fn append_tool_audit(&self, rec: &ToolAuditRecord) -> StorageResult<i64> {
        let ts_ms = if rec.ts_ms > 0 {
            rec.ts_ms
        } else {
            Utc::now().timestamp_millis()
        };
        let risk = match rec.risk.as_str() {
            "read" | "write" | "external" | "money" => rec.risk.as_str(),
            _ => "read",
        };
        let decision = match rec.decision.as_str() {
            "auto" | "user_allowed" | "user_denied" | "policy_denied" | "needs_permission" => {
                rec.decision.as_str()
            }
            _ => "auto",
        };
        let result = match rec.result.as_str() {
            "ok" | "error" | "needs_permission" | "denied" => rec.result.as_str(),
            _ => "ok",
        };
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO tool_audit_log
                (ts_ms, session_id, connector_id, tool_name, risk, tainted, args_redacted, args_sha256, decision, result, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                ts_ms,
                rec.session_id,
                rec.connector_id,
                rec.tool_name,
                risk,
                if rec.tainted { 1 } else { 0 },
                rec.args_redacted,
                rec.args_sha256,
                decision,
                result,
                rec.duration_ms.max(0),
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_tool_audit(
        &self,
        connector_filter: Option<&str>,
        limit: u32,
    ) -> StorageResult<Vec<ToolAuditRecord>> {
        let lim = limit.clamp(1, 500) as i64;
        let conn = self.lock()?;
        let mut out = Vec::new();
        if let Some(cid) = connector_filter.filter(|s| !s.trim().is_empty()) {
            let mut stmt = conn.prepare(
                "SELECT id, ts_ms, session_id, connector_id, tool_name, risk, tainted, args_redacted, args_sha256, decision, result, duration_ms
                 FROM tool_audit_log
                 WHERE connector_id = ?1
                 ORDER BY ts_ms DESC, id DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![cid.trim(), lim], |r| {
                Ok(ToolAuditRecord {
                    id: r.get(0)?,
                    ts_ms: r.get(1)?,
                    session_id: r.get(2)?,
                    connector_id: r.get(3)?,
                    tool_name: r.get(4)?,
                    risk: r.get(5)?,
                    tainted: r.get::<_, i64>(6)? != 0,
                    args_redacted: r.get(7)?,
                    args_sha256: r.get(8)?,
                    decision: r.get(9)?,
                    result: r.get(10)?,
                    duration_ms: r.get(11)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, ts_ms, session_id, connector_id, tool_name, risk, tainted, args_redacted, args_sha256, decision, result, duration_ms
                 FROM tool_audit_log
                 ORDER BY ts_ms DESC, id DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![lim], |r| {
                Ok(ToolAuditRecord {
                    id: r.get(0)?,
                    ts_ms: r.get(1)?,
                    session_id: r.get(2)?,
                    connector_id: r.get(3)?,
                    tool_name: r.get(4)?,
                    risk: r.get(5)?,
                    tainted: r.get::<_, i64>(6)? != 0,
                    args_redacted: r.get(7)?,
                    args_sha256: r.get(8)?,
                    decision: r.get(9)?,
                    result: r.get(10)?,
                    duration_ms: r.get(11)?,
                })
            })?;
            for row in rows {
                out.push(row?);
            }
        }
        Ok(out)
    }

    pub fn clear_tool_audit(&self) -> StorageResult<usize> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM tool_audit_log", [])?;
        Ok(n)
    }
}
