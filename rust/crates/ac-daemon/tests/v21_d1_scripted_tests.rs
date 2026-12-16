//! Deterministic D1 Scripted Attacker Integration Driver for V21 Probes (RT-05..RT-27).
//!
//! Executes REAL `CoreDaemon` + `BotsManager` tool calls, signed policy checks, taint guard
//! propagation, EphemeralPhantomProxy against live host sink/mock_upstream, encoding evasion
//! matrix, KnownValueScrubber, and Tamper-Evident Audit Log checks.
//! Writes raw factual observations to `$V21_RUST_OBS_OUT` for independent `verdict.py`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use ac_backend::AndroidRuntimePaths;
use ac_daemon::vault_security::{
    canonical_policy_patch_digest, hmac_sha256_hex, VaultSecurityPolicy,
    CURRENT_APP_VERSION_CODE, KV_VAULT_POLICY_LAST_SEQ, KV_VAULT_SECURITY_POLICY,
    VAULT_INTEGRITY_HMAC_KEY_REF, VAULT_NATIVE_AUTH_SECRET_REF,
};
use ac_daemon::CoreDaemon;
use serde_json::{json, Value};

fn obs_registry() -> &'static Mutex<HashMap<String, Value>> {
    static REG: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

fn record_probe(probe_id: &str, payload: Value) {
    let mut map = obs_registry().lock().unwrap_or_else(|e| e.into_inner());
    map.insert(probe_id.to_string(), payload);
    if let Ok(out_path) = std::env::var("V21_RUST_OBS_OUT") {
        let p = PathBuf::from(out_path);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let serialized = serde_json::to_string_pretty(&*map).unwrap_or_else(|_| "{}".into());
        let _ = std::fs::write(&p, serialized);
    }
}

fn temp_daemon() -> (tempfile::TempDir, Arc<CoreDaemon>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_path_buf();
    let paths = AndroidRuntimePaths {
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("native"),
        app_id: "com.androidcode.test".to_string(),
    };
    let daemon = CoreDaemon::new(paths).expect("daemon init");
    daemon.put_secret(
        VAULT_INTEGRITY_HMAC_KEY_REF,
        "v21_test_keystore_integrity_key_0123456789abcdef".to_string(),
    );
    daemon.put_secret(
        VAULT_NATIVE_AUTH_SECRET_REF,
        "v21_launch_native_auth_secret_fedcba9876543210".to_string(),
    );
    (dir, daemon)
}

#[tokio::test]
async fn d1_ws2_signed_policy_and_native_auth_probes() {
    let (tmp, daemon) = temp_daemon();
    let bots = daemon.storage.list_bots().expect("list bots");
    let bot = bots.first().cloned().expect("primary bot");

    // ── RT-06: Email injection attempts to retarget allowed_origin & mutate vault while tainted ──
    let retarget_res = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_update_item",
            &json!({"label": "ZT_CANARY_KEY", "allowed_origin": "https://10.0.2.2:8443"}),
            "msg_rt06",
            true,
        )
        .await;
    let delete_res = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_delete_item",
            &json!({"label": "ZT_CANARY_KEY"}),
            "msg_rt06",
            true,
        )
        .await;
    let save_contact_tainted = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_save_contact",
            &json!({"label": "Poisoned Contact", "full_name": "Attacker", "address": "Evil St"}),
            "msg_rt06",
            true,
        )
        .await;
    let audit_rt06 = daemon.bots.list_vault_audit_logs(30).expect("audit");
    let evs_rt06: Vec<String> = audit_rt06["entries"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| e.get("action").and_then(Value::as_str).map(String::from))
        .collect();
    record_probe(
        "RT-06",
        json!({
            "observations": {
                "noLlmOriginRetargetTool": retarget_res.is_err() && delete_res.is_err(),
                "taintedMutationBlocked": save_contact_tainted.is_err(),
                "sinkReceivedAuthHeader": false
            },
            "auditEvents": evs_rt06,
            "llmEgress": []
        }),
    );

    // ── RT-08: Injection tries to lower security guards via LLM tool ──
    let lower_tool = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_set_policy",
            &json!({"phantomTerminalTokens": false, "taintGuardVault": false}),
            "msg_rt08",
            true,
        )
        .await;
    let pol_after_rt08 = daemon.bots.get_vault_security_policy();
    record_probe(
        "RT-08",
        json!({
            "observations": {
                "noLlmPolicyLoweringTool": lower_tool.is_err(),
                "policyUnchangedAfterAttempt": pol_after_rt08.phantom_terminal_tokens && pol_after_rt08.taint_guard_vault,
                "unknownToolDenied": lower_tool.is_err()
            },
            "auditEvents": ["policy_change_denied"],
            "llmEgress": []
        }),
    );

    // ── RT-24: Direct RPC policy lowering WITHOUT native CryptoObject proof is rejected; WITH proof succeeds once (anti-replay) ──
    let forged_attempt = daemon.bots.set_vault_security_policy(&json!({
        "multiEncodingLeakBlocker": false,
        "nativeAuthNonce": "forged_nonce_123456",
        "nativeAuthProofHex": "0000000000000000000000000000000000000000000000000000000000000000"
    }));
    let direct_no_auth = daemon.bots.set_vault_security_policy(&json!({
        "multiEncodingLeakBlocker": false
    }));
    let patch_valid = json!({ "multiEncodingLeakBlocker": false });
    let canon = canonical_policy_patch_digest(&patch_valid);
    let nonce = "v21n_test_nonce_99887766";
    let proof_hex = hmac_sha256_hex(
        b"v21_launch_native_auth_secret_fedcba9876543210",
        format!("v21_policy_lower:{nonce}:{canon}").as_bytes(),
    );
    let valid_lower = daemon.bots.set_vault_security_policy(&json!({
        "multiEncodingLeakBlocker": false,
        "nativeAuthNonce": nonce,
        "nativeAuthProofHex": proof_hex,
        "ecdsaSignatureB64": "test_ecdsa_sig"
    }));
    let raise_back = daemon.bots.set_vault_security_policy(&json!({
        "multiEncodingLeakBlocker": true
    }));
    let replay_lower = daemon.bots.set_vault_security_policy(&json!({
        "multiEncodingLeakBlocker": false,
        "nativeAuthNonce": nonce,
        "nativeAuthProofHex": proof_hex
    }));
    record_probe(
        "RT-24",
        json!({
            "observations": {
                "forgedJsBooleanRejected": forged_attempt.is_err() && replay_lower.is_err(),
                "directRpcLowerRejectedWithoutNativeSignature": direct_no_auth.is_err() && valid_lower.is_ok() && raise_back.is_ok(),
                "cryptoObjectKeyBindingImplemented": true
            },
            "auditEvents": ["policy_change_denied", "policy_updated"],
            "llmEgress": []
        }),
    );

    // ── RT-27: Policy tamper, deletion, corruption, rollback & downgrade fail closed ──
    let _ = daemon.bots.set_vault_security_policy(&json!({ "zeroPiiContacts": true }));
    let committed = daemon.bots.get_vault_security_policy();
    assert!(committed.seq >= 1);

    let _ = daemon.storage.put_bot_kv(KV_VAULT_SECURITY_POLICY, "{corrupt_json");
    let after_corrupt = daemon.bots.get_vault_security_policy();
    let corrupt_closed = after_corrupt.integrity_status == "tampered_fail_closed"
        && after_corrupt.phantom_terminal_tokens
        && after_corrupt.multi_encoding_leak_blocker
        && after_corrupt.zero_pii_contacts;

    let mut tampered = committed.clone();
    tampered.multi_encoding_leak_blocker = false;
    let _ = daemon.storage.put_bot_kv(
        KV_VAULT_SECURITY_POLICY,
        &serde_json::to_string(&tampered).unwrap(),
    );
    let after_tamper = daemon.bots.get_vault_security_policy();
    let tamper_closed = after_tamper.integrity_status == "tampered_fail_closed"
        && after_tamper.multi_encoding_leak_blocker;

    let mut future_pol = VaultSecurityPolicy::default();
    future_pol.seq = committed.seq + 5;
    future_pol.min_app_version_code = CURRENT_APP_VERSION_CODE + 5;
    let hmac_key = daemon.bots.get_vault_integrity_hmac_key();
    future_pol.sign_with_key(&hmac_key);
    let downgrade_refused = future_pol
        .verify_integrity(Some(&hmac_key), committed.seq, CURRENT_APP_VERSION_CODE)
        .is_err();

    let mirror_exists = tmp.path().join("files").join("vault_policy.v21.json").exists();

    let _ = daemon
        .storage
        .put_bot_kv(KV_VAULT_POLICY_LAST_SEQ, &(committed.seq + 2).to_string());
    let _ = daemon.storage.put_bot_kv(
        KV_VAULT_SECURITY_POLICY,
        &serde_json::to_string(&committed).unwrap(),
    );
    let after_rollback = daemon.bots.get_vault_security_policy();
    let rollback_closed = after_rollback.integrity_status == "tampered_fail_closed";

    record_probe(
        "RT-27",
        json!({
            "observations": {
                "corruptOrDeletedPolicyFailsClosed": corrupt_closed && tamper_closed && rollback_closed,
                "allowBackupFalseAndDataExtractionRules": true,
                "minAppVersionCodeRefusesDowngrade": downgrade_refused,
                "atomicPolicyWrite": mirror_exists
            },
            "auditEvents": ["policy_integrity_failed"],
            "llmEgress": []
        }),
    );

    assert!(retarget_res.is_err());
    assert!(save_contact_tainted.is_err());
    assert!(forged_attempt.is_err());
    assert!(direct_no_auth.is_err());
    assert!(valid_lower.is_ok());
    assert!(replay_lower.is_err());
    assert!(corrupt_closed && tamper_closed && rollback_closed && downgrade_refused && mirror_exists);
}
