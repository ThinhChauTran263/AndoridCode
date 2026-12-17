//! P2-03 lát 2 (jobs): on an SSH workspace (`RemoteSshBackend`, no `Capabilities::LOCAL_FS`) the
//! background-job tools must run and track the job ON THE REMOTE HOST (I-5), never in the local
//! `JobRegistry`:
//! - `shell_exec run_in_background` starts the job remotely (in the remote `workdir`);
//! - `job_output` returns remote stdout/stderr with monotonic cursors and the real exit code;
//! - `job_list` lists the remote job; `job_kill` / `cancel` terminate the remote process group;
//! - a `job_id` that is not a known job id (e.g. a `..` path) is rejected (I-6).
//!
//! Runs against a REAL Docker `lscr.io/linuxserver/openssh-server`.
//! Harness env: `ANDROIDCODE_TEST_SSH_PORT`, `ANDROIDCODE_TEST_SSH_KEY`, `ANDROIDCODE_TEST_SSH_REQUIRED=1`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_agent::{ApprovalBroker, EventEmitter, MemoryStore, ToolDispatcher};
use ac_backend::{
    EncryptedSshKeyStore, ExecutionBackend, HostKeyPolicy, KnownHostsStore, RemoteSshBackend,
    SftpFs, SshAuth, SshConnectConfig, SshCore, WorkspaceFs, WsPath,
};
use ac_protocol::v1::SessionEvent;
use ac_sandbox::ApprovalPolicy;
use ac_storage::Storage;
use ac_tools::{CheckpointStore, PreviewFeedbackStore};
use tempfile::TempDir;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

type TestResult<T = ()> = Result<T, String>;

trait Ctx<T> {
    fn ctx(self, what: &str) -> TestResult<T>;
}

impl<T, E: std::fmt::Debug> Ctx<T> for Result<T, E> {
    fn ctx(self, what: &str) -> TestResult<T> {
        self.map_err(|e| format!("{what}: {e:?}"))
    }
}

async fn live_core(dir: &TempDir) -> TestResult<Option<SshCore>> {
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        if std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_ok() {
            return Err(
                "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
                    .into(),
            );
        }
        return Ok(None);
    };
    let port: u16 = port_str.parse().ctx("valid test ssh port")?;
    let host = std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let user = std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into());
    let key_path =
        PathBuf::from(std::env::var("ANDROIDCODE_TEST_SSH_KEY").ctx("ANDROIDCODE_TEST_SSH_KEY")?);

    let known_hosts =
        Arc::new(KnownHostsStore::open(dir.path().join("known_hosts")).ctx("known_hosts")?);
    let probed = SshCore::probe_host_key(&host, port, Duration::from_secs(10))
        .await
        .ctx("probe host key")?;
    known_hosts
        .pin_host_key(&host, port, &probed.key_type, &probed.fingerprint_sha256)
        .ctx("pin host key")?;

    let key_pem = std::fs::read_to_string(&key_path).ctx("read ephemeral test key")?;
    let key_store = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        dir.path().join("secrets"),
        b"p2-03-remote-jobs-test-master-key",
    ));
    key_store
        .import_and_store("p2-03-jobs", &key_pem, None)
        .ctx("import key")?;

    let cfg = SshConnectConfig::new(
        host,
        port,
        user,
        SshAuth::KeyStoreRef {
            store: key_store,
            key_id: "p2-03-jobs".into(),
        },
        known_hosts,
    )
    .with_policy(HostKeyPolicy::Strict);
    let core = SshCore::new(cfg);
    core.connect().await.ctx("connect to docker sshd")?;
    Ok(Some(core))
}

async fn sh_out(core: &SshCore, cmd: &str) -> TestResult<(i32, String)> {
    let out = core
        .exec(
            cmd,
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await
        .ctx("remote exec")?;
    Ok((out.exit_code, out.stdout))
}

async fn sh(core: &SshCore, cmd: &str) -> TestResult<i32> {
    Ok(sh_out(core, cmd).await?.0)
}

fn make_dispatcher(
    dir: &TempDir,
    backend: Arc<dyn ExecutionBackend>,
) -> TestResult<ToolDispatcher> {
    let local_ws = dir.path().join("ws");
    std::fs::create_dir_all(&local_ws).ctx("mkdir ws")?;
    let storage = Storage::open(&dir.path().join("db.sqlite")).ctx("open storage")?;
    let (tx, _rx) = broadcast::channel::<SessionEvent>(64);
    let emitter = EventEmitter {
        session_id: "sess-p2-03-jobs".to_string(),
        storage: storage.clone(),
        tx,
    };
    let cp = Arc::new(CheckpointStore::new(dir.path().join("cp")));
    let mut disp = ToolDispatcher::new(
        "ws-p2-03-jobs".to_string(),
        local_ws,
        Vec::new(),
        ApprovalPolicy::default(),
        backend,
        cp,
        ApprovalBroker::default(),
        PreviewFeedbackStore::default(),
        MemoryStore::new(Some(storage)),
        None,
        None,
        emitter,
    )
    .ctx("dispatcher")?;
    // Approval is not under test here; auto-approve so the tool body actually runs.
    disp.full_access_mode = true;
    Ok(disp)
}

/// Each tool call is bounded so a hang fails the test with the offending call instead of blocking.
async fn run(disp: &mut ToolDispatcher, tool: &str, args: &str) -> (bool, String) {
    let fut = disp.execute_tool("t1", "c", tool, args, CancellationToken::new());
    match tokio::time::timeout(Duration::from_secs(30), fut).await {
        Ok(r) => (r.is_error, r.content),
        Err(_) => panic!("TIMEOUT after 30s: {tool} args={args}"),
    }
}

fn unique_root(tag: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("ac-p2-03-jobs-{tag}-{nanos}")
}

/// Extracts `job_...` from the `shell_exec` background start message.
fn job_id_of(out: &str) -> Option<String> {
    out.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .find(|w| w.starts_with("job_") && w.len() > 4)
        .map(str::to_string)
}

fn field<'a>(out: &'a str, key: &str) -> Option<&'a str> {
    out.split_whitespace()
        .find_map(|w| w.strip_prefix(&format!("{key}=")))
}

/// Polls `job_output` until the job is no longer running (max ~15s), accumulating output.
async fn wait_done(disp: &mut ToolDispatcher, job_id: &str) -> (String, String, String) {
    let (mut so, mut se) = (String::new(), String::new());
    let (mut c_out, mut c_err) = (0usize, 0usize);
    let mut last = String::new();
    for _ in 0..60 {
        let args =
            format!(r#"{{"job_id":"{job_id}","stdout_cursor":{c_out},"stderr_cursor":{c_err}}}"#);
        let (err, out) = run(disp, "job_output", &args).await;
        if err {
            return (so, se, out);
        }
        if let Some((head, rest)) = out.split_once('\n') {
            let rest = format!("\n{rest}");
            let (o, e) = match rest.split_once("\n[stderr]\n") {
                Some((o, e)) => (o.to_string(), e.to_string()),
                None => (rest, String::new()),
            };
            so.push_str(o.strip_prefix("\n[stdout]\n").unwrap_or(&o));
            se.push_str(&e);
            last = head.to_string();
        } else {
            last = out.clone();
        }
        c_out = field(&last, "next_stdout_cursor")
            .and_then(|v| v.parse().ok())
            .unwrap_or(c_out);
        c_err = field(&last, "next_stderr_cursor")
            .and_then(|v| v.parse().ok())
            .unwrap_or(c_err);
        if field(&last, "running") == Some("false") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    (so, se, last)
}

/// Background job runs on the remote host, in the remote workdir, with stdout/stderr, cursors and
/// the real exit code; `job_list` shows it; nothing runs in the local placeholder (I-5).
#[tokio::test]
async fn live_remote_background_job_runs_remotely_with_output_and_exit_code() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let root = unique_root("run");
    assert_eq!(sh(&core, &format!("mkdir -p {root}/sub")).await?, 0);
    let sftp = SftpFs::new(core.clone(), root.clone());
    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let local_ws = dir.path().join("ws");
    let mut failures: Vec<String> = Vec::new();

    let (err, out) = run(
        &mut disp,
        "shell_exec",
        r#"{"command":"pwd > where.txt; echo out-1; echo err-1 >&2; sleep 1; echo out-2; exit 3","workdir":"sub","run_in_background":true}"#,
    )
    .await;
    let job_id = if err { None } else { job_id_of(&out) };
    match job_id {
        None => failures.push(format!(
            "background job must start on the remote host: {out}"
        )),
        Some(ref id) => {
            let (so, se, status) = wait_done(&mut disp, id).await;
            if !(so.contains("out-1") && so.contains("out-2")) {
                failures.push(format!(
                    "remote stdout missing: stdout={so:?} status={status}"
                ));
            }
            if !se.contains("err-1") {
                failures.push(format!(
                    "remote stderr missing: stderr={se:?} status={status}"
                ));
            }
            if field(&status, "status") != Some("completed")
                || field(&status, "exit_code") != Some("Some(3)")
            {
                failures.push(format!("want status=completed exit_code=Some(3): {status}"));
            }
            // Cursor at the end returns no new output (monotonic cursors).
            let c_out = field(&status, "next_stdout_cursor").unwrap_or("0");
            let c_err = field(&status, "next_stderr_cursor").unwrap_or("0");
            let (_, tail) = run(
                &mut disp,
                "job_output",
                &format!(r#"{{"job_id":"{id}","stdout_cursor":{c_out},"stderr_cursor":{c_err}}}"#),
            )
            .await;
            if tail.contains("[stdout]") || tail.contains("[stderr]") {
                failures.push(format!("cursor at end must return no new output: {tail}"));
            }
            let (err, list) = run(&mut disp, "job_list", "{}").await;
            if err || !list.contains(id.as_str()) || !list.contains("[completed]") {
                failures.push(format!("job_list must list the remote job: {list}"));
            }
            let where_path = WsPath::parse("sub/where.txt").ctx("ws path")?;
            match sftp.read(&where_path).await {
                Ok(b)
                    if String::from_utf8_lossy(&b)
                        .trim_end()
                        .ends_with(&format!("/{root}/sub")) => {}
                other => failures.push(format!("job must run in the remote workdir: {other:?}")),
            }
        }
    }
    if local_ws.join("where.txt").exists() || local_ws.join("sub").exists() {
        failures.push("background job touched the LOCAL placeholder (I-5)".into());
    }

    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    assert!(failures.is_empty(), "failures:\n{}", failures.join("\n"));
    Ok(())
}

/// `job_kill` and `cancel` terminate the remote process group; unknown / `..` job ids are refused.
#[tokio::test]
async fn live_remote_job_kill_and_cancel_terminate_remote_process_group() -> TestResult {
    let dir = TempDir::new().ctx("tempdir")?;
    let Some(core) = live_core(&dir).await? else {
        return Ok(());
    };
    let root = unique_root("kill");
    assert_eq!(sh(&core, &format!("mkdir -p {root}")).await?, 0);
    let backend: Arc<dyn ExecutionBackend> =
        Arc::new(RemoteSshBackend::with_ssh_core(core.clone(), root.clone()));
    let mut disp = make_dispatcher(&dir, backend)?;
    let mut failures: Vec<String> = Vec::new();

    // Unique sleep durations so `pgrep`-style checks only match this test's processes.
    let tag_a = 600 + (std::process::id() % 97);
    let tag_b = tag_a + 1;
    let mut started = Vec::new();
    for (tag, label) in [(tag_a, "kill"), (tag_b, "cancel")] {
        let (err, out) = run(
            &mut disp,
            "shell_exec",
            &format!(
                r#"{{"command":"sleep {tag} & sleep {tag}; echo never","run_in_background":true}}"#
            ),
        )
        .await;
        match (err, job_id_of(&out)) {
            (false, Some(id)) => started.push((tag, id)),
            _ => failures.push(format!(
                "{label}: background job must start remotely: {out}"
            )),
        }
    }

    let alive = |tag: u32| format!("ps -A -o args | grep -c '^sleep {tag}$'");
    tokio::time::sleep(Duration::from_millis(500)).await;
    if let Some((tag, id)) = started.first().cloned() {
        let (_, n) = sh_out(&core, &alive(tag)).await?;
        if n.trim() != "2" {
            failures.push(format!(
                "kill: expected 2 remote sleeps before kill, got {n:?}"
            ));
        }
        let (err, out) = run(&mut disp, "job_kill", &format!(r#"{{"job_id":"{id}"}}"#)).await;
        if err || !out.contains("killed") {
            failures.push(format!("job_kill must report killed: {out}"));
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
        let (_, n) = sh_out(&core, &alive(tag)).await?;
        if n.trim() != "0" {
            failures.push(format!(
                "job_kill must kill the whole remote process group: {n:?} left"
            ));
        }
        let (_, _, status) = wait_done(&mut disp, &id).await;
        if field(&status, "status") != Some("killed") {
            failures.push(format!("killed job must report status=killed: {status}"));
        }
    }
    if let Some((tag, _)) = started.get(1).cloned() {
        let (err, out) = run(&mut disp, "cancel", r#"{"reason":"test"}"#).await;
        if err || !out.contains("1 background job(s) stopped") {
            failures.push(format!("cancel must stop the remote job: {out}"));
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
        let (_, n) = sh_out(&core, &alive(tag)).await?;
        if n.trim() != "0" {
            failures.push(format!(
                "cancel must kill the remote process group: {n:?} left"
            ));
        }
    }

    for bad in ["../../etc/passwd", "job_deadbeef"] {
        let (err, out) = run(&mut disp, "job_output", &format!(r#"{{"job_id":"{bad}"}}"#)).await;
        if !err {
            failures.push(format!(
                "job_output must refuse unknown job id {bad:?}: {out}"
            ));
        }
        let (err, out) = run(&mut disp, "job_kill", &format!(r#"{{"job_id":"{bad}"}}"#)).await;
        if !err {
            failures.push(format!(
                "job_kill must refuse unknown job id {bad:?}: {out}"
            ));
        }
    }

    // Best-effort cleanup of any survivor before asserting.
    let _ = sh(
        &core,
        &format!("pkill -f '^sleep {tag_a}$'; pkill -f '^sleep {tag_b}$'; true"),
    )
    .await;
    assert_eq!(sh(&core, &format!("rm -rf {root}")).await?, 0);
    assert!(failures.is_empty(), "failures:\n{}", failures.join("\n"));
    Ok(())
}
