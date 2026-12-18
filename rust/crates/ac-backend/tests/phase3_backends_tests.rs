use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use ac_backend::{
    build_kiri_argv, AvfLinuxBackend, BackendKind, CommandSpec, ExecutionBackend,
    ExternalTermuxBackend, KiriContainerConfig, ProcessLimits, RemoteSshBackend,
};
use tempfile::TempDir;

#[test]
fn kiri_argv_builder_sets_mount_memory_and_network_flags() {
    let cfg = KiriContainerConfig {
        enabled: true,
        binary_path: "/usr/local/bin/kiri".into(),
        image: "node:22-slim".into(),
        network_enabled: false,
        memory_limit_mb: Some(512),
    };
    let argv = build_kiri_argv(
        &cfg,
        "/home/droid/proj",
        "npm",
        &["test".into(), "--silent".into()],
    );
    assert_eq!(argv[0], "/usr/local/bin/kiri");
    assert!(argv.contains(&"run".to_string()));
    assert!(argv.contains(&"--network=none".to_string()));
    assert!(argv.contains(&"--memory=512m".to_string()));
    assert!(argv.contains(&"/home/droid/proj:/workspace".to_string()));
    assert_eq!(argv.last().map(String::as_str), Some("--silent"));
}

#[tokio::test]
async fn phase3_backends_expose_kinds_envs_and_file_ops() {
    let tmp = TempDir::new().expect("tempdir");
    let sample = tmp.path().join("hello.txt");

    let termux = ExternalTermuxBackend::new(
        tmp.path().join("termux-usr"),
        tmp.path().join("termux-home"),
    );
    assert_eq!(termux.kind(), BackendKind::ExternalTermux);
    assert!(!termux.is_available());
    termux
        .write_file(&sample, b"line1\nline2\n")
        .await
        .expect("write");
    let slice = termux.read_file(&sample, None).await.expect("read");
    assert_eq!(slice.total_lines, 2);

    let avf = AvfLinuxBackend {
        kiri: KiriContainerConfig {
            enabled: true,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_eq!(avf.kind(), BackendKind::AvfLinux);
    let spec = CommandSpec {
        program: "pytest".into(),
        args: vec!["-q".into()],
        cwd: PathBuf::from("/home/droid/app"),
        extra_env: BTreeMap::new(),
        timeout: Duration::from_secs(30),
        limits: ProcessLimits::default(),
    };
    let avf_args = avf.build_vm_ssh_args(&spec);
    assert!(avf_args.contains(&"droid@127.0.0.1".to_string()));
    assert!(avf_args.last().expect("cmd").contains("kiri run"));

    let ssh = RemoteSshBackend {
        host: "devbox.internal".into(),
        port: 2222,
        user: "dev".into(),
        identity_file: Some(PathBuf::from("/tmp/id_ed25519")),
        remote_workspace_root: "/srv/repo".into(),
        kiri: KiriContainerConfig::default(),
        ssh_core: None,
        port_forwarder: None,
        container: None,
    };
    assert_eq!(ssh.kind(), BackendKind::RemoteSsh);
    let ssh_args = ssh.build_ssh_args(&spec);
    assert!(ssh_args.contains(&"dev@devbox.internal".to_string()));
    assert!(ssh_args.contains(&"-i".to_string()));
    assert!(ssh_args.last().expect("cmd").contains("cd /srv/repo"));
}
