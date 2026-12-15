pub mod autostart;

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tracing::{error, info, warn};

use crate::api::{build_router, AppState};
use crate::collector::default_watcher;
use crate::config::{load_or_create_config, load_or_create_token, write_secure_file, AppPaths};
use crate::pipeline::{ActivityPipeline, DaemonRuntimeStatus, SharedDaemonStatus};
use crate::storage::Storage;

pub use autostart::{autostart_label, render_launchd_plist, render_systemd_unit};

/// Runs the foreground activity collector and local HTTP server until shutdown signal.
pub async fn run_daemon(paths: &AppPaths) -> Result<()> {
    let config = load_or_create_config(paths)?;
    let token = load_or_create_token(paths)?;
    let storage = Storage::open(&paths.db_path)?;

    let pid = std::process::id();
    write_secure_file(&paths.pid_path, format!("{pid}\n").as_bytes())?;

    let addr: SocketAddr = format!("{}:{}", config.host, config.port)
        .parse()
        .with_context(|| format!("invalid bind address {}:{}", config.host, config.port))?;

    let watcher = default_watcher();
    let initial_perms = watcher.check_permissions();

    let status: SharedDaemonStatus = Arc::new(RwLock::new(DaemonRuntimeStatus {
        tracking: true,
        is_afk: false,
        is_screen_locked: false,
        accessibility_granted: initial_perms.accessibility_granted,
        last_sample_ts: None,
        current_app_name: None,
    }));

    let state = AppState {
        storage: storage.clone(),
        status: status.clone(),
        api_token: token,
        started_at: chrono::Utc::now().timestamp(),
    };

    let router = build_router(state, &config.allowed_origins);
    let listener = TcpListener::bind(addr)
        .await
        .with_context(|| format!("failed to bind API server on {addr}"))?;

    info!(%addr, "Time daemon started");

    let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(false);

    let collector_status = status.clone();
    let heartbeat_secs = config.heartbeat_interval_secs;
    let idle_threshold_secs = config.idle_threshold_secs;
    let max_merge_gap_secs = config.max_merge_gap_secs;
    let collector_handle = tokio::spawn(async move {
        let mut pipeline = ActivityPipeline::new(storage, idle_threshold_secs, max_merge_gap_secs);
        let mut interval = tokio::time::interval(Duration::from_secs(heartbeat_secs));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                _ = interval.tick() => {
                    let perms = watcher.check_permissions();
                    match watcher.sample() {
                        Ok(sample) => {
                            match pipeline.process_sample(sample) {
                                Ok(outcome) => {
                                    let mut guard = collector_status.write().await;
                                    guard.tracking = true;
                                    guard.is_afk = outcome.is_afk;
                                    guard.is_screen_locked = outcome.is_screen_locked;
                                    guard.accessibility_granted = perms.accessibility_granted;
                                    guard.last_sample_ts = Some(outcome.timestamp);
                                    guard.current_app_name = Some(outcome.app_name);
                                }
                                Err(err) => {
                                    error!(error = %err, "failed to persist activity sample");
                                }
                            }
                        }
                        Err(err) => {
                            warn!(error = %err, "activity sample failed");
                            let mut guard = collector_status.write().await;
                            guard.accessibility_granted = perms.accessibility_granted;
                        }
                    }
                }
                _ = shutdown_rx.changed() => {
                    pipeline.flush();
                    break;
                }
            }
        }
    });

    let server_shutdown = shutdown_tx.clone();
    let server = axum::serve(listener, router).with_graceful_shutdown(async move {
        wait_for_shutdown_signal().await;
        let _ = server_shutdown.send(true);
    });

    let serve_result = server.await;
    let _ = shutdown_tx.send(true);
    let _ = collector_handle.await;

    if paths.pid_path.exists() {
        let _ = fs::remove_file(&paths.pid_path);
    }

    serve_result.context("HTTP server exited with error")?;
    info!("Time daemon stopped cleanly");
    Ok(())
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Starts the daemon in the background (or installs/enables an OS autostart service).
pub async fn start_background(paths: &AppPaths, install_autostart_flag: bool) -> Result<()> {
    let config = load_or_create_config(paths)?;
    let _ = load_or_create_token(paths)?;
    let _ = Storage::open(&paths.db_path)?;

    if local_http_get(&config.host, config.port, "/api/v1/health", None).is_ok() {
        println!(
            "Time daemon is already running at http://{}:{}",
            config.host, config.port
        );
        return Ok(());
    }

    let exe = std::env::current_exe().context("failed to locate current executable")?;

    if install_autostart_flag {
        autostart::install_autostart(paths, &exe)?;
    } else {
        let log_file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&paths.log_path)
            .with_context(|| format!("failed to open log file {}", paths.log_path.display()))?;
        let log_err = log_file.try_clone()?;

        Command::new(&exe)
            .arg("--data-dir")
            .arg(&paths.data_dir)
            .arg("daemon")
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_file))
            .stderr(Stdio::from(log_err))
            .spawn()
            .context("failed to spawn background daemon")?;
    }

    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(150)).await;
        if local_http_get(&config.host, config.port, "/api/v1/health", None).is_ok() {
            println!(
                "Time daemon started on http://{}:{}",
                config.host, config.port
            );
            return Ok(());
        }
    }

    bail!(
        "daemon did not become healthy in time; inspect {}",
        paths.log_path.display()
    );
}

/// Stops the running background daemon (or disables/removes the OS autostart service).
pub fn stop_daemon(paths: &AppPaths, uninstall_autostart_flag: bool) -> Result<()> {
    if uninstall_autostart_flag {
        autostart::uninstall_autostart(paths)?;
        println!("Uninstalled {} autostart service", autostart_label());
        return Ok(());
    }

    let Some(pid) = read_pid_file(&paths.pid_path)? else {
        println!("Time daemon is not running (no PID file found)");
        return Ok(());
    };

    if autostart::terminate_pid(pid)? {
        let _ = fs::remove_file(&paths.pid_path);
        println!("Stopped Time daemon (PID {pid})");
    } else {
        println!("Process {pid} was not running; cleaned up stale PID file");
        let _ = fs::remove_file(&paths.pid_path);
    }

    Ok(())
}

/// Reads and parses the daemon PID file if it exists.
pub fn read_pid_file(pid_path: &Path) -> Result<Option<u32>> {
    if !pid_path.exists() {
        return Ok(None);
    }
    let pid_str = fs::read_to_string(pid_path)?;
    let pid: u32 = pid_str.trim().parse().context("invalid PID in time.pid")?;
    Ok(Some(pid))
}

/// Performs a lightweight local HTTP/1.1 GET probe against the daemon.
pub fn local_http_get(
    host: &str,
    port: u16,
    path: &str,
    bearer_token: Option<&str>,
) -> Result<(u16, String)> {
    let mut stream = TcpStream::connect((host, port))
        .with_context(|| format!("failed to connect to {host}:{port}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;

    let mut req = format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n");
    if let Some(tok) = bearer_token {
        req.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    req.push_str("\r\n");

    stream.write_all(req.as_bytes())?;

    let mut raw = String::new();
    stream.read_to_string(&mut raw)?;

    parse_http_response(&raw)
}

/// Parses a raw HTTP/1.1 response into `(status_code, body)`.
pub fn parse_http_response(raw: &str) -> Result<(u16, String)> {
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .context("malformed HTTP response")?;
    let status_line = head.lines().next().context("missing HTTP status line")?;
    let code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .context("invalid HTTP status code")?;

    Ok((code, body.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parses_http_response_status_and_body() {
        let raw = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"status\":\"ok\"}";
        let (code, body) = parse_http_response(raw).expect("parse");
        assert_eq!(code, 200);
        assert_eq!(body, "{\"status\":\"ok\"}");
        assert!(parse_http_response("invalid").is_err());
    }

    #[test]
    fn renders_launchd_plist_with_expected_paths() {
        let dir = PathBuf::from("/tmp/time-test");
        let paths = AppPaths::resolve(Some(&dir)).expect("paths");
        let exe = PathBuf::from("/Applications/Time.app/Contents/MacOS/time");
        let plist = render_launchd_plist(&paths, &exe);
        assert!(plist.contains("<string>com.time.tracker</string>"));
        assert!(plist.contains("<string>/Applications/Time.app/Contents/MacOS/time</string>"));
        assert!(plist.contains("<string>/tmp/time-test</string>"));
    }

    #[test]
    fn renders_systemd_unit_with_expected_paths() {
        let dir = PathBuf::from("/tmp/time-linux");
        let paths = AppPaths::resolve(Some(&dir)).expect("paths");
        let exe = PathBuf::from("/usr/local/bin/time");
        let unit = render_systemd_unit(&paths, &exe);
        assert!(unit
            .contains("ExecStart=\"/usr/local/bin/time\" --data-dir \"/tmp/time-linux\" daemon"));
        assert!(unit.contains("WantedBy=default.target"));
    }

    #[test]
    fn read_pid_file_handles_missing_and_valid_pid() {
        let dir = tempfile::tempdir().expect("tmp");
        let pid_path = dir.path().join("time.pid");
        assert_eq!(read_pid_file(&pid_path).expect("missing"), None);
        fs::write(&pid_path, "4242\n").expect("write");
        assert_eq!(read_pid_file(&pid_path).expect("valid"), Some(4242));
    }

    #[test]
    fn parse_http_response_rejects_malformed_responses() {
        assert!(parse_http_response("").is_err());
        assert!(parse_http_response("HTTP/1.1 200 OK\r\n").is_err());
        assert!(parse_http_response("\r\n\r\nbody").is_err());
        assert!(parse_http_response("HTTP/1.1 OK\r\n\r\n").is_err());
        assert!(parse_http_response("HTTP/1.1 999999\r\n\r\n").is_err());
    }

    #[test]
    fn read_pid_file_rejects_invalid_contents() {
        let dir = tempfile::tempdir().expect("tmp");
        let pid_path = dir.path().join("time.pid");
        fs::write(&pid_path, "not-a-pid\n").expect("write");
        assert!(read_pid_file(&pid_path).is_err());
    }

    #[test]
    fn local_http_get_sends_request_and_parses_response() {
        use std::io::{BufRead, BufReader};
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().expect("accept");
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut request = String::new();
                loop {
                    let mut line = String::new();
                    let read = reader.read_line(&mut line).expect("read line");
                    if read == 0 || line == "\r\n" {
                        break;
                    }
                    request.push_str(&line);
                }
                requests.push(request);
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                    .expect("write response");
            }
            requests
        });

        let (code, body) = local_http_get(
            "127.0.0.1",
            addr.port(),
            "/api/v1/status",
            Some("secret-token"),
        )
        .expect("authenticated get");
        assert_eq!(code, 200);
        assert_eq!(body, "ok");

        let (code, body) =
            local_http_get("127.0.0.1", addr.port(), "/api/v1/health", None).expect("plain get");
        assert_eq!(code, 200);
        assert_eq!(body, "ok");

        let requests = handle.join().expect("server thread");
        assert!(requests[0].starts_with("GET /api/v1/status HTTP/1.1\r\n"));
        assert!(requests[0].contains("Host: 127.0.0.1:"));
        assert!(requests[0].contains("Connection: close\r\n"));
        assert!(requests[0].contains("Authorization: Bearer secret-token\r\n"));
        assert!(requests[1].starts_with("GET /api/v1/health HTTP/1.1\r\n"));
        assert!(!requests[1].contains("Authorization:"));
    }

    #[test]
    fn stop_daemon_handles_missing_invalid_and_stale_pid_files() {
        let dir = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
        paths.ensure_dirs().expect("dirs");

        stop_daemon(&paths, false).expect("missing pid");

        fs::write(&paths.pid_path, "garbage\n").expect("write bad pid");
        assert!(stop_daemon(&paths, false).is_err());
        fs::remove_file(&paths.pid_path).expect("cleanup");

        #[cfg(unix)]
        {
            fs::write(&paths.pid_path, format!("{}\n", u32::MAX)).expect("write stale pid");
            stop_daemon(&paths, false).expect("stale pid");
            assert!(!paths.pid_path.exists());
        }
    }

    #[tokio::test]
    async fn start_background_detects_already_running_daemon() {
        use std::io::{Read, Write};
        let dir = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
        paths.ensure_dirs().expect("dirs");
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        fs::write(
            &paths.config_path,
            format!("host = \"127.0.0.1\"\nport = {port}\n"),
        )
        .expect("write config");

        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut buf = [0u8; 512];
            let _ = stream.read(&mut buf);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\r\n{\"status\":\"ok\"}")
                .expect("write response");
        });

        start_background(&paths, false)
            .await
            .expect("already running");
        handle.join().expect("server thread");
    }

    #[tokio::test]
    async fn run_daemon_rejects_invalid_bind_address() {
        let dir = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
        paths.ensure_dirs().expect("dirs");
        fs::write(&paths.config_path, "host = \"not a host\"\nport = 5600\n")
            .expect("write config");

        let err = run_daemon(&paths).await.expect_err("invalid address");
        assert!(err.to_string().contains("invalid bind address"));
    }
}
