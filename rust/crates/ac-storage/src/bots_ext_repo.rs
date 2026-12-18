//! SQLite V5 persistence extensions for KiroCrew 0.16.0 Wave C-2 Bots features:
//! Change Cards, Held Limits & Held Offers, Bot Teams, Dynamic Dashboards,
//! Worker Sessions & Fresh Start epochs, Per-Bot Hooks, Linked Channels,
//! Autonudge logs, Cron Lessons, Memory Origin & Usage time-window queries.

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::bots_repo::{BotMessageRecord, BotUsageEventRecord};
use crate::repo::{StorageRepo, StorageResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotExtMeta {
    pub avatar_image_url: String,
    pub is_starred: bool,
    pub starters_json: String,
    pub thread_epoch: i64,
    pub last_read_at_ms: i64,
    pub held_limits_json: String,
    pub autonudge_json: String,
    pub webhook_token: String,
    pub webhook_enabled: bool,
}

impl Default for BotExtMeta {
    fn default() -> Self {
        Self {
            avatar_image_url: String::new(),
            is_starred: false,
            starters_json: "[]".into(),
            thread_epoch: 1,
            last_read_at_ms: 0,
            held_limits_json: "{}".into(),
            autonudge_json: "{}".into(),
            webhook_token: String::new(),
            webhook_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotMessageExtRecord {
    pub base: BotMessageRecord,
    pub thread_epoch: i64,
    pub reasoning_text: String,
    pub tool_calls_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotChangeCardRecord {
    pub id: String,
    pub bot_id: String,
    pub message_id: String,
    pub kind: String,
    pub risk: String,
    pub title: String,
    pub summary: String,
    pub payload_json: String,
    pub undo_snapshot_json: String,
    pub status: String,
    pub created_at_ms: i64,
    pub resolved_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotHeldOfferRecord {
    pub id: String,
    pub bot_id: String,
    pub message_id: String,
    pub connector_id: String,
    pub tool_name: String,
    pub args_json: String,
    pub risk: String,
    pub reason: String,
    pub status: String,
    pub result_summary: String,
    pub created_at_ms: i64,
    pub resolved_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotTeamRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub color: String,
    pub emoji: String,
    pub member_bot_ids_json: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotDashboardRecord {
    pub bot_id: String,
    pub title: String,
    pub html_content: String,
    pub template_id: String,
    pub stale_reason: String,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotWorkerSessionRecord {
    pub id: String,
    pub bot_id: String,
    pub title: String,
    pub kind: String,
    pub status: String,
    pub prompt: String,
    pub summary: String,
    pub tokens_used: i64,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotHookRecord {
    pub id: String,
    pub bot_id: String,
    pub name: String,
    pub event: String,
    pub action_kind: String,
    pub action_config_json: String,
    pub enabled: bool,
    pub run_count: i64,
    pub last_status: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotLinkedChannelRecord {
    pub id: String,
    pub bot_id: String,
    pub connector_id: String,
    pub channel_label: String,
    pub routing_mode: String,
    pub filter_pattern: String,
    pub enabled: bool,
    pub last_message_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotAutonudgeLogRecord {
    pub id: String,
    pub bot_id: String,
    pub decision: String,
    pub reason: String,
    pub prompt_sent: String,
    pub ts_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotCronLessonRecord {
    pub id: String,
    pub bot_id: String,
    pub schedule_id: String,
    pub lesson_text: String,
    pub outcome: String,
    pub auto_pinned: bool,
    pub superseded_by: Option<String>,
    pub created_at_ms: i64,
}

impl StorageRepo {
    // ── Bot V5 extended metadata columns ─────────────────────────────────

    pub fn get_bot_ext_meta(&self, bot_id: &str) -> StorageResult<BotExtMeta> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT avatar_image_url, is_starred, starters_json, thread_epoch, last_read_at_ms,
                        held_limits_json, autonudge_json, webhook_token, webhook_enabled
                 FROM bots WHERE id = ?1",
                params![bot_id],
                |r| {
                    Ok(BotExtMeta {
                        avatar_image_url: r.get(0)?,
                        is_starred: r.get::<_, i64>(1)? != 0,
                        starters_json: r.get(2)?,
                        thread_epoch: r.get(3)?,
                        last_read_at_ms: r.get(4)?,
                        held_limits_json: r.get(5)?,
                        autonudge_json: r.get(6)?,
                        webhook_token: r.get(7)?,
                        webhook_enabled: r.get::<_, i64>(8)? != 0,
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    }

    pub fn update_bot_avatar(
        &self,
        bot_id: &str,
        shape: &str,
        color: &str,
        pose: &str,
        image_url: &str,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE bots SET avatar_shape = ?1, avatar_color = ?2, avatar_pose = ?3,
                             avatar_image_url = ?4, updated_at_ms = ?5 WHERE id = ?6",
            params![shape, color, pose, image_url, now, bot_id],
        )?;
        Ok(())
    }

    pub fn set_bot_starred(&self, bot_id: &str, starred: bool) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE bots SET is_starred = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![if starred { 1i64 } else { 0i64 }, now, bot_id],
        )?;
        Ok(())
    }

    pub fn update_bot_starters(&self, bot_id: &str, starters_json: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE bots SET starters_json = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![starters_json, now, bot_id],
        )?;
        Ok(())
    }

    pub fn bump_bot_thread_epoch(&self, bot_id: &str) -> StorageResult<i64> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        let current: i64 = conn
            .query_row(
                "SELECT thread_epoch FROM bots WHERE id = ?1",
                params![bot_id],
                |r| r.get(0),
            )
            .unwrap_or(1);
        let next = current.saturating_add(1);
        conn.execute(
            "UPDATE bots SET thread_epoch = ?1, last_message_preview = '', last_read_at_ms = ?2, updated_at_ms = ?2 WHERE id = ?3",
            params![next, now, bot_id],
        )?;
        Ok(next)
    }

    pub fn mark_bot_read(&self, bot_id: &str, ts_ms: i64) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE bots SET last_read_at_ms = ?1 WHERE id = ?2",
            params![ts_ms, bot_id],
        )?;
        Ok(())
    }

    pub fn update_bot_held_limits(&self, bot_id: &str, held_limits_json: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE bots SET held_limits_json = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![held_limits_json, now, bot_id],
        )?;
        Ok(())
    }

    pub fn update_bot_autonudge(&self, bot_id: &str, autonudge_json: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE bots SET autonudge_json = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![autonudge_json, now, bot_id],
        )?;
        Ok(())
    }

    pub fn update_bot_webhook(
        &self,
        bot_id: &str,
        webhook_token: &str,
        webhook_enabled: bool,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE bots SET webhook_token = ?1, webhook_enabled = ?2, updated_at_ms = ?3 WHERE id = ?4",
            params![
                webhook_token,
                if webhook_enabled { 1i64 } else { 0i64 },
                now,
                bot_id
            ],
        )?;
        Ok(())
    }

    // ── Extended Messages (thread_epoch, reasoning, tool_calls) ──────────

    pub fn insert_bot_message_ext(&self, msg: &BotMessageExtRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_messages (
                id, bot_id, role, content, model_used, tool_chips_json, created_at_ms,
                thread_epoch, reasoning_text, tool_calls_json
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                msg.base.id,
                msg.base.bot_id,
                msg.base.role,
                msg.base.content,
                msg.base.model_used,
                msg.base.tool_chips_json,
                msg.base.created_at_ms,
                msg.thread_epoch,
                msg.reasoning_text,
                msg.tool_calls_json,
            ],
        )?;
        let preview: String = msg
            .base
            .content
            .replace('\n', " ")
            .chars()
            .take(140)
            .collect();
        conn.execute(
            "UPDATE bots SET last_message_preview = ?1, last_message_at_ms = ?2, updated_at_ms = ?2 WHERE id = ?3",
            params![preview, msg.base.created_at_ms, msg.base.bot_id],
        )?;
        Ok(())
    }

    pub fn list_bot_messages_ext(
        &self,
        bot_id: &str,
        thread_epoch: i64,
        limit: u32,
    ) -> StorageResult<Vec<BotMessageExtRecord>> {
        let conn = self.lock()?;
        let lim = i64::from(limit.clamp(1, 500));
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, role, content, model_used, tool_chips_json, created_at_ms,
                    thread_epoch, reasoning_text, tool_calls_json
             FROM (
                 SELECT id, bot_id, role, content, model_used, tool_chips_json, created_at_ms,
                        thread_epoch, reasoning_text, tool_calls_json
                 FROM bot_messages
                 WHERE bot_id = ?1 AND thread_epoch = ?2
                 ORDER BY created_at_ms DESC
                 LIMIT ?3
             )
             ORDER BY created_at_ms ASC",
        )?;
        let rows = stmt.query_map(params![bot_id, thread_epoch, lim], |r| {
            Ok(BotMessageExtRecord {
                base: BotMessageRecord {
                    id: r.get(0)?,
                    bot_id: r.get(1)?,
                    role: r.get(2)?,
                    content: r.get(3)?,
                    model_used: r.get(4)?,
                    tool_chips_json: r.get(5)?,
                    created_at_ms: r.get(6)?,
                },
                thread_epoch: r.get(7)?,
                reasoning_text: r.get(8)?,
                tool_calls_json: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // ── Memory Origin & Schedule failure tracking ────────────────────────

    pub fn set_bot_memory_origin(&self, memory_id: &str, origin: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE bot_memories SET origin = ?1 WHERE id = ?2",
            params![origin, memory_id],
        )?;
        Ok(())
    }

    pub fn get_bot_memory_origins(&self, bot_id: &str) -> StorageResult<std::collections::HashMap<String, String>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT id, origin FROM bot_memories WHERE bot_id = ?1")?;
        let rows = stmt.query_map(params![bot_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (id, origin) = row?;
            map.insert(id, origin);
        }
        Ok(map)
    }

    pub fn get_schedule_failure_meta(&self, schedule_id: &str) -> StorageResult<(i64, i64)> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT auto_pause_after_failures, consecutive_failures FROM bot_schedules WHERE id = ?1",
                params![schedule_id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()?;
        Ok(row.unwrap_or((3, 0)))
    }

    pub fn set_schedule_failure_meta(
        &self,
        schedule_id: &str,
        auto_pause_after_failures: i64,
        consecutive_failures: i64,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE bot_schedules SET auto_pause_after_failures = ?1, consecutive_failures = ?2 WHERE id = ?3",
            params![auto_pause_after_failures, consecutive_failures, schedule_id],
        )?;
        Ok(())
    }

    pub fn list_bot_usage_since(
        &self,
        bot_id: &str,
        since_ms: i64,
        limit: u32,
    ) -> StorageResult<Vec<BotUsageEventRecord>> {
        let conn = self.lock()?;
        let lim = i64::from(limit.clamp(1, 2000));
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, model, source, input_tokens, output_tokens, ts_ms
             FROM bot_usage_events
             WHERE bot_id = ?1 AND ts_ms >= ?2
             ORDER BY ts_ms DESC
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![bot_id, since_ms, lim], |r| {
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

    // ── Change Cards (#2) ────────────────────────────────────────────────

    pub fn upsert_bot_change_card(&self, card: &BotChangeCardRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_change_cards (
                id, bot_id, message_id, kind, risk, title, summary, payload_json,
                undo_snapshot_json, status, created_at_ms, resolved_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                undo_snapshot_json = excluded.undo_snapshot_json,
                status = excluded.status,
                resolved_at_ms = excluded.resolved_at_ms",
            params![
                card.id,
                card.bot_id,
                card.message_id,
                card.kind,
                card.risk,
                card.title,
                card.summary,
                card.payload_json,
                card.undo_snapshot_json,
                card.status,
                card.created_at_ms,
                card.resolved_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_change_cards(&self, bot_id: &str) -> StorageResult<Vec<BotChangeCardRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, message_id, kind, risk, title, summary, payload_json,
                    undo_snapshot_json, status, created_at_ms, resolved_at_ms
             FROM bot_change_cards WHERE bot_id = ?1 ORDER BY created_at_ms DESC LIMIT 100",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotChangeCardRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                message_id: r.get(2)?,
                kind: r.get(3)?,
                risk: r.get(4)?,
                title: r.get(5)?,
                summary: r.get(6)?,
                payload_json: r.get(7)?,
                undo_snapshot_json: r.get(8)?,
                status: r.get(9)?,
                created_at_ms: r.get(10)?,
                resolved_at_ms: r.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_bot_change_card(&self, id: &str) -> StorageResult<Option<BotChangeCardRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, bot_id, message_id, kind, risk, title, summary, payload_json,
                    undo_snapshot_json, status, created_at_ms, resolved_at_ms
             FROM bot_change_cards WHERE id = ?1",
            params![id],
            |r| {
                Ok(BotChangeCardRecord {
                    id: r.get(0)?,
                    bot_id: r.get(1)?,
                    message_id: r.get(2)?,
                    kind: r.get(3)?,
                    risk: r.get(4)?,
                    title: r.get(5)?,
                    summary: r.get(6)?,
                    payload_json: r.get(7)?,
                    undo_snapshot_json: r.get(8)?,
                    status: r.get(9)?,
                    created_at_ms: r.get(10)?,
                    resolved_at_ms: r.get(11)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    // ── Held Offers (#11) ────────────────────────────────────────────────

    pub fn upsert_bot_held_offer(&self, offer: &BotHeldOfferRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_held_offers (
                id, bot_id, message_id, connector_id, tool_name, args_json, risk, reason,
                status, result_summary, created_at_ms, resolved_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                status = excluded.status,
                result_summary = excluded.result_summary,
                resolved_at_ms = excluded.resolved_at_ms",
            params![
                offer.id,
                offer.bot_id,
                offer.message_id,
                offer.connector_id,
                offer.tool_name,
                offer.args_json,
                offer.risk,
                offer.reason,
                offer.status,
                offer.result_summary,
                offer.created_at_ms,
                offer.resolved_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_held_offers(&self, bot_id: &str) -> StorageResult<Vec<BotHeldOfferRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, message_id, connector_id, tool_name, args_json, risk, reason,
                    status, result_summary, created_at_ms, resolved_at_ms
             FROM bot_held_offers WHERE bot_id = ?1 ORDER BY created_at_ms DESC LIMIT 100",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotHeldOfferRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                message_id: r.get(2)?,
                connector_id: r.get(3)?,
                tool_name: r.get(4)?,
                args_json: r.get(5)?,
                risk: r.get(6)?,
                reason: r.get(7)?,
                status: r.get(8)?,
                result_summary: r.get(9)?,
                created_at_ms: r.get(10)?,
                resolved_at_ms: r.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_bot_held_offer(&self, id: &str) -> StorageResult<Option<BotHeldOfferRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, bot_id, message_id, connector_id, tool_name, args_json, risk, reason,
                    status, result_summary, created_at_ms, resolved_at_ms
             FROM bot_held_offers WHERE id = ?1",
            params![id],
            |r| {
                Ok(BotHeldOfferRecord {
                    id: r.get(0)?,
                    bot_id: r.get(1)?,
                    message_id: r.get(2)?,
                    connector_id: r.get(3)?,
                    tool_name: r.get(4)?,
                    args_json: r.get(5)?,
                    risk: r.get(6)?,
                    reason: r.get(7)?,
                    status: r.get(8)?,
                    result_summary: r.get(9)?,
                    created_at_ms: r.get(10)?,
                    resolved_at_ms: r.get(11)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    // ── Bot Teams (#4) ───────────────────────────────────────────────────

    pub fn upsert_bot_team(&self, team: &BotTeamRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_teams (id, name, description, color, emoji, member_bot_ids_json, created_at_ms, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                color = excluded.color,
                emoji = excluded.emoji,
                member_bot_ids_json = excluded.member_bot_ids_json,
                updated_at_ms = excluded.updated_at_ms",
            params![
                team.id,
                team.name,
                team.description,
                team.color,
                team.emoji,
                team.member_bot_ids_json,
                team.created_at_ms,
                team.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_teams(&self) -> StorageResult<Vec<BotTeamRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, description, color, emoji, member_bot_ids_json, created_at_ms, updated_at_ms
             FROM bot_teams ORDER BY updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BotTeamRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                color: r.get(3)?,
                emoji: r.get(4)?,
                member_bot_ids_json: r.get(5)?,
                created_at_ms: r.get(6)?,
                updated_at_ms: r.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_bot_team(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bot_teams WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    // ── Bot Dynamic Dashboard (#5) ───────────────────────────────────────

    pub fn upsert_bot_dashboard(&self, dash: &BotDashboardRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_dashboards (bot_id, title, html_content, template_id, stale_reason, updated_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(bot_id) DO UPDATE SET
                title = excluded.title,
                html_content = excluded.html_content,
                template_id = excluded.template_id,
                stale_reason = excluded.stale_reason,
                updated_at_ms = excluded.updated_at_ms",
            params![
                dash.bot_id,
                dash.title,
                dash.html_content,
                dash.template_id,
                dash.stale_reason,
                dash.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn get_bot_dashboard(&self, bot_id: &str) -> StorageResult<Option<BotDashboardRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT bot_id, title, html_content, template_id, stale_reason, updated_at_ms
             FROM bot_dashboards WHERE bot_id = ?1",
            params![bot_id],
            |r| {
                Ok(BotDashboardRecord {
                    bot_id: r.get(0)?,
                    title: r.get(1)?,
                    html_content: r.get(2)?,
                    template_id: r.get(3)?,
                    stale_reason: r.get(4)?,
                    updated_at_ms: r.get(5)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn mark_bot_dashboard_stale(&self, bot_id: &str, reason: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE bot_dashboards SET stale_reason = ?1 WHERE bot_id = ?2",
            params![reason, bot_id],
        )?;
        Ok(())
    }

    // ── Worker Sessions (#6) ─────────────────────────────────────────────

    pub fn upsert_bot_worker_session(&self, sess: &BotWorkerSessionRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_worker_sessions (
                id, bot_id, title, kind, status, prompt, summary, tokens_used, started_at_ms, ended_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                status = excluded.status,
                summary = excluded.summary,
                tokens_used = excluded.tokens_used,
                ended_at_ms = excluded.ended_at_ms",
            params![
                sess.id,
                sess.bot_id,
                sess.title,
                sess.kind,
                sess.status,
                sess.prompt,
                sess.summary,
                sess.tokens_used,
                sess.started_at_ms,
                sess.ended_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_worker_sessions(&self, bot_id: &str, limit: u32) -> StorageResult<Vec<BotWorkerSessionRecord>> {
        let conn = self.lock()?;
        let lim = i64::from(limit.clamp(1, 200));
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, title, kind, status, prompt, summary, tokens_used, started_at_ms, ended_at_ms
             FROM bot_worker_sessions WHERE bot_id = ?1 ORDER BY started_at_ms DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![bot_id, lim], |r| {
            Ok(BotWorkerSessionRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                title: r.get(2)?,
                kind: r.get(3)?,
                status: r.get(4)?,
                prompt: r.get(5)?,
                summary: r.get(6)?,
                tokens_used: r.get(7)?,
                started_at_ms: r.get(8)?,
                ended_at_ms: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn count_running_bot_workers(&self, bot_id: &str) -> StorageResult<i64> {
        let conn = self.lock()?;
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM bot_worker_sessions WHERE bot_id = ?1 AND status = 'running'",
            params![bot_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    // ── Per-Bot Hooks (#7) ───────────────────────────────────────────────

    pub fn upsert_bot_hook(&self, hook: &BotHookRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_hooks (
                id, bot_id, name, event, action_kind, action_config_json, enabled,
                run_count, last_status, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                event = excluded.event,
                action_kind = excluded.action_kind,
                action_config_json = excluded.action_config_json,
                enabled = excluded.enabled,
                run_count = excluded.run_count,
                last_status = excluded.last_status,
                updated_at_ms = excluded.updated_at_ms",
            params![
                hook.id,
                hook.bot_id,
                hook.name,
                hook.event,
                hook.action_kind,
                hook.action_config_json,
                if hook.enabled { 1i64 } else { 0i64 },
                hook.run_count,
                hook.last_status,
                hook.created_at_ms,
                hook.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_hooks(&self, bot_id: Option<&str>) -> StorageResult<Vec<BotHookRecord>> {
        let conn = self.lock()?;
        let map_row = |r: &rusqlite::Row<'_>| {
            Ok(BotHookRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                name: r.get(2)?,
                event: r.get(3)?,
                action_kind: r.get(4)?,
                action_config_json: r.get(5)?,
                enabled: r.get::<_, i64>(6)? != 0,
                run_count: r.get(7)?,
                last_status: r.get(8)?,
                created_at_ms: r.get(9)?,
                updated_at_ms: r.get(10)?,
            })
        };
        let mut out = Vec::new();
        if let Some(bid) = bot_id {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, name, event, action_kind, action_config_json, enabled,
                        run_count, last_status, created_at_ms, updated_at_ms
                 FROM bot_hooks WHERE bot_id = ?1 ORDER BY updated_at_ms DESC",
            )?;
            for r in stmt.query_map(params![bid], map_row)? {
                out.push(r?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, name, event, action_kind, action_config_json, enabled,
                        run_count, last_status, created_at_ms, updated_at_ms
                 FROM bot_hooks ORDER BY updated_at_ms DESC",
            )?;
            for r in stmt.query_map([], map_row)? {
                out.push(r?);
            }
        }
        Ok(out)
    }

    pub fn delete_bot_hook(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bot_hooks WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    // ── Bot Linked Channels (#7) ─────────────────────────────────────────

    pub fn upsert_bot_linked_channel(&self, ch: &BotLinkedChannelRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_linked_channels (
                id, bot_id, connector_id, channel_label, routing_mode, filter_pattern,
                enabled, last_message_at_ms, created_at_ms, updated_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                connector_id = excluded.connector_id,
                channel_label = excluded.channel_label,
                routing_mode = excluded.routing_mode,
                filter_pattern = excluded.filter_pattern,
                enabled = excluded.enabled,
                last_message_at_ms = excluded.last_message_at_ms,
                updated_at_ms = excluded.updated_at_ms",
            params![
                ch.id,
                ch.bot_id,
                ch.connector_id,
                ch.channel_label,
                ch.routing_mode,
                ch.filter_pattern,
                if ch.enabled { 1i64 } else { 0i64 },
                ch.last_message_at_ms,
                ch.created_at_ms,
                ch.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_linked_channels(&self, bot_id: Option<&str>) -> StorageResult<Vec<BotLinkedChannelRecord>> {
        let conn = self.lock()?;
        let map_row = |r: &rusqlite::Row<'_>| {
            Ok(BotLinkedChannelRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                connector_id: r.get(2)?,
                channel_label: r.get(3)?,
                routing_mode: r.get(4)?,
                filter_pattern: r.get(5)?,
                enabled: r.get::<_, i64>(6)? != 0,
                last_message_at_ms: r.get(7)?,
                created_at_ms: r.get(8)?,
                updated_at_ms: r.get(9)?,
            })
        };
        let mut out = Vec::new();
        if let Some(bid) = bot_id {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, connector_id, channel_label, routing_mode, filter_pattern,
                        enabled, last_message_at_ms, created_at_ms, updated_at_ms
                 FROM bot_linked_channels WHERE bot_id = ?1 ORDER BY updated_at_ms DESC",
            )?;
            for r in stmt.query_map(params![bid], map_row)? {
                out.push(r?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, connector_id, channel_label, routing_mode, filter_pattern,
                        enabled, last_message_at_ms, created_at_ms, updated_at_ms
                 FROM bot_linked_channels ORDER BY updated_at_ms DESC",
            )?;
            for r in stmt.query_map([], map_row)? {
                out.push(r?);
            }
        }
        Ok(out)
    }

    pub fn delete_bot_linked_channel(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bot_linked_channels WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    // ── Autonudge Logs (#12) ─────────────────────────────────────────────

    pub fn append_bot_autonudge_log(&self, log: &BotAutonudgeLogRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_autonudge_logs (id, bot_id, decision, reason, prompt_sent, ts_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![log.id, log.bot_id, log.decision, log.reason, log.prompt_sent, log.ts_ms],
        )?;
        Ok(())
    }

    pub fn list_bot_autonudge_logs(&self, bot_id: &str, limit: u32) -> StorageResult<Vec<BotAutonudgeLogRecord>> {
        let conn = self.lock()?;
        let lim = i64::from(limit.clamp(1, 100));
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, decision, reason, prompt_sent, ts_ms
             FROM bot_autonudge_logs WHERE bot_id = ?1 ORDER BY ts_ms DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![bot_id, lim], |r| {
            Ok(BotAutonudgeLogRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                decision: r.get(2)?,
                reason: r.get(3)?,
                prompt_sent: r.get(4)?,
                ts_ms: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // ── Cron Lessons (#13) ───────────────────────────────────────────────

    pub fn upsert_bot_cron_lesson(&self, lesson: &BotCronLessonRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_cron_lessons (
                id, bot_id, schedule_id, lesson_text, outcome, auto_pinned, superseded_by, created_at_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                auto_pinned = excluded.auto_pinned,
                superseded_by = excluded.superseded_by",
            params![
                lesson.id,
                lesson.bot_id,
                lesson.schedule_id,
                lesson.lesson_text,
                lesson.outcome,
                if lesson.auto_pinned { 1i64 } else { 0i64 },
                lesson.superseded_by,
                lesson.created_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_cron_lessons(&self, bot_id: &str) -> StorageResult<Vec<BotCronLessonRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, schedule_id, lesson_text, outcome, auto_pinned, superseded_by, created_at_ms
             FROM bot_cron_lessons WHERE bot_id = ?1 ORDER BY auto_pinned DESC, created_at_ms DESC LIMIT 50",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotCronLessonRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                schedule_id: r.get(2)?,
                lesson_text: r.get(3)?,
                outcome: r.get(4)?,
                auto_pinned: r.get::<_, i64>(5)? != 0,
                superseded_by: r.get(6)?,
                created_at_ms: r.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_bot_cron_lesson(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let n = conn.execute("DELETE FROM bot_cron_lessons WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }
}
