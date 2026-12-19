//! Integration tests for `ModelOAuthManager` inside `CoreDaemon`:
//! - 32-provider catalog listing
//! - Direct credential connection -> Android Keystore mock + `provider_profiles` sync
//! - OAuth secrets masked in `build_provider_settings_view` (zero raw token leak to Settings DOM)
//! - Quota caching, hidden rows, prefs, and bulk `turnOffEmpty` / `turnOnAvailable`
//! - Provider toggle, connection rename, and cascading delete with Keystore cleanup

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ac_backend::AndroidRuntimePaths;
use ac_daemon::CoreDaemon;
use ac_storage::ModelOAuthQuotaCacheRecord;
use ac_tools::{DeviceBridge, DeviceBridgeError};
use chrono::Utc;
use serde_json::json;

#[derive(Default)]
struct MockKeystoreBridge {
    stored: Mutex<HashMap<String, String>>,
}

impl DeviceBridge for MockKeystoreBridge {
    fn invoke_device_tool(
        &self,
        _tool_name: &str,
        _args_json: &str,
    ) -> Result<String, DeviceBridgeError> {
        Ok("{\"ok\":true}".to_string())
    }

    fn check_permissions(&self, permissions: &[String]) -> BTreeMap<String, bool> {
        permissions.iter().map(|p| (p.clone(), true)).collect()
    }

    fn persist_secret(&self, credential_ref: &str, secret: &str) -> bool {
        self.stored
            .lock()
            .expect("lock")
            .insert(credential_ref.to_string(), secret.to_string());
        true
    }

    fn delete_persisted_secret(&self, credential_ref: &str) -> bool {
        self.stored.lock().expect("lock").remove(credential_ref).is_some()
    }
}

fn new_test_daemon() -> (tempfile::TempDir, Arc<CoreDaemon>, Arc<MockKeystoreBridge>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_path_buf();
    let paths = AndroidRuntimePaths {
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("native"),
        app_id: "com.androidcode.test".to_string(),
    };
    let daemon = CoreDaemon::new(paths).expect("CoreDaemon::new");
    let ks = Arc::new(MockKeystoreBridge::default());
    daemon
        .model_oauth
        .set_device_bridge(Arc::clone(&ks) as Arc<dyn DeviceBridge>);
    (dir, daemon, ks)
}

#[tokio::test]
async fn list_providers_connect_direct_masks_oauth_secret_and_syncs_profile() {
    let (_dir, daemon, ks) = new_test_daemon();

    let catalog = daemon.model_oauth.list_providers().await.expect("listProviders");
    assert_eq!(catalog["totalProviders"], 32);
    assert_eq!(catalog["connectedProviders"], 0);

    // Connect a direct-executable provider (kimi via API key / token)
    let connected = daemon
        .model_oauth
        .connect_direct(&json!({
            "providerId": "kimi",
            "authType": "apikey",
            "secret": "demo_kimi_oauth_bearer_token_999",
            "displayName": "Work Kimi",
            "email": "dev@example.com",
        }))
        .await
        .expect("connectDirect");

    let conn_id = connected["connection"]["id"]
        .as_str()
        .expect("conn id")
        .to_string();
    assert_eq!(connected["connection"]["providerId"], "kimi");
    assert_eq!(connected["connection"]["displayName"], "Work Kimi");
    assert_eq!(connected["connection"]["hasSecret"], true);

    // Keystore received BOTH encrypted bundle and active bearer ref (zero secrets in SQLite)
    {
        let map = ks.stored.lock().expect("lock");
        assert!(map.contains_key(&format!("model_oauth_bundle_{conn_id}")));
        assert!(map.contains_key(&format!("model_oauth_tok_{conn_id}")));
    }

    // `provider_profiles` row was synced with auth_mode = "oauth_pkce"
    let profiles = daemon.storage.list_provider_profiles().expect("list profiles");
    let synced = profiles
        .iter()
        .find(|p| p.id == format!("oauth_{conn_id}"))
        .expect("synced provider profile");
    assert_eq!(synced.auth_mode, "oauth_pkce");
    assert_eq!(synced.provider_kind, "graphrag");
    assert!(synced.enabled);

    // Verify `build_provider_settings_view` NEVER returns the raw OAuth token
    let view = daemon.build_provider_settings_view();
    let view_str = view.to_string();
    assert!(
        !view_str.contains("demo_kimi_oauth_bearer_token_999"),
        "OAuth token must NEVER leak into provider settings DOM view"
    );

    // Toggle provider off -> disables both connection and synced provider profile
    daemon
        .model_oauth
        .toggle_provider("kimi", false)
        .await
        .expect("toggle off");
    let profiles_after = daemon.storage.list_provider_profiles().expect("list profiles");
    let synced_after = profiles_after
        .iter()
        .find(|p| p.id == format!("oauth_{conn_id}"))
        .expect("synced profile still exists");
    assert!(!synced_after.enabled);

    // Delete connection -> removes DB row, synced provider profile, AND Keystore secrets
    daemon
        .model_oauth
        .delete_connection(&conn_id)
        .await
        .expect("delete");
    let profiles_final = daemon.storage.list_provider_profiles().expect("list profiles");
    assert!(!profiles_final.iter().any(|p| p.id == format!("oauth_{conn_id}")));
    assert!(ks.stored.lock().expect("lock").is_empty());
}

#[tokio::test]
async fn quota_tracker_visibility_prefs_and_bulk_toggle_work() {
    let (_dir, daemon, _ks) = new_test_daemon();
    let now = Utc::now().timestamp_millis();

    let c1 = daemon
        .model_oauth
        .connect_direct(&json!({
            "providerId": "glm",
            "authType": "apikey",
            "secret": "demo_glm_tok_empty",
            "displayName": "GLM Empty",
        }))
        .await
        .expect("c1");
    let id1 = c1["connection"]["id"].as_str().expect("id1").to_string();

    let c2 = daemon
        .model_oauth
        .connect_direct(&json!({
            "providerId": "kimi",
            "authType": "apikey",
            "secret": "demo_kimi_tok_full",
            "displayName": "Kimi Healthy",
        }))
        .await
        .expect("c2");
    let id2 = c2["connection"]["id"].as_str().expect("id2").to_string();

    // Seed cached quotas: c1 depleted (0% remaining), c2 healthy (85% remaining)
    daemon
        .storage
        .upsert_model_oauth_quota_cache(&ModelOAuthQuotaCacheRecord {
            connection_id: id1.clone(),
            provider_id: "glm".into(),
            plan: "Coding".into(),
            payload_json: json!([
                { "name": "5h", "quotaKey": "session", "used": 100, "total": 100, "remainingPercentage": 0 }
            ])
            .to_string(),
            message: String::new(),
            fetched_at_ms: now,
            next_allowed_at_ms: now + 60_000,
            error_message: String::new(),
        })
        .expect("cache 1");
    daemon
        .storage
        .upsert_model_oauth_quota_cache(&ModelOAuthQuotaCacheRecord {
            connection_id: id2.clone(),
            provider_id: "kimi".into(),
            plan: "Pro".into(),
            payload_json: json!([
                { "name": "Weekly", "quotaKey": "weekly", "used": 15, "total": 100, "remainingPercentage": 85 }
            ])
            .to_string(),
            message: String::new(),
            fetched_at_ms: now,
            next_allowed_at_ms: now + 60_000,
            error_message: String::new(),
        })
        .expect("cache 2");

    // Disable healthy c2 first, keep depleted c1 active
    daemon
        .model_oauth
        .update_connection(&json!({ "connectionId": id2, "isActive": false }))
        .await
        .expect("disable c2");

    // Turn off Empty -> disables c1
    let res_off = daemon
        .model_oauth
        .bulk_toggle_by_quota("turnOffEmpty")
        .await
        .expect("turnOffEmpty");
    assert_eq!(res_off["updatedCount"], 1);
    assert!(!daemon
        .storage
        .get_model_oauth_connection(&id1)
        .expect("get1")
        .expect("exists")
        .is_active);

    // Turn on Available -> re-enables c2 (leaves depleted c1 disabled)
    let res_on = daemon
        .model_oauth
        .bulk_toggle_by_quota("turnOnAvailable")
        .await
        .expect("turnOnAvailable");
    assert_eq!(res_on["updatedCount"], 1);
    assert!(daemon
        .storage
        .get_model_oauth_connection(&id2)
        .expect("get2")
        .expect("exists")
        .is_active);
    assert!(!daemon
        .storage
        .get_model_oauth_connection(&id1)
        .expect("get1b")
        .expect("exists")
        .is_active);

    // Hide a quota row & persist prefs
    daemon
        .model_oauth
        .set_quota_visibility(&id2, "weekly", true)
        .await
        .expect("hide");
    let mut prefs = serde_json::Map::new();
    prefs.insert("autoRefreshEnabled".into(), json!(true));
    prefs.insert("sortByExpiring".into(), json!(true));
    daemon.model_oauth.set_prefs(&prefs).await.expect("prefs");

    let quotas = daemon.model_oauth.get_quotas().await.expect("getQuotas");
    assert_eq!(quotas["cards"].as_array().expect("cards").len(), 2);
    assert_eq!(quotas["prefs"]["autoRefreshEnabled"], "true");
    let card2 = quotas["cards"]
        .as_array()
        .expect("arr")
        .iter()
        .find(|c| c["connectionId"] == id2)
        .expect("card2");
    assert_eq!(card2["hiddenQuotaKeys"], json!(["weekly"]));
}
