//! BUG-8: `PackInstall` over the daemon RPC must run through the journaled P4-01 installer,
//! downloading from a real (local) HTTP server with Range/resume, checking free space before any
//! download, resolving `depends` in order, and blocking any archive whose SHA-256 differs.
//!
//! Wire format pinned here (signed by the same Ed25519 key as the manifest):
//! descriptor = PackManifestV2 fields + `download_url`, `size_bytes`, `installed_bytes`, `depends`,
//! `meta_signature_b64` over
//! `androidcode-pack-meta-v1\n{name}\n{version}\n{sha256}\n{size}\n{installed}\n{depends,}\n{url}\n`.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ac_backend::pack_installer::PackManifestV2;
use ac_backend::AndroidRuntimePaths;
use ac_daemon::CoreDaemon;
use ac_protocol::v1::{
    client_envelope, server_envelope, ClientEnvelope, PackInstallProgress, PackInstallRequest,
    PackStatusListRequest,
};
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const PREFIX: &str = "/data/data/dev.androidcode.app/files/usr";

fn must<T, E: std::fmt::Debug>(r: Result<T, E>, ctx: &str) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("{ctx}: {e:?}"),
    }
}

fn signing_key(tag: &str) -> SigningKey {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(tag.as_bytes());
    h.update(COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    h.update(nanos.to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    let seed: [u8; 32] = h.finalize().into();
    SigningKey::from_bytes(&seed)
}

fn noise(tag: &str, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 32);
    let mut block = Sha256::digest(tag.as_bytes());
    while out.len() < len {
        out.extend_from_slice(&block);
        block = Sha256::digest(block);
    }
    out.truncate(len);
    out
}

fn build_archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar_bytes = Vec::new();
    {
        let mut b = tar::Builder::new(&mut tar_bytes);
        for (name, data) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_entry_type(tar::EntryType::Regular);
            header.set_cksum();
            must(b.append_data(&mut header, name, *data), "tar append");
        }
        must(b.finish(), "tar finish");
    }
    must(zstd::stream::encode_all(&tar_bytes[..], 3), "zstd")
}

fn meta_payload(
    name: &str,
    version: &str,
    sha: &str,
    size: u64,
    installed: u64,
    depends: &[String],
    url: &str,
) -> Vec<u8> {
    format!(
        "androidcode-pack-meta-v1\n{name}\n{version}\n{}\n{size}\n{installed}\n{}\n{url}\n",
        sha.to_ascii_lowercase(),
        depends.join(",")
    )
    .into_bytes()
}

struct TestPack {
    name: String,
    version: String,
    archive: Vec<u8>,
    depends: Vec<String>,
    file: String,
    payload: Vec<u8>,
}

impl TestPack {
    fn new(name: &str, depends: &[&str]) -> Self {
        let file = format!("bin/{name}-tool");
        let payload = noise(name, 4096);
        let archive = build_archive(&[(file.as_str(), payload.as_slice())]);
        Self {
            name: name.into(),
            version: "1.0.0".into(),
            archive,
            depends: depends.iter().map(|d| (*d).to_string()).collect(),
            file,
            payload,
        }
    }

    fn url_path(&self) -> String {
        format!("/packs/{}-{}.tar.zst", self.name, self.version)
    }

    fn descriptor(
        &self,
        key: &SigningKey,
        base: &str,
        installed_bytes: Option<u64>,
    ) -> serde_json::Value {
        let sha = hex::encode(Sha256::digest(&self.archive));
        let mut m = PackManifestV2 {
            pack_name: self.name.clone(),
            version: self.version.clone(),
            abi: "arm64-v8a".into(),
            prefix: PREFIX.into(),
            sha256: sha.clone(),
            signature_b64: String::new(),
        };
        let b64 = base64::engine::general_purpose::STANDARD;
        m.signature_b64 = b64.encode(key.sign(&m.signing_payload()).to_bytes());
        let url = format!("{base}{}", self.url_path());
        let size = self.archive.len() as u64;
        let installed = installed_bytes.unwrap_or(self.payload.len() as u64);
        let meta = meta_payload(
            &self.name,
            &self.version,
            &sha,
            size,
            installed,
            &self.depends,
            &url,
        );
        serde_json::json!({
            "pack_name": m.pack_name,
            "version": m.version,
            "abi": m.abi,
            "prefix": m.prefix,
            "sha256": m.sha256,
            "signature_b64": m.signature_b64,
            "download_url": url,
            "size_bytes": size,
            "installed_bytes": installed,
            "depends": self.depends,
            "meta_signature_b64": b64.encode(key.sign(&meta).to_bytes()),
        })
    }
}

// ---------------------------------------------------------------- mock HTTP server (Range)

type ReqLog = (String, Option<String>, usize);

#[derive(Default)]
struct ServerState {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    cut_first: Mutex<BTreeMap<String, usize>>,
    log: Mutex<Vec<ReqLog>>,
}

struct Server {
    addr: SocketAddr,
    state: Arc<ServerState>,
}

impl Server {
    async fn start() -> Self {
        let listener = must(TcpListener::bind("127.0.0.1:0").await, "bind");
        let addr = must(listener.local_addr(), "addr");
        let state = Arc::new(ServerState::default());
        let st = Arc::clone(&state);
        tokio::spawn(async move {
            while let Ok((sock, _)) = listener.accept().await {
                tokio::spawn(handle_conn(sock, Arc::clone(&st)));
            }
        });
        Self { addr, state }
    }

    fn base(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn put(&self, path: &str, bytes: Vec<u8>) {
        must(self.state.files.lock(), "files").insert(path.into(), bytes);
    }

    fn cut_first_request_after(&self, path: &str, bytes: usize) {
        must(self.state.cut_first.lock(), "cut").insert(path.into(), bytes);
    }

    fn requests_for(&self, path: &str) -> Vec<ReqLog> {
        must(self.state.log.lock(), "log")
            .iter()
            .filter(|(p, _, _)| p == path)
            .cloned()
            .collect()
    }

    fn archive_requests(&self) -> Vec<ReqLog> {
        must(self.state.log.lock(), "log")
            .iter()
            .filter(|(p, _, _)| p.starts_with("/packs/"))
            .cloned()
            .collect()
    }
}

fn parse_range_start(v: &str) -> Option<usize> {
    v.strip_prefix("bytes=")?.split('-').next()?.parse().ok()
}

async fn handle_conn(mut sock: TcpStream, st: Arc<ServerState>) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let Ok(n) = sock.read(&mut tmp).await else {
            return;
        };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        if buf.len() > 16_384 {
            return;
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let path = request_line.split(' ').nth(1).unwrap_or("/").to_string();
    let range = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("range"))
        .map(|(_, v)| v.trim().to_string());
    let body = must(st.files.lock(), "files").get(&path).cloned();
    let Some(body) = body else {
        must(st.log.lock(), "log").push((path, range, 0));
        let _ = sock
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    };
    let total = body.len();
    let (status, start) = match range.as_deref().and_then(parse_range_start) {
        Some(s) if s < total => (206, s),
        _ => (200, 0),
    };
    let cut = if range.is_none() {
        must(st.cut_first.lock(), "cut").remove(&path)
    } else {
        None
    };
    let slice = &body[start..];
    let to_send = cut.map_or(slice.len(), |n| n.min(slice.len()));
    must(st.log.lock(), "log").push((path, range, to_send));
    let head = if status == 206 {
        format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            total - 1,
            slice.len()
        )
    } else {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            slice.len()
        )
    };
    let _ = sock.write_all(head.as_bytes()).await;
    let _ = sock.write_all(&slice[..to_send]).await;
    let _ = sock.flush().await;
    let _ = sock.shutdown().await;
}

// ---------------------------------------------------------------- daemon harness

struct Harness {
    _tmp: TempDir,
    paths: AndroidRuntimePaths,
    daemon: Arc<CoreDaemon>,
    key: SigningKey,
}

fn harness() -> Harness {
    let tmp = must(tempfile::tempdir(), "tempdir");
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".into(),
        files_dir: tmp.path().join("files"),
        cache_dir: tmp.path().join("cache"),
        native_lib_dir: tmp.path().join("lib"),
    };
    let daemon = must(CoreDaemon::new(paths.clone()), "daemon");
    let key = signing_key("pack-signer");
    must(
        std::fs::write(
            paths.files_dir.join("pack-pubkey.hex"),
            hex::encode(key.verifying_key().to_bytes()),
        ),
        "write pubkey",
    );
    Harness {
        _tmp: tmp,
        paths,
        daemon,
        key,
    }
}

impl Harness {
    async fn install(&self, id: u64, pack: &str, catalog_url: &str) -> PackInstallProgress {
        let resp = self
            .daemon
            .dispatch_envelope(ClientEnvelope {
                request_id: id,
                payload: Some(client_envelope::Payload::PackInstall(PackInstallRequest {
                    pack_name: pack.into(),
                    manifest_url_override: catalog_url.into(),
                })),
            })
            .await;
        match resp.payload {
            Some(server_envelope::Payload::PackInstallProgress(p)) => p,
            other => panic!("expected PackInstallProgress, got {other:?}"),
        }
    }

    async fn states(&self) -> BTreeMap<String, (String, bool)> {
        let resp = self
            .daemon
            .dispatch_envelope(ClientEnvelope {
                request_id: 900,
                payload: Some(client_envelope::Payload::PackStatusList(
                    PackStatusListRequest {},
                )),
            })
            .await;
        let Some(server_envelope::Payload::PackStatusList(list)) = resp.payload else {
            panic!("expected pack status list");
        };
        list.packs
            .into_iter()
            .map(|p| (p.pack_name, (p.install_state, p.signature_verified)))
            .collect()
    }

    fn part_path(&self, pack: &TestPack) -> std::path::PathBuf {
        self.paths
            .cache_dir
            .join("packs")
            .join(format!("{}-{}.tar.zst.part", pack.name, pack.version))
    }

    fn prefix_file_count(&self) -> usize {
        count_files(&self.paths.prefix_dir())
    }

    fn cache_file_count(&self) -> usize {
        count_files(&self.paths.cache_dir.join("packs"))
    }

    fn publish(&self, srv: &Server, packs: &[&TestPack]) -> String {
        let base = srv.base();
        let descs: Vec<serde_json::Value> = packs
            .iter()
            .map(|p| p.descriptor(&self.key, &base, None))
            .collect();
        publish_catalog(srv, packs, serde_json::json!({ "packs": descs }))
    }
}

fn publish_catalog(srv: &Server, packs: &[&TestPack], catalog: serde_json::Value) -> String {
    for p in packs {
        srv.put(&p.url_path(), p.archive.clone());
    }
    srv.put("/catalog.json", must(serde_json::to_vec(&catalog), "json"));
    format!("{}/catalog.json", srv.base())
}

fn count_files(dir: &Path) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                count_files(&p)
            } else {
                1
            }
        })
        .sum()
}

fn assert_failed(p: &PackInstallProgress, code: &str) {
    assert_eq!(p.stage, "failed", "expected failure {code}, got {p:?}");
    assert!(
        p.error_message.starts_with(code),
        "expected error code {code}, got: {}",
        p.error_message
    );
}

// ---------------------------------------------------------------- tests

#[tokio::test]
async fn rpc_downloads_over_http_verifies_and_installs() {
    let h = harness();
    let srv = Server::start().await;
    let base = TestPack::new("base", &[]);
    let url = h.publish(&srv, &[&base]);

    let p = h.install(10, "base", &url).await;
    assert_eq!(p.stage, "installed", "err={}", p.error_message);
    assert!(p.error_message.is_empty());

    let installed = must(
        std::fs::read(h.paths.prefix_dir().join(&base.file)),
        "installed file",
    );
    assert_eq!(installed, base.payload);
    let states = h.states().await;
    assert_eq!(states.get("base"), Some(&("installed".to_string(), true)));

    let reqs = srv.requests_for(&base.url_path());
    assert_eq!(reqs.len(), 1, "{reqs:?}");
    assert_eq!(reqs[0].1, None, "fresh download must not send Range");
    assert_eq!(h.cache_file_count(), 0, "no temp/archive files may remain");
}

#[tokio::test]
async fn rpc_resumes_interrupted_download_with_range() {
    let h = harness();
    let srv = Server::start().await;
    let base = TestPack::new("base", &[]);
    let url = h.publish(&srv, &[&base]);
    srv.cut_first_request_after(&base.url_path(), 1500);

    let first = h.install(20, "base", &url).await;
    assert_failed(&first, "DOWNLOAD_INTERRUPTED");
    let part_len = must(std::fs::metadata(h.part_path(&base)), "part file kept").len();
    assert!(
        part_len > 0 && part_len < base.archive.len() as u64,
        "part_len={part_len}"
    );
    assert_eq!(h.prefix_file_count(), 0, "nothing may be installed yet");

    let second = h.install(21, "base", &url).await;
    assert_eq!(second.stage, "installed", "err={}", second.error_message);
    let reqs = srv.requests_for(&base.url_path());
    assert_eq!(reqs.len(), 2, "{reqs:?}");
    assert_eq!(
        reqs[1].1.as_deref(),
        Some(format!("bytes={part_len}-").as_str())
    );
    assert_eq!(reqs[1].2 as u64, base.archive.len() as u64 - part_len);
    let installed = must(
        std::fs::read(h.paths.prefix_dir().join(&base.file)),
        "installed file",
    );
    assert_eq!(installed, base.payload);
}

#[tokio::test]
async fn rpc_rejects_corrupted_partial_file_and_recovers_on_retry() {
    let h = harness();
    let srv = Server::start().await;
    let base = TestPack::new("base", &[]);
    let url = h.publish(&srv, &[&base]);
    srv.cut_first_request_after(&base.url_path(), 1500);
    let first = h.install(30, "base", &url).await;
    assert_failed(&first, "DOWNLOAD_INTERRUPTED");

    let part = h.part_path(&base);
    let mut bytes = must(std::fs::read(&part), "read part");
    bytes[10] ^= 0xFF;
    must(std::fs::write(&part, &bytes), "corrupt part");

    let second = h.install(31, "base", &url).await;
    assert_failed(&second, "SHA256_MISMATCH");
    assert_eq!(h.prefix_file_count(), 0, "corrupted pack must not be used");
    assert_eq!(
        h.cache_file_count(),
        0,
        "corrupted temp/archive must be deleted"
    );
    let states = h.states().await;
    assert_ne!(states.get("base").map(|s| s.0.as_str()), Some("installed"));

    let third = h.install(32, "base", &url).await;
    assert_eq!(third.stage, "installed", "err={}", third.error_message);
}

#[tokio::test]
async fn rpc_discards_oversized_partial_file_and_downloads_fresh() {
    let h = harness();
    let srv = Server::start().await;
    let base = TestPack::new("base", &[]);
    let url = h.publish(&srv, &[&base]);
    let part = h.part_path(&base);
    must(
        std::fs::create_dir_all(must(part.parent().ok_or("parent"), "parent")),
        "mkdir",
    );
    must(
        std::fs::write(&part, vec![7u8; base.archive.len() + 10]),
        "stale part",
    );

    let p = h.install(40, "base", &url).await;
    assert_eq!(p.stage, "installed", "err={}", p.error_message);
    let reqs = srv.requests_for(&base.url_path());
    assert_eq!(reqs.len(), 1, "{reqs:?}");
    assert_eq!(
        reqs[0].1, None,
        "oversized part must be discarded, not resumed"
    );
}

#[tokio::test]
async fn rpc_rejects_insufficient_space_before_any_download() {
    let h = harness();
    let srv = Server::start().await;
    let base = TestPack::new("base", &[]);
    let desc = base.descriptor(&h.key, &srv.base(), Some(1u64 << 60));
    let url = publish_catalog(&srv, &[&base], serde_json::json!({ "packs": [desc] }));

    let p = h.install(50, "base", &url).await;
    assert_failed(&p, "INSUFFICIENT_STORAGE");
    assert!(
        srv.archive_requests().is_empty(),
        "must not download at all"
    );
    assert_eq!(h.cache_file_count(), 0);
    assert_eq!(h.prefix_file_count(), 0);
}

#[tokio::test]
async fn rpc_blocks_archive_with_wrong_sha256() {
    let h = harness();
    let srv = Server::start().await;
    let base = TestPack::new("base", &[]);
    let url = h.publish(&srv, &[&base]);
    let mut tampered = base.archive.clone();
    let mid = tampered.len() / 2;
    tampered[mid] ^= 0xFF;
    srv.put(&base.url_path(), tampered);

    let p = h.install(60, "base", &url).await;
    assert_failed(&p, "SHA256_MISMATCH");
    assert_eq!(
        h.prefix_file_count(),
        0,
        "tampered pack must never be extracted"
    );
    assert_eq!(h.cache_file_count(), 0, "tampered archive must be deleted");
    let states = h.states().await;
    assert_ne!(states.get("base").map(|s| s.0.as_str()), Some("installed"));
}

#[tokio::test]
async fn rpc_installs_dependencies_in_order_once_each() {
    let h = harness();
    let srv = Server::start().await;
    let base = TestPack::new("base", &[]);
    let node = TestPack::new("node", &["base"]);
    let python = TestPack::new("python", &["base"]);
    let lsp = TestPack::new("lsp-web", &["node", "python"]);
    let url = h.publish(&srv, &[&lsp, &python, &node, &base]);
    let mut rx = h.daemon.broadcast_tx.subscribe();

    let p = h.install(70, "lsp-web", &url).await;
    assert_eq!(p.stage, "installed", "err={}", p.error_message);
    assert_eq!(p.pack_name, "lsp-web");

    let mut installed_order = Vec::new();
    while let Ok(env) = rx.try_recv() {
        if let Some(server_envelope::Payload::PackInstallProgress(ev)) = env.payload {
            if ev.stage == "installed" {
                installed_order.push(ev.pack_name);
            }
        }
    }
    assert_eq!(installed_order, ["base", "node", "python", "lsp-web"]);
    let downloads: Vec<String> = srv.archive_requests().into_iter().map(|r| r.0).collect();
    assert_eq!(
        downloads,
        [
            base.url_path(),
            node.url_path(),
            python.url_path(),
            lsp.url_path()
        ]
    );
    let states = h.states().await;
    for name in ["base", "node", "python", "lsp-web"] {
        assert_eq!(
            states.get(name),
            Some(&("installed".to_string(), true)),
            "{name}"
        );
    }
}

#[tokio::test]
async fn rpc_detects_dependency_cycle_and_missing_dependency_without_downloading() {
    let h = harness();
    let srv = Server::start().await;
    let node = TestPack::new("node", &["python"]);
    let python = TestPack::new("python", &["node"]);
    let url = h.publish(&srv, &[&node, &python]);
    let p = h.install(80, "node", &url).await;
    assert_failed(&p, "DEPENDENCY_CYCLE");
    assert!(
        p.error_message.contains("node -> python -> node"),
        "{}",
        p.error_message
    );
    assert!(srv.archive_requests().is_empty());

    let srv2 = Server::start().await;
    let node2 = TestPack::new("node", &["python"]);
    let url2 = h.publish(&srv2, &[&node2]);
    let q = h.install(81, "node", &url2).await;
    assert_failed(&q, "MISSING_DEPENDENCY");
    assert!(srv2.archive_requests().is_empty());
    assert_eq!(h.prefix_file_count(), 0);
}

#[tokio::test]
async fn rpc_rejects_unsigned_depends_tampering() {
    let h = harness();
    let srv = Server::start().await;
    let base = TestPack::new("base", &[]);
    let node = TestPack::new("node", &["base"]);
    let base_desc = base.descriptor(&h.key, &srv.base(), None);
    let mut node_desc = node.descriptor(&h.key, &srv.base(), None);
    node_desc["depends"] = serde_json::json!([]);
    let url = publish_catalog(
        &srv,
        &[&base, &node],
        serde_json::json!({ "packs": [base_desc, node_desc] }),
    );

    let p = h.install(90, "node", &url).await;
    assert_failed(&p, "META_SIGNATURE_INVALID");
    assert!(srv.archive_requests().is_empty());
    assert_eq!(h.prefix_file_count(), 0);
}
