use std::collections::BTreeMap;

use ac_pty::{strip_ansi_escapes, PortDetector, PtyManager, PtySpawnSpec, DEFAULT_RING_BUFFER_BYTES};
use tempfile::tempdir;
use tokio::net::TcpListener;

#[test]
fn parses_vite_uvicorn_and_express_logs() {
    let detector = PortDetector::new();
    let sample = "\
  VITE v6.1.0  ready in 230 ms
  ➜  Local:   http://localhost:5173/app
INFO:     Uvicorn running on http://127.0.0.1:8000 (Press CTRL+C to quit)
Server listening on port 3000
";
    let parsed = detector.parse_ports_from_log(sample);
    let ports: Vec<u16> = parsed.iter().map(|(p, _)| *p).collect();
    assert!(ports.contains(&5173));
    assert!(ports.contains(&8000));
    assert!(ports.contains(&3000));
}

#[test]
fn parses_ansi_colored_vite_bold_port_and_chunk_split_urls() {
    let mut detector = PortDetector::new();

    // Real Vite 5/6 output wraps the port digits inside ANSI bold codes!
    let vite_ansi = "  \x1b[32m➜\x1b[39m  \x1b[1mLocal\x1b[22m:   \x1b[36mhttp://localhost:\x1b[1m5173\x1b[22m/\x1b[39m\r\n";
    let found = detector.feed_chunk(vite_ansi);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].port, 5173);
    assert_eq!(found[0].url, "http://127.0.0.1:5173/");

    // Chunk boundary splitting right across the URL host/port
    let first_half = detector.feed_chunk("Ready at http://127.0.0.1:");
    assert!(first_half.is_empty());
    let second_half = detector.feed_chunk("4173/dashboard)\n");
    assert_eq!(second_half.len(), 1);
    assert_eq!(second_half[0].port, 4173);
    assert_eq!(second_half[0].url, "http://127.0.0.1:4173/dashboard");
}

#[test]
fn strip_ansi_escapes_preserves_utf8_vietnamese_and_strips_csi_and_osc() {
    let raw = "\x1b]2;vite-dev\x07\x1b[38;2;10;200;120mXin chào Việt Nam\x1b[0m";
    assert_eq!(strip_ansi_escapes(raw), "Xin chào Việt Nam");
}

#[tokio::test]
async fn probes_live_loopback_listener_without_proc_net_tcp() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();

    let detector = PortDetector::new();
    let log = format!("Local: http://127.0.0.1:{port}/dashboard");
    let active = detector.detect_active_ports(&log, &[], false).await;

    assert_eq!(active.len(), 1);
    assert_eq!(active[0].port, port);
    assert_eq!(active[0].url, format!("http://127.0.0.1:{port}/dashboard"));
    assert!(active[0].verified_listening);

    drop(listener);
}

#[test]
fn pty_manager_captures_stderr_tracks_sessions_and_closes_all() {
    let mgr = PtyManager::new(DEFAULT_RING_BUFFER_BYTES);
    let tmp = tempdir().expect("tmp");

    let mut env = BTreeMap::new();
    if let Ok(path) = std::env::var("PATH") {
        env.insert("PATH".to_string(), path);
    }

    #[cfg(not(unix))]
    {
        let spec = PtySpawnSpec {
            workspace_id: "ws-err".into(),
            title: "stderr-tab".into(),
            program: "cmd.exe".into(),
            args: vec!["/C".into(), "echo stderr_port http://localhost:5174/ 1>&2".into()],
            cwd: tmp.path().to_path_buf(),
            env,
            cols: 80,
            rows: 24,
            helper_binary: std::path::PathBuf::from("unused"),
        };
        let snap = mgr.spawn(spec).expect("spawn");
        assert_eq!(mgr.list_sessions().len(), 1);

        // Wait briefly for child output to pump into ring buffer + PortDetector
        let mut saw = false;
        for _ in 0..40 {
            let hist = mgr.read_history(&snap.pty_id, 4096).expect("hist");
            if String::from_utf8_lossy(&hist).contains("stderr_port") {
                saw = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        assert!(saw, "expected Windows host PTY to capture child stderr");
        let ports = mgr.detected_ports("ws-err");
        assert!(
            ports.iter().any(|p| p.port == 5174),
            "expected stderr dev-server URL to trigger PortDetector, got {ports:?}"
        );

        let latest = mgr.snapshot(&snap.pty_id).expect("snapshot");
        assert_eq!(latest.pty_id, snap.pty_id);

        mgr.close_all();
        assert!(mgr.list_sessions().is_empty());
    }
    #[cfg(unix)]
    {
        let _ = (mgr, tmp, env, PtySpawnSpec::clone);
    }
}
