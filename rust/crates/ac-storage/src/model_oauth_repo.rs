//! SQLite persistence repository for Model OAuth connections and Quota Tracker (Migration V7).
//!
//! Security boundary: NO OAuth tokens, refresh tokens, cookies, DPoP keys, or client secrets
//! are ever stored in these tables — only non-secret account metadata and `credential_ref`
//! pointers resolved through Android Keystore + zeroized `SecretStore`.

use std::collections::BTreeMap;

use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::repo::{StorageRepo, StorageResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelOAuthConnectionRecord {
    pub id: String,
    pub provider_id: String,
    pub auth_type: String,
    pub display_name: String,
    pub email: String,
    pub account_id: String,
    pub plan: String,
    pub credential_ref: String,
    pub metadata_json: String,
    pub is_active: bool,
    pub priority: i64,
    pub test_status: String,
    pub last_error: String,
    pub last_error_code: String,
    pub last_error_type: String,
    pub last_error_at_ms: Option<i64>,
    pub expires_at_ms: Option<i64>,
    pub last_tested_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelOAuthQuotaCacheRecord {
    pub connection_id: String,
    pub provider_id: String,
    pub plan: String,
    pub payload_json: String,
    pub message: String,
    pub fetched_at_ms: i64,
    pub next_allowed_at_ms: i64,
    pub error_message: String,
}

const CONN_SELECT_COLS: &str = "id, provider_id, auth_type, display_name, email, account_id, plan,
    credential_ref, metadata_json, is_active, priority, test_status, last_error, last_error_code,
    last_error_type, last_error_at_ms, expires_at_ms, last_tested_at_ms, created_at_ms, updated_at_ms";

fn map_conn_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ModelOAuthConnectionRecord> {
    Ok(ModelOAuthConnectionRecord {
        id: r.get(0)?,
        provider_id: r.get(1)?,
        auth_type: r.get(2)?,
        display_name: r.get(3)?,
        email: r.get(4)?,
        account_id: r.get(5)?,
        plan: r.get(6)?,
        credential_ref: r.get(7)?,
        metadata_json: r.get(8)?,
        is_active: r.get::<_, i64>(9)? != 0,
        priority: r.get(10)?,
        test_status: r.get(11)?,
        last_error: r.get(12)?,
        last_error_code: r.get(13)?,
        last_error_type: r.get(14)?,
        last_error_at_ms: r.get(15)?,
        expires_at_ms: r.get(16)?,
        last_tested_at_ms: r.get(17)?,
        created_at_ms: r.get(18)?,
        updated_at_ms: r.get(19)?,
    })
}

fn map_quota_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ModelOAuthQuotaCacheRecord> {
    Ok(ModelOAuthQuotaCacheRecord {
        connection_id: r.get(0)?,
        provider_id: r.get(1)?,
        plan: r.get(2)?,
        payload_json: r.get(3)?,
        message: r.get(4)?,
        fetched_at_ms: r.get(5)?,
        next_allowed_at_ms: r.get(6)?,
        error_message: r.get(7)?,
    })
}

impl StorageRepo {
    pub fn list_model_oauth_connections(
        &self,
        provider_id: Option<&str>,
    ) -> StorageResult<Vec<ModelOAuthConnectionRecord>> {
        let conn = self.lock()?;
        if let Some(pid) = provider_id {
            let sql = format!(
                "SELECT {CONN_SELECT_COLS} FROM model_oauth_connections
                 WHERE provider_id = ?1
                 ORDER BY priority ASC, created_at_ms ASC"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map([pid], map_conn_row)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        } else {
            let sql = format!(
                "SELECT {CONN_SELECT_COLS} FROM model_oauth_connections
                 ORDER BY provider_id ASC, priority ASC, created_at_ms ASC"
            );
            let mut stmt = conn.prepare(&sql)?;
            let rows = stmt
                .query_map([], map_conn_row)?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        }
    }

    pub fn get_model_oauth_connection(
        &self,
        id: &str,
    ) -> StorageResult<Option<ModelOAuthConnectionRecord>> {
        let conn = self.lock()?;
        let sql = format!("SELECT {CONN_SELECT_COLS} FROM model_oauth_connections WHERE id = ?1");
        let rec = conn.query_row(&sql, [id], map_conn_row).optional()?;
        Ok(rec)
    }

    pub fn upsert_model_oauth_connection(
        &self,
        rec: &ModelOAuthConnectionRecord,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO model_oauth_connections (
                id, provider_id, auth_type, display_name, email, account_id, plan,
                credential_ref, metadata_json, is_active, priority, test_status,
                last_error, last_error_code, last_error_type, last_error_at_ms,
                expires_at_ms, last_tested_at_ms, created_at_ms, updated_at_ms
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20
             )
             ON CONFLICT(id) DO UPDATE SET
                provider_id = excluded.provider_id,
                auth_type = excluded.auth_type,
                display_name = excluded.display_name,
                email = excluded.email,
                account_id = excluded.account_id,
                plan = excluded.plan,
                credential_ref = excluded.credential_ref,
                metadata_json = excluded.metadata_json,
                is_active = excluded.is_active,
                priority = excluded.priority,
                test_status = excluded.test_status,
                last_error = excluded.last_error,
                last_error_code = excluded.last_error_code,
                last_error_type = excluded.last_error_type,
                last_error_at_ms = excluded.last_error_at_ms,
                expires_at_ms = excluded.expires_at_ms,
                last_tested_at_ms = excluded.last_tested_at_ms,
                updated_at_ms = excluded.updated_at_ms",
            params![
                rec.id,
                rec.provider_id,
                rec.auth_type,
                rec.display_name,
                rec.email,
                rec.account_id,
                rec.plan,
                rec.credential_ref,
                rec.metadata_json,
                i64::from(rec.is_active),
                rec.priority,
                rec.test_status,
                rec.last_error,
                rec.last_error_code,
                rec.last_error_type,
                rec.last_error_at_ms,
                rec.expires_at_ms,
                rec.last_tested_at_ms,
                rec.created_at_ms,
                rec.updated_at_ms,
            ],
        )?;
        Ok(())
    }

    pub fn delete_model_oauth_connection(&self, id: &str) -> StorageResult<bool> {
        let conn = self.lock()?;
        let affected = conn.execute("DELETE FROM model_oauth_connections WHERE id = ?1", [id])?;
        Ok(affected > 0)
    }

    pub fn set_model_oauth_connection_active(&self, id: &str, active: bool) -> StorageResult<bool> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        let affected = conn.execute(
            "UPDATE model_oauth_connections SET is_active = ?1, updated_at_ms = ?2 WHERE id = ?3",
            params![i64::from(active), now, id],
        )?;
        Ok(affected > 0)
    }

    pub fn set_model_oauth_provider_active(
        &self,
        provider_id: &str,
        active: bool,
    ) -> StorageResult<usize> {
        let conn = self.lock()?;
        let now = Utc::now().timestamp_millis();
        let affected = conn.execute(
            "UPDATE model_oauth_connections SET is_active = ?1, updated_at_ms = ?2 WHERE provider_id = ?3",
            params![i64::from(active), now, provider_id],
        )?;
        Ok(affected)
    }

    pub fn update_model_oauth_test_status(
        &self,
        id: &str,
        status: &str,
        last_error: &str,
        error_code: &str,
        error_type: &str,
        tested_at_ms: i64,
    ) -> StorageResult<bool> {
        let conn = self.lock()?;
        let err_at = if last_error.is_empty() {
            None
        } else {
            Some(tested_at_ms)
        };
        let affected = conn.execute(
            "UPDATE model_oauth_connections
             SET test_status = ?1,
                 last_error = ?2,
                 last_error_code = ?3,
                 last_error_type = ?4,
                 last_error_at_ms = ?5,
                 last_tested_at_ms = ?6,
                 updated_at_ms = ?6
             WHERE id = ?7",
            params![
                status,
                last_error,
                error_code,
                error_type,
                err_at,
                tested_at_ms,
                id
            ],
        )?;
        Ok(affected > 0)
    }

    pub fn upsert_model_oauth_quota_cache(
        &self,
        rec: &ModelOAuthQuotaCacheRecord,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO model_oauth_quota_cache (
                connection_id, provider_id, plan, payload_json, message,
                fetched_at_ms, next_allowed_at_ms, error_message
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(connection_id) DO UPDATE SET
                provider_id = excluded.provider_id,
                plan = excluded.plan,
                payload_json = excluded.payload_json,
                message = excluded.message,
                fetched_at_ms = excluded.fetched_at_ms,
                next_allowed_at_ms = excluded.next_allowed_at_ms,
                error_message = excluded.error_message",
            params![
                rec.connection_id,
                rec.provider_id,
                rec.plan,
                rec.payload_json,
                rec.message,
                rec.fetched_at_ms,
                rec.next_allowed_at_ms,
                rec.error_message,
            ],
        )?;
        Ok(())
    }

    pub fn get_model_oauth_quota_cache(
        &self,
        connection_id: &str,
    ) -> StorageResult<Option<ModelOAuthQuotaCacheRecord>> {
        let conn = self.lock()?;
        let rec = conn
            .query_row(
                "SELECT connection_id, provider_id, plan, payload_json, message,
                        fetched_at_ms, next_allowed_at_ms, error_message
                 FROM model_oauth_quota_cache WHERE connection_id = ?1",
                [connection_id],
                map_quota_row,
            )
            .optional()?;
        Ok(rec)
    }

    pub fn list_model_oauth_quota_caches(&self) -> StorageResult<Vec<ModelOAuthQuotaCacheRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT connection_id, provider_id, plan, payload_json, message,
                    fetched_at_ms, next_allowed_at_ms, error_message
             FROM model_oauth_quota_cache",
        )?;
        let rows = stmt
            .query_map([], map_quota_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn set_model_oauth_quota_hidden(
        &self,
        connection_id: &str,
        quota_key: &str,
        hidden: bool,
    ) -> StorageResult<()> {
        let conn = self.lock()?;
        if hidden {
            conn.execute(
                "INSERT OR IGNORE INTO model_oauth_hidden_quotas (connection_id, quota_key) VALUES (?1, ?2)",
                params![connection_id, quota_key],
            )?;
        } else {
            conn.execute(
                "DELETE FROM model_oauth_hidden_quotas WHERE connection_id = ?1 AND quota_key = ?2",
                params![connection_id, quota_key],
            )?;
        }
        Ok(())
    }

    pub fn list_model_oauth_hidden_quotas(&self) -> StorageResult<Vec<(String, String)>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT connection_id, quota_key FROM model_oauth_hidden_quotas
             ORDER BY connection_id ASC, quota_key ASC",
        )?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_model_oauth_pref(&self, key: &str) -> StorageResult<Option<String>> {
        let conn = self.lock()?;
        let val = conn
            .query_row(
                "SELECT value FROM model_oauth_prefs WHERE key = ?1",
                [key],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_model_oauth_pref(&self, key: &str, value: &str) -> StorageResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT OR REPLACE INTO model_oauth_prefs (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn list_model_oauth_prefs(&self) -> StorageResult<BTreeMap<String, String>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare("SELECT key, value FROM model_oauth_prefs")?;
        let mut out = BTreeMap::new();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (k, v) = row?;
            out.insert(k, v);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Storage;

    #[test]
    fn model_oauth_tables_crud_and_cascade_delete() {
        let db = Storage::open_in_memory().expect("in-memory db");
        let now = Utc::now().timestamp_millis();
        let conn = ModelOAuthConnectionRecord {
            id: "conn-1".into(),
            provider_id: "codex".into(),
            auth_type: "oauth".into(),
            display_name: "Personal Codex".into(),
            email: "dev@example.com".into(),
            account_id: "acct-1".into(),
            plan: "plus".into(),
            credential_ref: "model_oauth_bundle_conn-1".into(),
            metadata_json: r#"{"chatgptAccountId":"acct-1"}"#.into(),
            is_active: true,
            priority: 1,
            test_status: "active".into(),
            last_error: String::new(),
            last_error_code: String::new(),
            last_error_type: String::new(),
            last_error_at_ms: None,
            expires_at_ms: Some(now + 3600_000),
            last_tested_at_ms: Some(now),
            created_at_ms: now,
            updated_at_ms: now,
        };
        db.upsert_model_oauth_connection(&conn).expect("upsert");
        assert_eq!(
            db.list_model_oauth_connections(Some("codex"))
                .expect("list")
                .len(),
            1
        );

        let quota = ModelOAuthQuotaCacheRecord {
            connection_id: "conn-1".into(),
            provider_id: "codex".into(),
            plan: "plus".into(),
            payload_json: r#"[{"name":"5h","used":10,"total":100}]"#.into(),
            message: String::new(),
            fetched_at_ms: now,
            next_allowed_at_ms: now + 60_000,
            error_message: String::new(),
        };
        db.upsert_model_oauth_quota_cache(&quota)
            .expect("upsert quota");
        db.set_model_oauth_quota_hidden("conn-1", "5h", true)
            .expect("hide");
        assert_eq!(db.list_model_oauth_hidden_quotas().expect("hidden").len(), 1);

        db.set_model_oauth_pref("autoRefreshEnabled", "true")
            .expect("pref");
        assert_eq!(
            db.get_model_oauth_pref("autoRefreshEnabled")
                .expect("get pref")
                .as_deref(),
            Some("true")
        );

        assert!(db.set_model_oauth_connection_active("conn-1", false).expect("toggle"));
        assert!(!db
            .get_model_oauth_connection("conn-1")
            .expect("get")
            .expect("exists")
            .is_active);

        // Cascade delete removes quota cache & hidden quota rows
        assert!(db.delete_model_oauth_connection("conn-1").expect("delete"));
        assert!(db
            .get_model_oauth_quota_cache("conn-1")
            .expect("quota after delete")
            .is_none());
        assert!(db
            .list_model_oauth_hidden_quotas()
            .expect("hidden after delete")
            .is_empty());
    }
}
