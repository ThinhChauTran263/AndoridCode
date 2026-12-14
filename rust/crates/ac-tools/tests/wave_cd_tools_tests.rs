#![forbid(unsafe_code)]
//! Wave C/D integration tests for `ac-tools`:
//! 1. Stdio JSON-RPC LSP client (`LspSession`, `execute_lsp_on_session`, `run_lsp_operation`,
//!    `encode_lsp_frame`/`read_lsp_frame`, `goToDefinition`, `findReferences`, `hover`,
//!    pull & push `diagnostics`).
//! 2. Auto-formatter discovery (`ac_ported_opencode::formatter_match` -> `match_formatters_for_file`).
//! 3. Office anchors & document open/search (`ac_ported_zcode::gated::office_anchor` ->
//!    `parse_office_anchor`, `format_office_anchor`, `open_document_anchor`, `search_document_content`).
//! 4. Git Worktrees + `.worktreeinclude` + `worktree_policy` removal gates
//!    (`git_worktree_list`, `git_worktree_create`, `git_worktree_remove`, `WorktreeRemovalGate`).
//! 5. LaTeX SVG, Mermaid SVG, Patchmark streaming markdown healing, & all 16 Wave C/D tools.

use std::collections::BTreeMap;
use std::time::Duration;

use ac_backend::{AndroidRuntimePaths, CommandSpec, ExecutionBackend, LocalPackBackend, ProcessLimits};
use ac_tools::{
    build_probe_env_for_workspace, builtin_formatter_catalog, builtin_tool_definitions,
    create_markdown_stream, detect_mermaid_kind, encode_lsp_frame, execute_lsp_on_session,
    find_server_for_path, format_office_anchor, formatters_for_extension, git_worktree_create,
    git_worktree_list, git_worktree_remove, heal_streaming_markdown, is_concurrency_safe_tool,
    match_formatters_for_file, match_formatters_for_file_with_layers, office_column_name,
    open_document_anchor, parse_office_anchor, path_to_file_uri, read_lsp_frame, render_latex_svg,
    render_latex_unicode, render_mermaid_svg, run_lsp_operation, search_document_content,
    FormatterConfigEntry, FormatterConfigLayer, LspError, LspOperation, LspRequest,
    LspServerConfig, LspSession, PatchmarkStreamOptions, WorktreeCreateOptions,
    WorktreeRemovalGate, WorktreeRemoveOptions,
};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Minimal stored-mode (method 0) ZIP builder for synthetic `.docx`/`.xlsx`/`.pptx` test fixtures.
fn build_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cdir = Vec::new();
    let regular_attr: u32 = 0o100644 << 16;

    for (name, data) in entries {
        let local_offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let size = data.len() as u32;

        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        cdir.extend_from_slice(b"PK\x01\x02");
        cdir.extend_from_slice(&((3u16 << 8) | 20u16).to_le_bytes());
        cdir.extend_from_slice(&20u16.to_le_bytes());
        cdir.extend_from_slice(&0u16.to_le_bytes());
        cdir.extend_from_slice(&0u16.to_le_bytes());
        cdir.extend_from_slice(&0u16.to_le_bytes());
        cdir.extend_from_slice(&0u16.to_le_bytes());
        cdir.extend_from_slice(&0u32.to_le_bytes());
        cdir.extend_from_slice(&size.to_le_bytes());
        cdir.extend_from_slice(&size.to_le_bytes());
        cdir.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        cdir.extend_from_slice(&0u16.to_le_bytes());
        cdir.extend_from_slice(&0u16.to_le_bytes());
        cdir.extend_from_slice(&0u16.to_le_bytes());
        cdir.extend_from_slice(&0u16.to_le_bytes());
        cdir.extend_from_slice(&regular_attr.to_le_bytes());
        cdir.extend_from_slice(&local_offset.to_le_bytes());
        cdir.extend_from_slice(name_bytes);
    }

    let cdir_offset = out.len() as u32;
    let cdir_size = cdir.len() as u32;
    out.extend_from_slice(&cdir);

    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cdir_size.to_le_bytes());
    out.extend_from_slice(&cdir_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[tokio::test]
async fn lsp_jsonrpc_session_supports_definition_references_hover_and_diagnostics() -> TestResult {
    // 1. Frame encoding, URI conversion, and default server resolution
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"});
    let frame = encode_lsp_frame(&msg)?;
    let mut reader = BufReader::new(frame.as_slice());
    let decoded = read_lsp_frame(&mut reader).await?;
    assert_eq!(decoded, msg);

    let uri = path_to_file_uri(std::path::Path::new("/ws/src/my file.rs"));
    assert_eq!(uri, "file:///ws/src/my%20file.rs");

    let rs_srv = find_server_for_path(std::path::Path::new("src/lib.rs"), &[])
        .ok_or("rust-analyzer default missing")?;
    assert_eq!(rs_srv.language_id, "rust");
    assert_eq!(rs_srv.program, "rust-analyzer");

    // 2. Full bidirectional JSON-RPC session over tokio::io::duplex with mock LSP server
    let (client_rx_stream, mut server_tx_stream) = tokio::io::duplex(64 * 1024);
    let (mut client_tx_stream, server_rx_stream) = tokio::io::duplex(64 * 1024);

    let server_task = tokio::spawn(async move {
        let mut srv_reader = BufReader::new(server_rx_stream);
        loop {
            let Ok(req) = read_lsp_frame(&mut srv_reader).await else {
                break;
            };
            let method = req.get("method").and_then(Value::as_str).unwrap_or("");
            let id = req.get("id").cloned();

            match method {
                "initialize" => {
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "capabilities": { "hoverProvider": true, "definitionProvider": true } }
                    });
                    if let Ok(bytes) = encode_lsp_frame(&resp) {
                        let _ = server_tx_stream.write_all(&bytes).await;
                        let _ = server_tx_stream.flush().await;
                    }
                }
                "textDocument/didOpen" => {
                    // Push a diagnostic notification when a file is opened
                    if let Some(doc_uri) = req.pointer("/params/textDocument/uri").and_then(Value::as_str) {
                        let notif = json!({
                            "jsonrpc": "2.0",
                            "method": "textDocument/publishDiagnostics",
                            "params": {
                                "uri": doc_uri,
                                "diagnostics": [{
                                    "severity": 2,
                                    "range": {
                                        "start": { "line": 0, "character": 4 },
                                        "end": { "line": 0, "character": 8 }
                                    },
                                    "message": "unused variable `x`"
                                }]
                            }
                        });
                        if let Ok(bytes) = encode_lsp_frame(&notif) {
                            let _ = server_tx_stream.write_all(&bytes).await;
                            let _ = server_tx_stream.flush().await;
                        }
                    }
                }
                "textDocument/definition" => {
                    let doc_uri = req
                        .pointer("/params/textDocument/uri")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": [{
                            "uri": doc_uri,
                            "range": {
                                "start": { "line": 0, "character": 0 },
                                "end": { "line": 0, "character": 12 }
                            }
                        }]
                    });
                    if let Ok(bytes) = encode_lsp_frame(&resp) {
                        let _ = server_tx_stream.write_all(&bytes).await;
                        let _ = server_tx_stream.flush().await;
                    }
                }
                "textDocument/references" => {
                    let doc_uri = req
                        .pointer("/params/textDocument/uri")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": [
                            { "uri": doc_uri, "range": { "start": { "line": 0, "character": 3 }, "end": { "line": 0, "character": 6 } } },
                            { "uri": doc_uri, "range": { "start": { "line": 3, "character": 4 }, "end": { "line": 3, "character": 7 } } }
                        ]
                    });
                    if let Ok(bytes) = encode_lsp_frame(&resp) {
                        let _ = server_tx_stream.write_all(&bytes).await;
                        let _ = server_tx_stream.flush().await;
                    }
                }
                "textDocument/hover" => {
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "contents": { "kind": "markdown", "value": "```rust\nfn add(a: i32, b: i32) -> i32\n```" }
                        }
                    });
                    if let Ok(bytes) = encode_lsp_frame(&resp) {
                        let _ = server_tx_stream.write_all(&bytes).await;
                        let _ = server_tx_stream.flush().await;
                    }
                }
                "textDocument/diagnostic" => {
                    // Return -32601 MethodNotFound to exercise fallback to pushed publishDiagnostics!
                    let resp = json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": -32601, "message": "Method not found" }
                    });
                    if let Ok(bytes) = encode_lsp_frame(&resp) {
                        let _ = server_tx_stream.write_all(&bytes).await;
                        let _ = server_tx_stream.flush().await;
                    }
                }
                "shutdown" => {
                    let resp = json!({ "jsonrpc": "2.0", "id": id, "result": null });
                    if let Ok(bytes) = encode_lsp_frame(&resp) {
                        let _ = server_tx_stream.write_all(&bytes).await;
                        let _ = server_tx_stream.flush().await;
                    }
                    break;
                }
                _ => {}
            }
        }
    });

    let mut session = LspSession::new(
        BufReader::new(client_rx_stream),
        &mut client_tx_stream,
        Duration::from_secs(3),
    );
    let init = session.initialize("file:///ws").await?;
    assert!(init.pointer("/capabilities/hoverProvider").is_some());

    let doc_uri = "file:///ws/src/lib.rs";
    let src = "fn add(a: i32, b: i32) -> i32 { a + b }\n";

    let def = execute_lsp_on_session(
        &mut session,
        "rust",
        "mock-lsp",
        doc_uri,
        src,
        LspOperation::GoToDefinition,
        1,
        4,
    )
    .await?;
    assert!(def.summary.contains("goToDefinition (1 location(s))"), "{}", def.summary);

    let refs = execute_lsp_on_session(
        &mut session,
        "rust",
        "mock-lsp",
        doc_uri,
        src,
        LspOperation::FindReferences,
        1,
        4,
    )
    .await?;
    assert!(refs.summary.contains("findReferences (2 location(s))"), "{}", refs.summary);

    let hov = execute_lsp_on_session(
        &mut session,
        "rust",
        "mock-lsp",
        doc_uri,
        src,
        LspOperation::Hover,
        1,
        4,
    )
    .await?;
    assert!(hov.summary.contains("fn add(a: i32, b: i32)"), "{}", hov.summary);

    let diags = execute_lsp_on_session(
        &mut session,
        "rust",
        "mock-lsp",
        doc_uri,
        src,
        LspOperation::Diagnostics,
        1,
        1,
    )
    .await?;
    assert_eq!(diags.diagnostics.len(), 1);
    assert!(diags.summary.contains("unused variable `x`"), "{}", diags.summary);

    session.shutdown().await?;
    let _ = server_task.await;

    // 3. Missing language server binary returns structured ServerUnavailable error
    let dir = TempDir::new()?;
    let sample = dir.path().join("demo.rs");
    std::fs::write(&sample, src)?;
    let err = run_lsp_operation(&LspRequest {
        operation: LspOperation::Hover,
        file_path: sample,
        workspace_root: dir.path().to_path_buf(),
        line: 1,
        character: 1,
        timeout_ms: 2000,
        server_override: Some(LspServerConfig {
            language_id: "rust".into(),
            program: "definitely-nonexistent-lsp-binary-wave-cd".into(),
            args: Vec::new(),
            extensions: vec!["rs".into()],
        }),
    })
    .await
    .expect_err("missing binary must return ServerUnavailable");
    assert!(matches!(err, LspError::ServerUnavailable { .. }), "{err:?}");
    Ok(())
}

#[test]
fn formatter_match_discovers_workspace_config_npm_bins_and_custom_layers() -> TestResult {
    let catalog = builtin_formatter_catalog();
    assert_eq!(catalog.len(), 26);
    let ts_fmts = formatters_for_extension(".ts");
    assert!(ts_fmts.contains(&"prettier"));
    assert!(ts_fmts.contains(&"biome"));

    let dir = TempDir::new()?;
    let ws = dir.path();
    std::fs::create_dir_all(ws.join("src"))?;
    std::fs::create_dir_all(ws.join("node_modules").join(".bin"))?;

    // Place package.json declaring prettier + local node_modules/.bin/prettier
    std::fs::write(
        ws.join("package.json"),
        r#"{"name":"demo","devDependencies":{"prettier":"^3.0.0"}}"#,
    )?;
    let bin_name = if cfg!(windows) { "prettier.cmd" } else { "prettier" };
    std::fs::write(ws.join("node_modules").join(".bin").join(bin_name), "@echo off\n")?;
    let ts_file = ws.join("src").join("app.ts");
    std::fs::write(&ts_file, "export const x = 1;\n")?;

    let env = build_probe_env_for_workspace(&ts_file, ws);
    assert!(env.npm_bins.contains_key("prettier"));
    assert!(env.found_up.contains_key("package.json"));

    let matched = match_formatters_for_file(&ts_file, ws)?;
    assert!(
        matched.iter().any(|m| m.name == "prettier"),
        "expected prettier to match workspace TS file, got: {matched:#?}"
    );

    // Custom FormatterConfigLayer adds a workspace-specific formatter with `$FILE` substitution
    let mut custom_entries = BTreeMap::new();
    custom_entries.insert(
        "my-custom-fmt".to_string(),
        FormatterConfigEntry {
            disabled: Some(false),
            command: Some(vec!["myfmt".into(), "--write".into(), "$FILE".into()]),
            environment: None,
            extensions: Some(vec![".ts".into()]),
        },
    );
    let layers = vec![FormatterConfigLayer::Entries(custom_entries)];
    let with_custom = match_formatters_for_file_with_layers(&ts_file, ws, &layers)?;
    let custom_hit = with_custom
        .iter()
        .find(|m| m.name == "my-custom-fmt")
        .ok_or("custom formatter layer missing")?;
    assert!(custom_hit.command.iter().any(|arg| arg.ends_with("app.ts")));
    Ok(())
}

#[test]
fn office_anchor_open_document_and_search_document_work_for_docx_pdf_and_text() -> TestResult {
    // 1. Canonical office anchor parsing & formatting across docx/xlsx/pptx/pdf
    let parsed_docx = parse_office_anchor("docs/spec.docx#p:2-5")?;
    assert_eq!(parsed_docx["kind"], json!("docx"));
    assert_eq!(format_office_anchor("docs/spec.docx", Some("p:2-5"))?, "docs/spec.docx#p:2-5");
    assert_eq!(office_column_name(1)?, "A");
    assert_eq!(office_column_name(27)?, "AA");

    let parsed_xlsx = parse_office_anchor("data/budget.xlsx#Sales!A1:D10")?;
    assert_eq!(parsed_xlsx["kind"], json!("xlsx"));

    let parsed_pptx = parse_office_anchor("slides/demo.pptx#slide:2")?;
    assert_eq!(parsed_pptx["kind"], json!("pptx"));

    let parsed_pdf = parse_office_anchor("manual.pdf#page:3")?;
    assert_eq!(parsed_pdf["kind"], json!("pdf"));

    // 2. Stored OOXML `.docx` vetted via zip_vet -> open & search
    let dir = TempDir::new()?;
    let docx_bytes = build_stored_zip(&[
        (
            "[Content_Types].xml",
            b"<Types><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>",
        ),
        (
            "word/document.xml",
            b"<w:document><w:body><w:p><w:r><w:t>AndroidCode Wave C Architecture Specification</w:t></w:r></w:p></w:body></w:document>",
        ),
    ]);
    let docx_path = dir.path().join("spec.docx");
    std::fs::write(&docx_path, &docx_bytes)?;

    let opened_docx = open_document_anchor(&docx_path, "spec.docx", "spec.docx#p:1", 4096)?;
    assert_eq!(opened_docx.kind, "docx");
    assert_eq!(opened_docx.archive_entries.len(), 2);
    assert!(
        opened_docx
            .sections
            .iter()
            .any(|s| s.text.contains("Wave C Architecture Specification")),
        "{opened_docx:#?}"
    );

    let search_docx = search_document_content(&docx_path, "spec.docx", "Architecture", 10)?;
    assert_eq!(search_docx.hits.len(), 1);
    assert!(search_docx.hits[0].anchor.starts_with("spec.docx#p:"));

    // 3. Synthetic `.pdf` open & search
    let pdf_path = dir.path().join("report.pdf");
    std::fs::write(
        &pdf_path,
        b"%PDF-1.4\n1 0 obj << /Type /Page >> (Quarterly Revenue Target Met) Tj endobj\n2 0 obj << /Type /Page >> (Next Year Roadmap Notes) Tj endobj\n%%EOF\n",
    )?;
    let opened_pdf = open_document_anchor(&pdf_path, "report.pdf", "report.pdf#page:1", 4096)?;
    assert_eq!(opened_pdf.kind, "pdf");
    assert!(opened_pdf.sections[0].text.contains("Quarterly Revenue Target Met"));
    let search_pdf = search_document_content(&pdf_path, "report.pdf", "Roadmap", 10)?;
    assert_eq!(search_pdf.hits.len(), 1);
    assert!(search_pdf.hits[0].snippet.contains("Roadmap"));
    Ok(())
}

#[tokio::test]
async fn git_worktree_lifecycle_respects_worktreeinclude_and_removal_policy() -> TestResult {
    let tmp = TempDir::new()?;
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    paths.ensure_layout()?;
    let backend = LocalPackBackend::new(paths);
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(&repo)?;

    let run_git = |args: &[&str]| {
        let spec = CommandSpec {
            program: "git".into(),
            args: args.iter().map(|s| (*s).to_string()).collect(),
            cwd: repo.clone(),
            extra_env: BTreeMap::new(),
            timeout: Duration::from_secs(15),
            limits: ProcessLimits::default(),
        };
        backend.exec_command(spec, CancellationToken::new())
    };

    let init = run_git(&["init"]).await?;
    assert_eq!(init.exit_code, 0, "git init stderr: {}", init.stderr);
    assert_eq!(run_git(&["config", "user.email", "test@androidcode.dev"]).await?.exit_code, 0);
    assert_eq!(run_git(&["config", "user.name", "AndroidCode Test"]).await?.exit_code, 0);

    std::fs::write(repo.join("README.md"), "# Demo Repo\n")?;
    std::fs::write(repo.join(".gitignore"), ".env.local\n")?;
    std::fs::write(repo.join(".worktreeinclude"), ".env.local\n")?;
    std::fs::write(repo.join(".env.local"), "FEATURE_FLAG=on\n")?;
    assert_eq!(run_git(&["add", "README.md", ".gitignore", ".worktreeinclude"]).await?.exit_code, 0);
    assert_eq!(run_git(&["commit", "-m", "initial commit"]).await?.exit_code, 0);

    // 1. List initial worktree
    let initial = git_worktree_list(&backend, &repo).await?;
    assert_eq!(initial.len(), 1);

    // 2. Create worktree & verify `.worktreeinclude` copied gitignored `.env.local`!
    let wt_path = tmp.path().join("wt-feature");
    let created = git_worktree_create(
        &backend,
        &repo,
        &WorktreeCreateOptions {
            worktree_path: wt_path.clone(),
            branch: Some("feat/wave-cd".into()),
            start_ref: None,
            create_branch: true,
            apply_worktree_include: true,
        },
    )
    .await?;
    assert_eq!(created.copied_included_files, vec![".env.local".to_string()]);
    assert_eq!(
        std::fs::read_to_string(wt_path.join(".env.local"))?,
        "FEATURE_FLAG=on\n"
    );

    let after_create = git_worktree_list(&backend, &repo).await?;
    assert_eq!(after_create.len(), 2);

    // 3. Removal gate lease lifecycle
    let mut gate = WorktreeRemovalGate::default();
    assert!(!gate.is_removing(&wt_path));
    gate.acquire(&wt_path)?;
    assert!(gate.is_removing(&wt_path));
    assert!(gate.should_block_session("ses-1", Some(&wt_path)));
    assert!(gate.should_block_session("ses-other", None));
    gate.relax(&wt_path, &["ses-1".to_string()])?;
    // Released session stays blocked while unrelated cwd-less session is unblocked after relax
    assert!(gate.should_block_session("ses-1", Some(&wt_path)));
    assert!(!gate.should_block_session("ses-other", None));
    gate.release(&wt_path)?;
    assert!(!gate.is_removing(&wt_path));

    // 4. Dirty worktree removal MUST be blocked when force == false
    std::fs::write(wt_path.join("dirty.txt"), "uncommitted\n")?;
    let blocked_dirty = git_worktree_remove(
        &backend,
        &repo,
        &WorktreeRemoveOptions {
            worktree_path: wt_path.clone(),
            force: false,
            ..WorktreeRemoveOptions::default()
        },
        &mut gate,
    )
    .await?;
    assert!(!blocked_dirty.removed, "dirty worktree must not be removed without force");

    // 5. Active terminal MUST block removal when force == false
    let blocked_term = git_worktree_remove(
        &backend,
        &repo,
        &WorktreeRemoveOptions {
            worktree_path: wt_path.clone(),
            force: false,
            has_active_terminals: true,
            ..WorktreeRemoveOptions::default()
        },
        &mut gate,
    )
    .await?;
    assert!(!blocked_term.removed);

    // 6. Forced removal succeeds and releases lease
    let removed = git_worktree_remove(
        &backend,
        &repo,
        &WorktreeRemoveOptions {
            worktree_path: wt_path.clone(),
            force: true,
            ..WorktreeRemoveOptions::default()
        },
        &mut gate,
    )
    .await?;
    assert!(removed.removed, "forced remove failed: {removed:#?}");
    assert!(!gate.is_removing(&wt_path));

    let after_remove = git_worktree_list(&backend, &repo).await?;
    assert_eq!(after_remove.len(), 1);
    Ok(())
}

#[test]
fn latex_mermaid_patchmark_and_all_16_wave_cd_tools_are_wired() -> TestResult {
    // 1. LaTeX SVG & Unicode rendering
    let latex_svg = render_latex_svg(r"\frac{a+b}{c}")?;
    assert!(latex_svg.contains("<svg"), "{latex_svg}");
    let latex_uni = render_latex_unicode(r"\alpha + \beta")?;
    assert!(latex_uni.contains('α') && latex_uni.contains('β'), "{latex_uni}");

    // 2. Mermaid kind detection & SVG rendering
    let src = "flowchart LR\n  A[Start] --> B[Finish]";
    assert!(detect_mermaid_kind(src).is_some());
    let mermaid_svg = render_mermaid_svg(src, 80)?;
    assert!(mermaid_svg.contains("<svg"), "{mermaid_svg}");
    assert!(mermaid_svg.contains("Start") && mermaid_svg.contains("Finish"));

    // 3. Patchmark streaming markdown healing
    let healed = heal_streaming_markdown("Working on **important `code");
    assert!(healed.contains("**") && healed.ends_with("**"), "{healed}");
    let mut stream = create_markdown_stream(PatchmarkStreamOptions::default());
    let f1 = stream.append("Hello **wor");
    assert!(!f1.blocks.is_empty() || !f1.text.is_empty());
    let f2 = stream.finalize();
    assert!(f2.text.contains("Hello **wor"));

    // 4. All 16 new Wave C/D built-in tools are registered with matching concurrency flags
    let defs = builtin_tool_definitions();
    let expected = [
        ("lsp", true),
        ("open_document", true),
        ("search_document", true),
        ("propose_change", false),
        ("work_brief", false),
        ("work_report", false),
        ("team_task_create", false),
        ("team_task_list", true),
        ("team_task_update", false),
        ("timeline_tasks", false),
        ("cron_create", false),
        ("cron_list", true),
        ("cron_delete", false),
        ("enter_worktree", false),
        ("exit_worktree", false),
        ("ralph", false),
    ];
    for (name, safe) in expected {
        let def = defs
            .iter()
            .find(|d| d.name == name)
            .ok_or_else(|| format!("missing Wave C/D tool definition '{name}'"))?;
        assert_eq!(def.concurrency_safe, safe, "concurrency_safe mismatch for '{name}'");
        assert_eq!(
            is_concurrency_safe_tool(name),
            safe,
            "is_concurrency_safe_tool mismatch for '{name}'"
        );
    }
    Ok(())
}
