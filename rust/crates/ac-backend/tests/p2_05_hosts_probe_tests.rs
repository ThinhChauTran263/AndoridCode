//! P2-05: `hosts.toml` (no secrets, ProxyJump), TOFU host-key check (hard-block on mismatch) and the
//! single-command capability probe, exercised against a REAL Docker `lscr.io/linuxserver/openssh-server`.
//!
//! Harness env (same as `p2_02_sftp_fs_tests.rs`): `ANDROIDCODE_TEST_SSH_PORT`, `ANDROIDCODE_TEST_SSH_KEY`,
//! optional `ANDROIDCODE_TEST_SSH_HOST` / `ANDROIDCODE_TEST_SSH_USER`.
//! `ANDROIDCODE_TEST_SSH_REQUIRED=1` turns a missing harness into a hard failure (used for evidence).

use std::collections::BTreeMap;
use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ac_backend::{
    build_connect_config, check_host_key, parse_probe_output, probe_command, test_host_connection,
    BackendError, BackendErrorCode, Capabilities, EncryptedSshKeyStore, HostConfig, HostKeyState,
    HostsConfigStore, HostsFile, HostsPaths, KnownHostsStore, SshCore,
};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

type TestResult = Result<(), Box<dyn Error>>;

const WRONG_FP: &str = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

fn host(id: &str, address: &str, port: u16, user: &str, key_ref: &str, jump: &str) -> HostConfig {
    HostConfig {
        id: id.into(),
        label: format!("label {id}"),
        address: address.into(),
        port,
        user: user.into(),
        key_ref: key_ref.into(),
        jump: jump.into(),
        workdir: "~/androidcode/projects".into(),
        container: "auto".into(),
        container_image: String::new(),
    }
}

fn is_code(err: &BackendError, want: BackendErrorCode) -> bool {
    matches!(err, BackendError::Coded { code, .. } if *code == want)
}

fn stores(
    dir: &TempDir,
) -> Result<(Arc<EncryptedSshKeyStore>, Arc<KnownHostsStore>), Box<dyn Error>> {
    let paths = HostsPaths::from_files_dir(dir.path());
    let ks = Arc::new(EncryptedSshKeyStore::from_keystore_secret(
        paths.ssh_secrets_dir.clone(),
        b"p2-05-hosts-test-master-key",
    ));
    let kh = Arc::new(KnownHostsStore::open(paths.known_hosts.clone())?);
    Ok((ks, kh))
}

#[test]
fn host_config_container_image_requires_sha256_digest_pin() -> TestResult {
    let mut h = host("cbox", "127.0.0.1", 22, "acdev", "keystore:ssh/cbox", "");
    h.container = "docker".into();
    h.container_image = "alpine:3.20".into();
    assert!(
        h.validate().is_err(),
        "I-7: mutable tag must be rejected in hosts.toml container_image"
    );

    h.container_image = format!("alpine@sha256:{}", "a".repeat(64));
    h.validate()?;

    let dir = TempDir::new()?;
    let store = HostsConfigStore::new(HostsPaths::from_files_dir(dir.path()).hosts_toml);
    let mut file = HostsFile::default();
    file.upsert(h.clone())?;
    store.save(&file)?;
    let loaded = store.load()?;
    assert_eq!(loaded.get("cbox"), Some(&h));
    Ok(())
}

#[test]
fn hosts_toml_roundtrip_contains_only_key_refs() -> TestResult {
    let dir = TempDir::new()?;
    let paths = HostsPaths::from_files_dir(dir.path());
    assert!(paths.hosts_toml.ends_with("config/hosts.toml"));
    let store = HostsConfigStore::new(paths.hosts_toml.clone());
    assert_eq!(store.load()?, HostsFile::default());

    let mut file = HostsFile::default();
    file.upsert(host(
        "bastion",
        "bastion.example",
        22,
        "ops",
        "keystore:ssh/bastion",
        "",
    ))?;
    file.upsert(host(
        "pc-home",
        "my-pc.ts.net",
        2222,
        "dev",
        "keystore:ssh/pc-home",
        "bastion",
    ))?;
    store.save(&file)?;

    let raw = std::fs::read_to_string(&paths.hosts_toml)?;
    assert!(raw.contains("[[host]]"));
    assert!(raw.contains("key_ref = \"keystore:ssh/pc-home\""));
    assert!(raw.contains("jump = \"bastion\""));
    assert!(!raw.contains("PRIVATE KEY"));
    assert_eq!(store.load()?, file);

    // upsert replaces by id, remove deletes
    file.upsert(host(
        "pc-home",
        "10.0.0.2",
        22,
        "dev",
        "keystore:ssh/pc-home",
        "",
    ))?;
    assert_eq!(file.hosts.len(), 2);
    assert_eq!(
        file.get("pc-home").map(|h| h.address.as_str()),
        Some("10.0.0.2")
    );
    assert!(file.remove("pc-home")?);
    assert!(!file.remove("pc-home")?);
    Ok(())
}

#[test]
fn hosts_config_rejects_secrets_and_bad_fields() -> TestResult {
    let mut file = HostsFile::default();
    // Built from two pieces so no full PEM header literal sits in the source (I-4 scanner).
    let pem = concat!("-----BEGIN OPENSSH ", "PRIVATE KEY-----");
    assert!(file.upsert(host("a", "h", 22, "u", pem, "")).is_err());
    assert!(file
        .upsert(host("a", "h", 22, "u", "/sdcard/id_ed25519", ""))
        .is_err());
    assert!(file.upsert(host("../x", "h", 22, "u", "", "")).is_err());
    assert!(file
        .upsert(host("a", "-oProxyCommand=x", 22, "u", "", ""))
        .is_err());
    assert!(file.upsert(host("a", "h", 0, "u", "", "")).is_err());
    let mut bad_container = host("a", "h", 22, "u", "", "");
    bad_container.container = "lxc".into();
    assert!(file.upsert(bad_container).is_err());
    let mut secret_label = host("a", "h", 22, "u", "", "");
    secret_label.label = format!("{pem} abc");
    assert!(file.upsert(secret_label).is_err());
    assert!(file.hosts.is_empty());

    let bad_toml =
        format!("[[host]]\nid = \"a\"\naddress = \"h\"\nuser = \"u\"\nkey_ref = \"{pem}\"\n");
    assert!(HostsFile::parse(&bad_toml).is_err());
    Ok(())
}

#[test]
fn jump_chain_resolves_and_cycles_are_rejected() -> TestResult {
    let dir = TempDir::new()?;
    let (ks, kh) = stores(&dir)?;
    let mut file = HostsFile::default();
    file.upsert(host("b", "jump.example", 2200, "j", "keystore:ssh/b", ""))?;
    file.upsert(host("a", "target.example", 22, "t", "keystore:ssh/a", "b"))?;
    let cfg = build_connect_config(&file, "a", ks.clone(), kh.clone())?;
    assert_eq!(cfg.host, "target.example");
    let jump = cfg.jump.as_deref().ok_or("jump missing")?;
    assert_eq!((jump.host.as_str(), jump.port), ("jump.example", 2200));
    assert!(jump.jump.is_none());

    assert!(file
        .upsert(host("b", "jump.example", 2200, "j", "", "a"))
        .is_err());
    assert!(file.upsert(host("c", "x", 22, "u", "", "missing")).is_err());
    assert!(file.upsert(host("d", "x", 22, "u", "", "d")).is_err());
    assert!(build_connect_config(&file, "nope", ks, kh).is_err());
    Ok(())
}

#[test]
fn parse_probe_output_maps_capabilities() -> TestResult {
    let debian = "os=Linux arch=x86_64\ntool=git path=/usr/bin/git\ntool=node path=/usr/local/bin/node\n\
        tool=python3 path=/usr/bin/python3\ntool=docker path=/usr/bin/docker\ntool=tmux path=/usr/bin/tmux\n\
        tool=nvidia-smi path=/usr/bin/nvidia-smi\ntool=apt-get path=/usr/bin/apt-get\nglibc=glibc 2.36\n\
        docker_ok=27.1.1\ndisk_free_kb=123456\ncpus=8\nprobe_done=1\n";
    let r = parse_probe_output(debian);
    assert!(r.complete);
    assert_eq!((r.os.as_str(), r.arch.as_str()), ("Linux", "x86_64"));
    assert_eq!(r.glibc_version.as_deref(), Some("2.36"));
    assert_eq!(r.docker_server_version.as_deref(), Some("27.1.1"));
    assert_eq!((r.disk_free_kb, r.cpus), (Some(123_456), Some(8)));
    assert_eq!(
        r.tools.get("node").map(String::as_str),
        Some("/usr/local/bin/node")
    );
    let want = Capabilities::NODE
        | Capabilities::PYTHON
        | Capabilities::GLIBC
        | Capabilities::APT
        | Capabilities::DOCKER
        | Capabilities::GPU
        | Capabilities::PERSISTENT_PTY
        | Capabilities::NATIVE_SPEED;
    assert_eq!(r.capabilities(), want);
    assert!(r.hints.is_empty());

    // busybox/musl host: docker CLI without daemon, no tmux, no glibc
    let busybox =
        "os=Linux arch=aarch64\ntool=git path=/usr/bin/git\ntool=docker path=/usr/bin/docker\n\
        docker_ok=\ncpus=4\nprobe_done=1\n";
    let r = parse_probe_output(busybox);
    assert!(r.complete);
    assert_eq!(r.capabilities(), Capabilities::NATIVE_SPEED);
    assert!(r.docker_server_version.is_none());
    assert!(r.hints.iter().any(|h| h.contains("tmux")));

    assert!(!parse_probe_output("os=Linux arch=x86_64\n").complete);

    let cmd = probe_command();
    assert!(cmd.starts_with("sh -c '") && cmd.ends_with('\''));
    assert_eq!(
        cmd.matches('\'').count(),
        2,
        "script must not embed single quotes"
    );
    assert!(cmd.contains("probe_done"));
    Ok(())
}

struct Live {
    host: String,
    port: u16,
    user: String,
    key_pem: String,
}

fn live_env() -> Result<Option<Live>, Box<dyn Error>> {
    let Ok(port_str) = std::env::var("ANDROIDCODE_TEST_SSH_PORT") else {
        if std::env::var("ANDROIDCODE_TEST_SSH_REQUIRED").is_ok() {
            return Err(
                "ANDROIDCODE_TEST_SSH_REQUIRED is set but ANDROIDCODE_TEST_SSH_PORT is missing"
                    .into(),
            );
        }
        return Ok(None);
    };
    let key_path = PathBuf::from(std::env::var("ANDROIDCODE_TEST_SSH_KEY")?);
    Ok(Some(Live {
        host: std::env::var("ANDROIDCODE_TEST_SSH_HOST").unwrap_or_else(|_| "127.0.0.1".into()),
        port: port_str.parse()?,
        user: std::env::var("ANDROIDCODE_TEST_SSH_USER").unwrap_or_else(|_| "acdev".into()),
        key_pem: std::fs::read_to_string(key_path)?,
    }))
}

async fn run(core: &SshCore, cmd: &str) -> Result<ac_backend::CommandOutput, Box<dyn Error>> {
    Ok(core
        .exec(
            cmd,
            &BTreeMap::new(),
            Duration::from_secs(30),
            CancellationToken::new(),
        )
        .await?)
}

fn unique_root() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("ac-p2-05-{nanos}")
}

fn live_file(live: &Live) -> Result<HostsFile, Box<dyn Error>> {
    let mut file = HostsFile::default();
    file.upsert(host(
        "docker",
        &live.host,
        live.port,
        &live.user,
        "keystore:ssh/p2-05",
        "",
    ))?;
    Ok(file)
}

#[tokio::test]
async fn live_probe_one_command_matches_independent_checks() -> TestResult {
    let Some(live) = live_env()? else {
        return Ok(());
    };
    let dir = TempDir::new()?;
    let (ks, kh) = stores(&dir)?;
    ks.import_and_store("p2-05", &live.key_pem, None)?;
    let store = HostsConfigStore::new(HostsPaths::from_files_dir(dir.path()).hosts_toml);
    store.save(&live_file(&live)?)?;
    let file = store.load()?;

    // TOFU: unknown first, never auto-pinned, connection refused until the user confirms.
    let check = check_host_key(&kh, &live.host, live.port, Duration::from_secs(10)).await?;
    assert_eq!(check.state, HostKeyState::Unknown);
    assert!(check.fingerprint_sha256.starts_with("SHA256:"));
    assert!(kh.get(&live.host, live.port).is_none());
    let err = test_host_connection(
        &file,
        "docker",
        ks.clone(),
        kh.clone(),
        Duration::from_secs(30),
    )
    .await
    .err()
    .ok_or("connection must be refused before TOFU confirmation")?;
    assert!(is_code(&err, BackendErrorCode::SetupRequired), "{err}");

    kh.pin_host_key(
        &live.host,
        live.port,
        &check.key_type,
        &check.fingerprint_sha256,
    )?;
    let again = check_host_key(&kh, &live.host, live.port, Duration::from_secs(10)).await?;
    assert_eq!(again.state, HostKeyState::Matched);

    let report = test_host_connection(
        &file,
        "docker",
        ks.clone(),
        kh.clone(),
        Duration::from_secs(30),
    )
    .await?;
    assert_eq!(report.host_id, "docker");
    assert!(report.probe.complete);
    let caps = report.probe.capabilities();
    assert!(caps.contains(Capabilities::NATIVE_SPEED));
    assert!(report.capabilities.iter().any(|c| c == "NATIVE_SPEED"));
    assert!(report.probe.cpus.unwrap_or(0) > 0);
    assert!(report.probe.disk_free_kb.is_some());

    // Independent per-tool checks on the same host must agree with the single probe command.
    let core = SshCore::new(build_connect_config(&file, "docker", ks, kh)?);
    core.connect().await?;
    let root = unique_root();
    assert_eq!(run(&core, &format!("mkdir -p {root}")).await?.exit_code, 0);
    let uname = run(&core, "uname -s").await?;
    assert_eq!(report.probe.os, uname.stdout.trim());
    for (tool, cap) in [
        ("node", Some(Capabilities::NODE)),
        ("python3", Some(Capabilities::PYTHON)),
        ("tmux", Some(Capabilities::PERSISTENT_PTY)),
        ("apt-get", Some(Capabilities::APT)),
        ("nvidia-smi", Some(Capabilities::GPU)),
        ("git", None),
        ("docker", None),
    ] {
        let probe_cmd = format!("cd {root} && command -v {tool} > found.txt 2>/dev/null");
        let present = run(&core, &probe_cmd).await?.exit_code == 0;
        assert_eq!(
            report.probe.tools.contains_key(tool),
            present,
            "tool {tool}"
        );
        if let Some(cap) = cap {
            assert_eq!(caps.contains(cap), present, "capability for {tool}");
        }
    }
    let glibc = run(&core, "getconf GNU_LIBC_VERSION").await?;
    let has_glibc = glibc.exit_code == 0 && glibc.stdout.contains("glibc");
    assert_eq!(caps.contains(Capabilities::GLIBC), has_glibc);
    assert_eq!(
        report.probe.hints.iter().any(|h| h.contains("tmux")),
        !report.probe.tools.contains_key("tmux")
    );

    assert_eq!(run(&core, &format!("rm -rf {root}")).await?.exit_code, 0);
    assert_ne!(run(&core, &format!("test -e {root}")).await?.exit_code, 0);
    Ok(())
}

#[tokio::test]
async fn live_host_key_mismatch_is_hard_blocked() -> TestResult {
    let Some(live) = live_env()? else {
        return Ok(());
    };
    let dir = TempDir::new()?;
    let (ks, kh) = stores(&dir)?;
    ks.import_and_store("p2-05", &live.key_pem, None)?;
    let file = live_file(&live)?;
    kh.pin_host_key(&live.host, live.port, "ssh-ed25519", WRONG_FP)?;

    let check = check_host_key(&kh, &live.host, live.port, Duration::from_secs(10)).await?;
    assert_eq!(check.state, HostKeyState::Mismatch);
    assert_eq!(check.expected_fingerprint.as_deref(), Some(WRONG_FP));
    assert_ne!(check.fingerprint_sha256, WRONG_FP);

    let err = test_host_connection(
        &file,
        "docker",
        ks.clone(),
        kh.clone(),
        Duration::from_secs(30),
    )
    .await
    .err()
    .ok_or("mismatch must block the connection")?;
    assert!(is_code(&err, BackendErrorCode::HostKeyMismatch), "{err}");

    let direct = SshCore::new(build_connect_config(&file, "docker", ks, kh.clone())?);
    let err = direct
        .connect()
        .await
        .err()
        .ok_or("direct connect must fail")?;
    assert!(is_code(&err, BackendErrorCode::HostKeyMismatch), "{err}");

    let err = kh
        .pin_host_key(
            &live.host,
            live.port,
            &check.key_type,
            &check.fingerprint_sha256,
        )
        .err()
        .ok_or("re-pin must not overwrite")?;
    assert!(is_code(&err, BackendErrorCode::HostKeyMismatch), "{err}");
    let pinned = kh.get(&live.host, live.port).ok_or("entry vanished")?;
    assert_eq!(pinned.fingerprint_sha256, WRONG_FP);
    Ok(())
}
