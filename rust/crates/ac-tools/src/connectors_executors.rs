//! Pure-Rust HTTP REST API executors for Google Workspace apps (Docs, Sheets, Slides,
//! Gmail, Drive, Calendar, Tasks, YouTube, GA4 Analytics, Search Console) and Social /
//! Messaging platforms (Telegram Bot API, Discord, X/Twitter, Facebook Page, Instagram
//! Business, Threads, Reddit, LinkedIn, WhatsApp Business Cloud API).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(25))
        .user_agent("AndroidCode/0.1.0 (Mobile AI Coding ADE)")
        .use_rustls_tls()
        .build()
        .map_err(|e| format!("build HTTP client failed: {e}"))
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            _ => {
                out.push_str(&format!("%{b:02X}"));
            }
        }
    }
    out
}

fn unix_secs_to_ymd(secs: i64) -> (i64, u32, u32) {
    // Howard Hinnant's civil-from-days algorithm (UTC, zero external deps).
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

fn utc_now_iso_and_date(offset_days: i64) -> (String, String) {
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + offset_days * 86_400;
    let (y, m, d) = unix_secs_to_ymd(now_secs);
    let rem = now_secs.rem_euclid(86_400);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    (
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z"),
        format!("{y:04}-{m:02}-{d:02}"),
    )
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max_chars).collect::<String>())
    }
}

async fn read_json_response(resp: reqwest::Response, label: &str) -> Result<Value, String> {
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("{label} read body failed: {e}"))?;
    if !status.is_success() {
        return Err(format!(
            "{label} HTTP {}: {}",
            status.as_u16(),
            truncate_str(&text, 400)
        ));
    }
    serde_json::from_str(&text).or_else(|_| Ok(json!({ "raw": truncate_str(&text, 2000) })))
}

/// Executes Google Workspace & Google Cloud REST API tools using a fresh Google OAuth 2.0
/// access token (works immediately in Personal OAuth Mode with zero paid gateway!).
pub async fn execute_google_rest_tool(
    tool_name: &str,
    args: &Value,
    access_token: &str,
) -> Result<String, String> {
    let client = build_client()?;
    let bearer = format!("Bearer {}", access_token.trim());

    match tool_name {
        "google.gmail.list_messages" => {
            let max_results = args.get("limit").and_then(Value::as_u64).unwrap_or(10).clamp(1, 25);
            let q = args.get("query").and_then(Value::as_str).unwrap_or("").trim();
            let mut req = client
                .get("https://gmail.googleapis.com/gmail/v1/users/me/messages")
                .header("Authorization", &bearer)
                .query(&[("maxResults", max_results.to_string())]);
            if !q.is_empty() {
                req = req.query(&[("q", q)]);
            }
            let val = read_json_response(req.send().await.map_err(|e| e.to_string())?, "Gmail").await?;
            Ok(val.to_string())
        }
        "google.drive.list_files" => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(15).clamp(1, 50);
            let q = args.get("query").and_then(Value::as_str).unwrap_or("").trim();
            let mut req = client
                .get("https://www.googleapis.com/drive/v3/files")
                .header("Authorization", &bearer)
                .query(&[
                    ("pageSize", limit.to_string()),
                    ("fields", "files(id,name,mimeType,modifiedTime,webViewLink)".to_string()),
                ]);
            if !q.is_empty() {
                req = req.query(&[("q", format!("name contains '{}' and trashed = false", q.replace('\'', "\\'")))]);
            }
            let val = read_json_response(req.send().await.map_err(|e| e.to_string())?, "Google Drive").await?;
            Ok(val.to_string())
        }
        "google.calendar.list_events" => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10).clamp(1, 50);
            let (now, _) = utc_now_iso_and_date(0);
            let resp = client
                .get("https://www.googleapis.com/calendar/v3/calendars/primary/events")
                .header("Authorization", &bearer)
                .query(&[
                    ("maxResults", limit.to_string()),
                    ("singleEvents", "true".to_string()),
                    ("orderBy", "startTime".to_string()),
                    ("timeMin", now),
                ])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Calendar").await?;
            Ok(val.to_string())
        }
        "google.tasks.list_tasks" => {
            let resp = client
                .get("https://tasks.googleapis.com/tasks/v1/users/@me/lists")
                .header("Authorization", &bearer)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Tasks").await?;
            Ok(val.to_string())
        }
        "google.docs.get_document" => {
            let doc_id = args
                .get("document_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "document_id is required".to_string())?;
            let resp = client
                .get(format!("https://docs.googleapis.com/v1/documents/{doc_id}"))
                .header("Authorization", &bearer)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Docs").await?;
            let title = val.get("title").and_then(Value::as_str).unwrap_or("");
            let mut text_out = String::new();
            if let Some(elems) = val.pointer("/body/content").and_then(Value::as_array) {
                for el in elems {
                    if let Some(p_elems) = el.pointer("/paragraph/elements").and_then(Value::as_array) {
                        for pe in p_elems {
                            if let Some(t) = pe.pointer("/textRun/content").and_then(Value::as_str) {
                                text_out.push_str(t);
                            }
                        }
                    }
                }
            }
            Ok(json!({ "documentId": doc_id, "title": title, "content": truncate_str(&text_out, 8000) }).to_string())
        }
        "google.docs.create_document" => {
            let title = args.get("title").and_then(Value::as_str).unwrap_or("Untitled Document");
            let resp = client
                .post("https://docs.googleapis.com/v1/documents")
                .header("Authorization", &bearer)
                .json(&json!({ "title": title }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Docs").await?;
            Ok(val.to_string())
        }
        "google.sheets.read_range" => {
            let sheet_id = args
                .get("spreadsheet_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "spreadsheet_id is required".to_string())?;
            let range = args.get("range").and_then(Value::as_str).unwrap_or("A1:Z50");
            let resp = client
                .get(format!(
                    "https://sheets.googleapis.com/v4/spreadsheets/{sheet_id}/values/{}",
                    percent_encode(range)
                ))
                .header("Authorization", &bearer)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Sheets").await?;
            Ok(val.to_string())
        }
        "google.sheets.append_row" => {
            let sheet_id = args
                .get("spreadsheet_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "spreadsheet_id is required".to_string())?;
            let range = args.get("range").and_then(Value::as_str).unwrap_or("Sheet1!A1");
            let values = args.get("values").cloned().unwrap_or_else(|| json!([]));
            let resp = client
                .post(format!(
                    "https://sheets.googleapis.com/v4/spreadsheets/{sheet_id}/values/{}:append",
                    percent_encode(range)
                ))
                .header("Authorization", &bearer)
                .query(&[("valueInputOption", "USER_ENTERED")])
                .json(&json!({ "values": [values] }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Sheets").await?;
            Ok(val.to_string())
        }
        "google.slides.get_presentation" => {
            let pres_id = args
                .get("presentation_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "presentation_id is required".to_string())?;
            let resp = client
                .get(format!("https://slides.googleapis.com/v1/presentations/{pres_id}"))
                .header("Authorization", &bearer)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Slides").await?;
            let title = val.get("title").and_then(Value::as_str).unwrap_or("");
            let slide_count = val.get("slides").and_then(Value::as_array).map(|a| a.len()).unwrap_or(0);
            Ok(json!({ "presentationId": pres_id, "title": title, "slideCount": slide_count }).to_string())
        }
        "google.youtube.search" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("Android coding");
            let max_results = args.get("limit").and_then(Value::as_u64).unwrap_or(8).clamp(1, 20);
            let resp = client
                .get("https://www.googleapis.com/youtube/v3/search")
                .header("Authorization", &bearer)
                .query(&[
                    ("part", "snippet".to_string()),
                    ("q", query.to_string()),
                    ("maxResults", max_results.to_string()),
                    ("type", "video".to_string()),
                ])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "YouTube Data API").await?;
            let items: Vec<Value> = val
                .get("items")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(|i| {
                            json!({
                                "videoId": i.pointer("/id/videoId").and_then(Value::as_str).unwrap_or(""),
                                "title": i.pointer("/snippet/title").and_then(Value::as_str).unwrap_or(""),
                                "channel": i.pointer("/snippet/channelTitle").and_then(Value::as_str).unwrap_or(""),
                                "publishedAt": i.pointer("/snippet/publishedAt").and_then(Value::as_str).unwrap_or(""),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(json!({ "count": items.len(), "videos": items }).to_string())
        }
        "google.analytics.run_report" => {
            let property_id = args
                .get("property_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "property_id (numeric GA4 property ID) is required".to_string())?;
            let days = args.get("days").and_then(Value::as_u64).unwrap_or(7).clamp(1, 90);
            let resp = client
                .post(format!("https://analyticsdata.googleapis.com/v1beta/properties/{property_id}:runReport"))
                .header("Authorization", &bearer)
                .json(&json!({
                    "dateRanges": [{ "startDate": format!("{days}daysAgo"), "endDate": "today" }],
                    "metrics": [{ "name": "activeUsers" }, { "name": "screenPageViews" }]
                }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Analytics GA4").await?;
            Ok(val.to_string())
        }
        "google.search_console.list_sites" => {
            let resp = client
                .get("https://www.googleapis.com/webmasters/v3/sites")
                .header("Authorization", &bearer)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Search Console").await?;
            Ok(val.to_string())
        }
        "google.search_console.query" => {
            let site_url = args
                .get("site_url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "site_url is required".to_string())?;
            let (_, end_date) = utc_now_iso_and_date(0);
            let (_, start_date) = utc_now_iso_and_date(-28);
            let resp = client
                .post(format!(
                    "https://www.googleapis.com/webmasters/v3/sites/{}/searchAnalytics/query",
                    percent_encode(site_url)
                ))
                .header("Authorization", &bearer)
                .json(&json!({
                    "startDate": start_date,
                    "endDate": end_date,
                    "dimensions": ["query"],
                    "rowLimit": 20
                }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            let val = read_json_response(resp, "Google Search Console").await?;
            Ok(val.to_string())
        }
        _ => Err(format!("Unsupported Google REST tool '{tool_name}'")),
    }
}

/// Executes pure-Rust Social & Messaging REST API tools (Telegram Bot API, Discord,
/// X/Twitter v2, Facebook Page Graph API, Instagram Business Graph API, Threads, Reddit,
/// LinkedIn, WhatsApp Business Cloud API).
pub async fn execute_social_api_tool(
    tool_name: &str,
    args: &Value,
    token: Option<&str>,
) -> Result<String, String> {
    let client = build_client()?;
    let require_tok = || -> Result<&str, String> {
        token
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("Token / API key not configured for '{tool_name}'"))
    };

    match tool_name {
        // ── Telegram Bot API ───────────────────────────────────────────────────
        "social.telegram.get_me" => {
            let tok = require_tok()?;
            let resp = client
                .get(format!("https://api.telegram.org/bot{tok}/getMe"))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Telegram").await?.to_string())
        }
        "social.telegram.get_updates" => {
            let tok = require_tok()?;
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(15).clamp(1, 50);
            let resp = client
                .get(format!("https://api.telegram.org/bot{tok}/getUpdates"))
                .query(&[("limit", limit.to_string())])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Telegram").await?.to_string())
        }
        "social.telegram.send_message" => {
            let tok = require_tok()?;
            let chat_id = args
                .get("chat_id")
                .and_then(|v| v.as_str().map(ToString::to_string).or_else(|| v.as_i64().map(|n| n.to_string())))
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "chat_id is required".to_string())?;
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "text is required".to_string())?;
            let resp = client
                .post(format!("https://api.telegram.org/bot{tok}/sendMessage"))
                .json(&json!({ "chat_id": chat_id, "text": text }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Telegram").await?.to_string())
        }

        // ── Discord REST API v10 ───────────────────────────────────────────────
        "social.discord.list_guilds" => {
            let tok = require_tok()?;
            let auth = if tok.starts_with("Bot ") || tok.starts_with("Bearer ") {
                tok.to_string()
            } else {
                format!("Bot {tok}")
            };
            let resp = client
                .get("https://discord.com/api/v10/users/@me/guilds")
                .header("Authorization", auth)
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Discord").await?.to_string())
        }
        "social.discord.read_messages" => {
            let tok = require_tok()?;
            let channel_id = args
                .get("channel_id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "channel_id is required".to_string())?;
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(15).clamp(1, 50);
            let auth = if tok.starts_with("Bot ") || tok.starts_with("Bearer ") {
                tok.to_string()
            } else {
                format!("Bot {tok}")
            };
            let resp = client
                .get(format!("https://discord.com/api/v10/channels/{channel_id}/messages"))
                .header("Authorization", auth)
                .query(&[("limit", limit.to_string())])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Discord").await?.to_string())
        }
        "social.discord.send_message" => {
            let tok = require_tok()?;
            let channel_id = args
                .get("channel_id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "channel_id is required".to_string())?;
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "content is required".to_string())?;
            let auth = if tok.starts_with("Bot ") || tok.starts_with("Bearer ") {
                tok.to_string()
            } else {
                format!("Bot {tok}")
            };
            let resp = client
                .post(format!("https://discord.com/api/v10/channels/{channel_id}/messages"))
                .header("Authorization", auth)
                .json(&json!({ "content": content }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Discord").await?.to_string())
        }

        // ── X (Twitter) API v2 ─────────────────────────────────────────────────
        "social.x.search_recent" => {
            let tok = require_tok()?;
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "query is required".to_string())?;
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10).clamp(10, 50);
            let resp = client
                .get("https://api.x.com/2/tweets/search/recent")
                .header("Authorization", format!("Bearer {tok}"))
                .query(&[
                    ("query", query.to_string()),
                    ("max_results", limit.to_string()),
                    ("tweet.fields", "created_at,public_metrics,author_id".to_string()),
                ])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "X API v2").await?.to_string())
        }
        "social.x.post_tweet" => {
            let tok = require_tok()?;
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "text is required".to_string())?;
            let resp = client
                .post("https://api.x.com/2/tweets")
                .header("Authorization", format!("Bearer {tok}"))
                .json(&json!({ "text": text }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "X API v2").await?.to_string())
        }

        // ── Facebook Page Graph API ────────────────────────────────────────────
        "social.facebook.list_posts" => {
            let tok = require_tok()?;
            let page_id = args.get("page_id").and_then(Value::as_str).unwrap_or("me");
            let resp = client
                .get(format!("https://graph.facebook.com/v21.0/{page_id}/posts"))
                .query(&[("fields", "id,message,created_time,permalink_url"), ("limit", "10"), ("access_token", tok)])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Facebook Graph API").await?.to_string())
        }
        "social.facebook.publish_post" => {
            let tok = require_tok()?;
            let page_id = args.get("page_id").and_then(Value::as_str).unwrap_or("me");
            let message = args
                .get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "message is required".to_string())?;
            let resp = client
                .post(format!("https://graph.facebook.com/v21.0/{page_id}/feed"))
                .form(&[("message", message), ("access_token", tok)])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Facebook Graph API").await?.to_string())
        }

        // ── Instagram Business Graph API ───────────────────────────────────────
        "social.instagram.list_media" => {
            let tok = require_tok()?;
            let ig_id = args.get("ig_user_id").and_then(Value::as_str).unwrap_or("me");
            let resp = client
                .get(format!("https://graph.instagram.com/v21.0/{ig_id}/media"))
                .query(&[("fields", "id,caption,media_type,permalink,timestamp"), ("limit", "10"), ("access_token", tok)])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Instagram Graph API").await?.to_string())
        }

        // ── Threads API ────────────────────────────────────────────────────────
        "social.threads.list_posts" => {
            let tok = require_tok()?;
            let resp = client
                .get("https://graph.threads.net/v1.0/me/threads")
                .query(&[("fields", "id,text,timestamp,permalink"), ("limit", "10"), ("access_token", tok)])
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "Threads API").await?.to_string())
        }

        // ── Reddit Public & OAuth API ──────────────────────────────────────────
        "social.reddit.search" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("android");
            let subreddit = args.get("subreddit").and_then(Value::as_str).unwrap_or("").trim();
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10).clamp(1, 25);
            let url = if subreddit.is_empty() {
                "https://www.reddit.com/search.json".to_string()
            } else {
                format!("https://www.reddit.com/r/{subreddit}/search.json")
            };
            let mut req = client.get(&url).query(&[
                ("q", query.to_string()),
                ("limit", limit.to_string()),
                ("restrict_sr", if subreddit.is_empty() { "false" } else { "true" }.to_string()),
            ]);
            if let Some(t) = token.map(str::trim).filter(|s| !s.is_empty()) {
                req = req.header("Authorization", format!("Bearer {t}"));
            }
            let val = read_json_response(req.send().await.map_err(|e| e.to_string())?, "Reddit").await?;
            let posts: Vec<Value> = val
                .pointer("/data/children")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(|c| {
                            json!({
                                "title": c.pointer("/data/title").and_then(Value::as_str).unwrap_or(""),
                                "subreddit": c.pointer("/data/subreddit_name_prefixed").and_then(Value::as_str).unwrap_or(""),
                                "score": c.pointer("/data/score").and_then(Value::as_i64).unwrap_or(0),
                                "url": format!("https://reddit.com{}", c.pointer("/data/permalink").and_then(Value::as_str).unwrap_or("")),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(json!({ "count": posts.len(), "posts": posts }).to_string())
        }

        // ── LinkedIn API ───────────────────────────────────────────────────────
        "social.linkedin.get_profile" => {
            let tok = require_tok()?;
            let resp = client
                .get("https://api.linkedin.com/v2/userinfo")
                .header("Authorization", format!("Bearer {tok}"))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "LinkedIn").await?.to_string())
        }

        // ── WhatsApp Business Cloud API ────────────────────────────────────────
        "social.whatsapp.send_business_message" => {
            let tok = require_tok()?;
            let phone_number_id = args
                .get("phone_number_id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "phone_number_id is required".to_string())?;
            let to = args
                .get("to")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "to (recipient phone in E.164 format) is required".to_string())?;
            let body = args
                .get("text")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "text is required".to_string())?;
            let resp = client
                .post(format!("https://graph.facebook.com/v21.0/{phone_number_id}/messages"))
                .header("Authorization", format!("Bearer {tok}"))
                .json(&json!({
                    "messaging_product": "whatsapp",
                    "to": to,
                    "type": "text",
                    "text": { "body": body }
                }))
                .send()
                .await
                .map_err(|e| e.to_string())?;
            Ok(read_json_response(resp, "WhatsApp Business API").await?.to_string())
        }

        _ => Err(format!("Unsupported social API tool '{tool_name}'")),
    }
}
