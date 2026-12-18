//! `androidcode-cored` standalone daemon CLI supporting `--socket <path>`, `--tcp <addr>`,
//! and `--data-dir <path>`.

use std::path::PathBuf;

use ac_backend::AndroidRuntimePaths;
use ac_daemon::CoreDaemon;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

struct CliArgs {
    socket: Option<PathBuf>,
    tcp: Option<String>,
    data_dir: PathBuf,
    app_id: String,
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = std::env::args().skip(1);
    let mut socket = None;
    let mut tcp = None;
    let mut data_dir = None;
    let mut app_id: Option<String> = std::env::var("ANDROIDCODE_APP_ID").ok();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--socket" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--socket requires a path argument".to_string())?;
                socket = Some(PathBuf::from(v));
            }
            "--tcp" => {
                let v = args.next().ok_or_else(|| {
                    "--tcp requires a host:port address (e.g. 127.0.0.1:7420)".to_string()
                })?;
                tcp = Some(v);
            }
            "--data-dir" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--data-dir requires a directory path".to_string())?;
                data_dir = Some(PathBuf::from(v));
            }
            "--app-id" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--app-id requires a package applicationId".to_string())?;
                app_id = Some(v);
            }
            "--version" | "-V" => {
                println!("androidcode-cored {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!(
                    "androidcode-cored {}\n\nUSAGE:\n  androidcode-cored [--data-dir <path>] [--socket <path>] [--tcp <addr>]\n\nOPTIONS:\n  --data-dir <path>  Root data directory (default: ./androidcode-data)\n  --socket <path>    Unix domain socket path (Unix/Android)\n  --tcp <addr>       Loopback TCP bind address (e.g. 127.0.0.1:7420)\n  -h, --help         Show help\n  -V, --version      Show version",
                    env!("CARGO_PKG_VERSION")
                );
                std::process::exit(0);
            }
            other => {
                return Err(format!("unknown argument '{other}' (use --help)"));
            }
        }
    }

    let data_dir = data_dir.unwrap_or_else(|| PathBuf::from("androidcode-data"));
    let app_id = app_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "dev.androidcode.app.sideload".to_string());
    if socket.is_none() && tcp.is_none() {
        tcp = Some("127.0.0.1:7420".to_string());
    }

    Ok(CliArgs {
        socket,
        tcp,
        data_dir,
        app_id,
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let cli = match parse_args() {
        Ok(c) => c,
        Err(msg) => {
            eprintln!("error: {msg}");
            std::process::exit(2);
        }
    };

    let paths = AndroidRuntimePaths {
        app_id: cli.app_id,
        files_dir: cli.data_dir.join("files"),
        cache_dir: cli.data_dir.join("cache"),
        native_lib_dir: cli.data_dir.join("lib"),
    };

    let daemon = CoreDaemon::new(paths)?;
    let shutdown = CancellationToken::new();

    let sig_cancel = shutdown.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            tracing::info!("Received Ctrl-C, shutting down androidcode-cored...");
            sig_cancel.cancel();
        }
    });

    if let Some(ref tcp_addr) = cli.tcp {
        let listener = TcpListener::bind(tcp_addr).await?;
        let bound = listener.local_addr()?;
        tracing::info!("androidcode-cored listening on tcp://{bound}");
        daemon.clone().serve_tcp(listener, shutdown.clone()).await?;
    } else if let Some(ref sock_path) = cli.socket {
        #[cfg(unix)]
        {
            tracing::info!(
                "androidcode-cored listening on unix://{}",
                sock_path.display()
            );
            daemon
                .clone()
                .serve_unix(sock_path, shutdown.clone())
                .await?;
        }
        #[cfg(not(unix))]
        {
            let _ = sock_path;
            anyhow::bail!("--socket Unix domain sockets are only supported on Unix/Android; use --tcp on Windows");
        }
    }

    daemon.shutdown_sessions().await;
    Ok(())
}
