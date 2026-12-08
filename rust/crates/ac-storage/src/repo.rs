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

#[derive(Clone)]
pub struct Storage {
    conn: Arc<Mutex<Connection>>,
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

    fn lock(&self) -> StorageResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| StorageError::LockPoisoned)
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
        let n = conn.execute("DELETE FROM provider_profiles WHERE id = ?1", [id])?;
        Ok(n > 0)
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
}
