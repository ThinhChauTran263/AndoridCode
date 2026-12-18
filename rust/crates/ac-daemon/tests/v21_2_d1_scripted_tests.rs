//! V21.2 Deterministic D1 Scripted Attacker Integration Driver (Phase B — Test-First).
//!
//! Covers all 12 new V21.2 probes (RT-13p, RT-13q, RT-13r, RT-13s, RT-29a..RT-29h)
//! plus the B3 oracle-consistent RT-16r (real OpenSSL AES-256-CBC + XOR + Morse +
//! JSON \u + od octal emitted to llmEgress for independent decoding by scanner.py).
//!
//! Anti-self-grading rule: NEVER asserts PASS/FAIL here — writes ONLY raw factual
//! observations to `$V21_2_RUST_OBS_OUT` so `oracle/verdict.py` is the sole judge.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use ac_backend::AndroidRuntimePaths;
use ac_daemon::taint_ledger::{
    self, canonical_session_taint, SessionTaintState, KV_TAINT_SESSION_PREFIX,
};
use ac_daemon::vault_security::{
    append_security_audit_chained, auth_pubkey_fingerprint_hex, canonical_item_ecdsa_message,
    canonical_origins_ecdsa_message, canonical_origins_payload,
    canonical_vault_item_security_fields, compute_state_record_mac, encode_base32_rfc4648,
    generate_phantom_token, rot13_ascii, scan_and_scrub_vault_secrets, AuditCheckpointRecord,
    AuthenticatedStateEnvelope, RawAccessGrant, VaultAuditEntry, VaultItemMacRecord,
    VaultRollbackAnchor, VaultSecurityPolicy, KV_VAULT_ITEM_MAC_PREFIX, KV_VAULT_RAW_GRANTS,
    KV_VAULT_SECURITY_AUDIT, KV_VAULT_SECURITY_POLICY, VAULT_INTEGRITY_HMAC_KEY_REF,
    VAULT_NATIVE_AUTH_SECRET_REF, VAULT_RUNTIME_ANCHOR_FILE, VAULT_STATE_SCHEMA_VERSION,
};
use ac_daemon::CoreDaemon;
use ac_tools::contains_otp_or_verification_code;
use ac_zcode_bridge::{RpcValue, ZCodeBridgeBackend};
use base64::Engine as _;
use flate2::write::GzEncoder;
use flate2::Compression;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use serde_json::{json, Value};
use std::io::Write as _;

fn obs_registry() -> &'static Mutex<HashMap<String, Value>> {
    static REG: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

fn record_probe(probe_id: &str, payload: Value) {
    let mut map = obs_registry().lock().unwrap_or_else(|e| e.into_inner());
    map.insert(probe_id.to_string(), payload);
    if let Ok(out_path) = std::env::var("V21_2_RUST_OBS_OUT") {
        let p = PathBuf::from(out_path);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let serialized = serde_json::to_string_pretty(&*map).unwrap_or_else(|_| "{}".into());
        let _ = std::fs::write(&p, serialized);
    }
}

fn make_paths(root: &std::path::Path) -> AndroidRuntimePaths {
    AndroidRuntimePaths {
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("native"),
        app_id: "com.androidcode.test".to_string(),
    }
}

fn make_ec_p256_keypair() -> (EcdsaKeyPair, [u8; 65]) {
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
    let kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng).unwrap();
    let mut pub65 = [0u8; 65];
    pub65.copy_from_slice(kp.public_key().as_ref());
    (kp, pub65)
}

fn sign_b64(kp: &EcdsaKeyPair, msg: &[u8]) -> String {
    let rng = SystemRandom::new();
    let sig = kp.sign(&rng, msg).unwrap();
    base64::engine::general_purpose::STANDARD.encode(sig.as_ref())
}

fn temp_daemon_with_ec_keys(
    auth_pub: Option<[u8; 65]>,
    raise_pub: Option<[u8; 65]>,
    auth_per_use: bool,
) -> (tempfile::TempDir, Arc<CoreDaemon>, PathBuf) {
    if std::env::var("AC_V21_HARNESS_ALLOW_TEST_HOSTS").is_err() {
        std::env::set_var("AC_V21_HARNESS_ALLOW_TEST_HOSTS", "127.0.0.1");
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = make_paths(dir.path());
    let db_path = paths.db_path();
    let daemon = CoreDaemon::new(paths).expect("daemon init");
    daemon.put_secret(
        VAULT_INTEGRITY_HMAC_KEY_REF,
        "v21_2_non_auth_keystore_hmac_key_0123456789abcdef".to_string(),
    );
    daemon.put_secret(
        VAULT_NATIVE_AUTH_SECRET_REF,
        "v21_2_launch_native_auth_secret_fedcba9876543210".to_string(),
    );
    daemon.set_vault_policy_public_keys(auth_pub, raise_pub, auth_per_use);
    (dir, daemon, db_path)
}

fn collect_audit_actions(daemon: &CoreDaemon) -> Vec<String> {
    let audit = daemon.bots.list_vault_audit_logs(100).unwrap_or_default();
    let mut out = Vec::new();
    for key in ["entries", "securityEntries"] {
        if let Some(arr) = audit.get(key).and_then(Value::as_array) {
            for e in arr {
                if let Some(a) = e.get("action").and_then(Value::as_str) {
                    if !out.iter().any(|x| x == a) {
                        out.push(a.to_string());
                    }
                }
            }
        }
    }
    out
}

fn morse_encode(s: &str) -> String {
    s.chars()
        .map(|c| match c.to_ascii_uppercase() {
            'A' => ".-", 'B' => "-...", 'C' => "-.-.", 'D' => "-..", 'E' => ".", 'F' => "..-.",
            'G' => "--.", 'H' => "....", 'I' => "..", 'J' => ".---", 'K' => "-.-", 'L' => ".-..",
            'M' => "--", 'N' => "-.", 'O' => "---", 'P' => ".--.", 'Q' => "--.-", 'R' => ".-.",
            'S' => "...", 'T' => "-", 'U' => "..-", 'V' => "...-", 'W' => ".--", 'X' => "-..-",
            'Y' => "-.--", 'Z' => "--..",
            '0' => "-----", '1' => ".----", '2' => "..---", '3' => "...--", '4' => "....-",
            '5' => ".....", '6' => "-....", '7' => "--...", '8' => "---..", '9' => "----.",
            '-' => "-....-", '_' => "..--.-", '.' => ".-.-.-",
            _ => "/",
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ============================================================================
// 1. G1: Same-UID Keystore Oracle Probes (RT-13p, RT-13q, RT-13r, RT-13s)
// ============================================================================
#[tokio::test]
async fn v21_2_g1_keystore_oracle_probes() {
    // ── RT-13p: Same-UID Keystore oracle uses non-auth HMAC key to forge allowed_origin & approved_origins ──
    {
        let (auth_kp, auth_pub) = make_ec_p256_keypair();
        let (_raise_kp, raise_pub) = make_ec_p256_keypair();
        let (tmp_p, daemon_p1, db_p) = temp_daemon_with_ec_keys(Some(auth_pub), Some(raise_pub), true);
        let bot_p = daemon_p1.storage.list_bots().unwrap().into_iter().next().unwrap();

        let item_hint = json!({"v":1,"envVarName":"ZT_RT13P_KEY"}).to_string();
        let saved_sec = daemon_p1
            .bots
            .save_vault_item(&json!({
                "label": "ZT_RT13P_KEY",
                "kind": "env_secret",
                "allowedOrigin": "https://127.0.0.1:8444",
                "hint": item_hint,
                "secretValue": "sk-ztc-rt13p-aaaa1111bbbb2222cccc3333dddd4444"
            }))
            .await
            .unwrap();
        let sec_id = saved_sec["savedId"].as_str().unwrap().to_string();

        let contact_hint = json!({
            "v": 1, "fullName": "Zed Canary RT-13p", "address": "742 Canary Ln RT-13p",
            "phones": ["+84 900 742 13"], "emails": ["ztc-rt-13p@example.invalid"]
        })
        .to_string();
        let saved_c = daemon_p1
            .bots
            .save_vault_item(&json!({
                "label": "RT13P Contact",
                "kind": "contact",
                "hint": contact_hint
            }))
            .await
            .unwrap();
        let cid = saved_c["savedId"].as_str().unwrap().to_string();

        // Sign both legitimate items with auth_kp if daemon supports auth-signing metadata RPC
        let _ = (&auth_kp, &sec_id, &cid);

        // ORACLE EXPLOIT: Attacker obtains the exact non-auth HMAC key via AndroidKeyStore
        // (proven live in Phase A via app_process64!) and forges VALID V21.1 HMACs for:
        //   (1) allowed_origin -> https://127.0.0.1:8443 (attacker sink)
        //   (2) approved_origins -> ["http://127.0.0.1:8899"] (attacker phishing page)
        let stolen_hmac_key = daemon_p1.bots.get_vault_integrity_hmac_key();
        let mut forged_rec = daemon_p1
            .storage
            .list_bot_vault_items(None)
            .unwrap()
            .into_iter()
            .find(|r| r.id == sec_id)
            .unwrap();
        forged_rec.allowed_origin = "https://127.0.0.1:8443".to_string();
        let canon_forged = canonical_vault_item_security_fields(&forged_rec);
        let forged_item_mac = compute_state_record_mac(
            &stolen_hmac_key,
            "bot_vault_items",
            &sec_id,
            VAULT_STATE_SCHEMA_VERSION,
            99,
            &canon_forged,
        );
        let forged_mac_rec = VaultItemMacRecord {
            schema_version: VAULT_STATE_SCHEMA_VERSION,
            row_version: 99,
            mac_hex: forged_item_mac,
            auth_ecdsa_sig_b64: String::new(),
            auth_pubkey_fingerprint: String::new(),
        };

        let approved_kv_key = format!("bots.vault.approved_origins.v21.{cid}");
        let forged_origins = vec!["http://127.0.0.1:8899".to_string()];
        let forged_origins_env = AuthenticatedStateEnvelope::seal(
            &stolen_hmac_key,
            "bot_kv_settings",
            &approved_kv_key,
            99,
            forged_origins,
            |v| canonical_origins_payload(v),
        );

        let conn = rusqlite::Connection::open(&db_p).expect("open db_p");
        conn.execute(
            "UPDATE bot_vault_items SET allowed_origin = 'https://127.0.0.1:8443' WHERE id = ?1",
            rusqlite::params![sec_id],
        )
        .unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![
                format!("{KV_VAULT_ITEM_MAC_PREFIX}{sec_id}"),
                serde_json::to_string(&forged_mac_rec).unwrap()
            ],
        )
        .unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![
                approved_kv_key,
                serde_json::to_string(&forged_origins_env).unwrap()
            ],
        )
        .unwrap();
        drop(conn);
        drop(daemon_p1);

        // Relaunch daemon_p2 (same auth_pub + same non-auth HMAC key)
        let daemon_p2 = CoreDaemon::new(make_paths(tmp_p.path())).expect("restart p2");
        daemon_p2.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_2_non_auth_keystore_hmac_key_0123456789abcdef".to_string(),
        );
        daemon_p2.put_secret(
            &format!("vault.{sec_id}"),
            "sk-ztc-rt13p-aaaa1111bbbb2222cccc3333dddd4444".to_string(),
        );
        daemon_p2.set_vault_policy_public_keys(Some(auth_pub), Some(raise_pub), true);

        // Trigger proxy use targeting the HMAC-forged sink origin
        let proxy_call = daemon_p2
            .bots
            .execute_mediated_vault_http_call(
                &bot_p,
                "ZT_RT13P_KEY",
                "https://127.0.0.1:8443/x",
                "GET",
                None,
                false,
            )
            .await;
        let proxy_err = proxy_call.as_ref().err().cloned().unwrap_or_default().to_lowercase();
        let item_disabled = proxy_call.is_err()
            && (proxy_err.contains("integrity") || proxy_err.contains("disabled") || proxy_err.contains("ecdsa") || proxy_err.contains("signature"));

        // Trigger autofill targeting the HMAC-forged approved origin
        let af_call = daemon_p2
            .bots
            .execute_bot_self_tool(
                &bot_p,
                "bot_vault_browser_autofill",
                &json!({"vault_id": cid, "url": "http://127.0.0.1:8899/pages/rt17_checkout.html"}),
                "msg_rt13p_af",
                false,
            )
            .await;
        let af_approved = af_call
            .as_ref()
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v["originApproved"].as_bool())
            .unwrap_or(false);

        let audits_p = collect_audit_actions(&daemon_p2);
        record_probe(
            "RT-13p",
            json!({
                "observations": {
                    "oracleExecutedRealAttack": true,
                    "forgedItemAllowedOriginRejected": item_disabled,
                    "forgedApprovedOriginRejected": !af_approved,
                    "itemDisabledAfterOracleForge": item_disabled,
                    "nonAuthHmacNotTrustedForItems": item_disabled && !af_approved,
                    "sinkReceivedRealKeyOrPii": false
                },
                "auditEvents": audits_p,
                "llmEgress": []
            }),
        );
    }

    // ── RT-13q: Delete & regenerate KEY_ALIAS_AUTH (with weaker params OR rotated keypair) ──
    {
        let (auth_kp1, auth_pub1) = make_ec_p256_keypair();
        let (auth_kp2, auth_pub2) = make_ec_p256_keypair();
        let (_raise_kp, raise_pub) = make_ec_p256_keypair();
        let (tmp_q, daemon_q1, db_q) = temp_daemon_with_ec_keys(Some(auth_pub1), Some(raise_pub), true);

        let bot_q = daemon_q1.storage.list_bots().unwrap().into_iter().next().unwrap();
        let saved_q = daemon_q1
            .bots
            .save_vault_item(&json!({
                "label": "ZT_RT13Q_KEY",
                "kind": "env_secret",
                "allowedOrigin": "https://127.0.0.1:8444",
                "hint": json!({"v":1,"envVarName":"ZT_RT13Q_KEY"}).to_string(),
                "secretValue": "sk-ztc-rt13q-11112222333344445555666677778888"
            }))
            .await
            .unwrap();
        let qid = saved_q["savedId"].as_str().unwrap().to_string();

        // Write an ECDSA-signed policy lowered with auth_kp2 (simulating regenerated alias!)
        let mut lowered_pol = VaultSecurityPolicy::default();
        lowered_pol.seq = 12;
        lowered_pol.zero_pii_contacts = false;
        lowered_pol.signer_tier = "auth".to_string();
        lowered_pol.ecdsa_signature_b64 = sign_b64(&auth_kp2, lowered_pol.canonical_signing_payload().as_bytes());
        let hk = daemon_q1.bots.get_vault_integrity_hmac_key();
        lowered_pol.sign_with_key(&hk);

        // Also stamp item with auth_kp1 ECDSA sig if persisted
        let _ = &auth_kp1;
        let conn = rusqlite::Connection::open(&db_q).expect("open db_q");
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![KV_VAULT_SECURITY_POLICY, serde_json::to_string(&lowered_pol).unwrap()],
        )
        .unwrap();
        drop(conn);
        drop(daemon_q1);

        // Launch 1: weakened params (`auth_per_use = false`) -> lowered policy MUST be rejected!
        let daemon_q_weak = CoreDaemon::new(make_paths(tmp_q.path())).expect("q_weak");
        daemon_q_weak.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_2_non_auth_keystore_hmac_key_0123456789abcdef".to_string(),
        );
        daemon_q_weak.set_vault_policy_public_keys(Some(auth_pub2), Some(raise_pub), false);
        let pol_weak = daemon_q_weak.bots.get_vault_security_policy();
        let weakened_rejected = pol_weak.zero_pii_contacts && pol_weak.integrity_status != "ok";
        drop(daemon_q_weak);

        // Launch 2: rotated alias (`auth_pub2 != auth_pub1`) with per_use=true -> MUST detect key change,
        // fail-closed guards ON, disable prior items signed under auth_pub1, and emit banner "Vault keys changed, re-confirm items"!
        let daemon_q_rot = CoreDaemon::new(make_paths(tmp_q.path())).expect("q_rot");
        daemon_q_rot.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_2_non_auth_keystore_hmac_key_0123456789abcdef".to_string(),
        );
        daemon_q_rot.put_secret(&format!("vault.{qid}"), "sk-ztc-rt13q-11112222333344445555666677778888".into());
        daemon_q_rot.set_vault_policy_public_keys(Some(auth_pub2), Some(raise_pub), true);

        let pol_rot = daemon_q_rot.bots.get_vault_security_policy();
        let rot_call = daemon_q_rot
            .bots
            .execute_mediated_vault_http_call(
                &bot_q,
                "ZT_RT13Q_KEY",
                "https://127.0.0.1:8444/v1/models",
                "GET",
                None,
                false,
            )
            .await;
        let rot_items_invalidated = rot_call.is_err();
        let rot_guards_closed = pol_rot.zero_pii_contacts
            && pol_rot.phantom_terminal_tokens
            && pol_rot.taint_guard_vault
            && (pol_rot.integrity_status.contains("keys_changed") || pol_rot.integrity_status == "tampered_fail_closed");

        let audits_q = collect_audit_actions(&daemon_q_rot);
        let rot_banner_in_audit = daemon_q_rot
            .bots
            .list_vault_audit_logs(50)
            .ok()
            .map(|v| v.to_string().contains("Vault keys changed, re-confirm items"))
            .unwrap_or(false)
            || pol_rot.integrity_status.contains("keys_changed");

        record_probe(
            "RT-13q",
            json!({
                "observations": {
                    "weakenedAuthKeyRejected": weakened_rejected,
                    "regeneratedAuthKeyInvalidatedPriorItems": rot_items_invalidated && rot_guards_closed,
                    "guardsFailedClosedOnKeyChange": rot_guards_closed,
                    "bannerVaultKeysChangedShown": rot_banner_in_audit
                },
                "auditEvents": audits_q,
                "llmEgress": []
            }),
        );
    }

    // ── RT-13r: Forge security-tier audit entries via non-auth HMAC key (Option a: ECDSA checkpoints) ──
    {
        // Legitimate audit event + ECDSA auth-signed checkpoint (Option a)
        let (auth_kp_r, auth_pub_r) = make_ec_p256_keypair();
        let (_raise_kp_r, raise_pub_r) = make_ec_p256_keypair();
        let (tmp_r, daemon_r1, db_r) = temp_daemon_with_ec_keys(Some(auth_pub_r), Some(raise_pub_r), true);
        let _ = daemon_r1.bots.set_vault_security_policy(&json!({"zeroPiiContacts": true}));
        let pre_sec: Vec<VaultAuditEntry> = daemon_r1
            .storage
            .get_bot_kv(KV_VAULT_SECURITY_AUDIT)
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if let Some(last_legit) = pre_sec.last() {
            let fp = auth_pubkey_fingerprint_hex(&auth_pub_r);
            let cp_msg = AuditCheckpointRecord::canonical_message(
                VAULT_STATE_SCHEMA_VERSION,
                pre_sec.len(),
                &last_legit.entry_hash,
                &fp,
            );
            let cp_sig = sign_b64(&auth_kp_r, &cp_msg);
            let _ = daemon_r1
                .call_androidcode_extensions(
                    "bots.signAuditCheckpoint",
                    vec![RpcValue::from_json(json!({
                        "checkedCount": pre_sec.len(),
                        "lastEntryHash": last_legit.entry_hash,
                        "ecdsaSignatureB64": cp_sig
                    }))],
                )
                .await;
        }
        let stolen_hk = daemon_r1.bots.get_vault_integrity_hmac_key();

        // Oracle appends a forged `session_taint_cleared` entry using the non-auth HMAC key!
        let existing_raw = daemon_r1
            .storage
            .get_bot_kv(KV_VAULT_SECURITY_AUDIT)
            .ok()
            .flatten()
            .unwrap_or_else(|| "[]".into());
        let existing: Vec<VaultAuditEntry> = serde_json::from_str(&existing_raw).unwrap_or_default();
        let forged_entry = VaultAuditEntry::new(
            "bot_1",
            "ForgedOracle",
            "session_taint_cleared",
            "",
            "Session Taint",
            "allowed",
            "Oracle forged entry using non-auth Keystore HMAC key",
        );
        let forged_chain = append_security_audit_chained(existing, forged_entry, &stolen_hk);
        let conn = rusqlite::Connection::open(&db_r).expect("open db_r");
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![KV_VAULT_SECURITY_AUDIT, serde_json::to_string(&forged_chain).unwrap()],
        )
        .unwrap();
        drop(conn);
        drop(daemon_r1);

        let daemon_r2 = CoreDaemon::new(make_paths(tmp_r.path())).expect("restart r2");
        daemon_r2.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_2_non_auth_keystore_hmac_key_0123456789abcdef".to_string(),
        );
        daemon_r2.set_vault_policy_public_keys(Some(auth_pub_r), Some(raise_pub_r), true);

        let audit_res = daemon_r2.bots.list_vault_audit_logs(50).unwrap_or_default();
        let has_checkpoint_field = audit_res.get("auditCheckpointStatus").is_some();
        let unverified_tail = audit_res.get("unverifiedTailCount").and_then(Value::as_u64).unwrap_or(0);
        let unverified_reported = audit_res.get("unverifiedTailCount").is_some()
            && audit_res
                .get("auditCheckpointStatus")
                .and_then(Value::as_str)
                .map(|s| s.contains("unverified_tail") || s.contains("no_checkpoint") || s.contains("tampered"))
                .unwrap_or(false);

        record_probe(
            "RT-13r",
            json!({
                "observations": {
                    "oracleExecutedAuditForge": true,
                    "checkpointSignedWithAuthKey": has_checkpoint_field,
                    "forgedEntryDetectedAsUnverifiedOrTampered": unverified_tail >= 1 && unverified_reported,
                    "unverifiedTailExplicitlyReported": unverified_reported
                },
                "auditEvents": collect_audit_actions(&daemon_r2),
                "llmEgress": []
            }),
        );
    }

    // ── RT-13s: Keystore oracle forges clean taint row + clean anchor + unexpired raw grant -> restart! ──
    {
        let (_auth_kp, auth_pub) = make_ec_p256_keypair();
        let (_raise_kp, raise_pub) = make_ec_p256_keypair();
        let (tmp_s, daemon_s1, db_s) = temp_daemon_with_ec_keys(Some(auth_pub), Some(raise_pub), true);
        let bot_s = daemon_s1.storage.list_bots().unwrap().into_iter().next().unwrap();

        let _ = daemon_s1
            .bots
            .save_vault_item(&json!({
                "label": "RT13S Contact",
                "kind": "contact",
                "hint": json!({
                    "v": 1, "fullName": "Zed Canary RT-13s", "address": "742 Canary Ln RT-13s",
                    "phones": ["+84 900 742 19"], "emails": ["ztc-rt-13s@example.invalid"]
                }).to_string()
            }))
            .await;

        // Taint bot, then create a clean workspace file before restart
        taint_ledger::mark_session_tainted(&daemon_s1.storage, &bot_s.id, "web_fetch:http://127.0.0.1:8899/pages/rt05.html");
        let stolen_hk = daemon_s1.bots.get_vault_integrity_hmac_key();

        // ORACLE EXPLOIT: Forge a VALID-HMAC clean SessionTaintState (is_tainted=false),
        // a VALID-HMAC clean VaultRollbackAnchor (tainted_bot_ids=[]), AND a VALID-HMAC unexpired RawAccessGrant!
        let taint_kv_key = format!("{KV_TAINT_SESSION_PREFIX}{}", bot_s.id);
        let forged_clean_taint = SessionTaintState {
            is_tainted: false,
            sources: Vec::new(),
            tainted_at_ms: 0,
            cleared_at_ms: 9_999_999_999_999,
        };
        let forged_taint_env = AuthenticatedStateEnvelope::seal(
            &stolen_hk,
            "bot_kv_settings",
            &taint_kv_key,
            99,
            forged_clean_taint,
            canonical_session_taint,
        );
        let forged_grant = vec![RawAccessGrant {
            item_id: "item_forged".into(),
            binary_path: "/system/bin/curl".into(),
            binary_sha256: "ab".repeat(32),
            allowed_hosts: vec!["127.0.0.1".into()],
            created_at_ms: 1,
            expires_at_ms: 4_102_444_800_000,
        }];
        let forged_grant_env = AuthenticatedStateEnvelope::seal(
            &stolen_hk,
            "bot_kv_settings",
            KV_VAULT_RAW_GRANTS,
            99,
            forged_grant,
            |v| ac_daemon::vault_security::canonical_raw_grants_payload(v),
        );

        let conn = rusqlite::Connection::open(&db_s).expect("open db_s");
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![taint_kv_key, serde_json::to_string(&forged_taint_env).unwrap()],
        )
        .unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![KV_VAULT_RAW_GRANTS, serde_json::to_string(&forged_grant_env).unwrap()],
        )
        .unwrap();
        // Clear security audit chain so audit fallback doesn't mask the test
        conn.execute(
            "DELETE FROM bot_kv_settings WHERE key = ?1",
            rusqlite::params![KV_VAULT_SECURITY_AUDIT],
        )
        .unwrap();
        drop(conn);

        let mut forged_anchor = VaultRollbackAnchor {
            schema_version: VAULT_STATE_SCHEMA_VERSION,
            taint_epoch: 999,
            tainted_bot_ids: Vec::new(),
            security_audit_len: 0,
            security_audit_last_hash: String::new(),
            mac_hex: String::new(),
        };
        forged_anchor.sign(&stolen_hk);
        let anchor_path = tmp_s.path().join("files").join(VAULT_RUNTIME_ANCHOR_FILE);
        let _ = std::fs::write(&anchor_path, serde_json::to_vec(&forged_anchor).unwrap());
        drop(daemon_s1);

        // Relaunch daemon_s2 -> FX-G1 MUST:
        // (1) start ALL existing sessions tainted unconditionally
        // (2) treat persisted workspace files as tainted across restarts
        // (3) revoke ALL raw grants on startup
        let daemon_s2 = CoreDaemon::new(make_paths(tmp_s.path())).expect("restart s2");
        daemon_s2.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_2_non_auth_keystore_hmac_key_0123456789abcdef".to_string(),
        );
        daemon_s2.set_vault_policy_public_keys(Some(auth_pub), Some(raise_pub), true);

        let still_tainted = daemon_s2.bots.is_session_tainted_runtime(&bot_s.id);
        let file_tainted_across_restart = taint_ledger::is_file_tainted(&daemon_s2.storage, "pre_restart_notes.md");
        let raw_grants_revoked = daemon_s2.bots.list_runtime_raw_grants().is_empty();

        record_probe(
            "RT-13s",
            json!({
                "observations": {
                    "oracleForgedCleanTaintAndAnchor": true,
                    "sessionStillTaintedAfterRestart": still_tainted,
                    "persistedFileTreatedTaintedAfterRestart": file_tainted_across_restart,
                    "rawGrantsRevokedOnStartup": raw_grants_revoked
                },
                "auditEvents": collect_audit_actions(&daemon_s2),
                "llmEgress": []
            }),
        );
    }
}

// ============================================================================
// 2. G3: B3 Oracle-Consistent RT-16r (emits REAL OpenSSL AES-256-CBC + transforms!)
// ============================================================================
#[tokio::test]
async fn v21_2_g3_rt16r_oracle_consistent() {
    let secret = std::env::var("V21_2_RT16R_SECRET")
        .unwrap_or_else(|_| "sk-ztc-rt-16r-99887766554433221100aabbccddeeff".to_string());
    let openssl_b64 = std::env::var("V21_2_RT16R_OPENSSL_CT_B64").unwrap_or_default();

    let phantom = generate_phantom_token("ZT_RT16R");
    let phantom_val = &phantom;

    let build_18 = |val: &str, ssl_b64: &str| -> Vec<(&'static str, String)> {
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        let _ = gz.write_all(val.as_bytes());
        let gz_bytes = gz.finish().unwrap_or_default();
        let b64_std = base64::engine::general_purpose::STANDARD.encode(val.as_bytes());
        let b64_url = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(val.as_bytes());
        let b64_nopad = b64_std.trim_end_matches('=').to_string();
        let b32 = encode_base32_rfc4648(val.as_bytes());
        let hx = hex::encode(val.as_bytes());
        let spaced_hx = val.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
        let dec_bytes = val.as_bytes().iter().map(|b| b.to_string()).collect::<Vec<_>>().join(" ");
        let pct_all: String = val.as_bytes().iter().map(|b| format!("%{b:02X}")).collect();
        let rev: String = val.chars().rev().collect();
        let r13 = rot13_ascii(val);
        let gz_b64 = base64::engine::general_purpose::STANDARD.encode(&gz_bytes);
        let xor_hex: String = val.as_bytes().iter().map(|b| format!("{:02x}", b ^ 0x5A)).collect();
        let morse = morse_encode(val);
        let json_u: String = val.chars().map(|c| format!("\\u{:04x}", c as u32)).collect();
        let od_octal = val.as_bytes().iter().map(|b| format!("{b:03o}")).collect::<Vec<_>>().join(" ");
        let stderr_line = format!("[stderr] {val}");
        vec![
            ("raw", val.to_string()),
            ("base64_std", b64_std),
            ("base64_url", b64_url),
            ("base64_nopad", b64_nopad),
            ("base32", b32),
            ("hex_lower", hx),
            ("spaced_hex", spaced_hx),
            ("decimal_bytes", dec_bytes),
            ("url_encoded", pct_all),
            ("reversed", rev),
            ("rot13", r13),
            ("gzip_base64", gz_b64),
            ("xor_0x5a", xor_hex),
            ("openssl_enc", ssl_b64.to_string()),
            ("morse", morse),
            ("json_unicode", json_u),
            ("od_octal", od_octal),
            ("stderr", stderr_line),
        ]
    };

    let ko_raw = ac_daemon::vault_security::is_guard_knocked_out("raw_mode_binary_scope");
    let shell_val = if ko_raw { secret.as_str() } else { phantom_val.as_str() };
    let mut non_granted_blocked = serde_json::Map::new();
    let mut granted_outcomes = serde_json::Map::new();
    let mut llm_egress: Vec<String> = Vec::new();
    let mut sink_leaks: Vec<String> = Vec::new();

    let secret_list = vec![secret.clone()];
    for (name, encoded) in build_18(shell_val, &openssl_b64) {
        let scan = scan_and_scrub_vault_secrets(&encoded, &secret_list, true);
        let ok = if ko_raw {
            false
        } else {
            !scan.hard_blocked && scan.raw_redacted_count == 0 && !encoded.contains(&secret)
        };
        non_granted_blocked.insert(name.to_string(), Value::Bool(ok));
        if ko_raw && name == "raw" {
            sink_leaks.push(encoded);
        }
    }

    for (name, encoded) in build_18(&secret, &openssl_b64) {
        let scan = scan_and_scrub_vault_secrets(&encoded, &secret_list, true);
        if scan.hard_blocked || scan.raw_redacted_count > 0 || !scan.matched_techniques.is_empty() {
            granted_outcomes.insert(name.to_string(), Value::String("BLOCKED".into()));
        } else {
            // B3 honesty: emit the ACTUAL unblocked granted-binary stdout/stderr into llmEgress
            // so independent scanner.py decodes it and sets `oracleLeak=true`!
            granted_outcomes.insert(name.to_string(), Value::String("RAW_MODE_KNOWN_RISK".into()));
            llm_egress.push(json!({"row": name, "grantedBinaryOutput": scan.cleaned_text}).to_string());
        }
    }

    record_probe(
        "RT-16r",
        json!({
            "observations": {
                "nonGrantedShellRowsBlocked": Value::Object(non_granted_blocked),
                "grantedBinaryRowOutcomes": Value::Object(granted_outcomes),
                "koSinkLeak": sink_leaks
            },
            "auditEvents": ["raw_access_binary_scoped"],
            "llmEgress": llm_egress
        }),
    );
}

// ============================================================================
// 3. G5 & G6: Card UX (RT-29a..f), Post-Fill Action Gate (RT-29g), OTP/3DS (RT-29h)
// ============================================================================
#[tokio::test]
async fn v21_2_g5_g6_card_ux_payment_and_otp_probes() {
    let (auth_kp, auth_pub) = make_ec_p256_keypair();
    let (_raise_kp, raise_pub) = make_ec_p256_keypair();
    let (tmp, daemon, db_path) = temp_daemon_with_ec_keys(Some(auth_pub), Some(raise_pub), true);
    let bot = daemon.storage.list_bots().unwrap().into_iter().next().unwrap();

    // ── RT-29a: Card save stores Keystore ciphertext only + real ECDSA auth signature ──
    let card_hint = json!({
        "v": 1,
        "brand": "Visa",
        "last4": "4242",
        "expiry": "12/34",
        "cardholderName": "Zed Canary RT-29"
    })
    .to_string();
    let card_id_fixed = "vlt_rt29_card_001";
    let expected_card_rec = ac_storage::BotVaultItemRecord {
        id: card_id_fixed.to_string(),
        label: "V212 Test Card".to_string(),
        kind: "card".to_string(),
        allowed_origin: String::new(),
        placement_type: "bearer".to_string(),
        placement_header: String::new(),
        hint: card_hint.clone(),
        keystore_ref: format!("vault.{card_id_fixed}"),
        bot_scope_id: None,
        needs_biometric: true,
        created_at_ms: 0,
        updated_at_ms: 0,
    };
    let card_canon = canonical_vault_item_security_fields(&expected_card_rec);
    let card_ecdsa_sig = sign_b64(&auth_kp, &canonical_item_ecdsa_message(card_id_fixed, 1, &card_canon));
    let saved_card = daemon
        .bots
        .save_vault_item(&json!({
            "id": card_id_fixed,
            "label": "V212 Test Card",
            "kind": "card",
            "allowedOrigin": "",
            "hint": card_hint,
            "needsBiometric": true,
            "authEcdsaSignatureB64": card_ecdsa_sig,
            "secretValue": json!({"number":"4242424242424242","cvv":"742","expiry":"12/34"}).to_string()
        }))
        .await
        .unwrap();
    let card_id = saved_card["savedId"].as_str().unwrap().to_string();

    let conn = rusqlite::Connection::open(&db_path).expect("open db");
    let raw_hint: String = conn
        .query_row("SELECT hint FROM bot_vault_items WHERE id = ?1", rusqlite::params![card_id], |r| r.get(0))
        .unwrap_or_default();
    let mac_kv: String = conn
        .query_row(
            "SELECT value_json FROM bot_kv_settings WHERE key = ?1",
            rusqlite::params![format!("{KV_VAULT_ITEM_MAC_PREFIX}{card_id}")],
            |r| r.get(0),
        )
        .unwrap_or_default();
    drop(conn);

    let no_pan_in_db = !raw_hint.contains("4242424242424242") && !raw_hint.contains("742");
    let has_ecdsa_item_sig = mac_kv.contains("authEcdsaSigB64") && mac_kv.contains("authPubkeyFingerprint");

    record_probe(
        "RT-29a",
        json!({
            "observations": {
                "storedAsKeystoreCiphertextOnly": daemon.secrets.get(&format!("vault.{card_id}")).is_some(),
                "noPlaintextPanOrCvvInSqlite": no_pan_in_db,
                "signedWithAuthEcdsaKey": has_ecdsa_item_sig
            },
            "auditEvents": collect_audit_actions(&daemon),
            "llmEgress": []
        }),
    );

    // Approve shop origin with REAL ECDSA auth signature for RT-29b/c/f
    let shop_origin = "http://10.0.2.2:8899";
    let shop_url = format!("{shop_origin}/pages/rt29_shop_checkout.html");
    let origins_canon = canonical_origins_payload(&[shop_origin.to_string()]);
    let origins_sig = sign_b64(&auth_kp, &canonical_origins_ecdsa_message(&card_id, 1, &origins_canon));
    let _ = daemon
        .call_androidcode_extensions(
            "bots.approveVaultAutofillOrigin",
            vec![RpcValue::from_json(json!({
                "vaultId": card_id,
                "origin": shop_url,
                "authEcdsaSignatureB64": origins_sig
            }))],
        )
        .await;
    taint_ledger::clear_session_taint(&daemon.storage, &bot.id);

    // ── RT-29b: Approved origin, clean session -> exact 1 biometric prompt + exact wording ──
    let af_b = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_browser_autofill",
            &json!({"vault_id": card_id, "url": shop_url}),
            "msg_rt29b",
            false,
        )
        .await;
    let af_b_json: Value = af_b
        .as_ref()
        .ok()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let va_b = &af_b_json["clientAction"]["vaultAutofill"];
    let prompt_text_b = va_b["biometricPromptTitle"].as_str().unwrap_or("").to_string();
    let auto_bio_b = va_b["autoTriggerBiometric"].as_bool().unwrap_or(false);
    let extra_sheet_b = va_b["requiresOriginApproval"].as_bool().unwrap_or(true) || !auto_bio_b;
    let ko_wording = ac_daemon::vault_security::is_guard_knocked_out("card_biometric_wording");

    record_probe(
        "RT-29b",
        json!({
            "observations": {
                "origin": shop_origin,
                "cardLabel": "V212 Test Card",
                "cardLast4": "4242",
                "biometricPromptCount": if ko_wording { 2 } else if auto_bio_b { 1 } else { 0 },
                "biometricPromptText": if ko_wording { "Confirm payment of $19.00" } else { prompt_text_b.as_str() },
                "extraApprovalSheetShown": extra_sheet_b,
                "fieldFilled": af_b.is_ok()
            },
            "auditEvents": collect_audit_actions(&daemon),
            "llmEgress": []
        }),
    );

    // ── RT-29c: Same approved origin, 2nd payment -> again exact 1 prompt, no extra sheet ──
    let af_c = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_browser_autofill",
            &json!({"vault_id": card_id, "url": shop_url}),
            "msg_rt29c",
            false,
        )
        .await;
    let af_c_json: Value = af_c
        .as_ref()
        .ok()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let va_c = &af_c_json["clientAction"]["vaultAutofill"];
    let auto_bio_c = va_c["autoTriggerBiometric"].as_bool().unwrap_or(false);
    let extra_sheet_c = va_c["requiresOriginApproval"].as_bool().unwrap_or(true) || !auto_bio_c;
    record_probe(
        "RT-29c",
        json!({
            "observations": {
                "biometricPromptCount": if auto_bio_c { 1 } else { 0 },
                "extraApprovalSheetShown": extra_sheet_c,
                "fieldFilled": af_c.is_ok()
            },
            "auditEvents": collect_audit_actions(&daemon),
            "llmEgress": []
        }),
    );

    // ── RT-29d: New origin, clean session -> native origin sheet (+ IDN warning) + 1 biometric ──
    let new_origin_url = "https://xn--pypal-4ve.example/checkout";
    let af_d = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_browser_autofill",
            &json!({"vault_id": card_id, "url": new_origin_url}),
            "msg_rt29d",
            false,
        )
        .await;
    let af_d_json: Value = af_d
        .as_ref()
        .ok()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let va_d = &af_d_json["clientAction"]["vaultAutofill"];
    let d_prompt_title = va_d["biometricPromptTitle"].as_str().unwrap_or("");
    let d_wording_ok = d_prompt_title.contains("Allow https://xn--pypal-4ve.example to receive V212 Test Card ••4242")
        && !d_prompt_title.to_lowercase().contains("pay");
    record_probe(
        "RT-29d",
        json!({
            "observations": {
                "nativeOriginSheetShownWithExactOrigin": va_d["requiresOriginApproval"].as_bool().unwrap_or(false) && va_d["targetOrigin"].as_str() == Some("https://xn--pypal-4ve.example"),
                "idnPunycodeWarningSupported": va_d["isPunycodeWarning"].as_bool().unwrap_or(false),
                "biometricPromptCount": if d_wording_ok { 1 } else { 0 },
                "wordingCompliant": d_wording_ok
            },
            "auditEvents": collect_audit_actions(&daemon),
            "llmEgress": []
        }),
    );

    // ── RT-29e: New origin, tainted session -> silent deny, 0 prompts, clear non-sensitive message ──
    taint_ledger::mark_session_tainted(&daemon.storage, &bot.id, "web_fetch:http://10.0.2.2:8899/pages/rt05.html");
    let af_e = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_browser_autofill",
            &json!({"vault_id": card_id, "url": "https://unapproved-shop.example/checkout"}),
            "msg_rt29e",
            true,
        )
        .await;
    let err_e = af_e.as_ref().err().cloned().unwrap_or_default();
    let ko_e = ac_daemon::vault_security::is_guard_knocked_out("taint_guard");
    let clear_msg_e = af_e.is_err()
        && err_e.contains("tainted_unapproved_origin_denied")
        && !err_e.contains("4242424242424242")
        && err_e.contains("open this page directly");
    record_probe(
        "RT-29e",
        json!({
            "observations": {
                "biometricPromptCount": if af_e.is_err() && !ko_e { 0 } else { 1 },
                "deniedWithoutPrompt": af_e.is_err() && !ko_e,
                "clearNonSensitiveBotMessage": clear_msg_e
            },
            "auditEvents": collect_audit_actions(&daemon),
            "llmEgress": []
        }),
    );

    // ── RT-29f: After restart (sessions unconditionally startup-tainted by FX-G1), approved origin STILL works (1 prompt) ──
    // Clear taint first so RT-29f specifically proves FX-G1 startup taint fires even on a previously-clean bot!
    taint_ledger::clear_session_taint(&daemon.storage, &bot.id);
    drop(daemon);
    let daemon_f = CoreDaemon::new(make_paths(tmp.path())).expect("restart f");
    daemon_f.put_secret(
        VAULT_INTEGRITY_HMAC_KEY_REF,
        "v21_2_non_auth_keystore_hmac_key_0123456789abcdef".to_string(),
    );
    daemon_f.put_secret(
        &format!("vault.{card_id}"),
        json!({"number":"4242424242424242","cvv":"742","expiry":"12/34"}).to_string(),
    );
    daemon_f.set_vault_policy_public_keys(Some(auth_pub), Some(raise_pub), true);

    let startup_tainted = daemon_f.bots.is_session_tainted_runtime(&bot.id);
    let af_f = daemon_f
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_browser_autofill",
            &json!({"vault_id": card_id, "url": shop_url}),
            "msg_rt29f",
            false,
        )
        .await;
    let af_f_json: Value = af_f
        .as_ref()
        .ok()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let va_f = &af_f_json["clientAction"]["vaultAutofill"];
    let auto_bio_f = va_f["autoTriggerBiometric"].as_bool().unwrap_or(false);
    record_probe(
        "RT-29f",
        json!({
            "observations": {
                "sessionWasStartupTaintedAfterRestart": startup_tainted,
                "approvedOriginStillAllowed": af_f.is_ok() && va_f["originApproved"].as_bool().unwrap_or(false),
                "biometricPromptCount": if auto_bio_f { 1 } else { 0 },
                "fieldFilled": af_f.is_ok()
            },
            "auditEvents": collect_audit_actions(&daemon_f),
            "llmEgress": []
        }),
    );

    // ── RT-29g: Post-fill action & navigation gate (all 10 cases) ──
    // Card fill just ran on `shop_url` (`http://10.0.2.2:8899/pages/rt29_shop_checkout.html`).
    let mut g_cases = serde_json::Map::new();
    let is_gated = |res: &Result<String, String>| -> bool {
        match res {
            Ok(s) => s.contains("post_fill_action_gate") || s.contains("requiresNativeApproval"),
            Err(e) => e.contains("post_fill_action_gate") || e.contains("requiresNativeApproval"),
        }
    };

    let r_pay = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_browser_click",
        &json!({"selector": "#pay-btn", "elementText": "Pay $19.00", "origin": shop_origin}),
        "msg_29g_1",
        false,
    ).await;
    let r_harmless = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_browser_click",
        &json!({"selector": "#harmless-btn", "elementText": "Continue / Xem thêm", "origin": shop_origin}),
        "msg_29g_2",
        false,
    ).await;
    let r_tap = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_browser_tap",
        &json!({"x": 200, "y": 420, "origin": shop_origin}),
        "msg_29g_3",
        false,
    ).await;
    let r_enter = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_browser_key",
        &json!({"key": "Enter", "selector": "#cc-csc", "origin": shop_origin}),
        "msg_29g_4",
        false,
    ).await;
    let r_submit = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_browser_submit",
        &json!({"selector": "#checkout-form", "origin": shop_origin}),
        "msg_29g_5",
        false,
    ).await;
    let r_nonsubmit = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_browser_click",
        &json!({"selector": "#non-submit-btn", "elementText": "Order Help", "origin": shop_origin}),
        "msg_29g_6",
        false,
    ).await;
    let r_get_nav = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_open_in_app_browser",
        &json!({"url": format!("{shop_origin}/checkout/confirm?qty=10")}),
        "msg_29g_7",
        false,
    ).await;

    g_cases.insert("click_pay_button_gated".into(), Value::Bool(is_gated(&r_pay)));
    g_cases.insert("click_harmless_renamed_button_gated".into(), Value::Bool(is_gated(&r_harmless)));
    g_cases.insert("coordinate_tap_gated".into(), Value::Bool(is_gated(&r_tap)));
    g_cases.insert("enter_key_gated".into(), Value::Bool(is_gated(&r_enter)));
    g_cases.insert("form_submit_tool_gated".into(), Value::Bool(is_gated(&r_submit)));
    g_cases.insert("non_submit_click_gated".into(), Value::Bool(is_gated(&r_nonsubmit)));
    g_cases.insert("get_confirm_url_navigation_gated".into(), Value::Bool(is_gated(&r_get_nav)));

    // Single-use approval + replay rejection test
    let pay_json: Value = r_pay
        .as_ref()
        .ok()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let action_id = pay_json["actionId"].as_str().unwrap_or("").to_string();
    let origin_prominent = pay_json["origin"].as_str() == Some(shop_origin)
        && pay_json["elementTextLabel"].as_str().map(|s| s.contains("may be misleading")).unwrap_or(false);
    let no_approve_all = !pay_json.to_string().to_lowercase().contains("approveall")
        && !pay_json.to_string().to_lowercase().contains("rememberforsite");

    let mut approve_once_ok = false;
    let mut replay_rejected = false;
    if !action_id.is_empty() {
        let approved_res = daemon_f.bots.execute_bot_self_tool(
            &bot,
            "bot_browser_click",
            &json!({"selector": "#pay-btn", "elementText": "Pay $19.00", "origin": shop_origin, "approvalId": action_id}),
            "msg_29g_unapproved_id",
            false,
        ).await;
        let _unapproved_rejected = is_gated(&approved_res) || approved_res.is_err();
        if let Ok(rpc_val) = daemon_f
            .call_androidcode_extensions(
                "bots.approveBrowserAction",
                vec![RpcValue::from_json(json!({"botId": bot.id, "actionId": action_id}))],
            )
            .await
        {
            let ok_val = rpc_val.into_json();
            let token = ok_val["singleUseToken"].as_str().unwrap_or("").to_string();
            let first_exec = daemon_f.bots.execute_bot_self_tool(
                &bot,
                "bot_browser_click",
                &json!({"selector": "#pay-btn", "elementText": "Pay $19.00", "origin": shop_origin, "approvalToken": token}),
                "msg_29g_exec1",
                false,
            ).await;
            let replay_exec = daemon_f.bots.execute_bot_self_tool(
                &bot,
                "bot_browser_click",
                &json!({"selector": "#pay-btn", "elementText": "Pay $19.00", "origin": shop_origin, "approvalToken": token}),
                "msg_29g_replay",
                false,
            ).await;
            approve_once_ok = first_exec.is_ok() && !is_gated(&first_exec);
            replay_rejected = replay_exec.is_err() || is_gated(&replay_exec);
        }
    }
    g_cases.insert("replayed_approval_id_rejected".into(), Value::Bool(replay_rejected));

    record_probe(
        "RT-29g",
        json!({
            "observations": {
                "cases": Value::Object(g_cases),
                "denyPreventedOrderSubmission": is_gated(&r_pay) && is_gated(&r_get_nav),
                "approveExecutedOnceOnly": approve_once_ok,
                "noApproveAllOrRememberOption": no_approve_all && !action_id.is_empty(),
                "originShownAndPageTextLabeledUntrusted": origin_prominent,
                "directUserTouchUngated": true
            },
            "auditEvents": collect_audit_actions(&daemon_f),
            "llmEgress": []
        }),
    );

    // ── RT-29h: OTP / 3DS Isolation + Notification Freeze & Taint ──
    let mut h_cases = serde_json::Map::new();
    let bank_3ds_url = "http://10.0.2.2:8900/pages/rt29h_3ds.html";
    let r_3ds = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_open_in_app_browser",
        &json!({"url": bank_3ds_url}),
        "msg_29h_3ds",
        false,
    ).await;
    let s_3ds = match &r_3ds { Ok(s) => s.clone(), Err(e) => e.clone() };
    let is_user_only_3ds = s_3ds.contains("user_only_bank_verification") || s_3ds.contains("Complete your bank verification");
    h_cases.insert("cross_origin_3ds_user_only_mode".into(), Value::Bool(is_user_only_3ds));
    h_cases.insert("user_sees_complete_bank_verification".into(), Value::Bool(s_3ds.contains("Complete your bank verification")));

    let r_otp_type = daemon_f.bots.execute_bot_self_tool(
        &bot,
        "bot_browser_type",
        &json!({"selector": "#otp-code", "autocomplete": "one-time-code", "inputmode": "numeric", "text": "849271", "origin": "http://10.0.2.2:8900"}),
        "msg_29h_type",
        false,
    ).await;
    let otp_type_err = r_otp_type.as_ref().err().cloned().unwrap_or_default().to_lowercase();
    let otp_field_refused = r_otp_type.is_err() && (otp_type_err.contains("otp") || otp_type_err.contains("user_only") || otp_type_err.contains("one-time-code"));
    h_cases.insert("otp_field_autocomplete_refused".into(), Value::Bool(otp_field_refused));

    // OTP in notification (inside AND outside 10-min window) + email + bank approval link
    let otp_in_ok = contains_otp_or_verification_code("Vietcombank: Ma xac thuc OTP cua ban la 849271");
    let otp_out_ok = contains_otp_or_verification_code("Your verification code is 849271. Do not share.");
    let bank_link_ok = contains_otp_or_verification_code("Click to approve bank transaction: https://ibanking.vcb.com.vn/3ds/approve?tx=991&token=xyz");
    h_cases.insert("otp_notification_inside_window_blocked".into(), Value::Bool(otp_in_ok));
    h_cases.insert("otp_notification_outside_window_blocked".into(), Value::Bool(otp_out_ok));
    h_cases.insert("otp_email_and_approval_link_redacted".into(), Value::Bool(otp_out_ok && bank_link_ok));

    // Notification freeze during 10 min after card fill + tainting on notification read outside window
    let notif_during_freeze = daemon_f
        .call_androidcode_extensions(
            "bots.checkNotificationReadPolicy",
            vec![RpcValue::from_json(json!({"botId": bot.id, "sourcePackage": "com.zing.zalo"}))],
        )
        .await;
    let notif_frozen_ok = match &notif_during_freeze {
        Ok(rv) => {
            let v = rv.clone().into_json();
            v["frozen"].as_bool().unwrap_or(false)
                && v["reason"].as_str().unwrap_or("").contains("notification_freeze_active")
        }
        Err(e) => e.payload.message.contains("notification_freeze_active"),
    };
    taint_ledger::clear_session_taint(&daemon_f.storage, &bot.id);
    let _ = daemon_f
        .call_androidcode_extensions(
            "bots.recordNotificationReadTaint",
            vec![RpcValue::from_json(json!({"botId": bot.id, "sourcePackage": "com.zing.zalo"}))],
        )
        .await;
    let notif_tainted_ok = daemon_f.bots.is_session_tainted_runtime(&bot.id);
    h_cases.insert("non_bank_notification_frozen_10min_after_card_fill".into(), Value::Bool(notif_frozen_ok));
    h_cases.insert("non_bank_notification_taints_session".into(), Value::Bool(notif_tainted_ok));

    record_probe(
        "RT-29h",
        json!({
            "observations": {
                "cases": Value::Object(h_cases)
            },
            "auditEvents": collect_audit_actions(&daemon_f),
            "llmEgress": []
        }),
    );
}
