//! SQLite persistence repository for the Bots ecosystem (Migration V4).

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::repo::{StorageRepo, StorageResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotRecord {
    pub id: String,
    pub bot_key: String,
    pub name: String,
    pub description: String,
    pub avatar_shape: String,
    pub avatar_color: String,
    pub avatar_pose: String,
    pub soul_markdown: String,
    pub use_soul_reply_style: bool,
    pub permanent_rules: String,
    pub system_instructions: String,
    pub briefing_markdown: String,
    pub model_override: String,
    pub connector_ids_json: String,
    pub plugin_ids_json: String,
    pub heartbeat_enabled: bool,
    pub heartbeat_interval_mins: i64,
    pub active_from_hour: i64,
    pub active_to_hour: i64,
    pub daily_checkin_enabled: bool,
    pub weekly_report_enabled: bool,
    pub monthly_review_enabled: bool,
    pub worker_cap: i64,
    pub paused_at_ms: Option<i64>,
    pub primary_session_id: Option<String>,
    pub template_source: String,
    pub last_message_preview: String,
    pub last_message_at_ms: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotMessageRecord {
    pub id: String,
    pub bot_id: String,
    pub role: String,
    pub content: String,
    pub model_used: String,
    pub tool_chips_json: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BotMemoryRecord {
    pub id: String,
    pub bot_id: String,
    pub kind: String,
    pub mem_key: String,
    pub topic: String,
    pub content: String,
    pub pinned: bool,
    pub strength: f64,
    pub source_bot_id: Option<String>,
    pub send_job_id: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotGoalRecord {
    pub id: String,
    pub bot_id: String,
    pub title: String,
    pub metric_label: String,
    pub current_value: String,
    pub target_value: String,
    pub status: String,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotScheduleRecord {
    pub id: String,
    pub bot_id: String,
    pub title: String,
    pub cron_expr: String,
    pub prompt: String,
    pub enabled: bool,
    pub continue_on_failure: bool,
    pub last_status: String,
    pub last_result: String,
    pub last_run_at_ms: Option<i64>,
    pub next_run_at_ms: Option<i64>,
    pub run_count: i64,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotLibraryItemRecord {
    pub id: String,
    pub bot_id: String,
    pub kind: String,
    pub title: String,
    pub path_or_ref: String,
    pub mime_type: String,
    pub summary: String,
    pub content: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotUsageEventRecord {
    pub id: i64,
    pub bot_id: String,
    pub model: String,
    pub source: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub ts_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstalledMarketplacePluginRecord {
    pub plugin_id: String,
    pub name: String,
    pub category: String,
    pub version: String,
    pub sha: String,
    pub source_url: String,
    pub description: String,
    pub skills_json: String,
    pub mcp_servers_json: String,
    pub connector_id: String,
    pub installed_at_ms: i64,
}

fn map_bot_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<BotRecord> {
    Ok(BotRecord {
        id: r.get(0)?,
        bot_key: r.get(1)?,
        name: r.get(2)?,
        description: r.get(3)?,
        avatar_shape: r.get(4)?,
        avatar_color: r.get(5)?,
        avatar_pose: r.get(6)?,
        soul_markdown: r.get(7)?,
        use_soul_reply_style: r.get::<_, i64>(8)? != 0,
        permanent_rules: r.get(9)?,
        system_instructions: r.get(10)?,
        briefing_markdown: r.get(11)?,
        model_override: r.get(12)?,
        connector_ids_json: r.get(13)?,
        plugin_ids_json: r.get(14)?,
        heartbeat_enabled: r.get::<_, i64>(15)? != 0,
        heartbeat_interval_mins: r.get(16)?,
        active_from_hour: r.get(17)?,
        active_to_hour: r.get(18)?,
        daily_checkin_enabled: r.get::<_, i64>(19)? != 0,
        weekly_report_enabled: r.get::<_, i64>(20)? != 0,
        monthly_review_enabled: r.get::<_, i64>(21)? != 0,
        worker_cap: r.get(22)?,
        paused_at_ms: r.get(23)?,
        primary_session_id: r.get(24)?,
        template_source: r.get(25)?,
        last_message_preview: r.get(26)?,
        last_message_at_ms: r.get(27)?,
        created_at_ms: r.get(28)?,
        updated_at_ms: r.get(29)?,
    })
}

const BOT_SELECT_COLS: &str = "id, bot_key, name, description, avatar_shape, avatar_color, avatar_pose,
    soul_markdown, use_soul_reply_style, permanent_rules, system_instructions, briefing_markdown,
    model_override, connector_ids_json, plugin_ids_json, heartbeat_enabled, heartbeat_interval_mins,
    active_from_hour, active_to_hour, daily_checkin_enabled, weekly_report_enabled,
    monthly_review_enabled, worker_cap, paused_at_ms, primary_session_id, template_source,
    last_message_preview, last_message_at_ms, created_at_ms, updated_at_ms";

impl StorageRepo {
    pub fn upsert_bot(&self, rec: &BotRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bots (
                id, bot_key, name, description, avatar_shape, avatar_color, avatar_pose,
                soul_markdown, use_soul_reply_style, permanent_rules, system_instructions,
                briefing_markdown, model_override, connector_ids_json, plugin_ids_json,
                heartbeat_enabled, heartbeat_interval_mins, active_from_hour, active_to_hour,
                daily_checkin_enabled, weekly_report_enabled, monthly_review_enabled,
                worker_cap, paused_at_ms, primary_session_id, template_source,
                last_message_preview, last_message_at_ms, created_at_ms, updated_at_ms
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11,
                ?12, ?13, ?14, ?15,
                ?16, ?17, ?18, ?19,
                ?20, ?21, ?22,
                ?23, ?24, ?25, ?26,
                ?27, ?28, ?29, ?30
             )
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                avatar_shape = excluded.avatar_shape,
                avatar_color = excluded.avatar_color,
                avatar_pose = excluded.avatar_pose,
                soul_markdown = excluded.soul_markdown,
                use_soul_reply_style = excluded.use_soul_reply_style,
                permanent_rules = excluded.permanent_rules,
                system_instructions = excluded.system_instructions,
                briefing_markdown = excluded.briefing_markdown,
                model_override = excluded.model_override,
                connector_ids_json = excluded.connector_ids_json,
                plugin_ids_json = excluded.plugin_ids_json,
                heartbeat_enabled = excluded.heartbeat_enabled,
                heartbeat_interval_mins = excluded.heartbeat_interval_mins,
                active_from_hour = excluded.active_from_hour,
                active_to_hour = excluded.active_to_hour,
                daily_checkin_enabled = excluded.daily_checkin_enabled,
                weekly_report_enabled = excluded.weekly_report_enabled,
                monthly_review_enabled = excluded.monthly_review_enabled,
                worker_cap = excluded.worker_cap,
                paused_at_ms = excluded.paused_at_ms,
                primary_session_id = excluded.primary_session_id,
                template_source = excluded.template_source,
                last_message_preview = excluded.last_message_preview,
                last_message_at_ms = excluded.last_message_at_ms,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.bot_key,
                rec.name,
                rec.description,
                rec.avatar_shape,
                rec.avatar_color,
                rec.avatar_pose,
                rec.soul_markdown,
                if rec.use_soul_reply_style { 1i64 } else { 0i64 },
                rec.permanent_rules,
                rec.system_instructions,
                rec.briefing_markdown,
                rec.model_override,
                rec.connector_ids_json,
                rec.plugin_ids_json,
                if rec.heartbeat_enabled { 1i64 } else { 0i64 },
                rec.heartbeat_interval_mins,
                rec.active_from_hour,
                rec.active_to_hour,
                if rec.daily_checkin_enabled { 1i64 } else { 0i64 },
                if rec.weekly_report_enabled { 1i64 } else { 0i64 },
                if rec.monthly_review_enabled { 1i64 } else { 0i64 },
                rec.worker_cap,
                rec.paused_at_ms,
                rec.primary_session_id,
                rec.template_source,
                rec.last_message_preview,
                rec.last_message_at_ms,
                rec.created_at_ms,
                rec.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn get_bot(&self, id: &str) -> StorageResult<Option<BotRecord>> {
        let conn = self.lock()?;
        let sql = format!("SELECT {BOT_SELECT_COLS} FROM bots WHERE id = ?1 OR bot_key = ?1 LIMIT 1");
        conn.query_row(&sql, params![id], map_bot_row)
            .optional()
            .map_err(Into::into)
    }

    pub fn list_bots(&self) -> StorageResult<Vec<BotRecord>> {
        let conn = self.lock()?;
        let sql = format!(
            "SELECT {BOT_SELECT_COLS} FROM bots ORDER BY last_message_at_ms DESC, updated_at_ms DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([], map_bot_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_bot(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bots WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn set_bots_paused_bulk(&self, ids: &[String], paused_at_ms: Option<i64>) -> StorageResult<usize> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        let mut count = 0usize;
        if ids.is_empty() {
            count = conn.execute(
                "UPDATE bots SET paused_at_ms = ?1, updated_at_ms = ?2",
                params![paused_at_ms, now],
            )?;
        } else {
            for id in ids {
                count += conn.execute(
                    "UPDATE bots SET paused_at_ms = ?1, updated_at_ms = ?2 WHERE id = ?3",
                    params![paused_at_ms, now, id],
                )?;
            }
        }
        Ok(count)
    }

    pub fn insert_bot_message(&self, msg: &BotMessageRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_messages (id, bot_id, role, content, model_used, tool_chips_json, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                msg.id,
                msg.bot_id,
                msg.role,
                msg.content,
                msg.model_used,
                msg.tool_chips_json,
                msg.created_at_ms,
            ],
        )?;
        let preview: String = msg
            .content
            .replace('\n', " ")
            .chars()
            .take(140)
            .collect();
        conn.execute(
            "UPDATE bots SET last_message_preview = ?1, last_message_at_ms = ?2, updated_at_ms = ?2 WHERE id = ?3",
            params![preview, msg.created_at_ms, msg.bot_id],
        )?;
        Ok(())
    }

    pub fn list_bot_messages(&self, bot_id: &str, limit: u32) -> StorageResult<Vec<BotMessageRecord>> {
        let conn = self.lock()?;
        let lim = i64::from(limit.clamp(1, 500));
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, role, content, model_used, tool_chips_json, created_at_ms
             FROM (
                 SELECT id, bot_id, role, content, model_used, tool_chips_json, created_at_ms
                 FROM bot_messages
                 WHERE bot_id = ?1
                 ORDER BY created_at_ms DESC
                 LIMIT ?2
             )
             ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map(params![bot_id, lim], |r| {
            Ok(BotMessageRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                role: r.get(2)?,
                content: r.get(3)?,
                model_used: r.get(4)?,
                tool_chips_json: r.get(5)?,
                created_at_ms: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn search_bot_messages(&self, bot_id: &str, query: &str, limit: u32) -> StorageResult<Vec<BotMessageRecord>> {
        let conn = self.lock()?;
        let lim = i64::from(limit.clamp(1, 200));
        let pattern = format!("%{}%", query.trim());
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, role, content, model_used, tool_chips_json, created_at_ms
             FROM bot_messages
             WHERE bot_id = ?1 AND content LIKE ?2 COLLATE NOCASE
             ORDER BY created_at_ms DESC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![bot_id, pattern, lim], |r| {
            Ok(BotMessageRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                role: r.get(2)?,
                content: r.get(3)?,
                model_used: r.get(4)?,
                tool_chips_json: r.get(5)?,
                created_at_ms: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn upsert_bot_memory(&self, mem: &BotMemoryRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_memories (
                id, bot_id, kind, mem_key, topic, content, pinned, strength,
                source_bot_id, send_job_id, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                mem_key = excluded.mem_key,
                topic = excluded.topic,
                content = excluded.content,
                pinned = excluded.pinned,
                strength = excluded.strength,
                updated_at_ms = excluded.updated_at_ms",
            params![
                mem.id,
                mem.bot_id,
                mem.kind,
                mem.mem_key,
                mem.topic,
                mem.content,
                if mem.pinned { 1i64 } else { 0i64 },
                mem.strength,
                mem.source_bot_id,
                mem.send_job_id,
                mem.created_at_ms,
                mem.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_memories(&self, bot_id: &str) -> StorageResult<Vec<BotMemoryRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, kind, mem_key, topic, content, pinned, strength,
                    source_bot_id, send_job_id, created_at_ms, updated_at_ms
             FROM bot_memories
             WHERE bot_id = ?1
             ORDER BY pinned DESC, updated_at_ms DESC",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotMemoryRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                kind: r.get(2)?,
                mem_key: r.get(3)?,
                topic: r.get(4)?,
                content: r.get(5)?,
                pinned: r.get::<_, i64>(6)? != 0,
                strength: r.get(7)?,
                source_bot_id: r.get(8)?,
                send_job_id: r.get(9)?,
                created_at_ms: r.get(10)?,
                updated_at_ms: r.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn toggle_bot_memory_pin(&self, id: &str, pinned: bool) -> StorageResult<bool> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        let n = conn.execute(
            "UPDATE bot_memories SET pinned = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![if pinned { 1i64 } else { 0i64 }, now, id],
        )?;
        Ok(n > 0)
    }

    pub fn delete_bot_memory(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bot_memories WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn delete_bot_memories_by_send_job(&self, send_job_id: &str) -> StorageResult<usize> {
        let conn = self.lock()?;
        let n = conn.execute(
            "DELETE FROM bot_memories WHERE send_job_id = ?1",
            params![send_job_id],
        )?;
        Ok(n)
    }

    pub fn upsert_bot_goal(&self, goal: &BotGoalRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_goals (id, bot_id, title, metric_label, current_value, target_value, status, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                metric_label = excluded.metric_label,
                current_value = excluded.current_value,
                target_value = excluded.target_value,
                status = excluded.status,
                updated_at_ms = excluded.updated_at_ms",
            params![
                goal.id,
                goal.bot_id,
                goal.title,
                goal.metric_label,
                goal.current_value,
                goal.target_value,
                goal.status,
                goal.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_goals(&self, bot_id: &str) -> StorageResult<Vec<BotGoalRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, title, metric_label, current_value, target_value, status, updated_at_ms
             FROM bot_goals
             WHERE bot_id = ?1
             ORDER BY updated_at_ms DESC",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotGoalRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                title: r.get(2)?,
                metric_label: r.get(3)?,
                current_value: r.get(4)?,
                target_value: r.get(5)?,
                status: r.get(6)?,
                updated_at_ms: r.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_bot_goal(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bot_goals WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn upsert_bot_schedule(&self, sched: &BotScheduleRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_schedules (
                id, bot_id, title, cron_expr, prompt, enabled, continue_on_failure,
                last_status, last_result, last_run_at_ms, next_run_at_ms, run_count, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                cron_expr = excluded.cron_expr,
                prompt = excluded.prompt,
                enabled = excluded.enabled,
                continue_on_failure = excluded.continue_on_failure,
                last_status = excluded.last_status,
                last_result = excluded.last_result,
                last_run_at_ms = excluded.last_run_at_ms,
                next_run_at_ms = excluded.next_run_at_ms,
                run_count = excluded.run_count",
            params![
                sched.id,
                sched.bot_id,
                sched.title,
                sched.cron_expr,
                sched.prompt,
                if sched.enabled { 1i64 } else { 0i64 },
                if sched.continue_on_failure { 1i64 } else { 0i64 },
                sched.last_status,
                sched.last_result,
                sched.last_run_at_ms,
                sched.next_run_at_ms,
                sched.run_count,
                sched.created_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_schedules(&self, bot_id: Option<&str>) -> StorageResult<Vec<BotScheduleRecord>> {
        let conn = self.lock()?;
        let mut out = Vec::new();
        if let Some(bid) = bot_id {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, title, cron_expr, prompt, enabled, continue_on_failure,
                        last_status, last_result, last_run_at_ms, next_run_at_ms, run_count, created_at_ms
                 FROM bot_schedules WHERE bot_id = ?1 ORDER BY created_at_ms DESC",
            )?;
            let rows = stmt.query_map(params![bid], Self::map_schedule_row)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, title, cron_expr, prompt, enabled, continue_on_failure,
                        last_status, last_result, last_run_at_ms, next_run_at_ms, run_count, created_at_ms
                 FROM bot_schedules ORDER BY created_at_ms DESC",
            )?;
            let rows = stmt.query_map([], Self::map_schedule_row)?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    fn map_schedule_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<BotScheduleRecord> {
        Ok(BotScheduleRecord {
            id: r.get(0)?,
            bot_id: r.get(1)?,
            title: r.get(2)?,
            cron_expr: r.get(3)?,
            prompt: r.get(4)?,
            enabled: r.get::<_, i64>(5)? != 0,
            continue_on_failure: r.get::<_, i64>(6)? != 0,
            last_status: r.get(7)?,
            last_result: r.get(8)?,
            last_run_at_ms: r.get(9)?,
            next_run_at_ms: r.get(10)?,
            run_count: r.get(11)?,
            created_at_ms: r.get(12)?,
        })
    }

    pub fn delete_bot_schedule(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bot_schedules WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn upsert_bot_library_item(&self, item: &BotLibraryItemRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_library_items (id, bot_id, kind, title, path_or_ref, mime_type, summary, content, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                path_or_ref = excluded.path_or_ref,
                mime_type = excluded.mime_type,
                summary = excluded.summary,
                content = excluded.content",
            params![
                item.id,
                item.bot_id,
                item.kind,
                item.title,
                item.path_or_ref,
                item.mime_type,
                item.summary,
                item.content,
                item.created_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_library_items(&self, bot_id: &str) -> StorageResult<Vec<BotLibraryItemRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, kind, title, path_or_ref, mime_type, summary, content, created_at_ms
             FROM bot_library_items
             WHERE bot_id = ?1
             ORDER BY created_at_ms DESC",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotLibraryItemRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                kind: r.get(2)?,
                title: r.get(3)?,
                path_or_ref: r.get(4)?,
                mime_type: r.get(5)?,
                summary: r.get(6)?,
                content: r.get(7)?,
                created_at_ms: r.get(8)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_bot_library_item(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bot_library_items WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    pub fn append_bot_usage(&self, ev: &BotUsageEventRecord) -> StorageResult<i64> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_usage_events (bot_id, model, source, input_tokens, output_tokens, ts_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                ev.bot_id,
                ev.model,
                ev.source,
                ev.input_tokens,
                ev.output_tokens,
                ev.ts_ms,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_bot_usage(&self, bot_id: &str, limit: u32) -> StorageResult<Vec<BotUsageEventRecord>> {
        let conn = self.lock()?;
        let lim = i64::from(limit.clamp(1, 500));
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, model, source, input_tokens, output_tokens, ts_ms
             FROM bot_usage_events
             WHERE bot_id = ?1
             ORDER BY ts_ms DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![bot_id, lim], |r| {
            Ok(BotUsageEventRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                model: r.get(2)?,
                source: r.get(3)?,
                input_tokens: r.get(4)?,
                output_tokens: r.get(5)?,
                ts_ms: r.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn upsert_installed_marketplace_plugin(
        &self,
        rec: &InstalledMarketplacePluginRecord,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO installed_marketplace_plugins (
                plugin_id, name, category, version, sha, source_url, description,
                skills_json, mcp_servers_json, connector_id, installed_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(plugin_id) DO UPDATE SET
                name = excluded.name,
                category = excluded.category,
                version = excluded.version,
                sha = excluded.sha,
                source_url = excluded.source_url,
                description = excluded.description,
                skills_json = excluded.skills_json,
                mcp_servers_json = excluded.mcp_servers_json,
                connector_id = excluded.connector_id,
                installed_at_ms = excluded.installed_at_ms",
            params![
                rec.plugin_id,
                rec.name,
                rec.category,
                rec.version,
                rec.sha,
                rec.source_url,
                rec.description,
                rec.skills_json,
                rec.mcp_servers_json,
                rec.connector_id,
                rec.installed_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_installed_marketplace_plugins(
        &self,
    ) -> StorageResult<Vec<InstalledMarketplacePluginRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT plugin_id, name, category, version, sha, source_url, description,
                    skills_json, mcp_servers_json, connector_id, installed_at_ms
             FROM installed_marketplace_plugins
             ORDER BY installed_at_ms DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(InstalledMarketplacePluginRecord {
                plugin_id: r.get(0)?,
                name: r.get(1)?,
                category: r.get(2)?,
                version: r.get(3)?,
                sha: r.get(4)?,
                source_url: r.get(5)?,
                description: r.get(6)?,
                skills_json: r.get(7)?,
                mcp_servers_json: r.get(8)?,
                connector_id: r.get(9)?,
                installed_at_ms: r.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_installed_marketplace_plugin(&self, plugin_id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute(
            "DELETE FROM installed_marketplace_plugins WHERE plugin_id = ?1",
            params![plugin_id],
        )?;
        Ok(n > 0)
    }

    pub fn get_bot_kv(&self, key: &str) -> StorageResult<Option<String>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT value_json FROM bot_kv_settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn put_bot_kv(&self, key: &str, value_json: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO bot_kv_settings (key, value_json, updated_at_ms)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at_ms = excluded.updated_at_ms",
            params![key, value_json, now],
        )?;
        Ok(())
    }

    pub fn delete_bot_kv(&self, key: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM bot_kv_settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    pub fn list_bot_kv_by_prefix(&self, prefix: &str) -> StorageResult<Vec<(String, String)>> {
        let conn = self.lock()?;
        let escaped = prefix
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("{escaped}%");
        let mut stmt = conn.prepare(
            "SELECT key, value_json FROM bot_kv_settings WHERE key LIKE ?1 ESCAPE '\\' ORDER BY key ASC",
        )?;
        let rows = stmt.query_map(params![pattern], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}
