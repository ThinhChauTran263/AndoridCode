use std::path::Path;
use std::time::Duration;

use ac_backend::{FsError, LocalFs, SearchQuery, UnavailableWorkspaceFs, WorkspaceFs, WsPath};
use tempfile::TempDir;

#[test]
fn wspath_rejects_traversal_absolute_drive_and_nul() {
    let invalid = [
        "..",
        "../secret.txt",
        "a/../../secret.txt",
        "a/b/../../../etc/passwd",
        "/etc/passwd",
        "\\windows\\system32\\cmd.exe",
        "C:/Windows/System32",
        "C:relative_drive.txt",
        "foo\0bar.txt",
    ];
    for raw in invalid {
        let res = WsPath::parse(raw);
        assert!(
            res.is_err(),
            "expected WsPath::parse({raw:?}) to fail, got {res:?}"
        );
    }

    assert_eq!(
        WsPath::parse("").unwrap_or_else(|e| panic!("{e}")).as_str(),
        ""
    );
    assert_eq!(
        WsPath::parse(".")
            .unwrap_or_else(|e| panic!("{e}"))
            .as_str(),
        ""
    );
    assert_eq!(
        WsPath::parse("./src/components/../App.tsx")
            .unwrap_or_else(|e| panic!("{e}"))
            .as_str(),
        "src/App.tsx"
    );
    assert_eq!(
        WsPath::parse("src\\nested\\file.ts")
            .unwrap_or_else(|e| panic!("{e}"))
            .as_str(),
        "src/nested/file.ts"
    );
}

#[cfg(unix)]
fn create_dir_link(link: &Path, target: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn create_dir_link(link: &Path, target: &Path) -> std::io::Result<()> {
    // NTFS directory junction works without Administrator privileges on Windows
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()?;
    if status.status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(
            String::from_utf8_lossy(&status.stderr).into_owned(),
        ))
    }
}

#[tokio::test]
async fn wspath_and_local_fs_block_symlink_and_junction_escapes() {
    let outer = TempDir::new().unwrap_or_else(|e| panic!("outer: {e}"));
    let outside_dir = outer.path().join("outside");
    let ws_root = outer.path().join("workspace");
    std::fs::create_dir_all(&outside_dir).unwrap_or_else(|e| panic!("{e}"));
    std::fs::create_dir_all(&ws_root).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(outside_dir.join("secret.txt"), b"TOP_SECRET").unwrap_or_else(|e| panic!("{e}"));

    let link_path = ws_root.join("escape_link");
    create_dir_link(&link_path, &outside_dir).unwrap_or_else(|e| panic!("dir link: {e}"));

    let fs = LocalFs::new(ws_root.clone());

    // Reading through escaping link MUST fail with PathEscape
    let escaped_read = WsPath::parse("escape_link/secret.txt").unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        fs.read(&escaped_read).await,
        Err(FsError::PathEscape(_))
    ));

    // Writing a new file through escaping link MUST fail with PathEscape and NOT touch outside_dir
    let escaped_write = WsPath::parse("escape_link/pwned.txt").unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        fs.write_atomic(&escaped_write, b"bad").await,
        Err(FsError::PathEscape(_))
    ));
    assert!(!outside_dir.join("pwned.txt").exists());

    // list() and search_text() MUST NOT surface files from outside_dir
    let entries = fs
        .list(&WsPath::root(), 4)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        entries
            .iter()
            .all(|e| !e.path.as_str().contains("secret.txt")),
        "escaping symlink leaked into list(): {entries:?}"
    );

    let hits = fs
        .search_text(&SearchQuery::new("TOP_SECRET"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        hits.is_empty(),
        "escaping symlink leaked into search_text(): {hits:?}"
    );
}

#[tokio::test]
async fn local_fs_write_atomic_preserves_integrity_and_cleans_temp_files() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let fs = LocalFs::new(tmp.path().to_path_buf());

    let p = WsPath::parse("src/App.tsx").unwrap_or_else(|e| panic!("{e}"));
    fs.write_atomic(&p, b"v1 content")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        fs.read(&p).await.unwrap_or_else(|e| panic!("{e}")),
        b"v1 content"
    );

    // Overwrite atomically
    fs.write_atomic(&p, b"v2 updated content")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        fs.read(&p).await.unwrap_or_else(|e| panic!("{e}")),
        b"v2 updated content"
    );

    // Failing write_atomic onto an existing directory MUST fail without leaving .ac_tmp debris
    let dir_p = WsPath::parse("src").unwrap_or_else(|e| panic!("{e}"));
    assert!(fs
        .write_atomic(&dir_p, b"cannot overwrite dir")
        .await
        .is_err());

    // Zero leftover .ac_tmp files anywhere under workspace
    let all = fs
        .list(&WsPath::root(), 4)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        all.iter().all(|e| !e.path.as_str().contains(".ac_tmp")),
        "temp files leaked: {all:?}"
    );
    // Original file inside src/ remains completely intact
    assert_eq!(
        fs.read(&p).await.unwrap_or_else(|e| panic!("{e}")),
        b"v2 updated content"
    );
}

#[tokio::test]
async fn local_fs_list_stat_rename_remove_search_and_git_exec() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let fs = LocalFs::new(tmp.path().to_path_buf());

    // Create .gitignore + tracked file + ignored file + node_modules file
    fs.write_atomic(
        &WsPath::parse(".gitignore").unwrap_or_else(|e| panic!("{e}")),
        b"ignored.log\n",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    fs.write_atomic(
        &WsPath::parse("src/index.ts").unwrap_or_else(|e| panic!("{e}")),
        b"export const GREETING = 'HelloAndroidCode';\n",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    fs.write_atomic(
        &WsPath::parse("ignored.log").unwrap_or_else(|e| panic!("{e}")),
        b"HelloAndroidCode inside gitignored file\n",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));
    fs.write_atomic(
        &WsPath::parse("node_modules/pkg/index.js").unwrap_or_else(|e| panic!("{e}")),
        b"HelloAndroidCode inside node_modules\n",
    )
    .await
    .unwrap_or_else(|e| panic!("{e}"));

    // Initialize git repo via git_exec so ignore crate respects .gitignore
    let init = fs
        .git_exec(&["init".into()])
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(init.exit_code, 0, "git init stderr: {}", init.stderr);

    let status = fs
        .git_exec(&["status".into(), "--short".into()])
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(status.exit_code, 0);
    assert!(status.stdout.contains("src/"));

    // search_text MUST find src/index.ts and MUST skip ignored.log & node_modules
    let hits = fs
        .search_text(&SearchQuery::new("HelloAndroidCode"))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(hits.len(), 1, "unexpected search hits: {hits:?}");
    assert_eq!(hits[0].path.as_str(), "src/index.ts");
    assert_eq!(hits[0].line, 1);

    // stat + rename + remove
    let src = WsPath::parse("src/index.ts").unwrap_or_else(|e| panic!("{e}"));
    let st = fs.stat(&src).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(!st.is_dir);
    assert!(st.size > 0);

    let dst = WsPath::parse("src/main.ts").unwrap_or_else(|e| panic!("{e}"));
    fs.rename(&src, &dst)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(fs.read(&src).await, Err(FsError::NotFound(_))));
    assert!(fs.read(&dst).await.is_ok());

    fs.remove(&dst, false)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(fs.read(&dst).await, Err(FsError::NotFound(_))));
    assert!(fs.remove(&WsPath::root(), true).await.is_err());
}

#[tokio::test]
async fn local_fs_watch_emits_modified_and_removed_and_unavailable_fails_closed() {
    let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
    let fs = LocalFs::new(tmp.path().to_path_buf()).with_poll_interval(Duration::from_millis(80));

    let mut stream = fs
        .watch(&WsPath::root())
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    // Internal atomic-write staging files (`.<name>.<pid>.<seq>.ac_tmp`) must never
    // leak as spurious watch events or workspace directory listings.
    std::fs::write(tmp.path().join(".live.txt.9999.1.ac_tmp"), b"staging")
        .unwrap_or_else(|e| panic!("{e}"));
    let listed = fs
        .list(&WsPath::root(), 2)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        listed
            .iter()
            .all(|entry| !entry.path.as_str().ends_with(".ac_tmp")),
        "atomic staging files must not appear in list(): {listed:?}"
    );

    let file = WsPath::parse("live.txt").unwrap_or_else(|e| panic!("{e}"));
    fs.write_atomic(&file, b"ping")
        .await
        .unwrap_or_else(|e| panic!("{e}"));

    let ev1 = tokio::time::timeout(Duration::from_secs(2), stream.recv())
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for Modified event"));
    assert_eq!(ev1, Some(ac_backend::FsWatchEvent::Modified(file.clone())));

    fs.remove(&file, false)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let ev2 = tokio::time::timeout(Duration::from_secs(2), stream.recv())
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for Removed event"));
    assert_eq!(ev2, Some(ac_backend::FsWatchEvent::Removed(file)));
    stream.stop();

    let unavail = UnavailableWorkspaceFs::new("remote not connected");
    assert!(!unavail.content_hash_hint());
    assert!(matches!(
        unavail.read(&WsPath::root()).await,
        Err(FsError::Unsupported(_))
    ));
}
