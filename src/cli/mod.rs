use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tracing::{error, info, warn};

use crate::analytics::spans_to_csv;
use crate::api::{build_router, AppState};
use crate::collector::default_watcher;
use crate::config::{load_or_create_config, load_or_create_token, write_secure_file, AppPaths};
use crate::pipeline::{ActivityPipeline, DaemonRuntimeStatus, SharedDaemonStatus};
use crate::storage::{SpanQuery, Storage};

/// Top-level CLI for Time.
#[derive(Debug, Parser)]
#[command(
    name = "time",
    version,
    about = "Local-first, privacy-by-design macOS time tracker"
)]
pub struct Cli {
    /// Override the data directory (defaults to ~/Library/Application Support/time on macOS).
    #[arg(long, global = true, env = "TIME_DATA_DIR")]
    pub data_dir: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Run the background collector and local REST API server in the foreground.
    Daemon,

    /// Start the daemon in the background (or install/load a launchd LaunchAgent).
    Start {
        /// Install and load a macOS launchd LaunchAgent plist for automatic startup.
        #[arg(long)]
        install_launchd: bool,
    },

    /// Stop the running background daemon.
    Stop {
        /// Unload and remove the macOS launchd LaunchAgent plist.
        #[arg(long)]
        uninstall_launchd: bool,
    },

    /// Query the running daemon status over the local REST API.
    Status,

    /// Inspect permissions, SQLite WAL health, file permissions, and API reachability.
    Doctor,

    /// Export recorded activity spans from local SQLite storage.
    Export {
        #[arg(long, value_enum, default_value_t = ExportFormat::Json)]
        format: ExportFormat,

        /// Inclusive start timestamp (Unix epoch seconds).
        #[arg(long)]
        from: Option<i64>,

        /// Inclusive end timestamp (Unix epoch seconds).
        #[arg(long)]
        to: Option<i64>,

        /// Include AFK / screen-locked spans.
        #[arg(long)]
        include_afk: bool,

        /// Write export output to a file instead of stdout.
        #[arg(long)]
        output: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ExportFormat {
    Json,
    Csv,
}

/// Executes the parsed CLI command.
pub async fn run_cli(cli: Cli) -> Result<()> {
    let paths = AppPaths::resolve(cli.data_dir.as_deref())?;

    match cli.command {
        Commands::Daemon => run_daemon(&paths).await,
        Commands::Start { install_launchd } => cmd_start(&paths, install_launchd).await,
        Commands::Stop { uninstall_launchd } => cmd_stop(&paths, uninstall_launchd),
        Commands::Status => cmd_status(&paths),
        Commands::Doctor => cmd_doctor(&paths),
        Commands::Export {
            format,
            from,
            to,
            include_afk,
            output,
        } => cmd_export(&paths, format, from, to, include_afk, output.as_deref()),
    }
}

async fn run_daemon(paths: &AppPaths) -> Result<()> {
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

    // Collector loop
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
                            let is_afk = sample.is_screen_locked || sample.idle_secs >= idle_threshold_secs as f64;
                            let is_locked = sample.is_screen_locked;
                            let ts = sample.timestamp;
                            let app = sample.app_name.clone();

                            if let Err(err) = pipeline.process_sample(sample) {
                                error!(error = %err, "failed to persist activity sample");
                            } else {
                                let mut guard = collector_status.write().await;
                                guard.tracking = true;
                                guard.is_afk = is_afk;
                                guard.is_screen_locked = is_locked;
                                guard.accessibility_granted = perms.accessibility_granted;
                                guard.last_sample_ts = Some(ts);
                                guard.current_app_name = Some(app);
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

async fn cmd_start(paths: &AppPaths, install_launchd: bool) -> Result<()> {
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

    if install_launchd {
        if !cfg!(target_os = "macos") {
            bail!("--install-launchd is only supported on macOS");
        }
        install_and_load_launchd(paths, &exe)?;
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

fn cmd_stop(paths: &AppPaths, uninstall_launchd: bool) -> Result<()> {
    if uninstall_launchd {
        if !cfg!(target_os = "macos") {
            bail!("--uninstall-launchd is only supported on macOS");
        }
        let uid = current_uid();
        let target = format!("gui/{uid}/com.time.tracker");
        let _ = Command::new("launchctl")
            .args(["bootout", &target])
            .status();
        if paths.launchd_plist_path.exists() {
            fs::remove_file(&paths.launchd_plist_path)?;
        }
        println!("Uninstalled launchd agent");
        return Ok(());
    }

    if !paths.pid_path.exists() {
        println!("Time daemon is not running (no PID file found)");
        return Ok(());
    }

    let pid_str = fs::read_to_string(&paths.pid_path)?;
    let pid: u32 = pid_str.trim().parse().context("invalid PID in time.pid")?;

    let status = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .context("failed to send SIGTERM")?;

    if status.success() {
        let _ = fs::remove_file(&paths.pid_path);
        println!("Stopped Time daemon (PID {pid})");
    } else {
        println!("Process {pid} was not running; cleaned up stale PID file");
        let _ = fs::remove_file(&paths.pid_path);
    }

    Ok(())
}

fn cmd_status(paths: &AppPaths) -> Result<()> {
    let config = load_or_create_config(paths)?;
    let token = load_or_create_token(paths)?;
    let (status_code, body) =
        local_http_get(&config.host, config.port, "/api/v1/status", Some(&token))
            .context("Time daemon is not reachable; run `time start` first")?;

    if status_code != 200 {
        bail!("unexpected status code {status_code}: {body}");
    }

    let parsed: serde_json::Value = serde_json::from_str(&body)?;
    println!("{}", serde_json::to_string_pretty(&parsed)?);
    Ok(())
}

fn cmd_doctor(paths: &AppPaths) -> Result<()> {
    let config = load_or_create_config(paths)?;
    let _ = load_or_create_token(paths)?;
    let storage = Storage::open(&paths.db_path)?;

    let schema_version = storage.schema_version()?;
    let journal_mode = storage.journal_mode()?;
    let watcher = default_watcher();
    let perms = watcher.check_permissions();
    let api_reachable = local_http_get(&config.host, config.port, "/api/v1/health", None).is_ok();

    println!("Time Doctor");
    println!("-----------");
    println!("Data directory:        {}", paths.data_dir.display());
    println!("Config file:           {}", paths.config_path.display());
    println!("Token file:            {}", paths.token_path.display());
    println!("Database:              {}", paths.db_path.display());
    println!("SQLite schema version: {schema_version}");
    println!("SQLite journal mode:   {journal_mode}");
    println!(
        "Accessibility access:  {}",
        if perms.accessibility_granted {
            "granted (window titles enabled)"
        } else {
            "not granted (degraded to app-level tracking; grant in System Settings -> Privacy & Security -> Accessibility)"
        }
    );
    println!(
        "LaunchAgent plist:     {}",
        if paths.launchd_plist_path.exists() {
            format!("installed ({})", paths.launchd_plist_path.display())
        } else {
            "not installed".to_string()
        }
    );
    println!(
        "API server:            {} (http://{}:{})",
        if api_reachable {
            "reachable"
        } else {
            "stopped"
        },
        config.host,
        config.port
    );

    Ok(())
}

fn cmd_export(
    paths: &AppPaths,
    format: ExportFormat,
    from: Option<i64>,
    to: Option<i64>,
    include_afk: bool,
    output: Option<&Path>,
) -> Result<()> {
    let storage = Storage::open(&paths.db_path)?;
    let spans = storage.query_spans(&SpanQuery {
        from,
        to,
        include_afk,
        limit: None,
        offset: None,
        descending: false,
    })?;

    let rendered = match format {
        ExportFormat::Json => serde_json::to_string_pretty(&spans)?,
        ExportFormat::Csv => spans_to_csv(&spans),
    };

    if let Some(out_path) = output {
        write_secure_file(out_path, rendered.as_bytes())?;
        println!("Exported {} spans to {}", spans.len(), out_path.display());
    } else {
        println!("{rendered}");
    }

    Ok(())
}

fn install_and_load_launchd(paths: &AppPaths, exe: &Path) -> Result<()> {
    if let Some(parent) = paths.launchd_plist_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>com.time.tracker</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
        <string>--data-dir</string>
        <string>{}</string>
        <string>daemon</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>StandardOutPath</key>
    <string>{}</string>
    <key>StandardErrorPath</key>
    <string>{}</string>
</dict>
</plist>
"#,
        exe.display(),
        paths.data_dir.display(),
        paths.log_path.display(),
        paths.log_path.display()
    );

    fs::write(&paths.launchd_plist_path, plist)?;

    let uid = current_uid();
    let domain = format!("gui/{uid}");
    let _ = Command::new("launchctl")
        .args(["bootout", &format!("{domain}/com.time.tracker")])
        .status();

    let status = Command::new("launchctl")
        .args(["bootstrap", &domain])
        .arg(&paths.launchd_plist_path)
        .status()
        .context("failed to run launchctl bootstrap")?;

    if !status.success() {
        bail!("launchctl bootstrap failed with exit status {status}");
    }
    Ok(())
}

fn current_uid() -> String {
    Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "501".to_string())
}

fn local_http_get(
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
