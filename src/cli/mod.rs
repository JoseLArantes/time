use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};

use crate::analytics::spans_to_csv;
use crate::collector::default_watcher;
use crate::config::{load_or_create_config, load_or_create_token, write_secure_file, AppPaths};
use crate::daemon::{autostart_label, local_http_get, run_daemon, start_background, stop_daemon};
use crate::storage::{SpanQuery, Storage};

/// Top-level CLI for Time.
#[derive(Debug, Parser)]
#[command(
    name = "time",
    version,
    about = "Local-first, privacy-by-design time tracker"
)]
pub struct Cli {
    /// Override the data directory (defaults to the OS standard application data directory).
    #[arg(long, global = true, env = "TIME_DATA_DIR")]
    pub data_dir: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Run the background collector and local REST API server in the foreground.
    Daemon,

    /// Start the daemon in the background (or install/enable OS login autostart).
    Start {
        /// Install and enable the OS background autostart service (launchd, systemd, or the Windows Startup folder).
        #[arg(long, alias = "install-launchd")]
        install_autostart: bool,
    },

    /// Stop the running background daemon.
    Stop {
        /// Disable and remove the OS background autostart service.
        #[arg(long, alias = "uninstall-launchd")]
        uninstall_autostart: bool,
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
        Commands::Start { install_autostart } => start_background(&paths, install_autostart).await,
        Commands::Stop {
            uninstall_autostart,
        } => stop_daemon(&paths, uninstall_autostart),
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

fn cmd_status(paths: &AppPaths) -> Result<()> {
    cmd_status_with_probe(paths, local_http_get)
}

fn cmd_status_with_probe<F>(paths: &AppPaths, probe: F) -> Result<()>
where
    F: Fn(&str, u16, &str, Option<&str>) -> Result<(u16, String)>,
{
    let config = load_or_create_config(paths)?;
    let token = load_or_create_token(paths)?;
    let (status_code, body) = probe(&config.host, config.port, "/api/v1/status", Some(&token))
        .context("Time daemon is not reachable; run `time start` first")?;

    if status_code != 200 {
        bail!("unexpected status code {status_code}: {body}");
    }

    let parsed: serde_json::Value = serde_json::from_str(&body)?;
    println!("{}", serde_json::to_string_pretty(&parsed)?);
    Ok(())
}

fn cmd_doctor(paths: &AppPaths) -> Result<()> {
    cmd_doctor_with_probe(paths, local_http_get)
}

fn cmd_doctor_with_probe<F>(paths: &AppPaths, probe: F) -> Result<()>
where
    F: Fn(&str, u16, &str, Option<&str>) -> Result<(u16, String)>,
{
    let config = load_or_create_config(paths)?;
    let _ = load_or_create_token(paths)?;
    let storage = Storage::open(&paths.db_path)?;

    let schema_version = storage.schema_version()?;
    let journal_mode = storage.journal_mode()?;
    let watcher = default_watcher();
    let perms = watcher.check_permissions();
    let api_reachable = probe(&config.host, config.port, "/api/v1/health", None).is_ok();

    println!("Time Doctor");
    println!("-----------");
    println!("Platform:              {}", watcher.platform_name());
    println!("Data directory:        {}", paths.data_dir.display());
    println!("Config file:           {}", paths.config_path.display());
    println!("Token file:            {}", paths.token_path.display());
    println!("Database:              {}", paths.db_path.display());
    println!("SQLite schema version: {schema_version}");
    println!("SQLite journal mode:   {journal_mode}");
    println!(
        "Window title access:   {}",
        if perms.accessibility_granted {
            "granted (window titles enabled)".to_string()
        } else if let Some(hint) = watcher.permission_hint() {
            format!("not granted (degraded to app-level tracking; {hint})")
        } else {
            "not granted (degraded to app-level tracking)".to_string()
        }
    );
    println!(
        "{:<22} {}",
        format!("{}:", autostart_label()),
        if paths.autostart_path.exists() {
            format!("installed ({})", paths.autostart_path.display())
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

#[cfg(test)]
mod tests;
