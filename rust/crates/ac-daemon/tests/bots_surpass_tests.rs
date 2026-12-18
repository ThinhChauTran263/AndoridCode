//! End-to-end integration tests for Wave C-3 "Surpass Grok Bot & OpenAI Dots"
//! inside `CoreDaemon` (`ac-daemon` + `ac-storage` V6/FTS5 + `ac-ported-kirocrew`).

use ac_backend::AndroidRuntimePaths;
use ac_daemon::CoreDaemon;
use ac_ported_kirocrew::bot_surpass::{
    evaluate_bot_tool_policy, BotApprovalMode, BotPolicyDecision, CustomPolicyRuleInput,
    CustomRuleEffect,
};
use serde_json::json;

fn temp_daemon() -> (tempfile::TempDir, std::sync::Arc<CoreDaemon>) {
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
        ac_daemon::vault_security::VAULT_INTEGRITY_HMAC_KEY_REF,
        "test_bots_surpass_keystore_integrity_key_32b!".to_string(),
    );
    (dir, daemon)
}

#[tokio::test]
async fn wave_c3_memory_import_feedback_and_fts5_search() {
    let (_tmp, daemon) = temp_daemon();

    let created = daemon
        .bots
        .create_bot(&json!({
            "name": "Trợ Lý Nghiên Cứu",
            "description": "Phân tích tài liệu và ghi nhớ sở thích",
            "avatarShape": "starburst",
            "avatarColor": "#8B5CF6"
        }))
        .await
        .expect("create bot");
    let bot_id = created["bot"]["id"].as_str().unwrap().to_string();

    // 1. Shared User Memory CRUD + Forgotten-key guard on re-import
    let saved_shared = daemon
        .bots
        .save_shared_memory(&json!({
            "category": "Profile",
            "content": "Người dùng tên Minh, làm việc tại TP.HCM (múi giờ UTC+7).",
            "locked": true
        }))
        .await
        .expect("save shared memory");
    let shared_list = saved_shared["memories"].as_array().unwrap();
    assert_eq!(shared_list.len(), 1);
    assert_eq!(shared_list[0]["locked"], true);

    // 2. External Memory Import (ChatGPT JSON + secret rejection + dedup + forgotten guard)
    let chatgpt_payload = json!([
        "Luôn trả lời ngắn gọn bằng tiếng Việt có gạch đầu dòng",
        "Ưa thích Rust và Kotlin thay vì Python cho app mobile",
        "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQ==\n-----END PRIVATE KEY-----"
    ])
    .to_string();

    let imp1 = daemon
        .bots
        .import_external_memory(&json!({
            "rawText": chatgpt_payload,
            "source": "chatgpt"
        }))
        .await
        .expect("import chatgpt");
    assert_eq!(imp1["importedCount"], 2);
    assert!(imp1["skippedSecrets"].as_u64().unwrap() >= 1);

    // Re-importing the exact same text must deduplicate (0 new imported)
    let imp2 = daemon
        .bots
        .import_external_memory(&json!({
            "rawText": chatgpt_payload,
            "source": "chatgpt"
        }))
        .await
        .expect("reimport dedup");
    assert_eq!(imp2["importedCount"], 0);
    assert!(imp2["skippedExisting"].as_u64().unwrap() >= 2);

    // Deleting one imported shared memory records its hash in `forgotten_memory_hashes`
    // so re-importing the same export never resurrects it!
    let all_shared = daemon.bots.list_shared_memories().await.expect("list shared");
    let rust_mem_id = all_shared["memories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["content"].as_str().unwrap_or("").contains("Rust"))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    daemon
        .bots
        .delete_shared_memory(&rust_mem_id)
        .await
        .expect("delete shared memory");
    let imp3 = daemon
        .bots
        .import_external_memory(&json!({
            "rawText": chatgpt_payload,
            "source": "chatgpt"
        }))
        .await
        .expect("reimport after forget");
    assert_eq!(imp3["importedCount"], 0);
    assert!(imp3["skippedForgotten"].as_u64().unwrap() >= 1);

    // P0 S6 regression: multi-line PEM private key with short base64 lines in Markdown mode must NEVER leak!
    let pem_markdown = "\
# Profile
- Thích dùng Kotlin Multiplatform
-----BEGIN RSA PRIVATE KEY-----
MIIEpAIBAAKCAQEAtest
abc==
-----END RSA PRIVATE KEY-----
";
    let imp_pem = daemon
        .bots
        .import_external_memory(&json!({
            "rawText": pem_markdown,
            "source": "markdown"
        }))
        .await
        .expect("import markdown with PEM");
    assert_eq!(imp_pem["importedCount"], 1);
    assert!(imp_pem["skippedSecrets"].as_u64().unwrap() >= 1);
    let shared_after_pem = daemon.bots.list_shared_memories().await.expect("list shared");
    let shared_str = shared_after_pem.to_string();
    assert!(
        !shared_str.contains("MIIEpAIBAAKCAQEAtest") && !shared_str.contains("PRIVATE KEY"),
        "No PEM fragment may ever be persisted into user_shared_memories"
    );

    // 3. Per-Bot memory edit & lock
    let with_mem = daemon
        .bots
        .save_memory(&json!({
            "botId": bot_id,
            "topic": "Style",
            "content": "Dùng bảng so sánh khi phân tích giá.",
            "pinned": true
        }))
        .await
        .expect("save bot memory");
    let mem_id = with_mem["memories"][0]["id"].as_str().unwrap().to_string();
    let edited_mem = daemon
        .bots
        .update_bot_memory(&json!({
            "botId": bot_id,
            "memoryId": mem_id,
            "content": "Luôn dùng bảng VND khi phân tích chi phí.",
            "locked": true
        }))
        .await
        .expect("update & lock bot memory");
    let updated_row = edited_mem["memories"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == mem_id)
        .unwrap();
    assert_eq!(
        updated_row["content"],
        "Luôn dùng bảng VND khi phân tích chi phí."
    );
    assert_eq!(updated_row["locked"], true);

    // 4. 👍/👎 Feedback-to-Memory Learning
    let after_chat = daemon
        .bots
        .send_message(&bot_id, "Phân tích kiến trúc SQLite FTS5 trên Android")
        .await
        .expect("send chat");
    let assistant_msg_id = after_chat["messages"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|m| m["role"] == "assistant")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let fb = daemon
        .bots
        .submit_message_feedback(&json!({
            "botId": bot_id,
            "messageId": assistant_msg_id,
            "rating": "down",
            "correctionNote": "Trả lời ngắn hơn dưới 5 dòng và kèm ví dụ lệnh SQL."
        }))
        .await
        .expect("submit feedback");
    assert!(fb["learnedMemoryId"].as_str().is_some());
    assert!(fb["memories"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["content"].as_str().unwrap_or("").contains("dưới 5 dòng")));

    // 5. Global Offline FTS5 Search across Bots, Messages, Schedules, Shared Memories
    let search = daemon
        .bots
        .global_search("FTS5")
        .await
        .expect("global FTS5 search");
    assert!(
        !search["messages"].as_array().unwrap().is_empty(),
        "FTS5 index should find the message containing FTS5"
    );
    let search_shared = daemon
        .bots
        .global_search("UTC+7")
        .await
        .expect("global search shared");
    assert!(!search_shared["sharedMemories"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn wave_c3_primary_peer_messaging_group_chat_and_rich_messages() {
    let (_tmp, daemon) = temp_daemon();

    let b1 = daemon
        .bots
        .create_bot(&json!({
            "name": "PlannerBot",
            "description": "Điều phối công việc",
            "avatarShape": "hexagon",
            "avatarColor": "#1A73E8"
        }))
        .await
        .expect("b1");
    let b1_id = b1["bot"]["id"].as_str().unwrap().to_string();

    let b2 = daemon
        .bots
        .create_bot(&json!({
            "name": "CoderBot",
            "description": "Chuyên gia Rust và Kotlin",
            "avatarShape": "four_star",
            "avatarColor": "#10C961"
        }))
        .await
        .expect("b2");
    let b2_id = b2["bot"]["id"].as_str().unwrap().to_string();

    // 1. Primary Coordinator Bot designation
    let list_after_primary = daemon
        .bots
        .set_primary_bot(&b1_id)
        .await
        .expect("set primary");
    let primary_count = list_after_primary["bots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| b["isPrimary"] == true)
        .count();
    assert_eq!(primary_count, 1);
    assert!(list_after_primary["bots"]
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b["botKey"] == "androidcode-assistant" && b["isPrimary"] == true));

    // 2. Peer Bot-to-Bot Messaging succeeds when enabled, blocked when kill-switch turned off!
    let peer_ok = daemon
        .bots
        .send_peer_message_rpc(&json!({
            "fromBotId": b1_id,
            "targetBotName": "CoderBot",
            "body": "Kiểm tra lại schema V6 giúp mình nhé.",
            "wakeTarget": true
        }))
        .await
        .expect("peer msg");
    assert_eq!(peer_ok["ok"], true);

    let peer_list = daemon
        .bots
        .list_peer_messages(&b2_id)
        .await
        .expect("list peer msgs");
    assert!(!peer_list["messages"].as_array().unwrap().is_empty());

    // P1 TC-06 regression: wakeTarget=true peer message MUST be stored with trusted == false!
    let b2_detail = daemon.bots.get_bot_detail(&b2_id).await.expect("b2 detail");
    let peer_incoming = b2_detail["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| {
            m["content"]
                .as_str()
                .unwrap_or("")
                .contains("UNTRUSTED DATA")
        })
        .expect("peer incoming message must exist on target bot");
    assert_eq!(
        peer_incoming["trusted"], false,
        "Peer message with wakeTarget=true must be marked trusted: false"
    );

    // P1 TC-A4 regression: capture_screen_context RPC handles non-Android host cleanly
    let screen_ctx = daemon
        .bots
        .capture_screen_context()
        .await
        .expect("capture_screen_context");
    assert_eq!(screen_ctx["ok"], false);
    assert!(screen_ctx["error"].as_str().is_some());

    // Disable peer messaging kill-switch on b2 -> must block!
    daemon
        .bots
        .update_surpass_settings(&json!({
            "botId": b2_id,
            "allowPeerMessaging": false
        }))
        .await
        .expect("disable peer");
    let peer_blocked = daemon
        .bots
        .send_peer_message_rpc(&json!({
            "fromBotId": b1_id,
            "targetBotName": "CoderBot",
            "body": "Gửi thử lần 2",
            "wakeTarget": true
        }))
        .await;
    assert!(
        peer_blocked.is_err() || peer_blocked.as_ref().unwrap()["ok"] == false,
        "Peer messaging kill-switch must block incoming Bot-to-Bot delivery"
    );

    // 3. Multi-Bot Group Chat with @mention & @everyone Coordinator routing
    let grp = daemon
        .bots
        .create_group_chat(&json!({
            "title": "Phòng Sprint Release",
            "memberBotIds": [b1_id, b2_id],
            "coordinatorBotId": b1_id,
            "allowBotToBot": true
        }))
        .await
        .expect("create group");
    let grp_id = grp["group"]["id"].as_str().unwrap().to_string();
    assert_eq!(grp["members"].as_array().unwrap().len(), 2);

    // Specific @CoderBot mention wakes CoderBot
    let grp_after_mention = daemon
        .bots
        .send_group_message(&json!({
            "groupId": grp_id,
            "text": "@CoderBot xem giúp bản build Android Sideload!"
        }))
        .await
        .expect("send @mention");
    let grp_msgs = grp_after_mention["messages"].as_array().unwrap();
    assert!(grp_msgs
        .iter()
        .any(|m| m["senderKind"] == "bot" && m["senderName"] == "CoderBot"));

    // @everyone wakes both member bots
    let grp_after_all = daemon
        .bots
        .send_group_message(&json!({
            "groupId": grp_id,
            "text": "@everyone báo cáo nhanh tiến độ hôm nay"
        }))
        .await
        .expect("send @everyone");
    let all_senders: Vec<&str> = grp_after_all["messages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["senderKind"] == "bot")
        .filter_map(|m| m["senderName"].as_str())
        .collect();
    assert!(all_senders.contains(&"PlannerBot"));
    assert!(all_senders.contains(&"CoderBot"));

    // 4. Rich message (attachments + quote), Reactions, `/whatsnew`, and Cascading Cancel
    let rich = daemon
        .bots
        .send_message_rich(&json!({
            "botId": b1_id,
            "text": "Kiểm tra ảnh chụp này và gọi số 0912345678 với mã vận đơn SPXVN1234567890.",
            "quoteText": "Báo cáo tuần",
            "attachments": [{
                "name": "mockup.png",
                "mimeType": "image/png",
                "markupNotes": ["#1: Đổi màu nút gửi sang xanh"]
            }]
        }))
        .await
        .expect("rich send");
    let user_msg = rich["messages"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|m| m["role"] == "user")
        .unwrap();
    let user_msg_id = user_msg["id"].as_str().unwrap().to_string();
    assert_eq!(user_msg["quoteText"], "Báo cáo tuần");
    assert_eq!(user_msg["attachments"].as_array().unwrap().len(), 1);
    assert!(!user_msg["smartEntities"].as_array().unwrap().is_empty());

    let reacted = daemon
        .bots
        .toggle_message_reaction(&b1_id, &user_msg_id, "❤️")
        .await
        .expect("react");
    let reacted_msg = reacted["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == user_msg_id)
        .unwrap();
    assert!(reacted_msg["reactions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r == "❤️"));

    let whatsnew = daemon
        .bots
        .send_message(&b1_id, "/whatsnew")
        .await
        .expect("whatsnew");
    assert!(whatsnew["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["content"]
        .as_str()
        .unwrap()
        .contains("AndroidCode Bots"));

    let cancel = daemon
        .bots
        .cancel_active_run(&b1_id)
        .await
        .expect("cancel active run");
    assert_eq!(cancel["ok"], true);
}

#[tokio::test]
async fn wave_c3_policy_rules_drafts_vault_workspace_and_clean_wipe() {
    let (_tmp, daemon) = temp_daemon();

    let created = daemon
        .bots
        .create_bot(&json!({
            "name": "OpsBot",
            "description": "Vận hành email & API an toàn",
            "avatarShape": "heart",
            "avatarColor": "#FF5C00"
        }))
        .await
        .expect("create ops bot");
    let bot_id = created["bot"]["id"].as_str().unwrap().to_string();
    let bot_key = created["bot"]["botKey"].as_str().unwrap().to_string();

    // 1. Deterministic Policy Engine precedence (`AskFirst` ALWAYS beats `AllowAuto`, Money requires Biometric)
    let rules = vec![
        CustomPolicyRuleInput {
            id: "r1".into(),
            effect: CustomRuleEffect::AllowAuto,
            natural_rule: "Tự động gửi email báo cáo".into(),
            tool_pattern: "gmail".into(),
            domain_pattern: "".into(),
            enabled: true,
        },
        CustomPolicyRuleInput {
            id: "r2".into(),
            effect: CustomRuleEffect::AskFirst,
            natural_rule: "Hỏi trước mọi lệnh gửi Gmail".into(),
            tool_pattern: "gmail".into(),
            domain_pattern: "".into(),
            enabled: true,
        },
    ];
    let dec = evaluate_bot_tool_policy(
        "google.gmail.send",
        "google.gmail",
        r#"{"to":"boss@company.com"}"#,
        "write",
        false,
        BotApprovalMode::AutoReview,
        None,
        1_700_000_000_000,
        false,
        true,
        &rules,
    );
    assert!(
        matches!(dec.decision, BotPolicyDecision::HoldForApproval),
        "AskFirst custom rule must ALWAYS beat AllowAuto"
    );

    let money_dec = evaluate_bot_tool_policy(
        "stripe.charge_payment",
        "mcp.stripe",
        r#"{"amount":500000}"#,
        "money",
        false,
        BotApprovalMode::RunEverything,
        Some(9_999_999_999_999),
        1_700_000_000_000,
        false,
        false,
        &[],
    );
    assert!(
        matches!(money_dec.decision, BotPolicyDecision::RequireBiometric),
        "Money/payment tools must ALWAYS require biometric confirmation even in Run Everything mode"
    );

    // Custom rule persistence via RPC
    let rules_res = daemon
        .bots
        .upsert_custom_rule(&json!({
            "botId": bot_id,
            "effect": "ask_first",
            "naturalRule": "Không gửi tin Zalo sau 22 giờ",
            "toolPattern": "zalo",
            "domainPattern": ""
        }))
        .await
        .expect("upsert rule");
    assert_eq!(rules_res["rules"].as_array().unwrap().len(), 1);

    // 2. Outbound Drafts: create in storage, edit via RPC, and quick-approve by saying "duyệt" in chat!
    let now_ms = chrono::Utc::now().timestamp_millis();
    let draft_id = format!("draft_{}", uuid::Uuid::new_v4());
    daemon
        .storage
        .upsert_bot_outbound_draft(&ac_storage::BotOutboundDraftRecord {
            id: draft_id.clone(),
            bot_id: bot_id.clone(),
            message_id: String::new(),
            channel: "email".into(),
            connector_id: "google.gmail".into(),
            tool_name: "google.gmail.send".into(),
            recipient: "team@example.com".into(),
            subject: "Weekly Sync".into(),
            body: "Nội dung nháp ban đầu".into(),
            extra_json: json!({
                "to": "team@example.com",
                "subject": "Weekly Sync",
                "body": "Nội dung nháp ban đầu"
            })
            .to_string(),
            status: "draft".into(),
            created_at_ms: now_ms,
            sent_at_ms: None,
        })
        .expect("insert draft");

    let edited_draft = daemon
        .bots
        .update_outbound_draft(&json!({
            "botId": bot_id,
            "draftId": draft_id,
            "subject": "Weekly Sync (Updated)",
            "body": "Nội dung đã chỉnh sửa trước khi gửi"
        }))
        .await
        .expect("edit draft");
    assert_eq!(
        edited_draft["outboundDrafts"][0]["subject"],
        "Weekly Sync (Updated)"
    );

    // Say "duyệt" in chat -> quick-approve pending draft!
    let after_approve = daemon
        .bots
        .send_message(&bot_id, "duyệt")
        .await
        .expect("say duyet");
    let draft_after = after_approve["outboundDrafts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == draft_id)
        .unwrap();
    assert_ne!(
        draft_after["status"], "draft",
        "Saying 'duyệt' should process pending outbound draft"
    );

    // 3. Mediated Secret Vault (exact HTTPS origin enforced; zero raw secret leakage)
    let bad_http = daemon
        .bots
        .save_vault_item(&json!({
            "label": "Insecure HTTP Key",
            "kind": "api_key",
            "allowedOrigin": "http://api.example.com",
            "placementType": "bearer",
            "secretValue": "sk-secret-value-123456",
            "botScopeId": bot_id
        }))
        .await;
    assert!(
        bad_http.is_err(),
        "Mediated Vault must reject plain HTTP origins"
    );

    let vault_ok = daemon
        .bots
        .save_vault_item(&json!({
            "label": "Linear Bot Key",
            "kind": "api_key",
            "hint": "Chỉ dùng đọc issue",
            "allowedOrigin": "https://api.linear.app",
            "placementType": "bearer",
            "secretValue": "lin_api_super_secret_token_xyz",
            "botScopeId": bot_id
        }))
        .await
        .expect("save vault item");
    let vault_str = vault_ok.to_string();
    assert!(
        !vault_str.contains("lin_api_super_secret_token_xyz"),
        "Raw secret value must NEVER be echoed back in list/save vault responses"
    );
    // Mediated request to a mismatched origin must be blocked!
    let bot_record = daemon.storage.get_bot(&bot_id).expect("get bot").unwrap();
    let mismatched = daemon
        .bots
        .execute_mediated_vault_http_call(
            &bot_record,
            "Linear Bot Key",
            "https://evil.attacker.example/steal",
            "GET",
            None,
            false,
        )
        .await;
    assert!(
        mismatched.is_err(),
        "Mediated Vault must hard-block requests to any origin other than allowedOrigin"
    );

    // 4. Isolated Bot Workspace + path-traversal rejection + Clean Wipe on delete_bot!
    daemon
        .bots
        .bot_workspace_write_file(&bot_key, "notes/brief.md", "# Isolated Bot File")
        .expect("workspace write");
    let read_back = daemon
        .bots
        .bot_workspace_read_file(&bot_key, "notes/brief.md")
        .expect("workspace read");
    assert!(read_back.contains("# Isolated Bot File"));
    assert!(
        daemon
            .bots
            .bot_workspace_read_file(&bot_key, "../../etc/passwd")
            .is_err(),
        "Path traversal outside Bot isolated workspace must fail"
    );
    let files_listing = daemon
        .bots
        .bot_workspace_list_files(&bot_key)
        .expect("list workspace");
    assert!(files_listing.contains("brief.md"));

    // Clean wipe on delete_bot must remove isolated workspace directory AND bot-scoped vault items!
    let bot_ws_dir = daemon.paths.files_dir.join("bots").join(&bot_key);
    assert!(bot_ws_dir.exists());
    daemon.bots.delete_bot(&bot_id).await.expect("delete bot");
    assert!(
        !bot_ws_dir.exists(),
        "delete_bot must cleanly wipe isolated Bot workspace directory"
    );
    let remaining_vault = daemon
        .bots
        .list_vault_items(Some(&bot_id))
        .await
        .expect("list vault after delete");
    assert!(remaining_vault["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["botScopeId"] != bot_id));
}

#[tokio::test]
async fn wave_c3_cron_triggers_pages_skills_team_wizard_and_audit() {
    let (_tmp, daemon) = temp_daemon();

    // 1. 5 Vietnamese Profession Team Wizard Packs + One-tap Launch
    let packs = daemon
        .bots
        .list_team_wizard_packs()
        .await
        .expect("list wizard packs");
    assert_eq!(packs["packs"].as_array().unwrap().len(), 5);

    let launched = daemon
        .bots
        .launch_team_wizard_pack("pack-dev-pro")
        .await
        .expect("launch pack-dev-pro");
    let created_ids = launched["createdBotIds"].as_array().unwrap();
    assert_eq!(created_ids.len(), 4, "pack-dev-pro should create all 4 real curated bots");
    assert!(launched["createdGroupId"].as_str().is_some());
    let bot_id = created_ids[0].as_str().unwrap().to_string();

    // 2. Real 5-field Cron validation (rejects 6-field) + Multi-Trigger + Android WorkManager sync
    let bad_cron = daemon
        .bots
        .upsert_schedule(&json!({
            "botId": bot_id,
            "title": "Bad 6-field Cron",
            "cronExpr": "*/10 * * * * *",
            "prompt": "invalid seconds cron"
        }))
        .await;
    assert!(
        bad_cron.is_err(),
        "6-field seconds cron expressions must be rejected"
    );

    let sched_res = daemon
        .bots
        .upsert_schedule(&json!({
            "botId": bot_id,
            "title": "Theo dõi giá & Điểm tin 7h",
            "cronExpr": "0 7 * * 1-5",
            "prompt": "Tổng hợp lịch họp và tin quan trọng.",
            "triggerKind": "cron",
            "enabled": true
        }))
        .await
        .expect("valid 5-field cron");
    let sched = &sched_res["schedules"][0];
    assert!(sched["nextRunAtMs"].as_i64().unwrap_or(0) > 0);
    assert!(!sched["cronDescriptionVi"].as_str().unwrap_or("").is_empty());

    // Verify Android WorkManager `run/automations.json` synced automatically!
    let automations_path = daemon.paths.files_dir.join("run").join("automations.json");
    assert!(
        automations_path.exists(),
        "Bots schedule changes must sync run/automations.json for Android WorkManager"
    );
    let automations_raw = std::fs::read_to_string(&automations_path).expect("read automations.json");
    assert!(automations_raw.contains("Theo dõi giá"));

    // Routine suggestions & usage-saving tips
    let suggestions = daemon
        .bots
        .get_routine_suggestions(&bot_id)
        .await
        .expect("routine suggestions");
    assert!(!suggestions["presets"].as_array().unwrap().is_empty());

    // 3. Interactive Page Comment-to-Edit & Page Action Trigger
    daemon
        .bots
        .refresh_dashboard(&bot_id)
        .await
        .expect("refresh dashboard");
    let with_comment = daemon
        .bots
        .add_page_comment(&json!({
            "botId": bot_id,
            "elementSelector": "#kpi-header",
            "commentText": "Thêm biểu đồ so sánh chi phí VND theo tuần"
        }))
        .await
        .expect("add page comment");
    assert_eq!(with_comment["pageComments"].as_array().unwrap().len(), 1);
    assert_eq!(with_comment["pageComments"][0]["status"], "open");

    let after_apply = daemon
        .bots
        .apply_page_comments(&bot_id)
        .await
        .expect("apply page comments");
    assert_eq!(after_apply["pageComments"][0]["status"], "resolved");

    let after_action = daemon
        .bots
        .trigger_page_action(&json!({
            "botId": bot_id,
            "actionKind": "refresh",
            "label": "Làm mới dữ liệu"
        }))
        .await
        .expect("trigger page action");
    assert!(after_action["dashboard"]["htmlContent"].as_str().is_some());

    // 4. On-device SKILL.md + Teach-a-Task Synthesis
    let skill_saved = daemon
        .bots
        .save_skill(&json!({
            "botId": bot_id,
            "name": "Morning Standup Report",
            "description": "Tổng hợp PR và lịch họp mỗi sáng",
            "markdown": "# Morning Standup\n1. Đọc PR mở\n2. Tóm tắt 3 gạch đầu dòng.",
            "shared": true
        }))
        .await
        .expect("save skill");
    assert!(!skill_saved["skills"].as_array().unwrap().is_empty());

    let taught = daemon
        .bots
        .save_taught_skill(&json!({
            "botId": bot_id,
            "name": "Gửi báo cáo Shopee",
            "description": "Tự động mở app và tóm tắt đơn hàng",
            "steps": [
                { "action": "click", "packageName": "com.shopee.vn", "targetText": "Đơn hàng", "value": "" },
                { "action": "scroll", "packageName": "com.shopee.vn", "targetText": "Danh sách", "value": "down" }
            ],
            "shared": false
        }))
        .await
        .expect("save taught skill");
    assert!(taught["skills"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["source"] == "taught"));

    // 5. Available Models, Library Pin, VND Usage Window & Audit CSV Export
    let models = daemon
        .bots
        .list_available_models()
        .await
        .expect("list models");
    assert!(!models["models"].as_array().unwrap().is_empty());

    let with_lib = daemon
        .bots
        .save_library_item(&json!({
            "botId": bot_id,
            "kind": "report",
            "title": "Báo cáo hiệu năng Q4",
            "content": "Tốc độ build giảm 40%."
        }))
        .await
        .expect("save lib");
    let lib_id = with_lib["library"][0]["id"].as_str().unwrap().to_string();
    let pinned_lib = daemon
        .bots
        .toggle_library_pin(&bot_id, &lib_id, true)
        .await
        .expect("pin lib");
    assert_eq!(pinned_lib["library"][0]["pinned"], true);

    let usage = daemon
        .bots
        .get_usage_window(&bot_id, "7d")
        .await
        .expect("usage window");
    assert!(usage["estimatedCostVndFormatted"]
        .as_str()
        .unwrap_or("")
        .contains("₫"));

    let audit = daemon
        .bots
        .export_audit_log(&json!({ "limit": 50 }))
        .await
        .expect("export audit");
    assert!(audit["csv"].as_str().unwrap_or("").starts_with("id,"));
}
