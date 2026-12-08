use ac_tools::{
    apply_search_replace, glob_files, grep_workspace, retain_or_spill, CheckpointStore,
    PreviewConsoleEntry, PreviewFeedbackStore,
};
use tempfile::tempdir;

#[test]
fn fuzzy_4pass_patch_handles_trailing_whitespace_and_unicode_quotes() {
    let original = "fn greet() {\n    println!(\"hello\");   \n}\n";
    // Search uses smart quotes and trimmed trailing whitespace
    let search = "println!(\u{201C}hello\u{201D});";
    let replace = "println!(\"world\");";

    let outcome = apply_search_replace(original, search, replace).expect("4-pass patch");
    assert!(outcome.updated_content.contains("println!(\"world\");"));
    assert_eq!(outcome.lines_added, 1);
    assert_eq!(outcome.lines_removed, 1);
}

#[test]
fn checkpoint_rollback_restores_edits_deletions_and_removes_new_files_without_git() {
    let tmp = tempdir().expect("tmp");
    let ws = tmp.path().join("workspace");
    let cp_dir = tmp.path().join("checkpoints");
    std::fs::create_dir_all(ws.join("src")).expect("src");

    std::fs::write(ws.join("src/a.ts"), "export const a = 1;\n").expect("a");
    std::fs::write(ws.join("src/b.ts"), "export const b = 2;\n").expect("b");

    let store = CheckpointStore::new(cp_dir);
    let snap = store.create_snapshot(&ws, "turn-1").expect("snapshot");

    // Mutate workspace: modify a.ts, delete b.ts, add c.ts
    std::fs::write(ws.join("src/a.ts"), "export const a = 999;\n").expect("mod a");
    std::fs::remove_file(ws.join("src/b.ts")).expect("del b");
    std::fs::write(ws.join("src/c.ts"), "export const c = 3;\n").expect("add c");

    let diff = store
        .diff_against_workspace(&snap.checkpoint_id, &ws)
        .expect("diff");
    assert_eq!(diff.files.len(), 3);
    assert!(diff.unified_diff.contains("+export const a = 999;"));

    let restored = store.rollback(&snap.checkpoint_id, &ws).expect("rollback");
    assert_eq!(restored, 3);
    assert_eq!(
        std::fs::read_to_string(ws.join("src/a.ts")).expect("read a"),
        "export const a = 1;\n"
    );
    assert_eq!(
        std::fs::read_to_string(ws.join("src/b.ts")).expect("read b"),
        "export const b = 2;\n"
    );
    assert!(!ws.join("src/c.ts").exists());
}

#[test]
fn spill_policy_spills_oversized_output_and_preserves_head_tail() {
    let tmp = tempdir().expect("tmp");
    let big = format!("HEAD_MARKER_{}_TAIL_MARKER", "x".repeat(30_000));
    let out = retain_or_spill(&big, 2000, Some(tmp.path()), "shell_exec");
    assert!(out.truncated);
    assert!(out.inline_text.contains("HEAD_MARKER_"));
    assert!(out.inline_text.contains("_TAIL_MARKER"));
    let spilled = out.spilled_path.expect("spilled file");
    assert_eq!(std::fs::read_to_string(spilled).expect("read spill"), big);
}

#[test]
fn glob_grep_and_preview_console_store_work() {
    let tmp = tempdir().expect("tmp");
    std::fs::create_dir_all(tmp.path().join("src")).expect("src");
    std::fs::write(tmp.path().join("src/app.tsx"), "const answer = 42;\n").expect("write");

    let files = glob_files(tmp.path(), "**/*.tsx", 20).expect("glob");
    assert_eq!(files, vec!["src/app.tsx"]);

    let hits = grep_workspace(tmp.path(), "answer\\s*=\\s*42", false, 20).expect("grep");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].line_number, 1);

    let preview = PreviewFeedbackStore::default();
    preview.push(
        "ws-1",
        PreviewConsoleEntry {
            level: "error".into(),
            message: "Uncaught ReferenceError: foo is not defined".into(),
            source_url: "http://127.0.0.1:5173/src/app.tsx".into(),
            line_number: 1,
            timestamp_ms: 100,
        },
    );
    assert_eq!(preview.recent("ws-1", 10).len(), 1);
}
