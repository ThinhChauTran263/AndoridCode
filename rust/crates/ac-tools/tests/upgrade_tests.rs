use ac_tools::{
    apply_multi_edit, apply_search_replace, build_repo_map, builtin_tool_definitions, MatchStage,
    PatchError, SearchReplaceEdit,
};
use tempfile::TempDir;

#[test]
fn patcher_8stage_handles_indent_whitespace_escape_unicode_and_block_anchor() {
    // Stage 4: Indentation-flexible (preserves target file's 4-space indentation!)
    let orig = "fn main() {\n    let count = 1;\n    println!(\"{count}\");\n}\n";
    let res = apply_search_replace(
        orig,
        "let count = 1;\nprintln!(\"{count}\");",
        "let count = 42;\nprintln!(\"answer={count}\");",
    )
    .expect("indent-flexible patch");
    assert_eq!(res.stage, MatchStage::TrimBoth);
    assert!(res.updated_content.contains("    let count = 42;"));
    assert!(res.updated_content.contains("    println!(\"answer={count}\");"));

    // Stage 5: Whitespace-collapsed
    let orig_ws = "const   total  =   a   +   b;\n";
    let res_ws =
        apply_search_replace(orig_ws, "const total = a + b;", "const total = a * b;")
            .expect("whitespace-collapsed patch");
    assert_eq!(res_ws.stage, MatchStage::WhitespaceCollapsed);
    assert_eq!(res_ws.updated_content, "const total = a * b;\n");

    // Stage 7: Unicode punctuation normalization (smart quotes & em-dash)
    let orig_uni = "let title = \"hello - world\";\n";
    let res_uni = apply_search_replace(
        orig_uni,
        "let title = \u{201C}hello \u{2014} world\u{201D};",
        "let title = \"hello_world\";",
    )
    .expect("unicode normalized patch");
    assert_eq!(res_uni.stage, MatchStage::UnicodeNormalized);
    assert_eq!(res_uni.updated_content, "let title = \"hello_world\";\n");

    // Stage 8: Block-anchor match (>=3 lines, minor middle drift)
    let orig_blk = "function compute(x) {\n  const step1 = x * 2;\n  const step2 = step1 + 10;\n  return step2;\n}\n";
    let search_blk = "function compute(x) {\n  const step1 = x * 2;\n  const step2 = step1 + 12;\n  return step2;\n}";
    let res_blk = apply_search_replace(
        orig_blk,
        search_blk,
        "function compute(x) {\n  return x * 2 + 100;\n}",
    )
    .expect("block-anchor patch");
    assert_eq!(res_blk.stage, MatchStage::BlockAnchor);
    assert!(res_blk.updated_content.contains("return x * 2 + 100;"));
}

#[test]
fn multi_edit_is_atomic_all_or_nothing() {
    let orig = "const a = 1;\nconst b = 2;\nconst c = 3;\n";
    let ok = apply_multi_edit(
        orig,
        &[
            SearchReplaceEdit {
                search: "const a = 1;".into(),
                replace: "const a = 10;".into(),
            },
            SearchReplaceEdit {
                search: "const c = 3;".into(),
                replace: "const c = 30;".into(),
            },
        ],
    )
    .expect("multi_edit ok");
    assert_eq!(ok.edits_applied, 2);
    assert_eq!(ok.updated_content, "const a = 10;\nconst b = 2;\nconst c = 30;\n");

    // Second edit fails -> whole multi_edit returns EditFailed(index=1)
    let err = apply_multi_edit(
        orig,
        &[
            SearchReplaceEdit {
                search: "const a = 1;".into(),
                replace: "const a = 99;".into(),
            },
            SearchReplaceEdit {
                search: "const missing = 999;".into(),
                replace: "const missing = 0;".into(),
            },
        ],
    )
    .expect_err("must fail atomically");
    assert!(matches!(err, PatchError::EditFailed { index: 1, .. }));
}

#[test]
fn repo_map_ranks_referenced_symbols_and_respects_budget() {
    let tmp = TempDir::new().expect("tempdir");
    std::fs::create_dir_all(tmp.path().join("src")).expect("mkdir");
    std::fs::write(
        tmp.path().join("src/core.rs"),
        "pub struct SharedEngine {}\npub fn run_shared_pipeline() {}\n",
    )
    .expect("write core.rs");
    std::fs::write(
        tmp.path().join("src/a.rs"),
        "use crate::core::{SharedEngine, run_shared_pipeline};\npub fn alpha() { run_shared_pipeline(); }\n",
    )
    .expect("write a.rs");
    std::fs::write(
        tmp.path().join("src/b.kt"),
        "class HelperActivity {\n  fun boot(engine: SharedEngine) {}\n}\n",
    )
    .expect("write b.kt");
    std::fs::write(
        tmp.path().join("src/c.ts"),
        "export interface ApiClient {}\nexport function callEngine(e: SharedEngine) {}\n",
    )
    .expect("write c.ts");

    let report = build_repo_map(tmp.path(), 600, 20);
    assert_eq!(report.files_scanned, 4);
    assert_eq!(report.files_included, 4);
    assert!(report.approx_tokens <= 650);
    assert!(report.rendered.contains("src/core.rs:"));
    assert!(report.rendered.contains("SharedEngine"));
    assert!(report.rendered.contains("HelperActivity"));
    assert!(report.rendered.contains("ApiClient"));

    // Verify src/core.rs ranks first because its symbols are referenced in 3 other files
    let core_pos = report.rendered.find("src/core.rs:").expect("core pos");
    let kt_pos = report.rendered.find("src/b.kt:").expect("kt pos");
    assert!(core_pos < kt_pos, "most-referenced file should rank higher");

    // Verify new built-in tools are registered
    let names: Vec<String> = builtin_tool_definitions()
        .into_iter()
        .map(|t| t.name)
        .collect();
    for expected in ["multi_edit", "list_dir", "repo_map", "preview_screenshot"] {
        assert!(
            names.iter().any(|n| n == expected),
            "missing builtin tool {expected}"
        );
    }
}

#[test]
fn ported_matcher_recovers_search_pasted_with_read_file_line_numbers() {
    let original = "fn main() {\n    let x = 1;\n}\n";
    let out = apply_search_replace(original, "2:     let x = 1;", "    let x = 2;")
        .expect("ported matcher fallback");
    assert_eq!(out.updated_content, "fn main() {\n    let x = 2;\n}\n");
    assert_eq!(out.stage, MatchStage::PortedMatcher);
}

#[test]
fn ported_matcher_keeps_crlf_and_still_reports_not_found() {
    let original = "a\r\nlet y = 3;\r\nb\r\n";
    let out = apply_search_replace(original, "2\tlet y = 3;", "let y = 4;").expect("crlf fallback");
    assert_eq!(out.updated_content, "a\r\nlet y = 4;\r\nb\r\n");

    let missing = apply_search_replace(original, "nothing like this", "x");
    assert!(matches!(missing, Err(ac_tools::PatchError::NotFound)));
}
