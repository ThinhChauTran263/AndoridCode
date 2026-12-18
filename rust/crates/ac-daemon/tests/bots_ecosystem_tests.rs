//! End-to-end integration tests for AndroidCode's KiroCrew 0.16.0 Bots + Grok Marketplace
//! + 82 App Connectors automation ecosystem inside `CoreDaemon`.

use ac_backend::AndroidRuntimePaths;
use ac_daemon::CoreDaemon;
use ac_ported_kirocrew::bot_proactive::PAUSED_SKIP;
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
    (dir, daemon)
}

#[tokio::test]
async fn bots_full_lifecycle_kirocrew_parity_and_marketplace() {
    let (_tmp, daemon) = temp_daemon();

    // 1. Initial seeded list includes starter Bot + palette (27 shapes × 12 colors)
    let list0 = daemon.bots.list_bots().await.expect("list bots");
    assert_eq!(list0["bots"].as_array().unwrap().len(), 1);
    assert_eq!(list0["palette"]["shapes"].as_array().unwrap().len(), 27);
    assert_eq!(list0["palette"]["colors"].as_array().unwrap().len(), 12);
    let starter_id = list0["bots"][0]["id"].as_str().unwrap().to_string();

    // 2. Create a custom Bot with heart mascot, vibrant orange, Soul & App Connectors
    let created = daemon
        .bots
        .create_bot(&json!({
            "name": "Research Scout",
            "description": "Monitors AI launches",
            "avatarShape": "heart",
            "avatarColor": "#FF5C00",
            "soulMarkdown": "Concise, analytical, cites sources.",
            "useSoulReplyStyle": true,
            "permanentRules": "Never leak credentials.",
            "connectorIds": ["mcp.firecrawl", "mcp.exa"],
            "pluginIds": ["firecrawl"],
            "heartbeatEnabled": true,
            "heartbeatIntervalMins": 60,
            "activeFromHour": 8,
            "activeToHour": 22
        }))
        .await
        .expect("create bot");
    let bot_id = created["bot"]["id"].as_str().unwrap().to_string();
    let original_key = created["bot"]["botKey"].as_str().unwrap().to_string();
    assert_eq!(created["bot"]["avatarShape"], "heart");
    assert_eq!(created["bot"]["avatarColor"], "#FF5C00");

    // 3. Rename preserves stable `bot_key` (KiroCrew 0.16.0 contract)
    let renamed = daemon
        .bots
        .rename_bot(&bot_id, "Deep Scout Pro")
        .await
        .expect("rename bot");
    assert_eq!(renamed["bot"]["name"], "Deep Scout Pro");
    assert_eq!(renamed["bot"]["botKey"], original_key);

    // 4. Send chat message + /remember + in-chat search
    let after_chat = daemon
        .bots
        .send_message(&bot_id, "Tóm tắt tính năng mới của AndroidCode")
        .await
        .expect("send msg");
    assert!(after_chat["messages"].as_array().unwrap().len() >= 3);

    let after_rem = daemon
        .bots
        .send_message(&bot_id, "/remember Workflow: Always run 16KB APK checks before ship")
        .await
        .expect("remember");
    assert!(!after_rem["memories"].as_array().unwrap().is_empty());
    assert!(!after_rem["memoryGraph"]["nodes"].as_array().unwrap().is_empty());

    let search = daemon
        .bots
        .search_messages(&bot_id, "AndroidCode")
        .await
        .expect("search");
    assert!(!search["hits"].as_array().unwrap().is_empty());

    // 5. Cross-Bot memory transfer (`memory.send`) + 1-tap Undo
    let send_res = daemon
        .bots
        .send_memories(&json!({
            "fromBotId": bot_id,
            "toBotId": starter_id
        }))
        .await
        .expect("send memories");
    assert_eq!(send_res["copied"], 1);
    let send_job_id = send_res["sendJobId"].as_str().unwrap().to_string();
    assert!(send_job_id.starts_with("send_"));

    let undo_res = daemon
        .bots
        .undo_send_memories(&send_job_id)
        .await
        .expect("undo send memories");
    assert_eq!(undo_res["removed"], 1);

    // 6. Goals + removing last goal turns off check-ins + 1-tap Undo restores them!
    let with_goal = daemon
        .bots
        .upsert_goal(&json!({
            "botId": bot_id,
            "title": "Ship weekly AI research digest",
            "metricLabel": "Digests",
            "currentValue": "2",
            "targetValue": "4"
        }))
        .await
        .expect("add goal");
    let goal_id = with_goal["goals"][0]["id"].as_str().unwrap().to_string();
    let with_checkins = daemon
        .bots
        .update_proactive(&json!({
            "botId": bot_id,
            "dailyCheckinEnabled": true,
            "heartbeatEnabled": true,
            "activeFromHour": 8,
            "activeToHour": 21
        }))
        .await
        .expect("enable checkins");
    assert_eq!(with_checkins["bot"]["dailyCheckinEnabled"], true);

    let after_del_goal = daemon
        .bots
        .delete_goal(&bot_id, &goal_id)
        .await
        .expect("delete last goal");
    assert_eq!(after_del_goal["bot"]["dailyCheckinEnabled"], false);
    assert_eq!(after_del_goal["bot"]["heartbeatEnabled"], false);
    assert_eq!(after_del_goal["canUndoRemovedGoal"], true);

    let after_undo_goal = daemon
        .bots
        .undo_delete_goal(&bot_id)
        .await
        .expect("undo goal");
    assert_eq!(after_undo_goal["goals"].as_array().unwrap().len(), 1);
    assert_eq!(after_undo_goal["bot"]["dailyCheckinEnabled"], true);
    assert_eq!(after_undo_goal["bot"]["heartbeatEnabled"], true);

    // 7. Schedule + Pause Bot enforces exact refusal & PAUSED_SKIP
    let with_sched = daemon
        .bots
        .upsert_schedule(&json!({
            "botId": bot_id,
            "title": "Morning Scan",
            "cronExpr": "0 8 * * *",
            "prompt": "Check latest releases"
        }))
        .await
        .expect("create schedule");
    let sched_id = with_sched["schedules"][0]["id"].as_str().unwrap().to_string();

    let paused = daemon.bots.set_paused(&bot_id, true).await.expect("pause");
    assert_eq!(paused["bot"]["paused"], true);
    let refused_send = daemon.bots.send_message(&bot_id, "Hello while paused").await;
    assert!(refused_send.is_err());
    assert!(refused_send
        .unwrap_err()
        .payload
        .message
        .contains("Resume it from its profile"));

    let skipped_run = daemon
        .bots
        .run_schedule_now(&bot_id, &sched_id)
        .await
        .expect("paused schedule skip");
    assert_eq!(skipped_run["runStatus"], "skipped");
    assert_eq!(skipped_run["runResult"], PAUSED_SKIP);

    // Resume & verify schedule runs cleanly
    daemon.bots.set_paused(&bot_id, false).await.expect("resume");
    let ran = daemon
        .bots
        .run_schedule_now(&bot_id, &sched_id)
        .await
        .expect("run schedule");
    assert_eq!(ran["schedules"][0]["lastStatus"], "succeeded");
    assert_eq!(ran["schedules"][0]["runCount"], 1);

    // 8. DND presets
    let dnd_1h = daemon
        .bots
        .set_dnd(&json!({"preset": "1h", "silenceBotChats": true}))
        .expect("dnd 1h");
    assert_eq!(dnd_1h["active"], true);
    assert_eq!(dnd_1h["silenceBotChats"], true);
    let dnd_off = daemon
        .bots
        .set_dnd(&json!({"preset": "off", "silenceBotChats": false}))
        .expect("dnd off");
    assert_eq!(dnd_off["active"], false);

    // 9. Share as Template sanitizes secrets/private data & Import clones cleanly
    let fake_key = format!("Use key {}{}", "sk-", "1234567890abcdef1234567890");
    daemon
        .bots
        .update_soul(&bot_id, &fake_key, true)
        .await
        .expect("soul with fake key");
    let exported = daemon
        .bots
        .export_template(&bot_id)
        .await
        .expect("export template");
    assert_eq!(exported["blueprint"]["soul_markdown"], "");
    assert!(exported["leftOut"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["field"] == "soul_markdown" && x["reason"] == "credential"));

    let cloned = daemon
        .bots
        .import_template(&json!({ "templateId": "tpl-chief-of-staff" }))
        .await
        .expect("clone curated template");
    assert_eq!(cloned["bot"]["name"], "Chief of Staff");
    assert!(!cloned["schedules"].as_array().unwrap().is_empty());

    // 10. Official Grok Marketplace (699+ verified plugins + 95 ready-made Bot templates) + 1-tap install
    let market = daemon
        .bots
        .list_marketplace(false)
        .await
        .expect("marketplace");
    assert!(
        market["pluginCount"].as_u64().unwrap() >= 699,
        "expected >= 699 plugins, got {}",
        market["pluginCount"]
    );
    assert_eq!(market["templates"].as_array().unwrap().len(), 95);
    assert_eq!(market["officialTemplateCount"].as_u64().unwrap(), 57);
    let all_have_icons = market["plugins"].as_array().unwrap().iter().all(|p| {
        !p["iconKey"].as_str().unwrap_or("").is_empty()
            || !p["iconUrl"].as_str().unwrap_or("").is_empty()
            || !p["faviconUrl"].as_str().unwrap_or("").is_empty()
    });
    assert!(all_have_icons, "every plugin must expose an iconKey, iconUrl, or faviconUrl");

    let inst = daemon
        .bots
        .install_marketplace_plugin("vercel", Some(&bot_id))
        .await
        .expect("install vercel plugin");
    assert_eq!(inst["ok"], true);
    assert_eq!(inst["matchedConnectorId"], "mcp.vercel");

    let updated_bot = daemon.bots.get_bot_detail(&bot_id).await.expect("detail");
    let conns = updated_bot["bot"]["connectorIds"].as_array().unwrap();
    assert!(conns.iter().any(|c| c == "mcp.vercel"));
}

#[tokio::test]
async fn bots_wave_c2_all_13_features_end_to_end() {
    let (_tmp, daemon) = temp_daemon();

    let created = daemon
        .bots
        .create_bot(&json!({
            "name": "Research Commander",
            "description": "Research & Dev automation bot",
            "avatarShape": "heart",
            "avatarColor": "#FF5C00",
            "connectorIds": ["android.calendar", "mcp.context7"]
        }))
        .await
        .expect("create bot");
    let bot_id = created["bot"]["id"].as_str().unwrap().to_string();

    // #1 Live Connector Tool Schema collection (Zero-Auth public MCP + bound connectors)
    let tool_schemas = daemon
        .connectors
        .collect_bot_tool_schemas(&["android.calendar".into(), "mcp.context7".into()])
        .await;
    // Public zero-auth connector catalog always resolves cleanly without crashing
    let _ = tool_schemas.len();

    // #2 Change Cards: create -> apply -> undo
    let cc = daemon
        .bots
        .create_change_card(&json!({
            "botId": bot_id,
            "kind": "crewmate.goal",
            "title": "Thêm mục tiêu Sprint",
            "summary": "10 tasks / tuần",
            "payload": { "title": "Hoàn thành Sprint", "metricLabel": "Tasks", "currentValue": "0", "targetValue": "10" }
        }))
        .await
        .expect("create change card");
    let card_id = cc["createdCardId"].as_str().unwrap().to_string();
    let applied = daemon
        .bots
        .apply_change_card(&bot_id, &card_id)
        .await
        .expect("apply change card");
    assert_eq!(applied["goals"].as_array().unwrap().len(), 1);
    let undone = daemon
        .bots
        .undo_change_card(&bot_id, &card_id)
        .await
        .expect("undo change card");
    assert_eq!(undone["goals"].as_array().unwrap().len(), 0);

    // #3 Starters (drop-never-refuse + credential drop) & Auto-Suggested Goals
    let starters_res = daemon
        .bots
        .update_starters(
            &bot_id,
            &[
                "Tóm tắt tin AI hôm nay".into(),
                "sk-ant-secret1234567890abcdef".into(),
                "Lập kế hoạch 3 bước".into(),
            ],
        )
        .await
        .expect("update starters");
    assert_eq!(starters_res["bot"]["starters"].as_array().unwrap().len(), 2);
    assert_eq!(starters_res["starterWarnings"].as_array().unwrap().len(), 1);
    let sug = daemon.bots.suggest_goals(&bot_id).await.expect("suggest goals");
    assert!(!sug["suggestions"].as_array().unwrap().is_empty());

    // #4 Direct Avatar Edit (with raster-verified PNG) + Star + Bot Teams
    let png_1x1 = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let av = daemon
        .bots
        .update_avatar(&json!({
            "botId": bot_id,
            "avatarShape": "clover",
            "avatarColor": "#10C961",
            "avatarImageUrl": png_1x1
        }))
        .await
        .expect("update avatar");
    assert_eq!(av["bot"]["avatarShape"], "clover");
    assert_eq!(av["bot"]["avatarImageUrl"], png_1x1);

    let starred_list = daemon.bots.toggle_star(&bot_id, true).await.expect("toggle star");
    assert_eq!(starred_list["bots"][0]["id"], bot_id);
    assert_eq!(starred_list["bots"][0]["isStarred"], true);

    let teams = daemon
        .bots
        .upsert_team(&json!({
            "name": "Core Ops Team",
            "emoji": "🚀",
            "color": "#1A73E8",
            "memberBotIds": [bot_id]
        }))
        .await
        .expect("upsert team");
    assert_eq!(teams["teams"].as_array().unwrap().len(), 1);

    // #5 Briefing & Sandboxed Dynamic HTML Dashboard (Refresh + Sanitizer + Save to Library)
    let briefed = daemon
        .bots
        .update_briefing(&bot_id, "## Briefing\n- Theo dõi API latency < 200ms")
        .await
        .expect("update briefing");
    assert!(briefed["bot"]["briefingMarkdown"]
        .as_str()
        .unwrap()
        .contains("latency"));
    let dashed = daemon
        .bots
        .refresh_dashboard(&bot_id)
        .await
        .expect("refresh dashboard");
    let html = dashed["dashboard"]["htmlContent"].as_str().unwrap();
    assert!(html.contains("Content-Security-Policy"));
    assert!(html.contains("Research Commander"));
    let saved_lib = daemon
        .bots
        .save_dashboard_to_library(&bot_id)
        .await
        .expect("save dashboard to library");
    assert!(!saved_lib["library"].as_array().unwrap().is_empty());

    // #6 Fresh Start preserves long-term memory while clearing active thread epoch + Worker Session
    let _ = daemon
        .bots
        .send_message(&bot_id, "/remember Style: Trả lời ngắn gọn")
        .await
        .expect("save mem");
    let fresh = daemon.bots.fresh_start(&bot_id).await.expect("fresh start");
    assert_eq!(fresh["messages"].as_array().unwrap().len(), 0);
    assert_eq!(fresh["preservedMemoriesCount"], 1);
    assert_eq!(fresh["memories"].as_array().unwrap().len(), 1);

    // #7 Per-Bot Hooks (`Runs in: 1 Bot` + rm_floor rejection) & Linked Channels
    let bad_hook = daemon
        .bots
        .upsert_hook(&json!({
            "botId": bot_id,
            "name": "Dangerous Hook",
            "event": "on_user_message",
            "actionKind": "shell_vetted",
            "actionConfig": { "command": "rm -rf /" }
        }))
        .await;
    assert!(bad_hook.is_err(), "rm -rf / hook must be blocked by shell_security");

    let hook_ok = daemon
        .bots
        .upsert_hook(&json!({
            "botId": bot_id,
            "name": "Vietnamese Brief",
            "event": "on_user_message",
            "actionKind": "inject_context",
            "actionConfig": { "text": "Luôn tóm tắt thành 3 gạch đầu dòng" }
        }))
        .await
        .expect("upsert safe hook");
    assert_eq!(hook_ok["hooks"][0]["runsInLabel"], "Runs in: Research Commander");

    let ch_ok = daemon
        .bots
        .upsert_linked_channel(&json!({
            "botId": bot_id,
            "connectorId": "android.zalo",
            "channelLabel": "Zalo Team",
            "routingMode": "keyword_filter",
            "filterPattern": "urgent"
        }))
        .await
        .expect("link channel");
    assert_eq!(ch_ok["linkedChannels"].as_array().unwrap().len(), 1);

    // #8 Real `.crewmate` ZIP Export/Import (zip_vet-gated) + Memory Backup/Merge + Dreaming
    let zip_exp = daemon
        .bots
        .export_crewmate_zip(&bot_id)
        .await
        .expect("export crewmate zip");
    assert_eq!(zip_exp["vettedBy"], "ac-ported-kirocrew::zip_vet");
    let b64_zip = zip_exp["base64Zip"].as_str().unwrap().to_string();
    let imported = daemon
        .bots
        .import_crewmate_zip(&json!({ "base64Zip": b64_zip, "name": "Cloned From Zip" }))
        .await
        .expect("import crewmate zip");
    assert_eq!(imported["bot"]["name"], "Cloned From Zip");

    let backup = daemon
        .bots
        .export_memory_backup(&bot_id)
        .await
        .expect("export mem backup");
    let backup_json = backup["backupJson"].as_str().unwrap().to_string();
    let merged = daemon
        .bots
        .import_memory_backup(&json!({
            "botId": imported["bot"]["id"].as_str().unwrap(),
            "backupJson": backup_json,
            "mode": "merge"
        }))
        .await
        .expect("import mem backup");
    assert_eq!(merged["importedCount"], 1);
    let dream = daemon.bots.run_memory_dream(&bot_id).await.expect("memory dream");
    assert_eq!(dream["inspected"], 1);

    // #9 Real HTTP Loopback Webhook (`POST /api/bots/{id}/wake`) + Usage Window + All Schedules
    let bridge = daemon.start_zcode_bridge().await.expect("start bridge");
    daemon.connectors.set_bridge_port(bridge.port);
    let wh = daemon
        .bots
        .configure_webhook(&json!({ "botId": bot_id, "enabled": true }))
        .await
        .expect("configure webhook");
    let wh_url = wh["webhookUrl"].as_str().unwrap().to_string();
    let wh_tok = wh["token"].as_str().unwrap().to_string();
    let client = reqwest::Client::new();
    // Unauthorized without valid Bearer token -> 401
    let bad_resp = client
        .post(&wh_url)
        .header("Authorization", "Bearer wrong_token")
        .json(&json!({ "prompt": "wake test" }))
        .send()
        .await
        .expect("bad wake req");
    assert_eq!(bad_resp.status().as_u16(), 401);
    // Authorized with valid Bearer token -> 200 OK
    let ok_resp = client
        .post(&wh_url)
        .header("Authorization", format!("Bearer {wh_tok}"))
        .json(&json!({ "prompt": "Wake ping từ Tasker", "source": "tasker" }))
        .send()
        .await
        .expect("good wake req");
    assert_eq!(ok_resp.status().as_u16(), 200);
    let wake_body: serde_json::Value = ok_resp.json().await.expect("wake json");
    assert_eq!(wake_body["ok"], true);
    bridge.shutdown.cancel();

    let usage_win = daemon
        .bots
        .get_usage_window(&bot_id, "7d")
        .await
        .expect("usage window");
    assert!(usage_win["totalRuns"].as_u64().unwrap() >= 1);

    // #10 Semantic (`Meaning`) vs Keyword (`Words`) Memory Search
    let _ = daemon
        .bots
        .save_memory(&json!({
            "botId": bot_id,
            "topic": "Thư điện tử",
            "content": "Luôn kiểm tra thư quan trọng trước 8h sáng"
        }))
        .await
        .expect("save semantic mem");
    let meaning = daemon
        .bots
        .search_memories(&bot_id, "gmail inbox", "meaning")
        .await
        .expect("meaning search");
    assert!(!meaning["matches"].as_array().unwrap().is_empty());

    // #11 Held Limits & #12 Autonudge & #13 Memory Audit/Repair + Cron Lessons
    let limits = daemon
        .bots
        .update_held_limits(&json!({
            "botId": bot_id,
            "maxToolCallsPerTurn": 4,
            "requireApprovalForWrites": true,
            "heldRules": ["Hỏi trước khi gửi tiền"]
        }))
        .await
        .expect("update held limits");
    assert_eq!(limits["bot"]["heldLimits"]["maxToolCallsPerTurn"], 4);

    let _ = daemon
        .bots
        .update_autonudge(&json!({
            "botId": bot_id,
            "enabled": true,
            "idleMinutes": 10,
            "maxNudges": 2
        }))
        .await
        .expect("update autonudge");
    let nudge = daemon
        .bots
        .check_autonudge_for_bot(&bot_id, true)
        .await
        .expect("check autonudge");
    assert_eq!(nudge["ok"], true);

    let audit = daemon.bots.audit_memories(&bot_id).await.expect("audit mem");
    assert!(audit["audit"]["total"].as_u64().unwrap() >= 2);
    let _ = daemon.bots.repair_memories(&bot_id).await.expect("repair mem");

    let all_scheds = daemon
        .bots
        .list_all_schedules()
        .await
        .expect("list all schedules");
    assert!(all_scheds["schedules"].is_array());
}
