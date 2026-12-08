use ac_pty::PortDetector;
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
