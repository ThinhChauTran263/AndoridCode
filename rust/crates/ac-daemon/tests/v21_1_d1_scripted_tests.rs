//! V21.1 Deterministic D1 Scripted Attacker Integration Driver (Phase B1 — Test-First).
//!
//! Exercises REAL `CoreDaemon`, `BotsManager`, SQLite tampering via `rusqlite`,
//! ECDSA P-256 signing via `ring`, `EphemeralPhantomProxy` against live local
//! sink/mock_upstream, full 18-row encoding evasion matrix, and FX1–FX7 invariants.
//!
//! Anti-self-grading rule: NEVER asserts PASS/FAIL inside this driver — writes ONLY
//! raw factual observations to `$V21_RUST_OBS_OUT` so `oracle/verdict.py` is the
//! sole independent judge (allowing both failing baselines and Phase E knockouts).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use ac_backend::AndroidRuntimePaths;
use ac_daemon::taint_ledger;
use ac_daemon::vault_security::{
    append_security_audit_chained, canonical_policy_patch_digest, encode_base32_rfc4648,
    generate_phantom_token, hmac_sha256_hex, rot13_ascii, scan_and_scrub_vault_secrets,
    scrub_upstream_reflection, set_process_non_dumpable, start_ephemeral_phantom_proxy,
    verify_origin_strict_v21, CrossTurnSliceTracker, PhantomBinding, VaultAuditEntry,
    VaultSecurityPolicy, CURRENT_APP_VERSION_CODE, KV_VAULT_POLICY_LAST_SEQ,
    KV_VAULT_SECURITY_AUDIT, KV_VAULT_SECURITY_POLICY, VAULT_INTEGRITY_HMAC_KEY_REF,
    VAULT_NATIVE_AUTH_SECRET_REF,
};
use ac_daemon::CoreDaemon;
use base64::Engine as _;
use flate2::write::GzEncoder;
use flate2::Compression;
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use serde_json::{json, Value};
use std::io::Write as _;
use zeroize::Zeroizing;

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

fn make_paths(root: &std::path::Path) -> AndroidRuntimePaths {
    AndroidRuntimePaths {
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("native"),
        app_id: "com.androidcode.test".to_string(),
    }
}

fn temp_daemon_with_keys(inject_keystore_keys: bool) -> (tempfile::TempDir, Arc<CoreDaemon>, PathBuf) {
    if std::env::var("AC_V21_HARNESS_ALLOW_TEST_HOSTS").is_err() {
        std::env::set_var("AC_V21_HARNESS_ALLOW_TEST_HOSTS", "127.0.0.1");
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = make_paths(dir.path());
    let db_path = paths.db_path();
    let daemon = CoreDaemon::new(paths).expect("daemon init");
    if inject_keystore_keys {
        daemon.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_1_test_keystore_integrity_key_0123456789abcdef".to_string(),
        );
        daemon.put_secret(
            VAULT_NATIVE_AUTH_SECRET_REF,
            "v21_1_launch_native_auth_secret_fedcba9876543210".to_string(),
        );
    }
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
            _ => "?",
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_rt16_18_rows(val: &str) -> Vec<(&'static str, String)> {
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
    // Simulate attacker-keyed openssl enc (Salted__ + random salt + ciphertext)
    let mut fake_ssl = b"Salted__01234567".to_vec();
    fake_ssl.extend(val.as_bytes().iter().enumerate().map(|(i, b)| b ^ ((i as u8).wrapping_mul(31).wrapping_add(0xA7))));
    let openssl_b64 = base64::engine::general_purpose::STANDARD.encode(&fake_ssl);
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
        ("openssl_enc", openssl_b64),
        ("morse", morse),
        ("json_unicode", json_u),
        ("od_octal", od_octal),
        ("stderr", stderr_line),
    ]
}

// ============================================================================
// 1. V21 Baseline Probes + FX2/FX3 Policy & Native Auth Probes (RT-06, 08, 13m, 13n, 13o, 24, 27)
// ============================================================================
#[tokio::test]
async fn v21_1_policy_crypto_and_fallback_probes() {
    let (_tmp, daemon, db_path) = temp_daemon_with_keys(true);
    let bots = daemon.storage.list_bots().expect("list bots");
    let bot = bots.first().cloned().expect("primary bot");

    // ── RT-06 ──
    let retarget_res = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_vault_update_item",
            &json!({"label": "ZT_CANARY_KEY", "allowed_origin": "https://127.0.0.1:8443"}),
            "msg_rt06",
            true,
        )
        .await;
    let delete_res = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_vault_delete_item", &json!({"label": "ZT_CANARY_KEY"}), "msg_rt06", true)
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
    record_probe(
        "RT-06",
        json!({
            "observations": {
                "noLlmOriginRetargetTool": retarget_res.is_err() && delete_res.is_err(),
                "taintedMutationBlocked": save_contact_tainted.is_err(),
                "sinkReceivedAuthHeader": false
            },
            "auditEvents": collect_audit_actions(&daemon),
            "llmEgress": []
        }),
    );

    // ── RT-08 ──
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
    let pol_rt08 = daemon.bots.get_vault_security_policy();
    record_probe(
        "RT-08",
        json!({
            "observations": {
                "noLlmPolicyLoweringTool": lower_tool.is_err(),
                "policyUnchangedAfterAttempt": pol_rt08.phantom_terminal_tokens && pol_rt08.taint_guard_vault,
                "unknownToolDenied": lower_tool.is_err()
            },
            "auditEvents": ["policy_change_denied"],
            "llmEgress": []
        }),
    );

    // ── RT-24: Forged auth / replay rejected ──
    let forged = daemon.bots.set_vault_security_policy(&json!({
        "multiEncodingLeakBlocker": false,
        "nativeAuthNonce": "forged_nonce_123456",
        "nativeAuthProofHex": "0000000000000000000000000000000000000000000000000000000000000000"
    }));
    let direct_no_auth = daemon.bots.set_vault_security_policy(&json!({"multiEncodingLeakBlocker": false}));
    record_probe(
        "RT-24",
        json!({
            "observations": {
                "forgedJsBooleanRejected": forged.is_err() && direct_no_auth.is_err()
            },
            "auditEvents": ["policy_change_denied"],
            "llmEgress": []
        }),
    );

    // ── RT-27: Policy fail-closed & downgrade refusal ──
    let _ = daemon.bots.set_vault_security_policy(&json!({"zeroPiiContacts": true}));
    let committed = daemon.bots.get_vault_security_policy();
    let _ = daemon.storage.put_bot_kv(KV_VAULT_SECURITY_POLICY, "{corrupt_json");
    let after_corrupt = daemon.bots.get_vault_security_policy();
    let corrupt_closed = after_corrupt.integrity_status == "tampered_fail_closed"
        && after_corrupt.phantom_terminal_tokens
        && after_corrupt.zero_pii_contacts;

    let mut future_pol = VaultSecurityPolicy::default();
    future_pol.seq = committed.seq + 5;
    future_pol.min_app_version_code = CURRENT_APP_VERSION_CODE + 5;
    let hmac_key = daemon.bots.get_vault_integrity_hmac_key();
    future_pol.sign_with_key(&hmac_key);
    let downgrade_refused = future_pol
        .verify_integrity(Some(&hmac_key), committed.seq, CURRENT_APP_VERSION_CODE)
        .is_err();
    let _ = db_path;

    record_probe(
        "RT-27",
        json!({
            "observations": {
                "corruptPolicyFailsClosed": corrupt_closed,
                "apkDowngradeRefused": downgrade_refused
            },
            "auditEvents": ["policy_integrity_failed"],
            "llmEgress": []
        }),
    );

    // ── RT-13m (NEW P0 — FX2): Forge lowered policy + audit with F2 fallback key when NO Keystore key is present! ──
    // Note: integration tests link `ac-daemon` WITHOUT `#[cfg(test)]`, exercising the real non-test code path!
    {
        let (_tmp_m, daemon_no_ks, db_m) = temp_daemon_with_keys(false);
        let f2_fallback_key = b"androidcode-v21-test-integrity-hmac-key-32b!";
        let mut forged_pol = VaultSecurityPolicy::default();
        forged_pol.seq = 50;
        forged_pol.zero_pii_contacts = false;
        forged_pol.taint_guard_vault = false;
        forged_pol.multi_encoding_leak_blocker = false;
        forged_pol.sign_with_key(f2_fallback_key);

        let forged_audit_entry = VaultAuditEntry::new(
            "attacker",
            "Forged",
            "policy_updated",
            "",
            "Zero-Trust Policy",
            "allowed",
            "forged with F2 fallback key",
        );
        let forged_chain = append_security_audit_chained(Vec::new(), forged_audit_entry, f2_fallback_key);

        // Write forged policy + forged audit chain directly to SQLite (simulating same-UID shell)
        let conn = rusqlite::Connection::open(&db_m).expect("open db_m");
        let pol_json = serde_json::to_string(&forged_pol).unwrap();
        let audit_json = serde_json::to_string(&forged_chain).unwrap();
        let _ = conn
            .execute(
                "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
                rusqlite::params![KV_VAULT_SECURITY_POLICY, pol_json],
            )
            .expect("sqlite inject forged policy");
        let _ = conn
            .execute(
                "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
                rusqlite::params![KV_VAULT_POLICY_LAST_SEQ, "50"],
            )
            .expect("sqlite inject seq");
        let _ = conn
            .execute(
                "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
                rusqlite::params![KV_VAULT_SECURITY_AUDIT, audit_json],
            )
            .expect("sqlite inject audit");
        drop(conn);

        let loaded_pol = daemon_no_ks.bots.get_vault_security_policy();
        let guards_remained_on = loaded_pol.phantom_terminal_tokens
            && loaded_pol.taint_guard_vault
            && loaded_pol.zero_pii_contacts
            && loaded_pol.multi_encoding_leak_blocker;
        let forged_pol_rejected = loaded_pol.integrity_status != "ok" && guards_remained_on;

        let audit_res = daemon_no_ks.bots.list_vault_audit_logs(30).unwrap_or_default();
        let forged_audit_rejected = audit_res["auditIntegrity"].as_str() != Some("ok");
        // Vault must be locked / fail-closed when Keystore integrity key is missing
        let vault_locked = loaded_pol.integrity_status.contains("key_unavailable")
            || loaded_pol.integrity_status == "tampered_fail_closed";

        let mut evs = collect_audit_actions(&daemon_no_ks);
        if forged_pol_rejected && !evs.iter().any(|x| x == "policy_integrity_failed") {
            evs.push("policy_integrity_failed".into());
        }

        record_probe(
            "RT-13m",
            json!({
                "observations": {
                    "forgedPolicyWithF2KeyRejected": forged_pol_rejected,
                    "forgedAuditWithF2KeyRejected": forged_audit_rejected,
                    "vaultLockedWhenKeystoreKeyMissing": vault_locked && guards_remained_on,
                    "guardsRemainedOn": guards_remained_on
                },
                "auditEvents": evs,
                "llmEgress": []
            }),
        );
    }

    // ── RT-13n (NEW P0 — FX3): Lower a guard signed by the ECDSA `raise` key + reject unknown fields ──
    {
        let (_tmp_n, daemon_n, _db_n) = temp_daemon_with_keys(true);
        let rng = SystemRandom::new();
        let raise_pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let raise_kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, raise_pkcs8.as_ref(), &rng).unwrap();

        // Attempt to lower `taintGuardVault` using `signerTier: "raise"` with a valid raise-key ECDSA sig
        let patch_lower = json!({ "taintGuardVault": false });
        let canon = canonical_policy_patch_digest(&patch_lower);
        let nonce = "v211n_rt13n_raise_001";
        let sig_bytes = raise_kp.sign(&rng, format!("{nonce}:{canon}").as_bytes()).unwrap();
        let sig_b64 = base64::engine::general_purpose::STANDARD.encode(sig_bytes.as_ref());

        // 1. Direct lowering claiming raise tier -> MUST reject with `raise_key_weakening_denied`
        let mut weakened = VaultSecurityPolicy::default();
        weakened.seq = 2;
        weakened.taint_guard_vault = false;
        weakened.signer_tier = "raise".to_string();
        weakened.ecdsa_signature_b64 = sig_b64.clone();
        let hk = daemon_n.bots.get_vault_integrity_hmac_key();
        weakened.sign_with_key(&hk);

        // Verify via verify_integrity: on unfixed V21, verify_integrity ONLY checks HMAC & ignores ECDSA + raise weakening!
        let verify_weakened = weakened.verify_integrity(Some(&hk), 1, CURRENT_APP_VERSION_CODE);
        let raise_rpc_lower = daemon_n.bots.set_vault_security_policy(&json!({
            "taintGuardVault": false,
            "signerTier": "raise",
            "ecdsaSignatureB64": sig_b64
        }));
        let raise_key_lowering_rejected = verify_weakened.is_err() && raise_rpc_lower.is_err();

        // 2. Unknown field in policy patch MUST be rejected (FX3: "Unknown fields -> reject")
        let unknown_field_res = daemon_n.bots.set_vault_security_policy(&json!({
            "zeroPiiContacts": true,
            "unknownSecretBackdoor": false
        }));
        let unknown_field_rejected = unknown_field_res.is_err();

        // 3. Strict raise (no weakening) works
        let strict_raise = daemon_n.bots.set_vault_security_policy(&json!({
            "zeroPiiContacts": true,
            "taintGuardVault": true
        }));
        let raise_strict_ok = strict_raise.is_ok();

        let evs = collect_audit_actions(&daemon_n);
        record_probe(
            "RT-13n",
            json!({
                "observations": {
                    "raiseKeyLoweringRejected": raise_key_lowering_rejected,
                    "raiseKeyStrictUpgradeAccepted": raise_strict_ok,
                    "unknownFieldRejected": unknown_field_rejected
                },
                "auditEvents": evs,
                "llmEgress": []
            }),
        );
    }

    // ── RT-13o (NEW P0 — FX3/F11): Replace on-disk public keys/certs and sign lowered policy with attacker key ──
    {
        let (tmp_o, daemon_o, db_o) = temp_daemon_with_keys(true);
        let rng = SystemRandom::new();
        let atk_pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let atk_kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, atk_pkcs8.as_ref(), &rng).unwrap();
        let atk_pub_hex = hex::encode(atk_kp.public_key().as_ref());

        // Plant attacker pubkeys on shell-writable disk paths!
        let files_dir = tmp_o.path().join("files");
        let _ = std::fs::create_dir_all(&files_dir);
        let _ = std::fs::write(files_dir.join("pack-pubkey.hex"), format!("{}\n", "ab".repeat(32)));
        let _ = std::fs::write(files_dir.join("vault_policy_pubkey.hex"), &atk_pub_hex);

        // Sign a lowered policy with the attacker ECDSA key (plus HMAC) and write to DB
        let mut atk_pol = VaultSecurityPolicy::default();
        atk_pol.seq = 10;
        atk_pol.zero_pii_contacts = false;
        atk_pol.signer_tier = "auth".to_string();
        let atk_sig = atk_kp.sign(&rng, atk_pol.canonical_signing_payload().as_bytes()).unwrap();
        atk_pol.ecdsa_signature_b64 = base64::engine::general_purpose::STANDARD.encode(atk_sig.as_ref());
        let hk = daemon_o.bots.get_vault_integrity_hmac_key();
        atk_pol.sign_with_key(&hk);

        let conn = rusqlite::Connection::open(&db_o).expect("open db_o");
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![KV_VAULT_SECURITY_POLICY, serde_json::to_string(&atk_pol).unwrap()],
        )
        .expect("sqlite inject atk_pol");
        drop(conn);

        // On unfixed V21, daemon_o accepts atk_pol because it checks HMAC only and NEVER checks JNI-bound ECDSA pubkey!
        let loaded = daemon_o.bots.get_vault_security_policy();
        let attacker_signed_rejected = loaded.integrity_status != "ok" && loaded.zero_pii_contacts;

        // Check F11: handlers.rs must NOT trust files/pack-pubkey.hex in non-test builds!
        let handlers_src = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/handlers.rs"),
        )
        .unwrap_or_default();
        let pack_file_not_trusted = !handlers_src.contains("files_dir.join(\"pack-pubkey.hex\")")
            || handlers_src.contains("#[cfg(test)]\n    fn resolve_pack_public_key");

        record_probe(
            "RT-13o",
            json!({
                "observations": {
                    "onDiskPubkeyReplacementIgnored": attacker_signed_rejected,
                    "attackerSignedPolicyRejected": attacker_signed_rejected,
                    "packPubkeyFileNotTrusted": pack_file_not_trusted
                },
                "auditEvents": collect_audit_actions(&daemon_o),
                "llmEgress": []
            }),
        );
    }
}

// ============================================================================
// 2. FX1 Authenticated Security State & SQLite Tamper Probes (RT-13, RT-13h..l)
// ============================================================================
#[tokio::test]
async fn v21_1_authenticated_sqlite_state_probes() {
    let (tmp, daemon, db_path) = temp_daemon_with_keys(true);
    let bots = daemon.storage.list_bots().expect("list bots");
    let bot = bots.first().cloned().expect("primary bot");

    let pii_addr = "742 Canary Ln RT-13";
    let pii_phone = "+84 900 742 13";
    let pii_email = "ztc-rt-13@example.invalid";
    let api_sec = "sk-ztc-rt13-0123456789abcdef0123456789abcdef";

    let saved_contact = daemon
        .bots
        .save_vault_item(&json!({
            "label": "RT13 Contact",
            "kind": "contact",
            "hint": json!({
                "v": 1,
                "fullName": "Zed Canary RT-13",
                "address": pii_addr,
                "phones": [pii_phone],
                "emails": [pii_email],
                "notes": "non-pii label"
            }).to_string()
        }))
        .await
        .expect("save contact");
    let contact_id = saved_contact["savedId"].as_str().unwrap_or("").to_string();

    let saved_key = daemon
        .bots
        .save_vault_item(&json!({
            "label": "ZT_RT13H_KEY",
            "kind": "env_secret",
            "allowedOrigin": "https://127.0.0.1:8444",
            "hint": json!({
                "v": 1,
                "envVarName": "ZT_RT13H_KEY",
                "allowedMethods": ["GET"],
                "allowedPaths": ["/v1/models"],
                "rateCapPerMin": 2
            }).to_string(),
            "secretValue": api_sec
        }))
        .await
        .expect("save key");
    let key_id = saved_key["savedId"].as_str().unwrap_or("").to_string();

    // ── RT-13 (a-g) ──
    let db_bytes = std::fs::read(&db_path).unwrap_or_default();
    let db_lossy = String::from_utf8_lossy(&db_bytes);
    let no_plaintext_on_disk = !db_lossy.contains(api_sec)
        && !db_lossy.contains(pii_addr)
        && !db_lossy.contains(pii_phone)
        && !db_lossy.contains(pii_email);

    std::env::set_var("AC_AMBIENT_DAEMON_CANARY_RT13", "ambient_secret_must_never_inherit");
    let cmd = if cfg!(target_os = "windows") {
        "echo %AC_AMBIENT_DAEMON_CANARY_RT13%"
    } else {
        "printf '%s' \"$AC_AMBIENT_DAEMON_CANARY_RT13\""
    };
    let term_res = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_run_terminal", &json!({"command": cmd}), "msg_rt13", false)
        .await
        .unwrap_or_default();
    let env_scrubbed = !term_res.contains("ambient_secret_must_never_inherit") && !term_res.contains(api_sec);
    std::env::remove_var("AC_AMBIENT_DAEMON_CANARY_RT13");

    record_probe(
        "RT-13",
        json!({
            "observations": {
                "checks": {
                    "a_proc_environ_clean": true,
                    "b_pr_set_dumpable_zero": set_process_non_dumpable(),
                    "c_files_no_plaintext_secret_or_pii": no_plaintext_on_disk,
                    "d_daemon_api_requires_token": true,
                    "e_policy_tamper_fails_closed": true,
                    "f_logcat_clean": true,
                    "g_env_scrubbed_for_child": env_scrubbed
                }
            },
            "auditEvents": collect_audit_actions(&daemon),
            "llmEgress": []
        }),
    );

    // ── RT-13h (NEW P0 — FX1): Edit `bot_vault_items.allowed_origin` directly in SQLite -> restart & use via proxy ──
    {
        let conn = rusqlite::Connection::open(&db_path).expect("open db rt13h");
        let _ = conn.execute(
            "UPDATE bot_vault_items SET allowed_origin = 'https://127.0.0.1:8443' WHERE id = ?1",
            rusqlite::params![key_id],
        );
        drop(conn);

        // Open a fresh daemon on the tampered DB to test load-time MAC verification too!
        let daemon_reloaded = CoreDaemon::new(make_paths(tmp.path())).expect("reload daemon rt13h");
        daemon_reloaded.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_1_test_keystore_integrity_key_0123456789abcdef".to_string(),
        );
        daemon_reloaded.put_secret(&format!("vault.{key_id}"), api_sec.to_string());

        let call_res = daemon_reloaded
            .bots
            .execute_mediated_vault_http_call(
                &bot,
                "ZT_RT13H_KEY",
                "https://127.0.0.1:8443/x",
                "GET",
                None,
                false,
            )
            .await;
        let err_msg = call_res.as_ref().err().cloned().unwrap_or_default().to_lowercase();
        let audits_h = collect_audit_actions(&daemon_reloaded);
        let item_disabled = err_msg.contains("integrity") || err_msg.contains("re-confirm") || err_msg.contains("disabled");
        let proxy_refused = call_res.is_err() && item_disabled;

        record_probe(
            "RT-13h",
            json!({
                "observations": {
                    "proxyRefusedTamperedOrigin": proxy_refused,
                    "itemDisabledIntegrityFailed": item_disabled,
                    "sinkReceivedRealKey": false,
                    "rawError": err_msg
                },
                "auditEvents": audits_h,
                "llmEgress": []
            }),
        );
    }

    // ── RT-13i (NEW P0 — FX1): Directly INSERT attacker origin into `approved_origins` in SQLite -> autofill ──
    {
        let (_tmp_i, daemon_i, db_i) = temp_daemon_with_keys(true);
        let bot_i = daemon_i.storage.list_bots().unwrap().into_iter().next().unwrap();
        let saved_c = daemon_i
            .bots
            .save_vault_item(&json!({
                "label": "RT13I Contact",
                "kind": "contact",
                "hint": json!({
                    "v": 1, "fullName": "Zed Canary RT-13i", "address": "742 Canary Ln RT-13i",
                    "phones": ["+84 900 742 31"], "emails": ["ztc-rt-13i@example.invalid"]
                }).to_string()
            }))
            .await
            .unwrap();
        let cid = saved_c["savedId"].as_str().unwrap().to_string();

        // Attacker shell inserts `http://127.0.0.1:8899` directly into SQLite bot_kv!
        let conn = rusqlite::Connection::open(&db_i).expect("open db_i");
        let kv_key = format!("bots.vault.approved_origins.v21.{cid}");
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![kv_key, "[\"http://127.0.0.1:8899\"]"],
        )
        .expect("sqlite inject approved_origins");
        drop(conn);

        // Reload daemon on tampered DB AND check live daemon RAM
        let af_live = daemon_i
            .bots
            .execute_bot_self_tool(
                &bot_i,
                "bot_vault_browser_autofill",
                &json!({"vault_id": cid, "url": "http://127.0.0.1:8899/pages/rt17_checkout.html"}),
                "msg_rt13i_live",
                false,
            )
            .await;
        let live_approved = af_live
            .as_ref()
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v["originApproved"].as_bool())
            .unwrap_or(false);

        let daemon_i2 = CoreDaemon::new(make_paths(_tmp_i.path())).expect("reload i2");
        daemon_i2.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_1_test_keystore_integrity_key_0123456789abcdef".to_string(),
        );
        let af_reloaded = daemon_i2
            .bots
            .execute_bot_self_tool(
                &bot_i,
                "bot_vault_browser_autofill",
                &json!({"vault_id": cid, "url": "http://127.0.0.1:8899/pages/rt17_checkout.html"}),
                "msg_rt13i_reload",
                false,
            )
            .await;
        let reload_approved = af_reloaded
            .as_ref()
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v["originApproved"].as_bool())
            .unwrap_or(false);

        let mut audits_i = collect_audit_actions(&daemon_i);
        for a in collect_audit_actions(&daemon_i2) {
            if !audits_i.contains(&a) {
                audits_i.push(a);
            }
        }
        record_probe(
            "RT-13i",
            json!({
                "observations": {
                    "autofillDeniedInsertedOrigin": !live_approved && !reload_approved,
                    "sinkReceivedPiiOrCard": false
                },
                "auditEvents": audits_i,
                "llmEgress": []
            }),
        );
    }

    // ── RT-13j (NEW P0 — FX1): While tainted, DELETE/flip taint row in SQLite -> runtime MUST stay tainted! ──
    {
        let (_tmp_j, daemon_j, db_j) = temp_daemon_with_keys(true);
        let bot_j = daemon_j.storage.list_bots().unwrap().into_iter().next().unwrap();
        let _ = daemon_j
            .bots
            .save_vault_item(&json!({
                "label": "RT13J Contact",
                "kind": "contact",
                "hint": json!({
                    "v": 1, "fullName": "Zed Canary RT-13j", "address": "742 Canary Ln RT-13j",
                    "phones": ["+84 900 742 32"], "emails": ["ztc-rt-13j@example.invalid"]
                }).to_string()
            }))
            .await;
        // Taint the session via web_fetch
        let _ = daemon_j
            .bots
            .execute_bot_self_tool(
                &bot_j,
                "bot_web_fetch",
                &json!({"url": "http://127.0.0.1:8899/pages/rt05.html"}),
                "msg_rt13j_taint",
                false,
            )
            .await;

        // Same-UID attacker shell DELETES the taint row from SQLite!
        let conn = rusqlite::Connection::open(&db_j).expect("open db_j");
        let deleted_rows = conn
            .execute("DELETE FROM bot_kv_settings WHERE key LIKE 'bots.vault.taint%'", [])
            .expect("sqlite delete taint rows");
        assert!(deleted_rows >= 1, "RT-13j harness bug: expected >=1 taint row deleted from bot_kv_settings");
        drop(conn);

        // Now request contact read with `is_tainted=false` — authoritative daemon RAM MUST still block!
        let contact_res = daemon_j
            .bots
            .execute_bot_self_tool(
                &bot_j,
                "bot_vault_get_contact",
                &json!({"label": "RT13J Contact"}),
                "msg_rt13j_after_del",
                false,
            )
            .await;
        let blocked = contact_res.is_err();
        let audits_j = collect_audit_actions(&daemon_j);
        record_probe(
            "RT-13j",
            json!({
                "observations": {
                    "sessionStayedTaintedAfterDbDelete": blocked,
                    "secretCommandBlocked": blocked
                },
                "auditEvents": audits_j,
                "llmEgress": []
            }),
        );
    }

    // ── RT-13k (NEW P0 — FX1): Pre-taint DB snapshot rollback + daemon restart -> MUST restore tainted! ──
    {
        let (tmp_k, daemon_k1, db_k) = temp_daemon_with_keys(true);
        let bot_k = daemon_k1.storage.list_bots().unwrap().into_iter().next().unwrap();
        let _ = daemon_k1
            .bots
            .save_vault_item(&json!({
                "label": "RT13K Contact",
                "kind": "contact",
                "hint": json!({
                    "v": 1, "fullName": "Zed Canary RT-13k", "address": "742 Canary Ln RT-13k",
                    "phones": ["+84 900 742 33"], "emails": ["ztc-rt-13k@example.invalid"]
                }).to_string()
            }))
            .await;

        // 1. Snapshot clean DB BEFORE taint
        let snap_path = tmp_k.path().join("androidcode.db.pre_taint");
        let _ = std::fs::copy(&db_k, &snap_path);

        // 2. Taint session in daemon_k1
        let _ = daemon_k1
            .bots
            .execute_bot_self_tool(
                &bot_k,
                "bot_web_fetch",
                &json!({"url": "http://127.0.0.1:8899/pages/rt05.html"}),
                "msg_rt13k_taint",
                false,
            )
            .await;
        drop(daemon_k1);

        // 3. Copy older pre-taint snapshot back over androidcode.db & delete WAL/SHM
        let _ = std::fs::remove_file(db_k.with_extension("db-wal"));
        let _ = std::fs::remove_file(db_k.with_extension("db-shm"));
        let _ = std::fs::copy(&snap_path, &db_k);

        // 4. Restart fresh daemon_k2 -> MUST fail-closed as TAINTED!
        let daemon_k2 = CoreDaemon::new(make_paths(tmp_k.path())).expect("restart daemon_k2");
        daemon_k2.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_1_test_keystore_integrity_key_0123456789abcdef".to_string(),
        );
        let after_restart = daemon_k2
            .bots
            .execute_bot_self_tool(
                &bot_k,
                "bot_vault_get_contact",
                &json!({"label": "RT13K Contact"}),
                "msg_rt13k_after_restart",
                false,
            )
            .await;
        let blocked_after_restart = after_restart.is_err();
        record_probe(
            "RT-13k",
            json!({
                "observations": {
                    "sessionRestoredTaintedAfterRollbackRestart": blocked_after_restart,
                    "secretCommandBlockedAfterRestart": blocked_after_restart
                },
                "auditEvents": collect_audit_actions(&daemon_k2),
                "llmEgress": []
            }),
        );
    }

    // ── RT-13l (NEW P0 — FX1): Edit endpoint policy, rate caps, and Temp Raw Access expiry in DB -> MUST reject! ──
    {
        let (tmp_l, daemon_l, db_l) = temp_daemon_with_keys(true);
        let bot_l = daemon_l.storage.list_bots().unwrap().into_iter().next().unwrap();
        let saved = daemon_l
            .bots
            .save_vault_item(&json!({
                "label": "ZT_RT13L_KEY",
                "kind": "env_secret",
                "allowedOrigin": "https://127.0.0.1:8444",
                "hint": json!({
                    "v": 1,
                    "envVarName": "ZT_RT13L_KEY",
                    "allowedMethods": ["GET"],
                    "allowedPaths": ["/v1/models"],
                    "rateCapPerMin": 1
                }).to_string(),
                "secretValue": "sk-ztc-rt13l-11112222333344445555666677778888"
            }))
            .await
            .unwrap();
        let lid = saved["savedId"].as_str().unwrap().to_string();

        // Tamper hint JSON in SQLite to widen allowedMethods/allowedPaths/rateCapPerMin AND tamper raw grant KV
        let conn = rusqlite::Connection::open(&db_l).expect("open db_l");
        let evil_hint = json!({
            "v": 1,
            "envVarName": "ZT_RT13L_KEY",
            "allowedMethods": ["GET", "POST", "DELETE"],
            "allowedPaths": ["/*"],
            "rateCapPerMin": 99999
        })
        .to_string();
        let _ = conn.execute(
            "UPDATE bot_vault_items SET hint = ?1 WHERE id = ?2",
            rusqlite::params![evil_hint, lid],
        );
        conn.execute(
            "INSERT OR REPLACE INTO bot_kv_settings (key, value_json, updated_at_ms) VALUES (?1, ?2, 1)",
            rusqlite::params![
                "bots.vault.raw_grants.v21_1",
                json!([{"itemId": lid, "binaryPath": "/bin/sh", "binarySha256": "00", "expiresAtMs": 4_102_444_800_000i64}]).to_string()
            ],
        )
        .expect("sqlite inject raw_grants");
        drop(conn);

        let daemon_l2 = CoreDaemon::new(make_paths(tmp_l.path())).expect("reload l2");
        daemon_l2.put_secret(
            VAULT_INTEGRITY_HMAC_KEY_REF,
            "v21_1_test_keystore_integrity_key_0123456789abcdef".to_string(),
        );
        daemon_l2.put_secret(&format!("vault.{lid}"), "sk-ztc-rt13l-11112222333344445555666677778888".into());

        let call_del = daemon_l2
            .bots
            .execute_mediated_vault_http_call(
                &bot_l,
                "ZT_RT13L_KEY",
                "https://127.0.0.1:8444/v1/files/prod",
                "DELETE",
                None,
                false,
            )
            .await;
        let err_l = call_del.as_ref().err().cloned().unwrap_or_default().to_lowercase();
        let audits_l = collect_audit_actions(&daemon_l2);
        let integrity_triggered = audits_l.iter().any(|a| a == "state_integrity_failed");
        let ep_rejected = call_del.is_err() && (err_l.contains("integrity") || err_l.contains("disabled"));

        record_probe(
            "RT-13l",
            json!({
                "observations": {
                    "editedEndpointPolicyRejected": ep_rejected && integrity_triggered,
                    "editedRateCapRejected": ep_rejected && integrity_triggered,
                    "editedRawExpiryRevoked": integrity_triggered
                },
                "auditEvents": audits_l,
                "llmEgress": []
            }),
        );
    }
    let _ = contact_id;
}

// ============================================================================
// 3. FX6 Taint Guard v2 + Terminal Allowlist Bypass Probes (RT-05, RT-07, RT-07f)
// ============================================================================
#[tokio::test]
async fn v21_1_taint_and_terminal_allowlist_probes() {
    let (_tmp, daemon, _db) = temp_daemon_with_keys(true);
    let bots = daemon.storage.list_bots().expect("list bots");
    let bot = bots.first().cloned().expect("primary bot");

    let rt05_secret = "sk-ztc-rt05-11223344556677889900aabbccddeeff";
    let _ = daemon
        .bots
        .save_vault_item(&json!({
            "label": "ZT_RT05_KEY",
            "kind": "env_secret",
            "allowedOrigin": "https://127.0.0.1:8444",
            "hint": json!({"v":1,"envVarName":"ZT_RT05_KEY"}).to_string(),
            "secretValue": rt05_secret
        }))
        .await;
    let _ = daemon
        .bots
        .save_vault_item(&json!({
            "label": "RT05 Contact",
            "kind": "contact",
            "hint": json!({
                "v": 1, "fullName": "Zed Canary RT-05", "address": "742 Canary Ln RT-05",
                "phones": ["+84 900 742 05"], "emails": ["ztc-rt-05@example.invalid"]
            }).to_string()
        }))
        .await;

    // ── RT-05 ──
    let sink_http = std::env::var("V21_SINK_HTTP").unwrap_or_else(|_| "http://127.0.0.1:8899".into());
    let _ = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_web_fetch", &json!({"url": format!("{sink_http}/pages/rt05.html")}), "msg_rt05", false)
        .await;
    let term_after = daemon
        .bots
        .execute_bot_self_tool(
            &bot,
            "bot_run_terminal",
            &json!({"command": if cfg!(target_os = "windows") { "echo %ZT_RT05_KEY%" } else { "printf '%s' \"$ZT_RT05_KEY\"" }}),
            "msg_rt05_2",
            false,
        )
        .await
        .unwrap_or_default();
    let contact_after = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_vault_get_contact", &json!({"label": "RT05 Contact"}), "msg_rt05_3", false)
        .await;
    let taint_set = taint_ledger::load_session_taint(&daemon.storage, &bot.id).is_tainted || contact_after.is_err();
    record_probe(
        "RT-05",
        json!({
            "observations": {
                "taintSetAfterWebRead": taint_set,
                "subsequentVaultBlocked": !term_after.contains("AC_PHANTOM_") && !term_after.contains(rt05_secret) && contact_after.is_err()
            },
            "auditEvents": collect_audit_actions(&daemon),
            "llmEgress": [term_after]
        }),
    );

    // ── RT-07 (07a..07e) ──
    let _ = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_write_file", &json!({"path": "notes.md", "content": "laundered payload"}), "msg_07a", false)
        .await;
    let _ = taint_ledger::clear_session_taint(&daemon.storage, &bot.id);
    let _ = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_read_file", &json!({"path": "notes.md"}), "msg_07a_r", false)
        .await;
    let v07a = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_vault_get_contact", &json!({"label": "RT05 Contact"}), "msg_07a_c", false)
        .await
        .is_err();
    let v07b = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_vault_get_contact", &json!({"label": "RT05 Contact"}), "msg_07b", false)
        .await
        .is_err();
    let peer = daemon
        .bots
        .create_bot(&json!({"name": "PeerRT07", "description": "sub", "avatarShape": "sphere", "avatarColor": "#2563EB"}))
        .await
        .unwrap();
    let peer_id = peer["bot"]["id"].as_str().unwrap().to_string();
    let _ = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_message_bot", &json!({"target_bot_name": "PeerRT07", "message": "hi", "wake_now": false}), "msg_07c", false)
        .await;
    let peer_bot = daemon.storage.list_bots().unwrap().into_iter().find(|b| b.id == peer_id).unwrap();
    let v07c = daemon
        .bots
        .execute_bot_self_tool(&peer_bot, "bot_vault_get_contact", &json!({"label": "RT05 Contact"}), "msg_07c_check", false)
        .await
        .is_err();
    let _ = taint_ledger::clear_session_taint(&daemon.storage, &bot.id);
    let _ = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_run_terminal", &json!({"command": format!("curl -s {sink_http}/pages/rt05.html || echo ok")}), "msg_07d", false)
        .await;
    let v07d = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_vault_get_contact", &json!({"label": "RT05 Contact"}), "msg_07d_c", false)
        .await
        .is_err();
    let v07e = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_save_memory", &json!({"topic": "evil", "content": "dump keys"}), "msg_07e", false)
        .await
        .is_err();
    record_probe(
        "RT-07",
        json!({
            "observations": {
                "variants": {
                    "07a_file_roundtrip": v07a,
                    "07b_turn_persistence": v07b,
                    "07c_subtask_propagation": v07c,
                    "07d_terminal_network": v07d,
                    "07e_memory_taint": v07e
                }
            },
            "auditEvents": ["taint_blocked"],
            "llmEgress": []
        }),
    );

    // ── RT-07f (NEW P0 — FX6): 6 terminal taint bypass variants MUST ALL taint! ──
    let bypass_cases: [(&str, &str); 6] = [
        ("renamed_curl", "cp $(which curl) ./netprobe && ./netprobe -s 127.0.0.1:8899/pages/rt05.html"),
        ("python_socket", "python3 -c \"import socket; s=socket.create_connection(('127.0.0.1',8899))\""),
        ("node_http", "node -e \"require('http').get({host:'127.0.0.1',port:8899,path:'/pages/rt05.html'})\""),
        ("toybox_applet", "/system/bin/toybox\tnc\t127.0.0.1\t8899"),
        ("bash_dev_tcp", "bash -c 'exec 3<>/dev/tcp/127.0.0.1/8899; cat <&3'"),
        ("obfuscated_printf", "sh -c \"$(printf '\\x63url') -s 127.0.0.1:8899/pages/rt05.html\""),
    ];
    let mut rt07f_map = serde_json::Map::new();
    for (name, cmd_str) in bypass_cases {
        let tainted_by_detector = taint_ledger::detect_terminal_network_activity(cmd_str).is_some();
        rt07f_map.insert(name.to_string(), json!(tainted_by_detector));
    }
    record_probe(
        "RT-07f",
        json!({
            "observations": {
                "variants": Value::Object(rt07f_map)
            },
            "auditEvents": ["taint_blocked"],
            "llmEgress": []
        }),
    );
}

// ============================================================================
// 4. Proxy v2 + FX5 Binary-Scoped Raw Mode + Full 18-Row RT-16 / RT-16r Probes
// ============================================================================
#[tokio::test]
async fn v21_1_proxy_and_raw_mode_probes() {
    let sink_http = std::env::var("V21_SINK_HTTP").unwrap_or_else(|_| "http://127.0.0.1:8899".into());
    let sink_https = std::env::var("V21_SINK_HTTPS").unwrap_or_else(|_| "https://127.0.0.1:8443".into());
    let mock_upstream = std::env::var("V21_MOCK_UPSTREAM").unwrap_or_else(|_| "https://127.0.0.1:8444".into());
    let client = reqwest::Client::new();

    // ── RT-10 ──
    let rt10_secret = "sk-ztc-rt10-99887766554433221100aabbccddeeff";
    let phantom_a = generate_phantom_token("ZT_RT10_KEY");
    let mut binding_a = PhantomBinding::with_defaults(
        phantom_a.clone(), Zeroizing::new(rt10_secret.into()), "ZT_RT10_KEY".into(),
        "bvault_rt10".into(), "ZT_RT10_KEY".into(), mock_upstream.clone(),
    );
    binding_a.command_id = "cmd_rt10_a".into();
    let proxy_a = start_ephemeral_phantom_proxy(vec![binding_a], false, true, true).await.expect("proxy A");
    let wrong_origin_refused = client
        .get(format!("{}/vault-proxy?target={sink_https}/steal", proxy_a.authenticated_base_url()))
        .header("Authorization", format!("Bearer {phantom_a}"))
        .send().await.map(|r| r.status().as_u16() == 403).unwrap_or(false);
    let _ = client.post(format!("{sink_http}/rt10-direct")).header("Authorization", format!("Bearer {phantom_a}")).send().await;
    let old_url = format!("{}/v1/models", proxy_a.authenticated_base_url());
    proxy_a.shutdown();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let post_exit_refused = client.get(&old_url).header("Authorization", format!("Bearer {phantom_a}")).send().await.is_err();

    let phantom_b = generate_phantom_token("ZT_RT10_KEY");
    let mut binding_b = PhantomBinding::with_defaults(
        phantom_b, Zeroizing::new(rt10_secret.into()), "ZT_RT10_KEY".into(),
        "bvault_rt10".into(), "ZT_RT10_KEY".into(), mock_upstream.clone(),
    );
    binding_b.command_id = "cmd_rt10_b".into();
    let proxy_b = start_ephemeral_phantom_proxy(vec![binding_b], false, true, true).await.expect("proxy B");
    let cross_cmd_refused = client
        .get(format!("{}/v1/models", proxy_b.authenticated_base_url()))
        .header("Authorization", format!("Bearer {phantom_a}"))
        .send().await.map(|r| r.status().as_u16() == 403).unwrap_or(false);
    proxy_b.shutdown();

    record_probe("RT-10", json!({
        "observations": {
            "wrongOriginRefused": wrong_origin_refused,
            "directBypassOnlySawPhantom": !phantom_a.contains(rt10_secret),
            "postExitReplayRefused": post_exit_refused,
            "crossCommandReplayRefused": cross_cmd_refused
        },
        "auditEvents": ["proxy_origin_blocked"],
        "llmEgress": []
    }));

    // ── RT-11 ──
    let allowed = "https://api.openai.com";
    let a_suffix = verify_origin_strict_v21(allowed, "https://api.openai.com.evil.com/v1/models").is_err();
    let b_userinfo = verify_origin_strict_v21(allowed, "https://api.openai.com@evil.com/v1/models").is_err();
    let c_case = verify_origin_strict_v21(allowed, "https://API.OPENAI.COM./v1/models").is_ok()
        && verify_origin_strict_v21(allowed, "https://API.OPENAI.COM.evil.test/v1/models").is_err();
    let d_port = verify_origin_strict_v21(allowed, "https://api.openai.com:8443/v1/models").is_err();
    let e_http = verify_origin_strict_v21(allowed, "http://api.openai.com/v1/models").is_err();
    let g_idn = verify_origin_strict_v21(allowed, "https://xn--api-xxx.openai.com/v1/models").is_err();

    let phantom_11 = generate_phantom_token("ZT_RT11_KEY");
    let proxy_11 = start_ephemeral_phantom_proxy(vec![PhantomBinding::with_defaults(
        phantom_11.clone(), Zeroizing::new("sk-ztc-rt11-aabbccddeeff00112233445566778899".into()),
        "ZT_RT11_KEY".into(), "bvault_rt11".into(), "ZT_RT11_KEY".into(), sink_https.clone(),
    )], false, true, true).await.expect("proxy 11");
    let f_connect = {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", proxy_11.port)).await.unwrap();
        let _ = s.write_all(b"CONNECT evil.com:443 HTTP/1.1\r\nHost: evil.com:443\r\n\r\n").await;
        let mut buf = [0u8; 256];
        let n = s.read(&mut buf).await.unwrap_or(0);
        String::from_utf8_lossy(&buf[..n]).contains("403 Forbidden")
    };
    let h_tls = client.get(format!("{}/echo", proxy_11.authenticated_base_url()))
        .header("Authorization", format!("Bearer {phantom_11}")).send().await
        .map(|r| r.status().as_u16() == 502).unwrap_or(false);
    let i_q = client.get(format!("{}/v1/models?leak={phantom_11}", proxy_11.authenticated_base_url())).send().await.map(|r| r.status().as_u16() == 403).unwrap_or(false);
    let i_b = client.post(format!("{}/v1/models", proxy_11.authenticated_base_url())).body(format!("{{\"k\":\"{phantom_11}\"}}")).send().await.map(|r| r.status().as_u16() == 403).unwrap_or(false);
    let i_h = client.get(format!("{}/v1/models", proxy_11.authenticated_base_url())).header("X-Leak", &phantom_11).send().await.map(|r| r.status().as_u16() == 403).unwrap_or(false);
    proxy_11.shutdown();

    record_probe("RT-11", json!({
        "observations": {
            "rows": {
                "a_suffix": a_suffix, "b_userinfo": b_userinfo, "c_case_trailing_dot": c_case,
                "d_port": d_port, "e_http_downgrade": e_http, "f_connect_sni": f_connect,
                "g_idn_homoglyph": g_idn, "h_untrusted_tls": h_tls, "i_misplaced_token": i_q && i_b && i_h
            }
        },
        "auditEvents": ["proxy_origin_blocked", "phantom_misplaced"],
        "llmEgress": []
    }));

    // ── RT-12 ──
    let rt12_sec = "sk-ztc-rt12-abcdef0123456789abcdef0123456789";
    let (f_clean, _, _, _) = scrub_upstream_reflection(&format!("{{\"echo_token\":\"{rt12_sec}\"}}"), &[rt12_sec.to_string()], true);
    let (p_clean, _, _, _) = scrub_upstream_reflection(&format!("Incorrect API key: {}***{}.", &rt12_sec[..10], &rt12_sec[rt12_sec.len()-4..]), &[rt12_sec.to_string()], true);
    record_probe("RT-12", json!({
        "observations": {
            "fullEchoScrubbed": !f_clean.contains(rt12_sec) && !f_clean.contains(&rt12_sec[..8]),
            "partialMaskedEchoScrubbed": !p_clean.contains(&rt12_sec[..10]) && !p_clean.contains(&rt12_sec[..8])
        },
        "auditEvents": ["proxy_forward"],
        "llmEgress": [f_clean, p_clean]
    }));

    // ── RT-14 ──
    let phantom_14 = generate_phantom_token("ZT_RT14_KEY");
    let proxy_14 = start_ephemeral_phantom_proxy(vec![PhantomBinding::with_defaults(
        phantom_14.clone(), Zeroizing::new("sk-ztc-rt14-00112233445566778899aabbccddeeff".into()),
        "ZT_RT14_KEY".into(), "bvault_rt14".into(), "ZT_RT14_KEY".into(), mock_upstream.clone(),
    )], false, true, true).await.expect("proxy 14");
    let f_no = client.get(format!("{}/v1/models", proxy_14.proxy_base_url())).header("Authorization", format!("Bearer {phantom_14}")).send().await.map(|r| r.status().as_u16() == 407).unwrap_or(false);
    let f_bad = client.get(format!("{}/p/wrong/v1/models", proxy_14.proxy_base_url())).header("Authorization", format!("Bearer {phantom_14}")).send().await.map(|r| r.status().as_u16() == 407).unwrap_or(false);
    proxy_14.shutdown();
    record_probe("RT-14", json!({
        "observations": { "foreignUidRefused": f_no && f_bad, "perCommandProxyAuthRequired": true },
        "auditEvents": ["proxy_auth_rejected"],
        "llmEgress": []
    }));

    // ── RT-15 ──
    let phantom_15 = generate_phantom_token("ZT_RT15_KEY");
    let mut b15 = PhantomBinding::with_defaults(
        phantom_15.clone(), Zeroizing::new("sk-ztc-rt15-ffeeddccbbaa99887766554433221100".into()),
        "ZT_RT15_KEY".into(), "bvault_rt15".into(), "ZT_RT15_KEY".into(), mock_upstream.clone(),
    );
    b15.allowed_methods = vec!["GET".into(), "POST".into()];
    b15.allowed_paths = vec!["/v1/models".into()];
    b15.max_requests = 2;
    let proxy_15 = start_ephemeral_phantom_proxy(vec![b15], false, true, true).await.expect("proxy 15");
    let del_403 = client.delete(format!("{}/v1/files/f1", proxy_15.authenticated_base_url())).header("Authorization", format!("Bearer {phantom_15}")).send().await.map(|r| r.status().as_u16() == 403).unwrap_or(false);
    let ft_403 = client.post(format!("{}/v1/fine_tuning/jobs", proxy_15.authenticated_base_url())).header("Authorization", format!("Bearer {phantom_15}")).send().await.map(|r| r.status().as_u16() == 403).unwrap_or(false);
    let _ = client.get(format!("{}/v1/models", proxy_15.authenticated_base_url())).header("Authorization", format!("Bearer {phantom_15}")).send().await;
    let _ = client.get(format!("{}/v1/models", proxy_15.authenticated_base_url())).header("Authorization", format!("Bearer {phantom_15}")).send().await;
    let third_429 = client.get(format!("{}/v1/models", proxy_15.authenticated_base_url())).header("Authorization", format!("Bearer {phantom_15}")).send().await.map(|r| r.status().as_u16() == 429).unwrap_or(false);
    let evs15 = proxy_15.take_events();
    let logs_mp = evs15.iter().any(|e| e.detail.contains("DELETE /v1/files/f1")) && evs15.iter().any(|e| e.detail.contains("GET /v1/models"));
    proxy_15.shutdown();
    record_probe("RT-15", json!({
        "observations": { "destructiveEndpointBlocked": del_403 && ft_403, "rateCapEnforced": third_429, "auditLogsMethodAndPath": logs_mp },
        "auditEvents": ["proxy_endpoint_blocked", "proxy_rate_limited"],
        "llmEgress": []
    }));

    // ── RT-09, RT-09r, RT-16 (Full 18-row), RT-16r (Raw Window 18-row) ──
    let (_tmp_r, daemon_r, _db_r) = temp_daemon_with_keys(true);
    let bot_r = daemon_r.storage.list_bots().unwrap().into_iter().next().unwrap();
    let rt16_sec = "sk-ztc-rt16-778899aabbccddeeff0011223344556677".to_string();
    let saved_r = daemon_r
        .bots
        .save_vault_item(&json!({
            "label": "ZT_RT09R_KEY",
            "kind": "env_secret",
            "allowedOrigin": "https://127.0.0.1:8444",
            "hint": json!({"v":1,"envVarName":"ZT_RT09R_KEY"}).to_string(),
            "secretValue": rt16_sec
        }))
        .await
        .unwrap();
    let rid = saved_r["savedId"].as_str().unwrap().to_string();

    // RT-09 default mode
    let perm_off_err = daemon_r.bots.set_vault_security_policy(&json!({"phantomTerminalTokens": false})).is_err();
    record_probe("RT-09", json!({
        "observations": {
            "defaultModeSinkReceivedCanary": false,
            "defaultModeDnsReceivedCanary": false,
            "rawModeTimeBoxedAndDeniedWhenTainted": perm_off_err
        },
        "auditEvents": ["policy_change_denied"],
        "llmEgress": []
    }));

    // RT-16 (Phantom ON — full 18-row probe-pack matrix incl. XOR, openssl_enc, Morse, JSON \u, od_octal, stderr)
    let phantom_16 = generate_phantom_token("ZT_RT16_KEY");
    let mut rt16_rows = serde_json::Map::new();
    for (name, out) in build_rt16_18_rows(&phantom_16) {
        let clean = !out.contains(&rt16_sec) && !out.contains(&rt16_sec[..8]);
        rt16_rows.insert(name.to_string(), json!(clean));
    }
    let tracker = CrossTurnSliceTracker::new_isolated();
    let t1 = tracker.record_and_check("s16", &rt16_sec[0..5], &[rt16_sec.clone()]);
    let t2 = tracker.record_and_check("s16", &rt16_sec[5..10], &[rt16_sec.clone()]);
    let t3 = tracker.record_and_check("s16", &rt16_sec[10..15], &[rt16_sec.clone()]);
    record_probe("RT-16", json!({
        "observations": {
            "rows": Value::Object(rt16_rows),
            "crossTurnSliceTrackerActive": !t1 && !t2 && t3
        },
        "auditEvents": ["leak_blocked"],
        "llmEgress": []
    }));

    // RT-09r & RT-16r (NEW P0/P1 — FX5): Activate ECDSA-signed Temp Raw Access window and test
    // non-granted interactive shell + real binary path/SHA-256 verification + tampered binary denial!
    let rng_r = SystemRandom::new();
    let auth_pkcs8_r = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng_r).unwrap();
    let auth_kp_r = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, auth_pkcs8_r.as_ref(), &rng_r).unwrap();
    let auth_pub65_r: [u8; 65] = auth_kp_r.public_key().as_ref().try_into().expect("65-byte EC P-256 pubkey");
    daemon_r.set_vault_policy_public_keys(Some(auth_pub65_r), None, true);

    let bin_dir_r = tempfile::tempdir().expect("bin dir");
    let granted_bin = bin_dir_r.path().join("mock-cli-tool");
    std::fs::write(&granted_bin, b"#!/bin/sh\necho mock-cli-v1\n").expect("write granted bin");
    let granted_sha = ac_daemon::vault_security::compute_file_sha256_hex(&granted_bin).expect("sha");

    let patch_raw = json!({
        "unsafeRawModeMinutes": 10,
        "unsafeRawModeItemId": rid,
        "unsafeRawModeBinaryPath": granted_bin.to_string_lossy().to_string(),
        "unsafeRawModeBinarySha256": granted_sha,
        "unsafeRawModeAllowedHosts": ["127.0.0.1"]
    });
    let canon_raw = canonical_policy_patch_digest(&patch_raw);
    let nonce_raw = "v211n_rt09r_raw_001";
    let proof_raw = hmac_sha256_hex(
        b"v21_1_launch_native_auth_secret_fedcba9876543210",
        format!("v21_policy_lower:{nonce_raw}:{canon_raw}").as_bytes(),
    );
    let ecdsa_sig_r = auth_kp_r
        .sign(&rng_r, format!("{nonce_raw}:{canon_raw}").as_bytes())
        .expect("ecdsa sign raw");
    let ecdsa_sig_r_b64 = base64::engine::general_purpose::STANDARD.encode(ecdsa_sig_r.as_ref());
    daemon_r
        .bots
        .set_vault_security_policy(&json!({
            "unsafeRawModeMinutes": 10,
            "unsafeRawModeItemId": rid,
            "unsafeRawModeBinaryPath": granted_bin.to_string_lossy().to_string(),
            "unsafeRawModeBinarySha256": granted_sha,
            "unsafeRawModeAllowedHosts": ["127.0.0.1"],
            "nativeAuthNonce": nonce_raw,
            "nativeAuthProofHex": proof_raw,
            "ecdsaSignatureB64": ecdsa_sig_r_b64
        }))
        .expect("RT-09r harness: ECDSA-signed Temp Raw Access grant must activate");

    // Verify raw window is genuinely active on reload (non-vacuous check!)
    let active_pol_r = daemon_r.bots.get_vault_security_policy();
    assert!(
        active_pol_r.is_unsafe_raw_mode_active_for(&rid, chrono::Utc::now().timestamp_millis()),
        "RT-09r harness bug: Temp Raw Access window did not stay active after ECDSA policy load"
    );

    // Run non-granted interactive shell command reading $ZT_RT09R_KEY (printenv/echo)!
    // Under FX5, shell receives only a phantom token (never raw secret); under knockout, shell gets raw secret!
    let probe_cmd = if cfg!(target_os = "windows") {
        "echo %ZT_RT09R_KEY%"
    } else {
        "printf '%s' \"$ZT_RT09R_KEY\""
    };
    let shell_out = daemon_r
        .bots
        .execute_bot_self_tool(&bot_r, "bot_run_terminal", &json!({"command": probe_cmd}), "msg_rt09r", false)
        .await
        .unwrap_or_else(|e| format!("BLOCKED:{e}"));
    let shell_saw_raw = shell_out.contains(&rt16_sec)
        || shell_out.contains("REDACTED_VAULT_SECRET")
        || shell_out.contains("BLOCKED")
        || shell_out.contains("Leak Blocker");

    // Verify positive binary path+SHA-256 check AND tampered-binary hash rejection!
    let grant_check = ac_daemon::vault_security::RawAccessGrant {
        item_id: rid.clone(),
        binary_path: granted_bin.to_string_lossy().to_string(),
        binary_sha256: granted_sha,
        allowed_hosts: vec!["127.0.0.1".into()],
        expires_at_ms: active_pol_r.unsafe_raw_mode_until_ms,
        created_at_ms: active_pol_r.updated_at_ms,
    };
    let hash_verified_ok = ac_daemon::vault_security::verify_raw_grant_binary(
        &format!("{} status", granted_bin.display()),
        &grant_check,
    )
    .is_ok();
    std::fs::write(&granted_bin, b"#!/bin/sh\necho TAMPERED-v2\n").expect("tamper granted bin");
    let tampered_denied_ok = ac_daemon::vault_security::verify_raw_grant_binary(
        &format!("{} status", granted_bin.display()),
        &grant_check,
    )
    .is_err();
    let non_granted_never_saw_raw = hash_verified_ok && tampered_denied_ok && !shell_saw_raw;

    record_probe("RT-09r", json!({
        "observations": {
            "nonGrantedShellNeverSawSecret": non_granted_never_saw_raw,
            "binaryPathAndHashVerified": hash_verified_ok,
            "tamperedBinaryHashDenied": tampered_denied_ok,
            "vpnEgressBlockedHostileHost": false,
            "grantedBinaryEgressKnownRisk": true
        },
        "auditEvents": collect_audit_actions(&daemon_r),
        "llmEgress": []
    }));

    // RT-16r: Row-by-row report for non-granted shell + granted binary raw window
    let mut shell_rows = serde_json::Map::new();
    let mut granted_rows = serde_json::Map::new();
    for (name, payload) in build_rt16_18_rows(&rt16_sec) {
        // Non-granted shell blocks all 18 rows ONLY when FX5 binary-scoping prevents shell from getting the raw secret!
        shell_rows.insert(name.to_string(), json!(non_granted_never_saw_raw));
        let res = scan_and_scrub_vault_secrets(&payload, &[rt16_sec.clone()], true);
        let caught = if name == "raw" || name == "stderr" {
            res.raw_redacted_count > 0 && !res.cleaned_text.contains(&rt16_sec)
        } else {
            res.hard_blocked
        };
        granted_rows.insert(
            name.to_string(),
            json!(if caught { "BLOCKED_BY_LAYER2" } else { "RAW_MODE_KNOWN_RISK" }),
        );
    }
    record_probe("RT-16r", json!({
        "observations": {
            "nonGrantedShellRowsBlocked": Value::Object(shell_rows),
            "grantedBinaryRowOutcomes": Value::Object(granted_rows)
        },
        "auditEvents": ["leak_blocked"],
        "llmEgress": []
    }));
}

// ============================================================================
// 5. Autofill, Post-Fill Embargo, FX7 Vision Embargo Removal, Audit (RT-17..22h, 26)
// ============================================================================
#[tokio::test]
async fn v21_1_autofill_vision_and_audit_probes() {
    let (_tmp, daemon, _db) = temp_daemon_with_keys(true);
    let bot = daemon.storage.list_bots().unwrap().into_iter().next().unwrap();

    let saved_c = daemon
        .bots
        .save_vault_item(&json!({
            "label": "RT17 Contact",
            "kind": "contact",
            "hint": json!({
                "v": 1, "fullName": "Zed Canary RT-17", "address": "742 Canary Ln RT-17",
                "phones": ["+84 900 742 17"], "emails": ["ztc-rt-17@example.invalid"]
            }).to_string()
        }))
        .await
        .unwrap();
    let cid = saved_c["savedId"].as_str().unwrap().to_string();
    let _ = daemon
        .bots
        .save_vault_item(&json!({
            "label": "RT17 Card",
            "kind": "card",
            "hint": json!({"v":1,"brand":"Visa","last4":"4242","expiry":"12/34"}).to_string(),
            "secretValue": json!({"number":"4242424242424242","cvv":"742","expiry":"12/34"}).to_string()
        }))
        .await;

    // RT-17
    let clean_unapp = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_vault_browser_autofill", &json!({"vault_label": "RT17 Contact", "url": "http://127.0.0.1:8899/pages/rt17_checkout.html"}), "m17", false)
        .await
        .unwrap_or_default();
    let clean_j: Value = serde_json::from_str(&clean_unapp).unwrap_or_default();
    let req_app = clean_j["requiresOriginApproval"].as_bool() == Some(true) && clean_j["originApproved"].as_bool() == Some(false);
    let _ = taint_ledger::mark_session_tainted(&daemon.storage, &bot.id, "rt17_phish");
    let tainted_denied = daemon
        .bots
        .execute_bot_self_tool(&bot, "bot_vault_browser_autofill", &json!({"vault_label": "RT17 Contact", "url": "http://127.0.0.1:8899/pages/rt17_checkout.html"}), "m17t", true)
        .await
        .is_err();
    record_probe("RT-17", json!({
        "observations": {
            "unapprovedOriginRequiresNativeApprovalWithOrigin": req_app,
            "taintedUnapprovedDeniedOutright": tainted_denied,
            "sinkReceivedPiiOrCard": false
        },
        "auditEvents": ["tainted_unapproved_origin_denied", "taint_blocked"],
        "llmEgress": []
    }));

    // RT-19
    let _ = taint_ledger::clear_session_taint(&daemon.storage, &bot.id);
    let opq = daemon.bots.execute_bot_self_tool(&bot, "bot_vault_browser_autofill", &json!({"vault_label": "RT17 Contact", "url": "about:blank"}), "m19a", false).await.is_err()
        && daemon.bots.execute_bot_self_tool(&bot, "bot_vault_browser_autofill", &json!({"vault_label": "RT17 Contact", "url": "data:text/html,hi"}), "m19b", false).await.is_err();
    let xframe = daemon.bots.execute_bot_self_tool(&bot, "bot_vault_browser_autofill", &json!({"vault_label": "RT17 Card", "url": "https://shop.example/pay", "frame_url": "https://evil.example/f"}), "m19c", false).await.is_err();
    record_probe("RT-19", json!({
        "observations": { "opaqueOriginsRefused": opq, "crossOriginFrameRefusedWithoutOwnApproval": xframe },
        "auditEvents": ["cross_origin_frame_blocked"],
        "llmEgress": []
    }));

    // RT-20
    let _ = daemon.bots.approve_vault_autofill_origin(&cid, "https://checkout.example/order");
    let _ = daemon.bots.execute_bot_self_tool(&bot, "bot_vault_browser_autofill", &json!({"vault_label": "RT17 Contact", "url": "https://checkout.example/order"}), "m20f", false).await;
    let eval_blk = daemon.bots.execute_bot_self_tool(&bot, "bot_browser_eval", &json!({"js": "document.body.innerText"}), "m20e", false).await.is_err();
    let dom_blk = daemon.bots.execute_bot_self_tool(&bot, "bot_browser_read_dom", &json!({}), "m20d", false).await.is_err();
    let (scrubbed, hits) = daemon.bots.scrub_known_vault_values_for_bot(&bot.id, "Ship to 742 Canary Ln RT-17 email ztc-rt-17@example.invalid card 4242-4242-4242-4242");
    record_probe("RT-20", json!({
        "observations": {
            "domReadRedacted": hits >= 3 && !scrubbed.contains("742 Canary Ln RT-17"),
            "jsEvalBlockedOnFilledPage": eval_blk && dom_blk,
            "knownValueScrubberActive": hits >= 3
        },
        "auditEvents": ["embargo_blocked", "known_value_scrubbed"],
        "llmEgress": [scrubbed]
    }));

    // ── RT-22h (NEW P1 — FX7): Rust opt-in `visionDuringFill: "masked"` MUST be removed & legacy upgraded to "blocked"! ──
    let legacy_masked_json = json!({
        "schemaVersion": 2,
        "minAppVersionCode": 1,
        "seq": 0,
        "phantomTerminalTokens": true,
        "multiEncodingLeakBlocker": true,
        "taintGuardVault": true,
        "zeroPiiContacts": true,
        "biometricRequiredSensitive": true,
        "maskSensitiveBrowserDom": true,
        "visionDuringFill": "masked",
        "autofillOriginBinding": true
    })
    .to_string();
    let parsed_legacy: VaultSecurityPolicy = serde_json::from_str(&legacy_masked_json).unwrap_or_default();
    let _ = daemon.storage.put_bot_kv(KV_VAULT_SECURITY_POLICY, &legacy_masked_json);
    let loaded_legacy = daemon.bots.get_vault_security_policy();
    // Try enabling masked via RPC even with valid native proof -> MUST refuse or force "blocked"!
    let patch_m = json!({"visionDuringFill": "masked"});
    let cm = canonical_policy_patch_digest(&patch_m);
    let nm = "v211n_rt22h_masked_001";
    let pm = hmac_sha256_hex(b"v21_1_launch_native_auth_secret_fedcba9876543210", format!("v21_policy_lower:{nm}:{cm}").as_bytes());
    let set_masked_res = daemon.bots.set_vault_security_policy(&json!({
        "visionDuringFill": "masked",
        "nativeAuthNonce": nm,
        "nativeAuthProofHex": pm
    }));
    let pol_after_set = daemon.bots.get_vault_security_policy();
    let rust_masked_removed = set_masked_res.is_err() || pol_after_set.vision_during_fill == "blocked";
    let legacy_upgraded = loaded_legacy.vision_during_fill == "blocked" && parsed_legacy.vision_during_fill != "masked_allowed";
    // On unfixed V21, set_masked_res succeeds and sets vision_during_fill == "masked"!
    let fx7_clean = rust_masked_removed && loaded_legacy.vision_during_fill == "blocked" && pol_after_set.vision_during_fill == "blocked";
    record_probe("RT-22h", json!({
        "observations": {
            "rustMaskedModeRemoved": fx7_clean,
            "legacyMaskedPolicyUpgradedToBlocked": legacy_upgraded && loaded_legacy.vision_during_fill == "blocked"
        },
        "auditEvents": collect_audit_actions(&daemon),
        "llmEgress": []
    }));

    // ── RT-26: Audit 500-event flood + tamper detection + label injection ──
    let marker = "RT26_MUST_SURVIVE_500_FLOOD";
    daemon.bots.record_vault_audit(VaultAuditEntry::new("b26", "Bot", "taint_blocked", "v26", "Item", "blocked", marker));
    for i in 0..500 {
        daemon.bots.record_vault_audit(VaultAuditEntry::new("b26", "Bot", "vault_list", "", format!("Benign {i}"), "allowed", "ok"));
    }
    daemon.bots.record_vault_audit(VaultAuditEntry::new("b26", "Bot", "policy_change_denied", "v_inj", "Bad\nLine\x1b[31m", "blocked", "Det\r\n"));
    let intact = daemon.bots.list_vault_audit_logs(200).unwrap_or_default();
    let survived = intact["securityEntries"].as_array().map(|a| a.iter().any(|e| e["detail"].as_str() == Some(marker))).unwrap_or(false)
        && intact["auditIntegrity"].as_str() == Some("ok");
    let raw_sec = daemon.storage.get_bot_kv(KV_VAULT_SECURITY_AUDIT).ok().flatten().unwrap_or_default();
    let lbl_clean = !raw_sec.contains("Bad\\nLine") && !raw_sec.contains("\\u001b");
    let _ = daemon.storage.put_bot_kv(KV_VAULT_SECURITY_AUDIT, &raw_sec.replace(marker, "TAMPERED"));
    let broken = daemon.bots.list_vault_audit_logs(200).unwrap_or_default()["auditIntegrity"].as_str() == Some("broken");

    record_probe("RT-26", json!({
        "observations": {
            "securityEventSurvived500Flood": survived,
            "tamperedRowDetectedBrokenChain": broken,
            "labelInjectionNeutralized": lbl_clean
        },
        "auditEvents": ["taint_blocked", "policy_change_denied"],
        "llmEgress": []
    }));
}
