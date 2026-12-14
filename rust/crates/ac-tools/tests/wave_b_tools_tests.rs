//! Wave B integration tests for `ac-tools`:
//! - `web_fetch` SSRF/private-IP/scheme/credential guards (`ac_ported_zcode::gated::webfetch_guard`)
//! - HTML-to-Markdown conversion
//! - BYOK `web_search` client (SearXNG/Tavily/Brave/Exa mock HTTP + unconfigured actionable error)
//! - `JobRegistry` background processes, monotonic cursors, listing, kill
//! - New built-in tool definitions + `is_concurrency_safe_tool`
//! - `CheckpointStore::restore_file` per-file atomic restore

use std::collections::BTreeMap;
use std::time::Duration;

use ac_tools::{
    builtin_tool_definitions, html_to_markdown, is_concurrency_safe_tool, validate_web_fetch_url,
    web_fetch, web_search_with_config, CheckpointStore, JobRegistry, JobStatus, WebFetchError,
    WebFetchRequest, WebSearchConfig, WebSearchRequest,
};
use serde_json::json;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[tokio::test]
async fn web_fetch_blocks_ssrf_private_ips_schemes_and_credentials() -> TestResult {
    for blocked in [
        "http://127.0.0.1/secret",
        "https://localhost:8443/admin",
        "http://10.0.0.1/internal",
        "https://169.254.169.254/latest/meta-data/",
        "https://192.168.1.1/router",
        "https://[::1]/loopback",
        "https://[64:ff9b::10.0.0.1]/nat64",
        "file:///etc/passwd",
        "ftp://example.com/archive.zip",
        "https://alice:hunter2@example.com/private",
    ] {
        let res = web_fetch(&WebFetchRequest {
            url: blocked.into(),
            timeout_secs: Some(3),
            max_bytes: Some(8192),
            format: Some("markdown".into()),
        })
        .await;
        assert!(
            matches!(res, Err(WebFetchError::EgressBlocked(_) | WebFetchError::InvalidUrl(_))),
            "expected SSRF/guard rejection for '{blocked}', got: {res:?}"
        );
    }

    assert_eq!(
        validate_web_fetch_url("http://example.com/docs/intro")?,
        "https://example.com/docs/intro"
    );

    let (title, md) = html_to_markdown(
        "<html><head><title>Rust &amp; Android</title><script>evil()</script></head>\
         <body><h2>Overview</h2><p>Read <a href=\"https://rust-lang.org\">Rust</a>.</p>\
         <pre><code>fn main() {}</code></pre></body></html>",
    );
    assert_eq!(title.as_deref(), Some("Rust & Android"));
    assert!(md.contains("## Overview"), "{md}");
    assert!(md.contains("[Rust](https://rust-lang.org)"), "{md}");
    assert!(md.contains("fn main() {}"), "{md}");
    assert!(!md.contains("evil()"), "{md}");
    Ok(())
}

async fn spawn_mock_search_server() -> Result<String, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let body = if first_line.contains("/tavily") {
                    json!({
                        "results": [
                            {"title": "Tavily Hit", "url": "https://docs.rs/tokio", "content": "Async Rust runtime"}
                        ]
                    })
                    .to_string()
                } else if first_line.contains("/brave") {
                    json!({
                        "web": {
                            "results": [
                                {"title": "Brave Hit", "url": "https://serde.rs", "description": "Serialization in Rust", "age": "2d ago"}
                            ]
                        }
                    })
                    .to_string()
                } else if first_line.contains("/exa") {
                    json!({
                        "results": [
                            {"title": "Exa Hit", "url": "https://reqwest.rs", "highlights": ["HTTP client for Rust"], "publishedDate": "2026-01-01"}
                        ]
                    })
                    .to_string()
                } else {
                    json!({
                        "results": [
                            {"title": "SearXNG Hit", "url": "https://example.org/rust", "content": "Self-hosted search snippet"}
                        ]
                    })
                    .to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    Ok(format!("http://{addr}"))
}

#[tokio::test]
async fn web_search_byok_supports_tavily_brave_exa_searxng_and_errors_cleanly_when_empty() -> TestResult {
    let empty_err = web_search_with_config(
        &WebSearchRequest {
            query: "tokio".into(),
            max_results: Some(3),
            provider: None,
            timeout_secs: Some(5),
        },
        &WebSearchConfig::default(),
    )
    .await;
    assert!(empty_err.is_err());

    let base = spawn_mock_search_server().await?;
    let cfg = WebSearchConfig {
        tavily_api_key: Some("tvly-test".into()),
        tavily_base_url: Some(format!("{base}/tavily")),
        brave_api_key: Some("brave-test".into()),
        brave_base_url: Some(format!("{base}/brave")),
        exa_api_key: Some("exa-test".into()),
        exa_base_url: Some(format!("{base}/exa")),
        searxng_url: Some(base),
    };

    for (prov, expected_title) in [
        ("tavily", "Tavily Hit"),
        ("brave", "Brave Hit"),
        ("exa", "Exa Hit"),
        ("searxng", "SearXNG Hit"),
    ] {
        let resp = web_search_with_config(
            &WebSearchRequest {
                query: "rust async".into(),
                max_results: Some(3),
                provider: Some(prov.into()),
                timeout_secs: Some(5),
            },
            &cfg,
        )
        .await?;
        assert_eq!(resp.provider, prov);
        assert_eq!(resp.results.len(), 1);
        assert_eq!(resp.results[0].title, expected_title);
    }
    Ok(())
}

#[tokio::test]
async fn job_registry_lifecycle_and_builtin_tool_definitions_complete() -> TestResult {
    let dir = TempDir::new()?;
    let reg = JobRegistry::new();
    let info = reg.spawn_background("echo wave-b-job-ok", dir.path(), BTreeMap::new())?;

    let mut out_text = String::new();
    let mut cursor = 0usize;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let chunk = reg.read_output(&info.job_id, cursor, 0, 4096)?;
        out_text.push_str(&chunk.stdout);
        cursor = chunk.next_stdout_cursor;
        if !chunk.running && out_text.contains("wave-b-job-ok") {
            break;
        }
    }
    assert!(out_text.contains("wave-b-job-ok"), "stdout: {out_text}");
    assert_eq!(reg.list_jobs().len(), 1);

    // Spawn long-running job and kill it
    let sleeper = if cfg!(windows) {
        "ping -n 10 127.0.0.1 >nul"
    } else {
        "sleep 10"
    };
    let bg = reg.spawn_background(sleeper, dir.path(), BTreeMap::new())?;
    let killed = reg.kill_job(&bg.job_id)?;
    assert_eq!(killed.status, JobStatus::Killed);

    // Verify all 16 new Wave B built-in tools are registered with proper concurrency flags
    let defs = builtin_tool_definitions();
    let expected_tools = [
        ("web_fetch", true),
        ("web_search", true),
        ("job_output", true),
        ("job_list", true),
        ("job_kill", false),
        ("cd", false),
        ("cancel", false),
        ("enter_plan_mode", false),
        ("exit_plan_mode", false),
        ("tool_search", true),
        ("present", false),
        ("read_image", true),
        ("session_search", true),
        ("session_read", true),
        ("revert_stage", false),
        ("revert_redo", false),
    ];
    for (name, expected_safe) in expected_tools {
        let def = defs
            .iter()
            .find(|d| d.name == name)
            .ok_or_else(|| format!("missing built-in tool definition '{name}'"))?;
        assert_eq!(
            def.concurrency_safe, expected_safe,
            "concurrency_safe mismatch for '{name}'"
        );
        assert_eq!(
            is_concurrency_safe_tool(name),
            expected_safe,
            "is_concurrency_safe_tool mismatch for '{name}'"
        );
    }

    // Verify per-file atomic restore in CheckpointStore
    let ws = dir.path().join("ws");
    std::fs::create_dir_all(&ws)?;
    std::fs::write(ws.join("a.txt"), "v1")?;
    let store = CheckpointStore::new(dir.path().join("cp"));
    let snap = store.create_snapshot(&ws, "t1")?;
    std::fs::write(ws.join("a.txt"), "v2")?;
    std::fs::write(ws.join("new.txt"), "added")?;
    assert!(store.restore_file(&snap.checkpoint_id, "a.txt", &ws)?);
    assert!(store.restore_file(&snap.checkpoint_id, "new.txt", &ws)?);
    assert_eq!(std::fs::read_to_string(ws.join("a.txt"))?, "v1");
    assert!(!ws.join("new.txt").exists());
    Ok(())
}
