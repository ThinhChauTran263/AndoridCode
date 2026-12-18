//! P3-04 pure logic: three-way SHA-256 plan, exclusion rules, `sha256sum` output parsing.

use std::collections::BTreeMap;
use std::error::Error;

use ac_backend::fs::FsError;
use ac_backend::sync::{
    is_excluded, parse_sha256sum_output, plan_sync, SyncAction, SYNC_MANIFEST_PATH,
};
use ac_backend::WsPath;

type TestResult = Result<(), Box<dyn Error>>;

fn hmap(pairs: &[(&str, &str)]) -> Result<BTreeMap<WsPath, String>, FsError> {
    pairs
        .iter()
        .map(|(p, h)| Ok((WsPath::parse(p)?, (*h).to_string())))
        .collect()
}

#[test]
fn plan_classifies_three_way_changes_with_host_precedence() -> TestResult {
    let base = hmap(&[
        ("same", "1"),
        ("local_edit", "1"),
        ("host_edit", "1"),
        ("both", "1"),
        ("del_local", "1"),
        ("del_host", "1"),
        ("gone", "1"),
        ("del_local_host_edit", "1"),
        ("local_edit_host_del", "1"),
    ])?;
    let local = hmap(&[
        ("same", "1"),
        ("local_edit", "2"),
        ("host_edit", "1"),
        ("both", "2"),
        ("del_host", "1"),
        ("new_local", "9"),
        ("local_edit_host_del", "5"),
        ("new_both_differ", "a"),
    ])?;
    let host = hmap(&[
        ("same", "1"),
        ("local_edit", "1"),
        ("host_edit", "3"),
        ("both", "3"),
        ("del_local", "1"),
        ("new_host", "8"),
        ("del_local_host_edit", "4"),
        ("new_both_differ", "b"),
    ])?;
    let plan = plan_sync(&local, &host, &base);
    let expect = [
        ("same", SyncAction::InSync),
        ("local_edit", SyncAction::Push),
        ("host_edit", SyncAction::Pull),
        ("both", SyncAction::Conflict),
        ("del_local", SyncAction::DeleteHost),
        ("del_host", SyncAction::DeleteLocal),
        ("gone", SyncAction::Forget),
        ("del_local_host_edit", SyncAction::Pull),
        ("local_edit_host_del", SyncAction::Conflict),
        ("new_local", SyncAction::Push),
        ("new_host", SyncAction::Pull),
        ("new_both_differ", SyncAction::Conflict),
    ];
    assert_eq!(plan.len(), expect.len());
    for (p, action) in expect {
        assert_eq!(
            plan.get(&WsPath::parse(p)?),
            Some(&action),
            "action for {p}"
        );
    }
    Ok(())
}

#[test]
fn exclusions_cover_heavy_dirs_git_objects_manifest_and_conflict_copies() -> TestResult {
    for p in [
        "node_modules/a/b.js",
        "pkg/node_modules/x.js",
        "target/debug/x",
        ".venv/bin/python",
        "dist/app.js",
        ".git/objects/ab/cdef",
        SYNC_MANIFEST_PATH,
        "src/a.rs.conflict-1734400000000",
    ] {
        assert!(is_excluded(&WsPath::parse(p)?), "{p} must be excluded");
    }
    for p in [
        "src/main.rs",
        "targets/x",
        "distance.txt",
        "a.conflict-notes",
        ".git/HEAD",
    ] {
        assert!(!is_excluded(&WsPath::parse(p)?), "{p} must be synced");
    }
    Ok(())
}

#[test]
fn sha256sum_output_parser_handles_text_binary_and_escaped_names() {
    let h1 = "a".repeat(64);
    let h2 = "b".repeat(64);
    let h3 = "c".repeat(64);
    let out = format!("{h1}  src/a.txt\n{h2} *bin.dat\n\\{h3}  dir/back\\\\slash\\nname\n");
    let parsed = parse_sha256sum_output(&out);
    assert_eq!(parsed.get("src/a.txt"), Some(&h1));
    assert_eq!(parsed.get("bin.dat"), Some(&h2));
    assert_eq!(parsed.get("dir/back\\slash\nname"), Some(&h3));
    assert_eq!(parsed.len(), 3);
}
