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
    start_background_with_probe(paths, install_autostart_flag, local_http_get).await
}

async fn start_background_with_probe<F>(
    paths: &AppPaths,
    install_autostart_flag: bool,
    probe: F,
) -> Result<()>
where
    F: Fn(&str, u16, &str, Option<&str>) -> Result<(u16, String)>,
{
    let config = load_or_create_config(paths)?;
    let _ = load_or_create_token(paths)?;
    let _ = Storage::open(&paths.db_path)?;

    if probe(&config.host, config.port, "/api/v1/health", None).is_ok() {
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
        if probe(&config.host, config.port, "/api/v1/health", None).is_ok() {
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
    stop_daemon_with_terminate(paths, uninstall_autostart_flag, autostart::terminate_pid)
}

fn stop_daemon_with_terminate<F>(
    paths: &AppPaths,
    uninstall_autostart_flag: bool,
    mut terminate: F,
) -> Result<()>
where
    F: FnMut(u32) -> Result<bool>,
{
    if uninstall_autostart_flag {
        autostart::uninstall_autostart(paths)?;
        println!("Uninstalled {} autostart service", autostart_label());
        return Ok(());
    }

    let Some(pid) = read_pid_file(&paths.pid_path)? else {
        println!("Time daemon is not running (no PID file found)");
        return Ok(());
    };

    if terminate(pid)? {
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
mod tests;
