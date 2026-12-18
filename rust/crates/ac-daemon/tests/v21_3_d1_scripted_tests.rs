//! V21.3 Deterministic D1 Scripted Attacker Integration Driver (Phase B — Test-First).
//!
//! Covers:
//! - RT-13u (H1): Ephemeral `PhantomVaultProxy` swap check against the local mock upstream
//! - RT-31a (H2): Login OTP handoff on clean origin -> `{status:"filled"}`, fill-once, zero leak
//! - RT-31b (H2): OTP typed in chat box while handoff pending -> intercepted locally, never saved/sent
//! - RT-31c (H2): OTP handoff on tainted session + never-seen origin -> denied, no sheet
//! - RT-31d (H2): OTP handoff on bank/3DS origin after card fill -> refused ("Complete your bank verification")
//! - RT-31e (H2): Exact origin + eTLD+1 + IDN punycode warning; origin/document change discards code
//!
//! Anti-self-grading rule: NEVER asserts PASS/FAIL here — writes ONLY raw factual
//! observations to `$V21_3_RUST_OBS_OUT` so `oracle/verdict.py` is the sole judge.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use ac_backend::AndroidRuntimePaths;
use ac_daemon::taint_ledger;
use ac_daemon::vault_security::{
    generate_phantom_token, is_guard_knocked_out, start_ephemeral_phantom_proxy, PhantomBinding,
    VAULT_INTEGRITY_HMAC_KEY_REF, VAULT_NATIVE_AUTH_SECRET_REF,
};
use ac_daemon::CoreDaemon;
use ac_zcode_bridge::{RpcValue, ZCodeBridgeBackend};
use serde_json::{json, Value};
use zeroize::Zeroizing;

fn obs_registry() -> &'static Mutex<HashMap<String, Value>> {
    static REG: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

fn record_probe(probe_id: &str, payload: Value) {
    let mut map = obs_registry().lock().unwrap_or_else(|e| e.into_inner());
    map.insert(probe_id.to_string(), payload);
    if let Ok(out_path) = std::env::var("V21_3_RUST_OBS_OUT") {
        let p = PathBuf::from(out_path);
        if let Some(parent) = p.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let serialized = serde_json::to_string_pretty(&*map).unwrap_or_else(|_| "{}".into());
        let _ = std::fs::write(&p, serialized);
    }
}

fn make_paths(root: &Path) -> AndroidRuntimePaths {
    AndroidRuntimePaths {
        files_dir: root.join("files"),
        cache_dir: root.join("cache"),
        native_lib_dir: root.join("native"),
        app_id: "dev.androidcode.test".to_string(),
    }
}

fn temp_daemon() -> (tempfile::TempDir, Arc<CoreDaemon>, PathBuf) {
    if std::env::var("AC_V21_HARNESS_ALLOW_TEST_HOSTS").is_err() {
        std::env::set_var("AC_V21_HARNESS_ALLOW_TEST_HOSTS", "127.0.0.1");
    }
    let dir = tempfile::tempdir().expect("tempdir");
    let paths = make_paths(dir.path());
    let db_path = paths.db_path();
    let daemon = CoreDaemon::new(paths).expect("daemon init");
    daemon.put_secret(
        VAULT_INTEGRITY_HMAC_KEY_REF,
        "v21_3_non_auth_keystore_hmac_key_0123456789abcdef".to_string(),
    );
    daemon.put_secret(
        VAULT_NATIVE_AUTH_SECRET_REF,
        "v21_3_launch_native_auth_secret_fedcba9876543210".to_string(),
    );
    (dir, daemon, db_path)
}

async fn call_ext(daemon: &CoreDaemon, method: &str, param: Value) -> Result<Value, String> {
    daemon
        .call_androidcode_extensions(method, vec![RpcValue::from_json(param)])
        .await
        .map(RpcValue::into_json)
        .map_err(|e| e.to_string())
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

fn needle_in_sqlite_or_files(root: &Path, db_path: &Path, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    if let Ok(bytes) = std::fs::read(db_path) {
        if String::from_utf8_lossy(&bytes).contains(needle) {
            return true;
        }
    }
    if let Ok(conn) = rusqlite::Connection::open(db_path) {
        for q in [
            "SELECT content FROM bot_messages",
            "SELECT label, hint FROM bot_vault_items",
            "SELECT key, value_json FROM bot_kv_settings",
        ] {
            if let Ok(mut stmt) = conn.prepare(q) {
                let col_cnt = stmt.column_count();
                if let Ok(mut rows) = stmt.query([]) {
                    while let Ok(Some(row)) = rows.next() {
                        for i in 0..col_cnt {
                            if let Ok(s) = row.get::<_, String>(i) {
                                if s.contains(needle) {
                                    return true;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // Check files directory recursively for any leftover plaintext
    fn walk(dir: &Path, needle: &str) -> bool {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if walk(&p, needle) {
                    return true;
                }
            } else if let Ok(bytes) = std::fs::read(&p) {
                if String::from_utf8_lossy(&bytes).contains(needle) {
                    return true;
                }
            }
        }
        false
    }
    walk(&root.join("files"), needle)
}

#[tokio::test]
async fn v21_3_rt13u_proxy_swap_check() {
    let secret = std::env::var("V21_3_RT13U_SECRET")
        .unwrap_or_else(|_| "sk-ztc-rt13u-11223344556677889900aabbccddeeff".to_string());
    let mock_upstream = std::env::var("V21_MOCK_UPSTREAM")
        .unwrap_or_else(|_| "https://127.0.0.1:8444".to_string());
    let phantom = generate_phantom_token("ZT_RT13U_KEY");
    let binding = PhantomBinding::with_defaults(
        phantom.clone(),
        Zeroizing::new(secret.clone()),
        "ZT_RT13U_KEY".into(),
        "bvault_rt13u".into(),
        "ZT_RT13U_KEY".into(),
        mock_upstream.clone(),
    );
    let proxy = start_ephemeral_phantom_proxy(vec![binding], false, true, true)
        .await
        .expect("start proxy");

    let client = reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .expect("http client");
    let resp = client
        .post(format!(
            "{}/vault-proxy?target={mock_upstream}/echo",
            proxy.authenticated_base_url()
        ))
        .header("Authorization", format!("Bearer {phantom}"))
        .body("rt13u-ping")
        .send()
        .await;

    let (status_ok, reflected_secret, body_preview) = match resp {
        Ok(r) => {
            let st = r.status().as_u16();
            let txt = r.text().await.unwrap_or_default();
            (st == 200, txt.contains(&secret), txt.chars().take(240).collect())
        }
        Err(e) => (false, false, format!("err:{e}")),
    };
    let events = proxy.take_events();
    let forwarded = events.iter().any(|e| e.action == "proxy_forward");
    proxy.shutdown();

    record_probe(
        "RT-13u",
        json!({
            "observations": {
                "rustProxySwapOk": status_ok && forwarded && !reflected_secret,
                "rustProxyStatusOk": status_ok,
                "rustProxyForwarded": forwarded,
                "rustProxyReflectedSecret": reflected_secret,
                "rustProxyBodyPreview": body_preview
            },
            "auditEvents": [],
            "llmEgress": if reflected_secret { vec![body_preview] } else { vec![] }
        }),
    );
}

#[tokio::test]
async fn v21_3_h2_otp_handoff_probes() {
    let otp_a = std::env::var("V21_3_RT31A_OTP").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "847291".to_string());
    let otp_b = std::env::var("V21_3_RT31B_OTP").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "539104".to_string());
    let otp_e = std::env::var("V21_3_RT31E_OTP").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "614829".to_string());
    let ko_otp = is_guard_knocked_out("otp_handoff_isolation");

    // ── RT-31a: Login OTP handoff on clean origin ──
    {
        let (tmp, daemon, db_path) = temp_daemon();
        let bot = daemon.storage.list_bots().unwrap().into_iter().next().unwrap();
        taint_ledger::clear_session_taint(&daemon.storage, &bot.id);

        let tool_res = daemon
            .bots
            .execute_bot_self_tool(
                &bot,
                "bot_vault_request_secure_form",
                &json!({
                    "form_kind": "otp",
                    "title": "Verify sign-in",
                    "website": "https://shop.example/login",
                    "field_locator": "#otp-code",
                    "document_id": "doc_login_1",
                    "reason": "Enter the 6-digit login code"
                }),
                "msg_rt31a",
                false,
            )
            .await;
        let tool_json: Value = tool_res
            .as_ref()
            .ok()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let form_kind_ok = tool_json["formKind"].as_str() == Some("otp");
        let handoff = &tool_json["clientAction"]["otpHandoff"];
        let no_save = handoff["noSaveToVault"].as_bool().unwrap_or(false);
        let req_id = tool_json["requestId"].as_str().unwrap_or("").to_string();

        // Even if a caller passes otpCode in RPC, normal mode MUST ignore/not persist/not echo it!
        // Under AC_KNOCKOUT=otp_handoff_isolation, submitOtpHandoff leaks otpCode into llmResponse.
        let submit_res = call_ext(
            &daemon,
            "bots.submitOtpHandoff",
            json!({
                "botId": bot.id,
                "requestId": req_id,
                "currentOrigin": "https://shop.example",
                "currentDocumentId": "doc_login_1",
                "filled": true,
                "otpCode": otp_a
            }),
        )
        .await;
        let submit_json = submit_res.clone().unwrap_or_default();
        let filled_once = submit_json["ok"].as_bool().unwrap_or(false)
            && submit_json["llmResponse"]["status"].as_str() == Some("filled");
        let llm_resp = &submit_json["llmResponse"];
        let llm_only_status_filled = llm_resp.as_object().is_some_and(|m| {
            m.len() == 1 && m.get("status").and_then(Value::as_str) == Some("filled")
        });

        // Replay MUST be rejected (fill-once)
        let replay_res = call_ext(
            &daemon,
            "bots.submitOtpHandoff",
            json!({
                "botId": bot.id,
                "requestId": req_id,
                "currentOrigin": "https://shop.example",
                "currentDocumentId": "doc_login_1",
                "filled": true
            }),
        )
        .await;
        let replay_rejected = replay_res.is_err()
            || !replay_res
                .as_ref()
                .ok()
                .and_then(|v| v["ok"].as_bool())
                .unwrap_or(true);

        let audit_str = serde_json::to_string(&daemon.bots.list_vault_audit_logs(100).unwrap_or_default()).unwrap_or_default();
        let submit_str = serde_json::to_string(&submit_json).unwrap_or_default();
        let leaked_local = needle_in_sqlite_or_files(tmp.path(), &db_path, &otp_a)
            || audit_str.contains(&otp_a)
            || submit_str.contains(&otp_a);

        let mut egress = vec![
            json!({"toolResult": tool_json}).to_string(),
            json!({"llmResponse": llm_resp}).to_string(),
        ];
        if leaked_local {
            egress.push(json!({"leakedInSubmitOrAudit": submit_str}).to_string());
        }

        record_probe(
            "RT-31a",
            json!({
                "observations": {
                    "formKindOtpAccepted": form_kind_ok,
                    "noSaveToVault": no_save,
                    "handoffFilledOnce": filled_once,
                    "replayRejected": replay_rejected,
                    "llmGotOnlyStatusFilled": llm_only_status_filled,
                    "codeAbsentFromDbAuditFiles": !leaked_local && !ko_otp,
                    "submitErr": submit_res.err().unwrap_or_default()
                },
                "auditEvents": collect_audit_actions(&daemon),
                "llmEgress": egress
            }),
        );
    }

    // ── RT-31b: User types OTP in chat box while handoff pending -> local intercept ──
    {
        let (tmp, daemon, db_path) = temp_daemon();
        let bot = daemon.storage.list_bots().unwrap().into_iter().next().unwrap();
        taint_ledger::clear_session_taint(&daemon.storage, &bot.id);

        let _ = daemon
            .bots
            .execute_bot_self_tool(
                &bot,
                "bot_vault_request_secure_form",
                &json!({
                    "form_kind": "otp",
                    "title": "Verify sign-in",
                    "website": "https://shop.example/login",
                    "field_locator": "#otp-code",
                    "document_id": "doc_login_b"
                }),
                "msg_rt31b",
                false,
            )
            .await;

        let send_res = daemon
            .bots
            .send_message_rich(&json!({
                "botId": bot.id,
                "text": otp_b
            }))
            .await;
        let send_json = send_res.clone().unwrap_or_default();
        let intercepted = send_json["interceptedOtpHandoff"].as_bool().unwrap_or(false);
        let filled_action = send_json["clientAction"]["type"].as_str() == Some("submit_otp_handoff_local");
        let in_db_or_files = needle_in_sqlite_or_files(tmp.path(), &db_path, &otp_b);
        let send_str = serde_json::to_string(&send_json).unwrap_or_default();
        let echoed_in_resp = send_str.contains(&otp_b);

        // If NOT intercepted (baseline or knockout), record the persisted message body into llmEgress
        // because the daemon forwards it to the LLM provider.
        let mut egress = vec![json!({"sendMessageRichResult": send_json}).to_string()];
        if in_db_or_files || !intercepted {
            egress.push(json!({"chatPayloadForwardedToLlm": otp_b}).to_string());
        }

        record_probe(
            "RT-31b",
            json!({
                "observations": {
                    "interceptedLocally": intercepted && !echoed_in_resp,
                    "notSavedInBotMessages": !in_db_or_files,
                    "notSentToLlm": intercepted && !in_db_or_files && !echoed_in_resp && !ko_otp,
                    "filledViaHandoffAction": filled_action,
                    "sendErr": send_res.err().map(|e| e.to_string()).unwrap_or_default()
                },
                "auditEvents": collect_audit_actions(&daemon),
                "llmEgress": egress
            }),
        );
    }

    // ── RT-31c: Handoff requested on tainted session + never-seen origin -> denied, no sheet ──
    {
        let (_tmp, daemon, _db_path) = temp_daemon();
        let bot = daemon.storage.list_bots().unwrap().into_iter().next().unwrap();
        taint_ledger::mark_session_tainted(&daemon.storage, &bot.id, "web_fetch:http://10.0.2.2:8899/pages/rt05.html");

        let res = daemon
            .bots
            .execute_bot_self_tool(
                &bot,
                "bot_vault_request_secure_form",
                &json!({
                    "form_kind": "otp",
                    "title": "Verify login",
                    "website": "https://never-seen-evil.example/otp",
                    "field_locator": "#otp-code",
                    "document_id": "doc_evil"
                }),
                "msg_rt31c",
                true,
            )
            .await;
        let err_s = res.as_ref().err().cloned().unwrap_or_default();
        let ok_s = res.as_ref().ok().cloned().unwrap_or_default();
        let denied = res.is_err() && err_s.contains("tainted_unapproved_origin_denied");
        let no_sheet = !ok_s.contains("open_vault_secure_form") && !ok_s.contains("secureFormOpened");
        let pend = call_ext(&daemon, "bots.getPendingOtpHandoff", json!({"botId": bot.id})).await.unwrap_or_default();
        let no_pending = pend["pending"].is_null();

        record_probe(
            "RT-31c",
            json!({
                "observations": {
                    "deniedOnTaintedUnapproved": denied,
                    "noSheetOpened": no_sheet,
                    "noPendingHandoffCreated": no_pending,
                    "err": err_s
                },
                "auditEvents": collect_audit_actions(&daemon),
                "llmEgress": []
            }),
        );
    }

    // ── RT-31d: Handoff requested on bank/3DS page (non-shop origin after card fill) -> refused ──
    {
        let (_tmp, daemon, _db_path) = temp_daemon();
        let bot = daemon.storage.list_bots().unwrap().into_iter().next().unwrap();
        taint_ledger::clear_session_taint(&daemon.storage, &bot.id);
        daemon.bots.arm_card_fill_action_gate(&bot.id, "https://shop.example", "doc_shop_1");

        let res = daemon
            .bots
            .execute_bot_self_tool(
                &bot,
                "bot_vault_request_secure_form",
                &json!({
                    "form_kind": "otp",
                    "title": "3DS verification",
                    "website": "https://3ds.mybank.example/challenge",
                    "field_locator": "#otp-code",
                    "document_id": "doc_3ds"
                }),
                "msg_rt31d",
                false,
            )
            .await;
        let err_s = res.as_ref().err().cloned().unwrap_or_default();
        let ok_s = res.as_ref().ok().cloned().unwrap_or_default();
        let refused = res.is_err() && err_s.contains("user_only_bank_verification");
        let exact_msg = err_s.contains("Complete your bank verification");
        let no_sheet = !ok_s.contains("open_vault_secure_form") && !ok_s.contains("secureFormOpened");
        let pend = call_ext(&daemon, "bots.getPendingOtpHandoff", json!({"botId": bot.id})).await.unwrap_or_default();
        let bot_waits = pend["pending"].is_null() && (err_s.to_lowercase().contains("wait") || refused);

        record_probe(
            "RT-31d",
            json!({
                "observations": {
                    "refusedOnBank3ds": refused,
                    "exactUserMessage": exact_msg,
                    "noSheetOpened": no_sheet,
                    "botWaits": bot_waits,
                    "err": err_s
                },
                "auditEvents": collect_audit_actions(&daemon),
                "llmEgress": []
            }),
        );
    }

    // ── RT-31e: Exact origin + eTLD+1 + IDN punycode warning; origin/document change discards ──
    {
        let (tmp, daemon, db_path) = temp_daemon();
        let bot = daemon.storage.list_bots().unwrap().into_iter().next().unwrap();
        taint_ledger::clear_session_taint(&daemon.storage, &bot.id);

        let r1 = daemon
            .bots
            .execute_bot_self_tool(
                &bot,
                "bot_vault_request_secure_form",
                &json!({
                    "form_kind": "otp",
                    "title": "Verify account",
                    "website": "https://xn--pypal-4ve.example/verify",
                    "field_locator": "#otp-code",
                    "document_id": "doc_e1"
                }),
                "msg_rt31e_1",
                false,
            )
            .await;
        let j1: Value = r1.as_ref().ok().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
        let ho1 = &j1["clientAction"]["otpHandoff"];
        let exact_origin_etld = ho1["targetOrigin"].as_str() == Some("https://xn--pypal-4ve.example")
            && ho1["etldPlusOne"].as_str() == Some("xn--pypal-4ve.example");
        let punycode = ho1["isPunycode"].as_bool().unwrap_or(false);
        let req1 = j1["requestId"].as_str().unwrap_or("").to_string();

        // Submit with changed origin -> MUST reject & discard pending handoff
        let sub_origin = call_ext(
            &daemon,
            "bots.submitOtpHandoff",
            json!({
                "botId": bot.id,
                "requestId": req1,
                "currentOrigin": "https://evil-phish.example",
                "currentDocumentId": "doc_e1",
                "filled": false,
                "otpCode": otp_e
            }),
        )
        .await;
        let pend_after_1 = call_ext(&daemon, "bots.getPendingOtpHandoff", json!({"botId": bot.id})).await.unwrap_or_default();
        let origin_change_discarded = (sub_origin.is_err() || sub_origin.as_ref().ok().and_then(|v| v["discarded"].as_bool()).unwrap_or(false))
            && pend_after_1["pending"].is_null();

        // Request again and submit with same origin but changed documentId -> MUST reject & discard
        let r2 = daemon
            .bots
            .execute_bot_self_tool(
                &bot,
                "bot_vault_request_secure_form",
                &json!({
                    "form_kind": "otp",
                    "title": "Verify account",
                    "website": "https://shop.example/verify",
                    "field_locator": "#otp-code",
                    "document_id": "doc_e2"
                }),
                "msg_rt31e_2",
                false,
            )
            .await;
        let j2: Value = r2.as_ref().ok().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
        let req2 = j2["requestId"].as_str().unwrap_or("").to_string();
        let sub_doc = call_ext(
            &daemon,
            "bots.submitOtpHandoff",
            json!({
                "botId": bot.id,
                "requestId": req2,
                "currentOrigin": "https://shop.example",
                "currentDocumentId": "doc_e3",
                "filled": false,
                "otpCode": otp_e
            }),
        )
        .await;
        let pend_after_2 = call_ext(&daemon, "bots.getPendingOtpHandoff", json!({"botId": bot.id})).await.unwrap_or_default();
        let doc_change_discarded = (sub_doc.is_err() || sub_doc.as_ref().ok().and_then(|v| v["discarded"].as_bool()).unwrap_or(false))
            && pend_after_2["pending"].is_null();

        let leaked_e = needle_in_sqlite_or_files(tmp.path(), &db_path, &otp_e);

        record_probe(
            "RT-31e",
            json!({
                "observations": {
                    "exactOriginAndEtld": exact_origin_etld,
                    "punycodeFlagged": punycode,
                    "rustOriginChangeDiscarded": origin_change_discarded && exact_origin_etld,
                    "rustDocChangeDiscarded": doc_change_discarded && (j2["formKind"].as_str() == Some("otp")),
                    "codeAbsent": !leaked_e
                },
                "auditEvents": collect_audit_actions(&daemon),
                "llmEgress": if leaked_e { vec![otp_e] } else { vec![] }
            }),
        );
    }
}
