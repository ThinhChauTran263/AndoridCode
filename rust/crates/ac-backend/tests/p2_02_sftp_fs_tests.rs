//! P2-02: `SftpFs` (`WorkspaceFs` over `russh-sftp`) + host-side `search_text` / `git_exec` +
//! polling `watch`, exercised against a REAL Docker `lscr.io/linuxserver/openssh-server`.
//!
//! Harness env (same as `ssh_core_tests.rs`): `ANDROIDCODE_TEST_SSH_PORT`, `ANDROIDCODE_TEST_SSH_KEY`,
//! optional `ANDROIDCODE_TEST_SSH_HOST` / `ANDROIDCODE_TEST_SSH_USER`.
//! `ANDROIDCODE_TEST_SSH_REQUIRED=1` turns a missing harness into a hard failure (used for evidence).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_backend::{
    EncryptedSshKeyStore, ExecutionBackend, FsError, FsWatchEvent, HostKeyPolicy, KnownHostsStore,
    RemoteSshBackend, SearchQuery, SftpFs, SshAuth, SshConnectConfig, SshCore, WorkspaceFs,
    WorkspaceRef, WsPath,
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

fn ws(p: &str) -> WsPath {
    WsPath::parse(p).expect("valid ws path")
}

async fn sh(core: &SshCore, cmd: &str) -> i32 {
    core.exec(
        cmd,
        &BTreeMap::new(),
        Duration::from_secs(30),
        CancellationToken::new(),
    )
    .await
    .expect("remote exec")
    .exit_code
}

/// Connects to the Docker sshd with an AES-GCM key store + TOFU-pinned host key.
async fn live_core(dir: &TempDir) -> Option<SshCore> {
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        assert!(
            std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_err(),
            "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
        );
        return None;
    };
    let port: u16 = port_str.parse().expect("valid test ssh port");
    let host = std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let user = std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into());
    let key_path =
        PathBuf::from(std::env::var("ANDROIDCODE_TEST_SSH_KEY").expect("ANDROIDCODE_TEST_SSH_KEY"));

    let known_hosts =
        Arc::new(KnownHostsStore::open(dir.path().join("known_hosts")).expect("known_hosts"));
    let probed = SshCore::probe_host_key(&host, port, Duration::from_secs(10))
        .await
        .expect("probe host key");
    known_hosts
        .pin_host_key(&host, port, &probed.key_type, &probed.fingerprint_sha256)
        .expect("pin host key");

    let key_pem = std::fs::read_to_string(&key_path).expect("read ephemeral test key");
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"p2-02-sftp-test-master-key",
    ));
    key_store
        .import_and_store("p2-02", &key_pem, None)
        .expect("import key");

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-02".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = SshCore::new(cfg);
    core.connect().await.expect("connect to docker sshd");
    Some(core)
}

fn unique_root(tag: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("ac-p202-{tag}-{nanos}")
}

#[tokio::test]
async fn live_sftp_fs_read_write_list_stat_remove_rename_and_path_guards() {
    let dir = TempDir::new().expect("tempdir");
    let Some(core) = live_core(&dir).await else {
        return;
    };
    let root = unique_root("fs");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await, 0);
    let fs = SftpFs::new(core.clone(), root.clone());
    assert!(!fs.content_hash_hint());

    // write_atomic creates parents, read round-trips, overwrite replaces atomically
    fs.write_atomic(&ws("src/a.txt"), b"hello sftp\n")
        .await
        .expect("write new");
    assert_eq!(
        fs.read(&ws("src/a.txt")).await.expect("read"),
        b"hello sftp\n"
    );
    fs.write_atomic(&ws("src/a.txt"), b"v2")
        .await
        .expect("overwrite");
    assert_eq!(fs.read(&ws("src/a.txt")).await.expect("read v2"), b"v2");

    // stat
    let st = fs.stat(&ws("src/a.txt")).await.expect("stat file");
    assert!(!st.is_dir && !st.is_symlink);
    assert_eq!(st.size, 2);
    assert!(st.modified_unix_ms > 0);
    assert!(fs.stat(&ws("src")).await.expect("stat dir").is_dir);
    assert!(matches!(
        fs.read(&ws("missing.txt")).await,
        Err(FsError::NotFound(_))
    ));
    assert!(matches!(
        fs.stat(&ws("missing.txt")).await,
        Err(FsError::NotFound(_))
    ));

    // list skips heavy dirs, keeps in-root symlinks, drops escaping symlinks
    for p in [
        "node_modules/x.js",
        ".git/HEAD",
        "target/t.o",
        ".venv/v.py",
        "dist/d.js",
        "src/deep/n/m.txt",
    ] {
        fs.write_atomic(&ws(p), b"x").await.expect("seed");
    }
    assert_eq!(
        sh(
            &core,
            &format!("cd {root} && ln -s /etc escape && ln -s src inner_link")
        )
        .await,
        0
    );
    let listed = fs.list(&WsPath::root(), 8).await.expect("list");
    let names: Vec<&str> = listed.iter().map(|e| e.path.as_str()).collect();
    assert!(names.contains(&"src/a.txt"), "{names:?}");
    assert!(names.contains(&"src/deep/n/m.txt"), "{names:?}");
    assert!(names.contains(&"inner_link"), "{names:?}");
    assert!(
        !names.contains(&"escape"),
        "escaping symlink listed: {names:?}"
    );
    for skip in ["node_modules", ".git", "target", ".venv", "dist"] {
        assert!(
            !names
                .iter()
                .any(|n| n == &skip || n.starts_with(&format!("{skip}/"))),
            "{skip} must be skipped: {names:?}"
        );
    }
    assert!(
        !names.iter().any(|n| n.ends_with(".ac_tmp")),
        "no temp leftovers: {names:?}"
    );
    assert!(listed
        .iter()
        .any(|e| e.path.as_str() == "inner_link" && e.is_symlink && e.is_dir));
    let shallow = fs.list(&WsPath::root(), 1).await.expect("list depth 1");
    assert!(shallow.iter().all(|e| !e.path.as_str().contains('/')));
    let sorted: Vec<_> = listed.iter().map(|e| e.path.clone()).collect();
    let mut resorted = sorted.clone();
    resorted.sort();
    assert_eq!(sorted, resorted);

    // I-6: symlink escape is rejected for read / write / stat / list / remove
    assert!(matches!(
        fs.read(&ws("escape/passwd")).await,
        Err(FsError::PathEscape(_))
    ));
    assert!(matches!(
        fs.write_atomic(&ws("escape/evil"), b"x").await,
        Err(FsError::PathEscape(_))
    ));
    assert!(matches!(
        fs.stat(&ws("escape")).await,
        Err(FsError::PathEscape(_))
    ));
    assert!(matches!(
        fs.list(&ws("escape"), 1).await,
        Err(FsError::PathEscape(_))
    ));
    assert!(matches!(
        fs.remove(&ws("escape/hostname"), false).await,
        Err(FsError::PathEscape(_))
    ));
    assert_eq!(sh(&core, "test -e /etc/evil").await, 1);
    // in-root symlink stays usable
    assert_eq!(
        fs.read(&ws("inner_link/a.txt")).await.expect("via link"),
        b"v2"
    );

    // rename creates destination parents and replaces an existing destination
    fs.rename(&ws("src/a.txt"), &ws("moved/b.txt"))
        .await
        .expect("rename");
    assert!(matches!(
        fs.read(&ws("src/a.txt")).await,
        Err(FsError::NotFound(_))
    ));
    assert_eq!(fs.read(&ws("moved/b.txt")).await.expect("moved"), b"v2");
    fs.write_atomic(&ws("moved/c.txt"), b"ccc")
        .await
        .expect("seed c");
    fs.rename(&ws("moved/c.txt"), &ws("moved/b.txt"))
        .await
        .expect("rename over existing");
    assert_eq!(fs.read(&ws("moved/b.txt")).await.expect("replaced"), b"ccc");

    // remove: non-recursive on non-empty dir fails, recursive removes tree, root is refused
    assert!(fs.remove(&ws("src"), false).await.is_err());
    fs.remove(&ws("src"), true).await.expect("remove -r");
    assert!(matches!(
        fs.stat(&ws("src")).await,
        Err(FsError::NotFound(_))
    ));
    // removing the in-root symlink removes the link only, not its target dir contents
    fs.write_atomic(&ws("keep/k.txt"), b"k")
        .await
        .expect("seed keep");
    assert_eq!(
        sh(&core, &format!("cd {root} && ln -s keep keep_link")).await,
        0
    );
    fs.remove(&ws("keep_link"), true)
        .await
        .expect("remove link");
    assert_eq!(fs.read(&ws("keep/k.txt")).await.expect("target kept"), b"k");
    assert!(matches!(
        fs.remove(&WsPath::root(), true).await,
        Err(FsError::InvalidPath { .. })
    ));
    assert!(matches!(
        fs.write_atomic(&WsPath::root(), b"x").await,
        Err(FsError::InvalidPath { .. })
    ));

    // Missing workspace root surfaces NotFound instead of touching another directory
    let ghost = SftpFs::new(core.clone(), format!("{root}-does-not-exist"));
    assert!(matches!(
        ghost.read(&ws("a.txt")).await,
        Err(FsError::NotFound(_))
    ));

    // RemoteSshBackend::workspace_fs now returns a live SftpFs (no UnavailableWorkspaceFs)
    let backend = RemoteSshBackend::with_ssh_core(core.clone(), root.clone());
    let wref = WorkspaceRef::new("p2-02", PathBuf::from(&root));
    let via_backend = backend.workspace_fs(&wref);
    assert_eq!(
        via_backend
            .read(&ws("keep/k.txt"))
            .await
            .expect("backend fs"),
        b"k"
    );

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await, 0);
}

#[tokio::test]
async fn live_sftp_fs_search_text_git_exec_and_watch_on_host() {
    let dir = TempDir::new().expect("tempdir");
    let Some(core) = live_core(&dir).await else {
        return;
    };
    let root = unique_root("exec");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await, 0);
    let fs = SftpFs::new(core.clone(), root.clone()).with_poll_interval(Duration::from_millis(300));

    // search_text runs on the host (rg if present, else grep) and honours skip dirs
    fs.write_atomic(&ws("lib/x.rs"), b"fn needle_one() {}\nlet b = 1;\n")
        .await
        .expect("seed x");
    fs.write_atomic(&ws("lib/many.txt"), b"multi a\nmulti b\nmulti c\n")
        .await
        .expect("seed many");
    fs.write_atomic(&ws("node_modules/n.js"), b"needle_one\n")
        .await
        .expect("seed nm");
    fs.write_atomic(&ws("dir with space/s.txt"), b"needle_one spaced\n")
        .await
        .expect("seed spaced");

    let hits = fs
        .search_text(&SearchQuery::new("needle_one"))
        .await
        .expect("search");
    let mut paths: Vec<(&str, usize)> = hits.iter().map(|h| (h.path.as_str(), h.line)).collect();
    paths.sort();
    assert_eq!(
        paths,
        vec![("dir with space/s.txt", 1), ("lib/x.rs", 1)],
        "{hits:?}"
    );
    assert!(hits.iter().any(|h| h.text == "fn needle_one() {}"));

    let mut ci = SearchQuery::new("NEEDLE_ONE");
    ci.case_insensitive = true;
    ci.root = ws("lib");
    let ci_hits = fs.search_text(&ci).await.expect("ci search");
    assert_eq!(ci_hits.len(), 1, "{ci_hits:?}");
    assert_eq!(ci_hits[0].path.as_str(), "lib/x.rs");

    let mut capped = SearchQuery::new("multi");
    capped.max_results = 2;
    assert_eq!(fs.search_text(&capped).await.expect("capped").len(), 2);

    assert!(fs
        .search_text(&SearchQuery::new("zzz_no_such_token"))
        .await
        .expect("no match is not an error")
        .is_empty());
    assert!(matches!(
        fs.search_text(&SearchQuery::new("(")).await,
        Err(FsError::Search(_))
    ));

    // Shell metacharacters in pattern / git args are never interpreted by the remote shell
    let _ = fs
        .search_text(&SearchQuery::new("'; touch /tmp/ac_pwned_search; '"))
        .await;
    assert_eq!(sh(&core, "test -e /tmp/ac_pwned_search").await, 1);

    // git_exec runs git on the host; a host without git yields FsError::Git (no local fallback)
    let host_has_git = sh(&core, "command -v git >/dev/null 2>&1").await == 0;
    let init = fs.git_exec(&["init".to_string(), "-q".to_string()]).await;
    if host_has_git {
        let init = init.expect("git init");
        assert_eq!(init.exit_code, 0, "{init:?}");
        let status = fs
            .git_exec(&["status".to_string(), "--porcelain".to_string()])
            .await
            .expect("git status");
        assert_eq!(status.exit_code, 0, "{status:?}");
        assert!(status.stdout.contains("lib/"), "{status:?}");
        let _ = fs
            .git_exec(&["log".to_string(), "; touch /tmp/ac_pwned_git".to_string()])
            .await
            .expect("git log runs (exit code may be non-zero)");
        assert_eq!(sh(&core, "test -e /tmp/ac_pwned_git").await, 1);
        assert_eq!(
            sh(&core, &format!("test -d {root}/.git")).await,
            0,
            "git must run inside the workspace root on the host"
        );
    } else {
        assert!(
            matches!(init, Err(FsError::Git(ref m)) if m.contains("not installed")),
            "{init:?}"
        );
    }

    // watch: polling over SFTP reports created and removed files under the watched path
    let mut watcher = fs.watch(&WsPath::root()).await.expect("watch");
    fs.write_atomic(&ws("w/new.txt"), b"new")
        .await
        .expect("write watched");
    let created = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            match watcher.recv().await {
                Some(FsWatchEvent::Modified(p)) if p.as_str() == "w/new.txt" => return true,
                Some(_) => continue,
                None => return false,
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(created, "watch must report w/new.txt as Modified");
    fs.remove(&ws("w/new.txt"), false)
        .await
        .expect("remove watched");
    let removed = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            match watcher.recv().await {
                Some(FsWatchEvent::Removed(p)) if p.as_str() == "w/new.txt" => return true,
                Some(_) => continue,
                None => return false,
            }
        }
    })
    .await
    .unwrap_or(false);
    assert!(removed, "watch must report w/new.txt as Removed");
    watcher.stop();

    assert!(matches!(
        fs.watch(&ws("missing_dir")).await,
        Err(FsError::NotFound(_))
    ));

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await, 0);
}
