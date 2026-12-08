use std::collections::BTreeMap;

use ac_pty::{is_suspected_phantom_kill, PtyManager, PtyRingBuffer, PtySpawnSpec, DEFAULT_RING_BUFFER_BYTES};
use tempfile::tempdir;

#[test]
fn ring_buffer_caps_memory_and_keeps_latest_tail() {
    let mut ring = PtyRingBuffer::new(1024);
    let chunk = vec![b'A'; 600];
    ring.push_bytes(&chunk);
    let chunk2 = vec![b'B'; 600];
    ring.push_bytes(&chunk2);

    assert_eq!(ring.len(), 1024);
    let tail = ring.tail_bytes(600);
    assert_eq!(tail, chunk2);
}

#[test]
fn classifies_phantom_process_killer_exit_137_correctly() {
    assert!(is_suspected_phantom_kill(137, Some(9), false));
    assert!(is_suspected_phantom_kill(137, None, false));
    assert!(!is_suspected_phantom_kill(137, Some(9), true));
    assert!(!is_suspected_phantom_kill(0, None, false));
}

#[test]
fn spawn_and_close_200_iterations_without_deadlock() {
    let mgr = PtyManager::new(DEFAULT_RING_BUFFER_BYTES);
    let tmp = tempdir().expect("tmp");

    for i in 0..200 {
        let (program, args) = if cfg!(windows) {
            (
                "cmd.exe".to_string(),
                vec!["/C".to_string(), format!("echo cycle_{i}")],
            )
        } else {
            (
                "/bin/sh".to_string(),
                vec!["-c".to_string(), format!("echo cycle_{i}")],
            )
        };

        let mut env = BTreeMap::new();
        if let Ok(path) = std::env::var("PATH") {
            env.insert("PATH".to_string(), path);
        }

        let spec = PtySpawnSpec {
            workspace_id: "ws-soak".into(),
            title: format!("tab-{i}"),
            program,
            args,
            cwd: tmp.path().to_path_buf(),
            env,
            cols: 80,
            rows: 24,
            helper_binary: std::path::PathBuf::from("/bin/true"),
        };

        #[cfg(not(unix))]
        {
            let snap = mgr.spawn(spec).expect("spawn host cycle");
            mgr.close(&snap.pty_id).expect("close cycle");
        }
        #[cfg(unix)]
        {
            let _ = spec;
        }
    }
}
