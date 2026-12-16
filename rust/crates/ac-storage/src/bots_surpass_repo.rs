//! SQLite V6 persistence for Wave C-3 Surpass-GrokBot Ecosystem:
//! - Shared User Memory (`user_shared_memories` + `forgotten_memory_hashes`)
//! - Message Feedback learning (`bot_message_feedback`)
//! - Multi-Bot Group Chat (`bot_group_threads` + `bot_group_messages`) & Peer Messaging (`bot_peer_messages`)
//! - Custom Policy Rules (`bot_custom_rules`), Outbound Drafts (`bot_outbound_drafts`), Mediated Vault (`bot_vault_items`)
//! - Page Comment-to-Edit (`bot_page_comments`), On-Device Skills (`bot_skills`), and FTS5 offline search (`bot_messages_fts`)
//! - Extended Bot/Message/Schedule/Memory/Library V6 metadata accessors

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::repo::{StorageRepo, StorageResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BotSurpassMeta {
    pub is_primary: bool,
    pub allow_peer_messaging: bool,
    pub approval_mode: String,
    pub run_everything_until_ms: Option<i64>,
    pub drafts_enabled: bool,
    pub budget_daily_usd: f64,
    pub bubble_theme_color: bool,
    pub voice_locale: String,
    pub voice_rate: f64,
    pub hidden: bool,
    pub section_name: String,
    pub read_shared_memory: bool,
    pub workspace_path: String,
    pub workspace_name: String,
}

impl Default for BotSurpassMeta {
    fn default() -> Self {
        Self {
            is_primary: false,
            allow_peer_messaging: true,
            approval_mode: "auto_review".into(),
            run_everything_until_ms: None,
            drafts_enabled: true,
            budget_daily_usd: 0.0,
            bubble_theme_color: true,
            voice_locale: "vi-VN".into(),
            voice_rate: 1.0,
            hidden: false,
            section_name: String::new(),
            read_shared_memory: true,
            workspace_path: String::new(),
            workspace_name: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct BotMessageSurpassMeta {
    pub parent_msg_id: Option<String>,
    pub quote_text: String,
    pub reactions_json: String,
    pub attachments_json: String,
    pub rich_cards_json: String,
    pub trusted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct BotScheduleSurpassMeta {
    pub trigger_kind: String,
    pub trigger_spec_json: String,
    pub auto_delete_on_condition: bool,
    pub run_history_json: String,
    pub last_fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserSharedMemoryRecord {
    pub id: String,
    pub category: String,
    pub mem_key: String,
    pub content: String,
    pub locked: bool,
    pub origin: String,
    pub source_import: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotMessageFeedbackRecord {
    pub message_id: String,
    pub bot_id: String,
    pub rating: String,
    pub correction_note: String,
    pub learned_memory_id: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotGroupThreadRecord {
    pub id: String,
    pub title: String,
    pub member_bot_ids_json: String,
    pub coordinator_bot_id: Option<String>,
    pub allow_bot_to_bot: bool,
    pub max_bot_hops: i64,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotGroupMessageRecord {
    pub id: String,
    pub group_id: String,
    pub sender_kind: String,
    pub sender_id: String,
    pub sender_name: String,
    pub content: String,
    pub reply_to_id: Option<String>,
    pub mentions_json: String,
    pub attachments_json: String,
    pub reactions_json: String,
    pub trusted: bool,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotPeerMessageRecord {
    pub id: String,
    pub from_bot_id: String,
    pub to_bot_id: String,
    pub body: String,
    pub wake_target: bool,
    pub hop_count: i64,
    pub status: String,
    pub reply_body: String,
    pub created_at_ms: i64,
    pub delivered_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotCustomRuleRecord {
    pub id: String,
    pub bot_id: Option<String>,
    pub effect: String,
    pub natural_rule: String,
    pub tool_pattern: String,
    pub domain_pattern: String,
    pub enabled: bool,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotOutboundDraftRecord {
    pub id: String,
    pub bot_id: String,
    pub message_id: String,
    pub channel: String,
    pub connector_id: String,
    pub tool_name: String,
    pub recipient: String,
    pub subject: String,
    pub body: String,
    pub extra_json: String,
    pub status: String,
    pub created_at_ms: i64,
    pub sent_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotVaultItemRecord {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub hint: String,
    pub allowed_origin: String,
    pub placement_type: String,
    pub placement_header: String,
    pub keystore_ref: String,
    pub bot_scope_id: Option<String>,
    pub needs_biometric: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotPageCommentRecord {
    pub id: String,
    pub bot_id: String,
    pub page_id: String,
    pub element_selector: String,
    pub element_text: String,
    pub comment_text: String,
    pub status: String,
    pub created_at_ms: i64,
    pub resolved_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotSkillRecord {
    pub id: String,
    pub bot_id: Option<String>,
    pub slug: String,
    pub name: String,
    pub description: String,
    pub markdown: String,
    pub shared: bool,
    pub source: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotFtsHit {
    pub msg_id: String,
    pub bot_id: String,
    pub snippet: String,
    pub created_at_ms: i64,
    pub role: String,
}

impl StorageRepo {
    // ── Bot V6 Metadata ──────────────────────────────────────────────────

    pub fn get_bot_surpass_meta(&self, bot_id: &str) -> StorageResult<BotSurpassMeta> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT is_primary, allow_peer_messaging, approval_mode, run_everything_until_ms,
                        drafts_enabled, budget_daily_usd, bubble_theme_color, voice_locale,
                        voice_rate, hidden, section_name, read_shared_memory,
                        workspace_path, workspace_name
                 FROM bots WHERE id = ?1",
                params![bot_id],
                |r| {
                    Ok(BotSurpassMeta {
                        is_primary: r.get::<_, i64>(0)? != 0,
                        allow_peer_messaging: r.get::<_, i64>(1)? != 0,
                        approval_mode: r.get(2)?,
                        run_everything_until_ms: r.get(3)?,
                        drafts_enabled: r.get::<_, i64>(4)? != 0,
                        budget_daily_usd: r.get(5)?,
                        bubble_theme_color: r.get::<_, i64>(6)? != 0,
                        voice_locale: r.get(7)?,
                        voice_rate: r.get(8)?,
                        hidden: r.get::<_, i64>(9)? != 0,
                        section_name: r.get(10)?,
                        read_shared_memory: r.get::<_, i64>(11)? != 0,
                        workspace_path: r.get(12)?,
                        workspace_name: r.get(13)?,
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    }

    pub fn update_bot_surpass_meta(
        &self,
        bot_id: &str,
        meta: &BotSurpassMeta,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE bots SET
                is_primary = ?1,
                allow_peer_messaging = ?2,
                approval_mode = ?3,
                run_everything_until_ms = ?4,
                drafts_enabled = ?5,
                budget_daily_usd = ?6,
                bubble_theme_color = ?7,
                voice_locale = ?8,
                voice_rate = ?9,
                hidden = ?10,
                section_name = ?11,
                read_shared_memory = ?12,
                workspace_path = ?13,
                workspace_name = ?14,
                updated_at_ms = ?15
             WHERE id = ?16",
            params![
                i64::from(meta.is_primary),
                i64::from(meta.allow_peer_messaging),
                meta.approval_mode,
                meta.run_everything_until_ms,
                i64::from(meta.drafts_enabled),
                meta.budget_daily_usd,
                i64::from(meta.bubble_theme_color),
                meta.voice_locale,
                meta.voice_rate,
                i64::from(meta.hidden),
                meta.section_name,
                i64::from(meta.read_shared_memory),
                meta.workspace_path,
                meta.workspace_name,
                now,
                bot_id,
            ],
        )?;
        Ok(())
    }

    pub fn set_primary_bot(&self, bot_id: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        conn.execute("UPDATE bots SET is_primary = 0 WHERE is_primary != 0", [])?;
        conn.execute(
            "UPDATE bots SET is_primary = 1, is_starred = 1, updated_at_ms = ?1 WHERE id = ?2",
            params![now, bot_id],
        )?;
        Ok(())
    }

    // ── Message V6 Metadata + FTS5 Indexing ──────────────────────────────

    pub fn update_bot_message_surpass_meta(
        &self,
        msg_id: &str,
        meta: &BotMessageSurpassMeta,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE bot_messages SET
                parent_msg_id = ?1,
                quote_text = ?2,
                reactions_json = ?3,
                attachments_json = ?4,
                rich_cards_json = ?5,
                trusted = ?6
             WHERE id = ?7",
            params![
                meta.parent_msg_id,
                meta.quote_text,
                meta.reactions_json,
                meta.attachments_json,
                meta.rich_cards_json,
                i64::from(meta.trusted),
                msg_id,
            ],
        )?;
        Ok(())
    }

    pub fn get_bot_messages_surpass_meta_map(
        &self,
        bot_id: &str,
    ) -> StorageResult<std::collections::HashMap<String, BotMessageSurpassMeta>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, parent_msg_id, quote_text, reactions_json, attachments_json, rich_cards_json, trusted
             FROM bot_messages WHERE bot_id = ?1",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                BotMessageSurpassMeta {
                    parent_msg_id: r.get(1)?,
                    quote_text: r.get(2)?,
                    reactions_json: r.get(3)?,
                    attachments_json: r.get(4)?,
                    rich_cards_json: r.get(5)?,
                    trusted: r.get::<_, i64>(6)? != 0,
                },
            ))
        })?;
        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (id, m) = row?;
            map.insert(id, m);
        }
        Ok(map)
    }

    pub fn toggle_bot_message_reaction(
        &self,
        bot_id: &str,
        msg_id: &str,
        emoji: &str,
    ) -> StorageResult<Vec<String>> {
        let conn = self.lock()?;
        let current: String = conn
            .query_row(
                "SELECT reactions_json FROM bot_messages WHERE id = ?1 AND bot_id = ?2",
                params![msg_id, bot_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| "[]".into());
        let mut list: Vec<String> = serde_json::from_str(&current).unwrap_or_default();
        // Single-emoji replacement rule (matches GrokBot mobile):
        // - Tapping the SAME emoji toggles it off.
        // - Picking a DIFFERENT emoji replaces the previous reaction so only 1 emoji stays active.
        if list.iter().any(|e| e == emoji) {
            list.retain(|e| e != emoji);
        } else {
            list = vec![emoji.to_string()];
        }
        let next_json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
        conn.execute(
            "UPDATE bot_messages SET reactions_json = ?1 WHERE id = ?2 AND bot_id = ?3",
            params![next_json, msg_id, bot_id],
        )?;
        Ok(list)
    }

    pub fn add_bot_message_reaction(
        &self,
        bot_id: &str,
        msg_id: &str,
        emoji: &str,
    ) -> StorageResult<Vec<String>> {
        let conn = self.lock()?;
        let current: String = conn
            .query_row(
                "SELECT reactions_json FROM bot_messages WHERE id = ?1 AND bot_id = ?2",
                params![msg_id, bot_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| "[]".into());
        let mut list: Vec<String> = serde_json::from_str(&current).unwrap_or_default();
        if list.first().map(String::as_str) != Some(emoji) || list.len() != 1 {
            list = vec![emoji.to_string()];
            let next_json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
            conn.execute(
                "UPDATE bot_messages SET reactions_json = ?1 WHERE id = ?2 AND bot_id = ?3",
                params![next_json, msg_id, bot_id],
            )?;
        }
        Ok(list)
    }

    pub fn index_bot_message_fts(
        &self,
        msg_id: &str,
        bot_id: &str,
        content: &str,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM bot_messages_fts WHERE msg_id = ?1",
            params![msg_id],
        )?;
        conn.execute(
            "INSERT INTO bot_messages_fts (msg_id, bot_id, content) VALUES (?1, ?2, ?3)",
            params![msg_id, bot_id, content],
        )?;
        Ok(())
    }

    /// Instant offline SQLite FTS5 search across one Bot or ALL Bots (falls back to LIKE
    /// if the query contains FTS syntax characters).
    pub fn search_bot_messages_fts(
        &self,
        bot_id: Option<&str>,
        query: &str,
        limit: usize,
    ) -> StorageResult<Vec<BotFtsHit>> {
        let q_trim = query.trim();
        if q_trim.is_empty() {
            return Ok(Vec::new());
        }
        let conn = self.lock()?;
        let lim = (limit.clamp(1, 100)) as i64;
        // Build safe FTS5 token query: `"tok1"* "tok2"*`
        let fts_tokens: Vec<String> = q_trim
            .split_whitespace()
            .map(|t| t.replace('"', ""))
            .filter(|t| !t.is_empty())
            .map(|t| format!("\"{t}\"*"))
            .collect();
        let fts_query = fts_tokens.join(" ");

        let fts_res: Result<Vec<BotFtsHit>, rusqlite::Error> = if !fts_query.is_empty() {
            if let Some(bid) = bot_id {
                let mut stmt = conn.prepare(
                    "SELECT f.msg_id, f.bot_id, m.content, m.created_at_ms, m.role
                     FROM bot_messages_fts f
                     JOIN bot_messages m ON m.id = f.msg_id
                     WHERE f.bot_id = ?1 AND bot_messages_fts MATCH ?2
                     ORDER BY m.created_at_ms DESC LIMIT ?3",
                )?;
                let rows = stmt.query_map(params![bid, fts_query, lim], |r| {
                    Ok(BotFtsHit {
                        msg_id: r.get(0)?,
                        bot_id: r.get(1)?,
                        snippet: r.get(2)?,
                        created_at_ms: r.get(3)?,
                        role: r.get(4)?,
                    })
                })?;
                rows.collect()
            } else {
                let mut stmt = conn.prepare(
                    "SELECT f.msg_id, f.bot_id, m.content, m.created_at_ms, m.role
                     FROM bot_messages_fts f
                     JOIN bot_messages m ON m.id = f.msg_id
                     WHERE bot_messages_fts MATCH ?1
                     ORDER BY m.created_at_ms DESC LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![fts_query, lim], |r| {
                    Ok(BotFtsHit {
                        msg_id: r.get(0)?,
                        bot_id: r.get(1)?,
                        snippet: r.get(2)?,
                        created_at_ms: r.get(3)?,
                        role: r.get(4)?,
                    })
                })?;
                rows.collect()
            }
        } else {
            Ok(Vec::new())
        };

        if let Ok(hits) = fts_res {
            if !hits.is_empty() {
                return Ok(hits);
            }
        }

        // Fallback LIKE scan for messages inserted prior to V6 migration
        let pattern = format!("%{q_trim}%");
        if let Some(bid) = bot_id {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, content, created_at_ms, role
                 FROM bot_messages
                 WHERE bot_id = ?1 AND content LIKE ?2 COLLATE NOCASE
                 ORDER BY created_at_ms DESC LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![bid, pattern, lim], |r| {
                Ok(BotFtsHit {
                    msg_id: r.get(0)?,
                    bot_id: r.get(1)?,
                    snippet: r.get(2)?,
                    created_at_ms: r.get(3)?,
                    role: r.get(4)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, content, created_at_ms, role
                 FROM bot_messages
                 WHERE content LIKE ?1 COLLATE NOCASE
                 ORDER BY created_at_ms DESC LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, lim], |r| {
                Ok(BotFtsHit {
                    msg_id: r.get(0)?,
                    bot_id: r.get(1)?,
                    snippet: r.get(2)?,
                    created_at_ms: r.get(3)?,
                    role: r.get(4)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        }
    }

    // ── Bot Memory Edit & Lock ───────────────────────────────────────────

    pub fn update_bot_memory_content_and_lock(
        &self,
        bot_id: &str,
        memory_id: &str,
        topic: Option<&str>,
        content: Option<&str>,
        locked: Option<bool>,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        if let Some(t) = topic {
            conn.execute(
                "UPDATE bot_memories SET topic = ?1, updated_at_ms = ?2 WHERE id = ?3 AND bot_id = ?4",
                params![t, now, memory_id, bot_id],
            )?;
        }
        if let Some(c) = content {
            conn.execute(
                "UPDATE bot_memories SET content = ?1, updated_at_ms = ?2 WHERE id = ?3 AND bot_id = ?4",
                params![c, now, memory_id, bot_id],
            )?;
        }
        if let Some(lk) = locked {
            conn.execute(
                "UPDATE bot_memories SET locked = ?1, updated_at_ms = ?2 WHERE id = ?3 AND bot_id = ?4",
                params![i64::from(lk), now, memory_id, bot_id],
            )?;
        }
        Ok(())
    }

    pub fn get_bot_memory_locks(
        &self,
        bot_id: &str,
    ) -> StorageResult<std::collections::HashMap<String, bool>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT id, locked FROM bot_memories WHERE bot_id = ?1")?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0))
        })?;
        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (id, lk) = row?;
            map.insert(id, lk);
        }
        Ok(map)
    }

    // ── Schedule V6 Metadata (Triggers & 20-Run History) ─────────────────

    pub fn get_schedule_surpass_meta(
        &self,
        schedule_id: &str,
    ) -> StorageResult<BotScheduleSurpassMeta> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT trigger_kind, trigger_spec_json, auto_delete_on_condition, run_history_json, last_fingerprint
                 FROM bot_schedules WHERE id = ?1",
                params![schedule_id],
                |r| {
                    Ok(BotScheduleSurpassMeta {
                        trigger_kind: r.get(0)?,
                        trigger_spec_json: r.get(1)?,
                        auto_delete_on_condition: r.get::<_, i64>(2)? != 0,
                        run_history_json: r.get(3)?,
                        last_fingerprint: r.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_else(|| BotScheduleSurpassMeta {
            trigger_kind: "cron".into(),
            trigger_spec_json: "{}".into(),
            auto_delete_on_condition: false,
            run_history_json: "[]".into(),
            last_fingerprint: String::new(),
        }))
    }

    pub fn set_schedule_surpass_meta(
        &self,
        schedule_id: &str,
        meta: &BotScheduleSurpassMeta,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE bot_schedules SET
                trigger_kind = ?1,
                trigger_spec_json = ?2,
                auto_delete_on_condition = ?3,
                run_history_json = ?4,
                last_fingerprint = ?5
             WHERE id = ?6",
            params![
                meta.trigger_kind,
                meta.trigger_spec_json,
                i64::from(meta.auto_delete_on_condition),
                meta.run_history_json,
                meta.last_fingerprint,
                schedule_id,
            ],
        )?;
        Ok(())
    }

    // ── Library Pin ──────────────────────────────────────────────────────

    pub fn toggle_library_item_pin(&self, item_id: &str, pinned: bool) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE bot_library_items SET pinned = ?1 WHERE id = ?2",
            params![i64::from(pinned), item_id],
        )?;
        Ok(())
    }

    pub fn get_library_item_pins(
        &self,
        bot_id: &str,
    ) -> StorageResult<std::collections::HashMap<String, bool>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT id, pinned FROM bot_library_items WHERE bot_id = ?1")?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0))
        })?;
        let mut map = std::collections::HashMap::new();
        for row in rows {
            let (id, p) = row?;
            map.insert(id, p);
        }
        Ok(map)
    }

    // ── Shared User Memory & Forgotten Hashes ────────────────────────────

    pub fn upsert_user_shared_memory(&self, rec: &UserSharedMemoryRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO user_shared_memories (
                id, category, mem_key, content, locked, origin, source_import, created_at_ms, updated_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(id) DO UPDATE SET
                category = excluded.category,
                mem_key = excluded.mem_key,
                content = excluded.content,
                locked = excluded.locked,
                origin = excluded.origin,
                source_import = excluded.source_import,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.category,
                rec.mem_key,
                rec.content,
                i64::from(rec.locked),
                rec.origin,
                rec.source_import,
                rec.created_at_ms,
                rec.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_user_shared_memories(&self) -> StorageResult<Vec<UserSharedMemoryRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, category, mem_key, content, locked, origin, source_import, created_at_ms, updated_at_ms
             FROM user_shared_memories ORDER BY locked DESC, updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(UserSharedMemoryRecord {
                id: r.get(0)?,
                category: r.get(1)?,
                mem_key: r.get(2)?,
                content: r.get(3)?,
                locked: r.get::<_, i64>(4)? != 0,
                origin: r.get(5)?,
                source_import: r.get(6)?,
                created_at_ms: r.get(7)?,
                updated_at_ms: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn delete_user_shared_memory(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let existing_key: Option<String> = conn
            .query_row(
                "SELECT mem_key FROM user_shared_memories WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let deleted = conn.execute("DELETE FROM user_shared_memories WHERE id = ?1", params![id])?;
        if let Some(mk) = existing_key.filter(|k| !k.is_empty()) {
            let now = Utc::now().timestamp_millis();
            let _ = conn.execute(
                "INSERT OR REPLACE INTO forgotten_memory_hashes (mem_key, forgotten_at_ms) VALUES (?1, ?2)",
                params![mk, now],
            );
        }
        Ok(deleted > 0)
    }

    pub fn is_memory_key_forgotten(&self, mem_key: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let found: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM forgotten_memory_hashes WHERE mem_key = ?1",
                params![mem_key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    // ── Message Feedback ─────────────────────────────────────────────────

    pub fn upsert_bot_message_feedback(&self, rec: &BotMessageFeedbackRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_message_feedback (message_id, bot_id, rating, correction_note, learned_memory_id, created_at_ms)
             VALUES (?1,?2,?3,?4,?5,?6)
             ON CONFLICT(message_id) DO UPDATE SET
                rating = excluded.rating,
                correction_note = excluded.correction_note,
                learned_memory_id = excluded.learned_memory_id,
                created_at_ms = excluded.created_at_ms",
            params![
                rec.message_id,
                rec.bot_id,
                rec.rating,
                rec.correction_note,
                rec.learned_memory_id,
                rec.created_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_message_feedback(&self, bot_id: &str) -> StorageResult<Vec<BotMessageFeedbackRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT message_id, bot_id, rating, correction_note, learned_memory_id, created_at_ms
             FROM bot_message_feedback WHERE bot_id = ?1 ORDER BY created_at_ms DESC",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotMessageFeedbackRecord {
                message_id: r.get(0)?,
                bot_id: r.get(1)?,
                rating: r.get(2)?,
                correction_note: r.get(3)?,
                learned_memory_id: r.get(4)?,
                created_at_ms: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // ── Group Chat Threads & Messages ────────────────────────────────────

    pub fn upsert_bot_group_thread(&self, rec: &BotGroupThreadRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_group_threads (
                id, title, member_bot_ids_json, coordinator_bot_id, allow_bot_to_bot, max_bot_hops, created_at_ms, updated_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                member_bot_ids_json = excluded.member_bot_ids_json,
                coordinator_bot_id = excluded.coordinator_bot_id,
                allow_bot_to_bot = excluded.allow_bot_to_bot,
                max_bot_hops = excluded.max_bot_hops,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.title,
                rec.member_bot_ids_json,
                rec.coordinator_bot_id,
                i64::from(rec.allow_bot_to_bot),
                rec.max_bot_hops,
                rec.created_at_ms,
                rec.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn get_bot_group_thread(&self, group_id: &str) -> StorageResult<Option<BotGroupThreadRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT id, title, member_bot_ids_json, coordinator_bot_id, allow_bot_to_bot, max_bot_hops, created_at_ms, updated_at_ms
                 FROM bot_group_threads WHERE id = ?1",
                params![group_id],
                |r| {
                    Ok(BotGroupThreadRecord {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        member_bot_ids_json: r.get(2)?,
                        coordinator_bot_id: r.get(3)?,
                        allow_bot_to_bot: r.get::<_, i64>(4)? != 0,
                        max_bot_hops: r.get(5)?,
                        created_at_ms: r.get(6)?,
                        updated_at_ms: r.get(7)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_bot_group_threads(&self) -> StorageResult<Vec<BotGroupThreadRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, title, member_bot_ids_json, coordinator_bot_id, allow_bot_to_bot, max_bot_hops, created_at_ms, updated_at_ms
             FROM bot_group_threads ORDER BY updated_at_ms DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BotGroupThreadRecord {
                id: r.get(0)?,
                title: r.get(1)?,
                member_bot_ids_json: r.get(2)?,
                coordinator_bot_id: r.get(3)?,
                allow_bot_to_bot: r.get::<_, i64>(4)? != 0,
                max_bot_hops: r.get(5)?,
                created_at_ms: r.get(6)?,
                updated_at_ms: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn delete_bot_group_thread(&self, group_id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM bot_group_threads WHERE id = ?1", params![group_id])? > 0)
    }

    pub fn insert_bot_group_message(&self, rec: &BotGroupMessageRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        let att_json = if rec.attachments_json.trim().is_empty() {
            "[]"
        } else {
            rec.attachments_json.as_str()
        };
        let react_json = if rec.reactions_json.trim().is_empty() {
            "[]"
        } else {
            rec.reactions_json.as_str()
        };
        conn.execute(
            "INSERT INTO bot_group_messages (
                id, group_id, sender_kind, sender_id, sender_name, content, reply_to_id, mentions_json, attachments_json, reactions_json, trusted, created_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                rec.id,
                rec.group_id,
                rec.sender_kind,
                rec.sender_id,
                rec.sender_name,
                rec.content,
                rec.reply_to_id,
                rec.mentions_json,
                att_json,
                react_json,
                i64::from(rec.trusted),
                rec.created_at_ms,
            ],
        )?;
        let _ = conn.execute(
            "UPDATE bot_group_threads SET updated_at_ms = ?1 WHERE id = ?2",
            params![rec.created_at_ms, rec.group_id],
        );
        Ok(())
    }

    pub fn list_bot_group_messages(
        &self,
        group_id: &str,
        limit: usize,
    ) -> StorageResult<Vec<BotGroupMessageRecord>> {
        let conn = self.lock()?;
        let lim = (limit.clamp(1, 300)) as i64;
        let mut stmt = conn.prepare(
            "SELECT id, group_id, sender_kind, sender_id, sender_name, content, reply_to_id, mentions_json,
                    COALESCE(attachments_json, '[]'), COALESCE(reactions_json, '[]'), trusted, created_at_ms
             FROM bot_group_messages WHERE group_id = ?1 ORDER BY created_at_ms ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![group_id, lim], |r| {
            Ok(BotGroupMessageRecord {
                id: r.get(0)?,
                group_id: r.get(1)?,
                sender_kind: r.get(2)?,
                sender_id: r.get(3)?,
                sender_name: r.get(4)?,
                content: r.get(5)?,
                reply_to_id: r.get(6)?,
                mentions_json: r.get(7)?,
                attachments_json: r.get(8)?,
                reactions_json: r.get(9)?,
                trusted: r.get::<_, i64>(10)? != 0,
                created_at_ms: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn get_bot_group_message(&self, msg_id: &str) -> StorageResult<Option<BotGroupMessageRecord>> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT id, group_id, sender_kind, sender_id, sender_name, content, reply_to_id, mentions_json,
                    COALESCE(attachments_json, '[]'), COALESCE(reactions_json, '[]'), trusted, created_at_ms
             FROM bot_group_messages WHERE id = ?1",
            params![msg_id],
            |r| {
                Ok(BotGroupMessageRecord {
                    id: r.get(0)?,
                    group_id: r.get(1)?,
                    sender_kind: r.get(2)?,
                    sender_id: r.get(3)?,
                    sender_name: r.get(4)?,
                    content: r.get(5)?,
                    reply_to_id: r.get(6)?,
                    mentions_json: r.get(7)?,
                    attachments_json: r.get(8)?,
                    reactions_json: r.get(9)?,
                    trusted: r.get::<_, i64>(10)? != 0,
                    created_at_ms: r.get(11)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn update_bot_group_message_reactions(
        &self,
        msg_id: &str,
        reactions_json: &str,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE bot_group_messages SET reactions_json = ?2 WHERE id = ?1",
            params![msg_id, reactions_json],
        )?;
        Ok(())
    }

    // ── Peer Bot-to-Bot Mailbox ──────────────────────────────────────────

    pub fn upsert_bot_peer_message(&self, rec: &BotPeerMessageRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_peer_messages (
                id, from_bot_id, to_bot_id, body, wake_target, hop_count, status, reply_body, created_at_ms, delivered_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET
                status = excluded.status,
                reply_body = excluded.reply_body,
                delivered_at_ms = excluded.delivered_at_ms",
            params![
                rec.id,
                rec.from_bot_id,
                rec.to_bot_id,
                rec.body,
                i64::from(rec.wake_target),
                rec.hop_count,
                rec.status,
                rec.reply_body,
                rec.created_at_ms,
                rec.delivered_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_peer_messages(
        &self,
        bot_id: &str,
        limit: usize,
    ) -> StorageResult<Vec<BotPeerMessageRecord>> {
        let conn = self.lock()?;
        let lim = (limit.clamp(1, 100)) as i64;
        let mut stmt = conn.prepare(
            "SELECT id, from_bot_id, to_bot_id, body, wake_target, hop_count, status, reply_body, created_at_ms, delivered_at_ms
             FROM bot_peer_messages WHERE to_bot_id = ?1 OR from_bot_id = ?1
             ORDER BY created_at_ms DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![bot_id, lim], |r| {
            Ok(BotPeerMessageRecord {
                id: r.get(0)?,
                from_bot_id: r.get(1)?,
                to_bot_id: r.get(2)?,
                body: r.get(3)?,
                wake_target: r.get::<_, i64>(4)? != 0,
                hop_count: r.get(5)?,
                status: r.get(6)?,
                reply_body: r.get(7)?,
                created_at_ms: r.get(8)?,
                delivered_at_ms: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // ── Custom Policy Rules ──────────────────────────────────────────────

    pub fn upsert_bot_custom_rule(&self, rec: &BotCustomRuleRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_custom_rules (id, bot_id, effect, natural_rule, tool_pattern, domain_pattern, enabled, created_at_ms)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET
                effect = excluded.effect,
                natural_rule = excluded.natural_rule,
                tool_pattern = excluded.tool_pattern,
                domain_pattern = excluded.domain_pattern,
                enabled = excluded.enabled",
            params![
                rec.id,
                rec.bot_id,
                rec.effect,
                rec.natural_rule,
                rec.tool_pattern,
                rec.domain_pattern,
                i64::from(rec.enabled),
                rec.created_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_custom_rules(&self, bot_id: Option<&str>) -> StorageResult<Vec<BotCustomRuleRecord>> {
        let conn = self.lock()?;
        if let Some(bid) = bot_id {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, effect, natural_rule, tool_pattern, domain_pattern, enabled, created_at_ms
                 FROM bot_custom_rules WHERE bot_id IS NULL OR bot_id = ?1 ORDER BY created_at_ms DESC",
            )?;
            let rows = stmt.query_map(params![bid], |r| {
                Ok(BotCustomRuleRecord {
                    id: r.get(0)?,
                    bot_id: r.get(1)?,
                    effect: r.get(2)?,
                    natural_rule: r.get(3)?,
                    tool_pattern: r.get(4)?,
                    domain_pattern: r.get(5)?,
                    enabled: r.get::<_, i64>(6)? != 0,
                    created_at_ms: r.get(7)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, effect, natural_rule, tool_pattern, domain_pattern, enabled, created_at_ms
                 FROM bot_custom_rules ORDER BY created_at_ms DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(BotCustomRuleRecord {
                    id: r.get(0)?,
                    bot_id: r.get(1)?,
                    effect: r.get(2)?,
                    natural_rule: r.get(3)?,
                    tool_pattern: r.get(4)?,
                    domain_pattern: r.get(5)?,
                    enabled: r.get::<_, i64>(6)? != 0,
                    created_at_ms: r.get(7)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        }
    }

    pub fn delete_bot_custom_rule(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM bot_custom_rules WHERE id = ?1", params![id])? > 0)
    }

    // ── Outbound Drafts (Draft-Before-Send Stack) ────────────────────────

    pub fn upsert_bot_outbound_draft(&self, rec: &BotOutboundDraftRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_outbound_drafts (
                id, bot_id, message_id, channel, connector_id, tool_name, recipient, subject, body, extra_json, status, created_at_ms, sent_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET
                recipient = excluded.recipient,
                subject = excluded.subject,
                body = excluded.body,
                extra_json = excluded.extra_json,
                status = excluded.status,
                sent_at_ms = excluded.sent_at_ms",
            params![
                rec.id,
                rec.bot_id,
                rec.message_id,
                rec.channel,
                rec.connector_id,
                rec.tool_name,
                rec.recipient,
                rec.subject,
                rec.body,
                rec.extra_json,
                rec.status,
                rec.created_at_ms,
                rec.sent_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn get_bot_outbound_draft(&self, id: &str) -> StorageResult<Option<BotOutboundDraftRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT id, bot_id, message_id, channel, connector_id, tool_name, recipient, subject, body, extra_json, status, created_at_ms, sent_at_ms
                 FROM bot_outbound_drafts WHERE id = ?1",
                params![id],
                |r| {
                    Ok(BotOutboundDraftRecord {
                        id: r.get(0)?,
                        bot_id: r.get(1)?,
                        message_id: r.get(2)?,
                        channel: r.get(3)?,
                        connector_id: r.get(4)?,
                        tool_name: r.get(5)?,
                        recipient: r.get(6)?,
                        subject: r.get(7)?,
                        body: r.get(8)?,
                        extra_json: r.get(9)?,
                        status: r.get(10)?,
                        created_at_ms: r.get(11)?,
                        sent_at_ms: r.get(12)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_bot_outbound_drafts(&self, bot_id: &str) -> StorageResult<Vec<BotOutboundDraftRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, message_id, channel, connector_id, tool_name, recipient, subject, body, extra_json, status, created_at_ms, sent_at_ms
             FROM bot_outbound_drafts WHERE bot_id = ?1 ORDER BY created_at_ms DESC LIMIT 50",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotOutboundDraftRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                message_id: r.get(2)?,
                channel: r.get(3)?,
                connector_id: r.get(4)?,
                tool_name: r.get(5)?,
                recipient: r.get(6)?,
                subject: r.get(7)?,
                body: r.get(8)?,
                extra_json: r.get(9)?,
                status: r.get(10)?,
                created_at_ms: r.get(11)?,
                sent_at_ms: r.get(12)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    // ── Mediated Secret Vault Metadata (Zero Plaintext in SQLite!) ───────

    pub fn upsert_bot_vault_item(&self, rec: &BotVaultItemRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_vault_items (
                id, label, kind, hint, allowed_origin, placement_type, placement_header, keystore_ref, bot_scope_id, needs_biometric, created_at_ms, updated_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
             ON CONFLICT(id) DO UPDATE SET
                label = excluded.label,
                kind = excluded.kind,
                hint = excluded.hint,
                allowed_origin = excluded.allowed_origin,
                placement_type = excluded.placement_type,
                placement_header = excluded.placement_header,
                keystore_ref = excluded.keystore_ref,
                bot_scope_id = excluded.bot_scope_id,
                needs_biometric = excluded.needs_biometric,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.label,
                rec.kind,
                rec.hint,
                rec.allowed_origin,
                rec.placement_type,
                rec.placement_header,
                rec.keystore_ref,
                rec.bot_scope_id,
                i64::from(rec.needs_biometric),
                rec.created_at_ms,
                rec.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_vault_items(&self, bot_id: Option<&str>) -> StorageResult<Vec<BotVaultItemRecord>> {
        let conn = self.lock()?;
        if let Some(bid) = bot_id {
            let mut stmt = conn.prepare(
                "SELECT id, label, kind, hint, allowed_origin, placement_type, placement_header, keystore_ref, bot_scope_id, needs_biometric, created_at_ms, updated_at_ms
                 FROM bot_vault_items WHERE bot_scope_id IS NULL OR bot_scope_id = ?1 ORDER BY updated_at_ms DESC",
            )?;
            let rows = stmt.query_map(params![bid], |r| {
                Ok(BotVaultItemRecord {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    kind: r.get(2)?,
                    hint: r.get(3)?,
                    allowed_origin: r.get(4)?,
                    placement_type: r.get(5)?,
                    placement_header: r.get(6)?,
                    keystore_ref: r.get(7)?,
                    bot_scope_id: r.get(8)?,
                    needs_biometric: r.get::<_, i64>(9)? != 0,
                    created_at_ms: r.get(10)?,
                    updated_at_ms: r.get(11)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, label, kind, hint, allowed_origin, placement_type, placement_header, keystore_ref, bot_scope_id, needs_biometric, created_at_ms, updated_at_ms
                 FROM bot_vault_items ORDER BY updated_at_ms DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(BotVaultItemRecord {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    kind: r.get(2)?,
                    hint: r.get(3)?,
                    allowed_origin: r.get(4)?,
                    placement_type: r.get(5)?,
                    placement_header: r.get(6)?,
                    keystore_ref: r.get(7)?,
                    bot_scope_id: r.get(8)?,
                    needs_biometric: r.get::<_, i64>(9)? != 0,
                    created_at_ms: r.get(10)?,
                    updated_at_ms: r.get(11)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        }
    }

    pub fn get_bot_vault_item_by_label(&self, label: &str) -> StorageResult<Option<BotVaultItemRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT id, label, kind, hint, allowed_origin, placement_type, placement_header, keystore_ref, bot_scope_id, needs_biometric, created_at_ms, updated_at_ms
                 FROM bot_vault_items WHERE lower(label) = lower(?1) OR id = ?1",
                params![label],
                |r| {
                    Ok(BotVaultItemRecord {
                        id: r.get(0)?,
                        label: r.get(1)?,
                        kind: r.get(2)?,
                        hint: r.get(3)?,
                        allowed_origin: r.get(4)?,
                        placement_type: r.get(5)?,
                        placement_header: r.get(6)?,
                        keystore_ref: r.get(7)?,
                        bot_scope_id: r.get(8)?,
                        needs_biometric: r.get::<_, i64>(9)? != 0,
                        created_at_ms: r.get(10)?,
                        updated_at_ms: r.get(11)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn delete_bot_vault_item(&self, id: &str) -> StorageResult<Option<String>> {
        let conn = self.lock()?;
        let ks_ref: Option<String> = conn
            .query_row(
                "SELECT keystore_ref FROM bot_vault_items WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        conn.execute("DELETE FROM bot_vault_items WHERE id = ?1", params![id])?;
        Ok(ks_ref)
    }

    pub fn delete_vault_items_for_bot(&self, bot_id: &str) -> StorageResult<Vec<String>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT keystore_ref FROM bot_vault_items WHERE bot_scope_id = ?1",
        )?;
        let refs: Vec<String> = stmt
            .query_map(params![bot_id], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        conn.execute(
            "DELETE FROM bot_vault_items WHERE bot_scope_id = ?1",
            params![bot_id],
        )?;
        Ok(refs)
    }

    // ── Page Comment-to-Edit ─────────────────────────────────────────────

    pub fn upsert_bot_page_comment(&self, rec: &BotPageCommentRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_page_comments (
                id, bot_id, page_id, element_selector, element_text, comment_text, status, created_at_ms, resolved_at_ms
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(id) DO UPDATE SET
                comment_text = excluded.comment_text,
                status = excluded.status,
                resolved_at_ms = excluded.resolved_at_ms",
            params![
                rec.id,
                rec.bot_id,
                rec.page_id,
                rec.element_selector,
                rec.element_text,
                rec.comment_text,
                rec.status,
                rec.created_at_ms,
                rec.resolved_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_page_comments(&self, bot_id: &str) -> StorageResult<Vec<BotPageCommentRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, bot_id, page_id, element_selector, element_text, comment_text, status, created_at_ms, resolved_at_ms
             FROM bot_page_comments WHERE bot_id = ?1 ORDER BY status ASC, created_at_ms DESC LIMIT 80",
        )?;
        let rows = stmt.query_map(params![bot_id], |r| {
            Ok(BotPageCommentRecord {
                id: r.get(0)?,
                bot_id: r.get(1)?,
                page_id: r.get(2)?,
                element_selector: r.get(3)?,
                element_text: r.get(4)?,
                comment_text: r.get(5)?,
                status: r.get(6)?,
                created_at_ms: r.get(7)?,
                resolved_at_ms: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn resolve_bot_page_comments(&self, bot_id: &str, ids: &[String]) -> StorageResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        for id in ids {
            conn.execute(
                "UPDATE bot_page_comments SET status = 'resolved', resolved_at_ms = ?1 WHERE id = ?2 AND bot_id = ?3",
                params![now, id, bot_id],
            )?;
        }
        Ok(())
    }

    pub fn delete_bot_page_comment(&self, bot_id: &str, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute(
            "DELETE FROM bot_page_comments WHERE id = ?1 AND bot_id = ?2",
            params![id, bot_id],
        )? > 0)
    }

    // ── On-Device Skills (SKILL.md + Teach-a-Task) ───────────────────────

    pub fn upsert_bot_skill(&self, rec: &BotSkillRecord) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO bot_skills (id, bot_id, slug, name, description, markdown, shared, source, created_at_ms, updated_at_ms)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
             ON CONFLICT(id) DO UPDATE SET
                slug = excluded.slug,
                name = excluded.name,
                description = excluded.description,
                markdown = excluded.markdown,
                shared = excluded.shared,
                source = excluded.source,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.bot_id,
                rec.slug,
                rec.name,
                rec.description,
                rec.markdown,
                i64::from(rec.shared),
                rec.source,
                rec.created_at_ms,
                rec.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn list_bot_skills(&self, bot_id: Option<&str>) -> StorageResult<Vec<BotSkillRecord>> {
        let conn = self.lock()?;
        if let Some(bid) = bot_id {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, slug, name, description, markdown, shared, source, created_at_ms, updated_at_ms
                 FROM bot_skills WHERE bot_id = ?1 OR shared = 1 ORDER BY updated_at_ms DESC",
            )?;
            let rows = stmt.query_map(params![bid], |r| {
                Ok(BotSkillRecord {
                    id: r.get(0)?,
                    bot_id: r.get(1)?,
                    slug: r.get(2)?,
                    name: r.get(3)?,
                    description: r.get(4)?,
                    markdown: r.get(5)?,
                    shared: r.get::<_, i64>(6)? != 0,
                    source: r.get(7)?,
                    created_at_ms: r.get(8)?,
                    updated_at_ms: r.get(9)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, bot_id, slug, name, description, markdown, shared, source, created_at_ms, updated_at_ms
                 FROM bot_skills ORDER BY updated_at_ms DESC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(BotSkillRecord {
                    id: r.get(0)?,
                    bot_id: r.get(1)?,
                    slug: r.get(2)?,
                    name: r.get(3)?,
                    description: r.get(4)?,
                    markdown: r.get(5)?,
                    shared: r.get::<_, i64>(6)? != 0,
                    source: r.get(7)?,
                    created_at_ms: r.get(8)?,
                    updated_at_ms: r.get(9)?,
                })
            })?;
            Ok(rows.collect::<Result<Vec<_>, _>>()?)
        }
    }

    pub fn delete_bot_skill(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM bot_skills WHERE id = ?1", params![id])? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bots_repo::{BotMessageRecord, BotRecord};
    use crate::repo::Storage;

    #[test]
    fn v6_schema_fts5_shared_memory_and_group_chat_roundtrip() {
        let storage = Storage::open_in_memory().expect("open memory db");
        let now = Utc::now().timestamp_millis();

        let bot = BotRecord {
            id: "bot_1".into(),
            bot_key: "alpha".into(),
            name: "Alpha".into(),
            description: "Test".into(),
            avatar_shape: "circle".into(),
            avatar_color: "#8B5CF6".into(),
            avatar_pose: "pose-1".into(),
            soul_markdown: "".into(),
            use_soul_reply_style: false,
            permanent_rules: "".into(),
            system_instructions: "".into(),
            briefing_markdown: "".into(),
            model_override: "".into(),
            connector_ids_json: "[]".into(),
            plugin_ids_json: "[]".into(),
            heartbeat_enabled: false,
            heartbeat_interval_mins: 60,
            active_from_hour: 0,
            active_to_hour: 24,
            daily_checkin_enabled: false,
            weekly_report_enabled: false,
            monthly_review_enabled: false,
            worker_cap: 2,
            paused_at_ms: None,
            primary_session_id: None,
            template_source: "".into(),
            last_message_preview: "".into(),
            last_message_at_ms: now,
            created_at_ms: now,
            updated_at_ms: now,
        };
        storage.upsert_bot(&bot).unwrap();
        storage.set_primary_bot("bot_1").unwrap();
        assert!(storage.get_bot_surpass_meta("bot_1").unwrap().is_primary);

        let msg = BotMessageRecord {
            id: "m1".into(),
            bot_id: "bot_1".into(),
            role: "assistant".into(),
            content: "Báo cáo doanh thu Shopee tháng 12 tăng trưởng 42%".into(),
            model_used: "gpt-5".into(),
            tool_chips_json: "[]".into(),
            created_at_ms: now,
        };
        storage.insert_bot_message(&msg).unwrap();
        storage
            .index_bot_message_fts(&msg.id, &msg.bot_id, &msg.content)
            .unwrap();
        let hits = storage
            .search_bot_messages_fts(None, "Shopee tăng trưởng", 10)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].msg_id, "m1");

        // Shared user memory + forgotten guard
        let shared = UserSharedMemoryRecord {
            id: "usm_1".into(),
            category: "Profile".into(),
            mem_key: "user.imported_abc".into(),
            content: "Sống tại TP.HCM".into(),
            locked: true,
            origin: "user_explicit".into(),
            source_import: "chatgpt".into(),
            created_at_ms: now,
            updated_at_ms: now,
        };
        storage.upsert_user_shared_memory(&shared).unwrap();
        assert_eq!(storage.list_user_shared_memories().unwrap().len(), 1);
        storage.delete_user_shared_memory("usm_1").unwrap();
        assert!(storage.is_memory_key_forgotten("user.imported_abc").unwrap());

        // Group chat
        let grp = BotGroupThreadRecord {
            id: "grp_1".into(),
            title: "War Room".into(),
            member_bot_ids_json: r#"["bot_1"]"#.into(),
            coordinator_bot_id: Some("bot_1".into()),
            allow_bot_to_bot: true,
            max_bot_hops: 20,
            created_at_ms: now,
            updated_at_ms: now,
        };
        storage.upsert_bot_group_thread(&grp).unwrap();
        assert_eq!(storage.list_bot_group_threads().unwrap().len(), 1);
    }
}
