//! P2-10 (C4): production wiring of the previously caller-less libraries, end-to-end against a REAL
//! Docker `lscr.io/linuxserver/openssh-server` (harness shared with `ac-backend/tests/p2_04_support`).
//!
//! - `PortForwarder` + `RemotePortDetector`: `hosts.connect` -> detector -> forward -> `port.opened` event
//!   -> WebSocket/HMR through the forwarded local port -> `port.closed` -> forward removed.
//! - `sync_local_first` + `SshSha256Hasher`: `sync.run` over the connected host (LocalFs <-> SftpFs).
//! - `termux_setup_command` + `TermuxRunCommand`: `termux.setup` (sideload only, I-2).
//!
//! Harness env: `ANDROIDCODE_TEST_SSH_PORT`, `ANDROIDCODE_TEST_SSH_KEY`, `ANDROIDCODE_TEST_SSH_CONTAINER`,
//! optional `ANDROIDCODE_TEST_SSH_USER`; `ANDROIDCODE_TEST_SSH_REQUIRED=1` makes a missing harness a failure.

#[allow(dead_code)]
#[path = "../../ac-backend/tests/p2_04_support/mod.rs"]
mod p2_04_support;

use std::sync::Arc;
use std::time::Duration;

use ac_backend::{AndroidRuntimePaths, BackendKind, EncryptedSshKeyStore, WorkspaceRef};
use ac_daemon::hosts_rpc::SSH_MASTER_SECRET_REF;
use ac_daemon::{CoreDaemon, RuntimeEvent, RuntimeEventKind};
use ac_storage::WorkspaceRecord;
use ac_zcode_bridge::{ChannelRouter, RpcValue};
use p2_04_support::ws::{kill_ws_server, sh, start_ws_server, ws_roundtrip};
use p2_04_support::{nanos, Ctx, Live, TestResult};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::net::TcpStream;
use tokio::sync::broadcast;
use tokio::time::{timeout, Instant};

const CHANNEL: &str = "androidcode-extensions";
const MASTER: &str = "p2-10-test-master-secret";
const HOST: &str = "p2-10-docker";

async fn rpc(
    router: &ChannelRouter,
    method: &str,
    param: Value,
) -> Result<Value, (String, String)> {
    match router
        .call(CHANNEL, method, vec![RpcValue::from_json(param)])
        .await
    {
        Ok(v) => Ok(v.into_json()),
        Err(e) => {
            let code = e
                .payload
                .code
                .as_ref()
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            Err((code, e.payload.message.clone()))
        }
    }
}

fn new_daemon(dir: &TempDir) -> TestResult<(Arc<CoreDaemon>, ChannelRouter)> {
    let paths = AndroidRuntimePaths {
        app_id: "dev.androidcode.app".to_string(),
        files_dir: dir.path().join("files"),
        cache_dir: dir.path().join("cache"),
        native_lib_dir: dir.path().join("lib"),
    };
    let daemon = CoreDaemon::new(paths).ctx("CoreDaemon::new")?;
    daemon.put_secret(SSH_MASTER_SECRET_REF, MASTER.to_string());
    let router = ChannelRouter::new(daemon.clone());
    Ok((daemon, router))
}

struct Env {
    _dir: TempDir,
    _harness: TempDir,
    daemon: Arc<CoreDaemon>,
    router: ChannelRouter,
    live: Live,
}

async fn provision(
    live: &Live,
    workdir: &str,
) -> TestResult<(TempDir, Arc<CoreDaemon>, ChannelRouter)> {
    let dir = TempDir::new().ctx("daemon dir")?;
    let (daemon, router) = new_daemon(&dir)?;
    let key_path = std::env::var("ANDROIDCODE_TEST_SSH_KEY").ctx("ANDROIDCODE_TEST_SSH_KEY")?;
    let key_pem = std::fs::read_to_string(key_path).ctx("read test key")?;
    let store = EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("files").join("secrets").join("ssh"),
        MASTER.as_bytes(),
    );
    store
        .import_and_store("p2-10", &key_pem, None)
        .ctx("import key")?;
    let user = std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into());
    let host = json!({
        "id": HOST, "label": "Docker sshd", "address": "127.0.0.1", "port": live.relay_port,
        "user": user, "key_ref": "keystore:ssh/p2-10", "workdir": workdir,
    });
    rpc(&router, "hosts.save", json!({ "host": host }))
        .await
        .ctx("hosts.save")?;
    let check = rpc(&router, "hosts.checkHostKey", json!({ "id": HOST }))
        .await
        .ctx("checkHostKey")?;
    let fp = check["fingerprint_sha256"]
        .as_str()
        .ok_or("no fingerprint")?
        .to_string();
    rpc(
        &router,
        "hosts.trustHostKey",
        json!({ "id": HOST, "fingerprint": fp }),
    )
    .await
    .ctx("trustHostKey")?;
    Ok((dir, daemon, router))
}

async fn setup(workdir: &str) -> TestResult<Option<Env>> {
    let harness = TempDir::new().ctx("harness dir")?;
    let Some(live) = Live::start(&harness).await? else {
        return Ok(None);
    };
    match provision(&live, workdir).await {
        Ok((dir, daemon, router)) => Ok(Some(Env {
            _dir: dir,
            _harness: harness,
            daemon,
            router,
            live,
        })),
        Err(e) => {
            live.teardown().await;
            Err(e)
        }
    }
}

async fn finish(env: Env, result: TestResult) -> TestResult {
    let _ = rpc(&env.router, "hosts.disconnect", json!({ "id": HOST })).await;
    env.live.teardown().await;
    result
}

async fn wait_port_event(
    rx: &mut broadcast::Receiver<RuntimeEvent>,
    kind: RuntimeEventKind,
    remote_port: u16,
) -> TestResult<RuntimeEvent> {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match timeout(left, rx.recv()).await.ctx("port event timeout")? {
            Ok(ev) => {
                let port = ev.meta.as_ref().and_then(|m| m["remote_port"].as_u64());
                if ev.event_type == kind && port == Some(u64::from(remote_port)) {
                    return Ok(ev);
                }
            }
            Err(broadcast::error::RecvError::Lagged(_)) => continue,
            Err(e) => return Err(format!("event bus closed: {e:?}")),
        }
    }
}

async fn ports_scenario(env: &Env) -> TestResult {
    let remote_port = 41000 + (nanos() % 2000) as u16;
    let mut events = env.daemon.event_bus.subscribe();
    let connected = rpc(
        &env.router,
        "hosts.connect",
        json!({ "id": HOST, "workspaceId": "ws-p2-10", "pollIntervalMs": 500 }),
    )
    .await
    .ctx("hosts.connect")?;
    assert_eq!(connected["connected"], true, "{connected}");

    start_ws_server(&env.live.core, "ac-p2-10-ws", remote_port).await?;
    let opened = wait_port_event(&mut events, RuntimeEventKind::PortOpened, remote_port).await?;
    assert_eq!(opened.ws, "ws-p2-10");
    let meta = opened.meta.clone().ok_or("port.opened without meta")?;
    let local = u16::try_from(meta["port"].as_u64().ok_or("meta.port")?).ctx("local port")?;
    assert_eq!(meta["url"], format!("http://127.0.0.1:{local}"));

    // HTTP upgrade + server-pushed HMR frame + echo through the daemon-owned forward.
    ws_roundtrip(local).await?;

    // `ExecutionBackend::expose_port` of the connected RemoteSsh backend reuses the same forward.
    let backend = env
        .daemon
        .backend_router
        .resolve(BackendKind::RemoteSsh)
        .ctx("resolve remote_ssh")?;
    let ws = WorkspaceRef::new("ws-p2-10", std::env::temp_dir());
    let endpoint = backend
        .expose_port(&ws, remote_port)
        .await
        .ctx("expose_port")?;
    assert_eq!(endpoint.port, local);

    kill_ws_server(&env.live.core, remote_port).await?;
    wait_port_event(&mut events, RuntimeEventKind::PortClosed, remote_port).await?;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        TcpStream::connect(("127.0.0.1", local)).await.is_err(),
        "forward for a closed remote port must be removed"
    );
    Ok(())
}

#[tokio::test]
async fn connect_detects_forwards_and_publishes_ports_e2e() -> TestResult {
    let Some(env) = setup("ac-p2-10-ports").await? else {
        return Ok(());
    };
    let result = ports_scenario(&env).await;
    finish(env, result).await
}

fn seed_workspace(
    env: &Env,
    id: &str,
    runtime_toml: Option<&str>,
) -> TestResult<std::path::PathBuf> {
    let root = env._dir.path().join(format!("ws-{id}"));
    std::fs::create_dir_all(root.join("src")).ctx("mkdir")?;
    if let Some(toml) = runtime_toml {
        std::fs::create_dir_all(root.join(".androidcode")).ctx("mkdir .androidcode")?;
        std::fs::write(root.join(".androidcode").join("runtime.toml"), toml).ctx("runtime.toml")?;
    }
    env.daemon
        .storage
        .create_workspace(&WorkspaceRecord {
            id: id.to_string(),
            name: id.to_string(),
            root_path: root.to_string_lossy().to_string(),
            backend_kind: "remote_ssh".to_string(),
            created_at_ms: 0,
            last_opened_at_ms: 0,
        })
        .ctx("create_workspace")?;
    Ok(root)
}

const LOCAL_FIRST: &str = "[runtime]\nbackend = \"remote_ssh\"\nsync_mode = \"local-first\"\n";

fn names(report: &Value, key: &str) -> Vec<String> {
    report[key]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

async fn sync_scenario(env: &Env, remote_root: &str) -> TestResult {
    let local = seed_workspace(env, "ws-sync", Some(LOCAL_FIRST))?;
    let a = local.join("src").join("a.txt");
    std::fs::write(&a, "v1").ctx("seed a.txt")?;
    rpc(
        &env.router,
        "hosts.connect",
        json!({ "id": HOST, "workspaceId": "ws-sync" }),
    )
    .await
    .ctx("hosts.connect")?;

    // 1. device-only files are pushed to the host (the workspace's runtime.toml is an ordinary file;
    //    only the device manifest, conflict copies and heavy dirs are excluded from sync).
    let r1 = rpc(&env.router, "sync.run", json!({ "workspaceId": "ws-sync" }))
        .await
        .ctx("sync.run #1")?;
    assert_eq!(
        names(&r1, "pushed"),
        vec![".androidcode/runtime.toml", "src/a.txt"],
        "{r1}"
    );
    assert_eq!(
        r1["hostHasher"], "",
        "host was empty before the first push: {r1}"
    );
    assert_eq!(
        sh(
            &env.live.core,
            &format!("grep -qx v1 {remote_root}/src/a.txt")
        )
        .await?,
        0
    );

    // 2. host-only change is pulled onto the device.
    sh(
        &env.live.core,
        &format!("printf v2 > {remote_root}/src/a.txt"),
    )
    .await?;
    let r2 = rpc(&env.router, "sync.run", json!({ "workspaceId": "ws-sync" }))
        .await
        .ctx("sync.run #2")?;
    assert_eq!(names(&r2, "pulled"), vec!["src/a.txt"], "{r2}");
    assert_eq!(std::fs::read_to_string(&a).ctx("read a.txt")?, "v2");

    // 3. both sides changed: host wins, device bytes survive as `.conflict-<ts>`.
    std::fs::write(&a, "device-edit").ctx("edit local")?;
    sh(
        &env.live.core,
        &format!("printf host-edit > {remote_root}/src/a.txt"),
    )
    .await?;
    let r3 = rpc(&env.router, "sync.run", json!({ "workspaceId": "ws-sync" }))
        .await
        .ctx("sync.run #3")?;
    let conflicts = r3["conflicts"].as_array().ok_or("conflicts")?;
    assert_eq!(conflicts.len(), 1, "{r3}");
    assert_eq!(std::fs::read_to_string(&a).ctx("read a.txt")?, "host-edit");
    let copy = conflicts[0]["conflictCopy"]
        .as_str()
        .ok_or("conflictCopy")?;
    assert_eq!(
        std::fs::read_to_string(local.join(copy)).ctx("conflict copy")?,
        "device-edit"
    );
    Ok(())
}

#[tokio::test]
async fn sync_run_pushes_pulls_and_resolves_conflicts_over_the_connected_host() -> TestResult {
    let root = format!("ac-p2-10-sync-{}", nanos());
    let Some(env) = setup(&root).await? else {
        return Ok(());
    };
    let result = sync_scenario(&env, &root).await;
    let _ = sh(&env.live.core, &format!("rm -rf {root}")).await;
    finish(env, result).await
}

#[tokio::test]
async fn sync_run_refuses_remote_first_workspace_and_unconnected_host() -> TestResult {
    let dir = TempDir::new().ctx("dir")?;
    let (daemon, router) = new_daemon(&dir)?;
    let seed = |id: &str, toml: Option<&str>| -> TestResult {
        let root = dir.path().join(id);
        std::fs::create_dir_all(root.join(".androidcode")).ctx("mkdir")?;
        if let Some(t) = toml {
            std::fs::write(root.join(".androidcode").join("runtime.toml"), t).ctx("toml")?;
        }
        daemon
            .storage
            .create_workspace(&WorkspaceRecord {
                id: id.to_string(),
                name: id.to_string(),
                root_path: root.to_string_lossy().to_string(),
                backend_kind: "remote_ssh".to_string(),
                created_at_ms: 0,
                last_opened_at_ms: 0,
            })
            .ctx("create_workspace")?;
        Ok(())
    };
    seed("ws-remote-first", None)?;
    seed("ws-local-first", Some(LOCAL_FIRST))?;
    let (code, _) = rpc(
        &router,
        "sync.run",
        json!({ "workspaceId": "ws-remote-first" }),
    )
    .await
    .err()
    .ok_or("remote-first workspace must not sync")?;
    assert_eq!(code, "SYNC_MODE");
    let (code, _) = rpc(
        &router,
        "sync.run",
        json!({ "workspaceId": "ws-local-first" }),
    )
    .await
    .err()
    .ok_or("unconnected host must not sync")?;
    assert_eq!(code, "SETUP_REQUIRED");
    Ok(())
}

#[tokio::test]
async fn termux_setup_rpc_is_sideload_only_and_returns_one_tap_command() -> TestResult {
    let dir = TempDir::new().ctx("dir")?;
    let (_daemon, router) = new_daemon(&dir)?;
    let ok = rpc(&router, "termux.setup", json!({ "flavor": "sideload" }))
        .await
        .ctx("termux.setup")?;
    let pubkey = ok["publicKeyOpenssh"].as_str().ok_or("publicKeyOpenssh")?;
    assert!(pubkey.starts_with("ssh-ed25519 "), "{pubkey}");
    let cmd = ok["setupCommand"].as_str().ok_or("setupCommand")?;
    assert!(
        cmd.starts_with("pkg install -y openssh tmux") && cmd.contains(pubkey),
        "{cmd}"
    );
    assert_eq!(
        ok["startSshd"]["path"],
        "/data/data/com.termux/files/usr/bin/sshd"
    );
    assert_eq!(ok["startSshd"]["background"], true);
    assert_eq!(ok["versionProbe"]["arguments"][0], "-c");
    assert_eq!(ok["sshPort"], 8022);
    // Idempotent: the same device key is reused, never regenerated.
    let again = rpc(&router, "termux.setup", json!({ "flavor": "sideload" }))
        .await
        .ctx("again")?;
    assert_eq!(again["publicKeyOpenssh"], ok["publicKeyOpenssh"]);
    // I-2: the play flavor never gets Termux.
    let (code, _) = rpc(&router, "termux.setup", json!({ "flavor": "play" }))
        .await
        .err()
        .ok_or("play flavor must be refused")?;
    assert_eq!(code, "NOT_AVAILABLE_ON_PLAY");
    Ok(())
}

#[tokio::test]
async fn connect_as_external_termux_is_sideload_only_and_executes_over_ssh() -> TestResult {
    let Some(env) = setup("ac-p2-10-termux").await? else {
        return Ok(());
    };
    let scenario = async {
        let (code, _) = rpc(
            &env.router,
            "hosts.connect",
            json!({ "id": HOST, "backend": "external_termux", "flavor": "play" }),
        )
        .await
        .err()
        .ok_or("play flavor must be refused")?;
        assert_eq!(code, "NOT_AVAILABLE_ON_PLAY");
        rpc(
            &env.router,
            "hosts.connect",
            json!({ "id": HOST, "backend": "external_termux", "flavor": "sideload" }),
        )
        .await
        .ctx("connect termux")?;
        let backend = env
            .daemon
            .backend_router
            .resolve(BackendKind::ExternalTermux)
            .ctx("resolve termux")?;
        let out = backend
            .exec_command(
                ac_backend::CommandSpec {
                    program: "echo".into(),
                    args: vec!["p2-10-termux".into()],
                    cwd: std::path::PathBuf::from("."),
                    extra_env: std::collections::BTreeMap::new(),
                    timeout: Duration::from_secs(20),
                    limits: ac_backend::ProcessLimits::default(),
                },
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .ctx("exec over ssh")?;
        assert!(out.stdout.contains("p2-10-termux"), "{}", out.stdout);
        Ok(())
    };
    let result: TestResult = scenario.await;
    finish(env, result).await
}
