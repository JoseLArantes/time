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
mod tests {
    use super::*;
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    use clap::Parser;
    use tempfile::tempdir;

    use crate::storage::{NewSpan, Storage};

    fn test_paths(root: &Path) -> AppPaths {
        AppPaths {
            data_dir: root.to_path_buf(),
            config_path: root.join("config.toml"),
            db_path: root.join("time.db"),
            token_path: root.join("api_token"),
            pid_path: root.join("time.pid"),
            log_path: root.join("time.log"),
            autostart_path: root.join("autostart"),
        }
    }

    fn write_config(paths: &AppPaths, port: u16) {
        paths.ensure_dirs().expect("dirs");
        fs::write(
            &paths.config_path,
            format!("host = \"127.0.0.1\"\nport = {port}\n"),
        )
        .expect("write config");
    }

    fn spawn_http_once(
        status_line: &'static str,
        body: &'static str,
    ) -> (u16, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut request = String::new();
            loop {
                let mut line = String::new();
                let read = reader.read_line(&mut line).expect("read");
                if read == 0 || line == "\r\n" {
                    break;
                }
                request.push_str(&line);
            }
            let response = format!(
                "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("write response");
            request
        });
        (port, handle)
    }

    #[test]
    fn cli_parses_commands_aliases_and_export_options() {
        let cli = Cli::try_parse_from(["time", "status"]).expect("status");
        assert!(cli.data_dir.is_none());
        assert!(matches!(cli.command, Commands::Status));

        let cli = Cli::try_parse_from([
            "time",
            "--data-dir",
            "/tmp/time-cli",
            "export",
            "--format",
            "csv",
            "--from",
            "10",
            "--to",
            "20",
            "--include-afk",
            "--output",
            "/tmp/out.csv",
        ])
        .expect("export");
        assert_eq!(cli.data_dir.as_deref(), Some(Path::new("/tmp/time-cli")));
        match cli.command {
            Commands::Export {
                format,
                from,
                to,
                include_afk,
                output,
            } => {
                assert!(matches!(format, ExportFormat::Csv));
                assert_eq!(from, Some(10));
                assert_eq!(to, Some(20));
                assert!(include_afk);
                assert_eq!(output.as_deref(), Some(Path::new("/tmp/out.csv")));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let cli = Cli::try_parse_from(["time", "export"]).expect("default export");
        match cli.command {
            Commands::Export {
                format,
                from,
                to,
                include_afk,
                output,
            } => {
                assert!(matches!(format, ExportFormat::Json));
                assert_eq!(from, None);
                assert_eq!(to, None);
                assert!(!include_afk);
                assert!(output.is_none());
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let start =
            Cli::try_parse_from(["time", "start", "--install-launchd"]).expect("start alias");
        assert!(matches!(
            start.command,
            Commands::Start {
                install_autostart: true
            }
        ));

        let stop =
            Cli::try_parse_from(["time", "stop", "--uninstall-launchd"]).expect("stop alias");
        assert!(matches!(
            stop.command,
            Commands::Stop {
                uninstall_autostart: true
            }
        ));

        assert!(Cli::try_parse_from(["time", "doctor"]).is_ok());
        assert!(Cli::try_parse_from(["time", "daemon"]).is_ok());
        assert!(Cli::try_parse_from(["time"]).is_err());
        assert!(Cli::try_parse_from(["time", "unknown"]).is_err());
    }

    #[test]
    fn cmd_export_writes_filtered_json_and_csv_files() {
        let dir = tempdir().expect("tmp");
        let paths = test_paths(dir.path());
        paths.ensure_dirs().expect("dirs");
        let storage = Storage::open(&paths.db_path).expect("db");
        storage
            .insert_span(&NewSpan {
                start_ts: 100,
                end_ts: 200,
                bundle_id: Some("com.example.Notes"),
                app_name: "Notes",
                window_title: Some("Daily, Notes"),
                domain: None,
                is_afk: false,
            })
            .expect("active");
        storage
            .insert_span(&NewSpan {
                start_ts: 200,
                end_ts: 300,
                bundle_id: None,
                app_name: "Idle",
                window_title: None,
                domain: None,
                is_afk: true,
            })
            .expect("afk");

        let json_out = dir.path().join("exports").join("spans.json");
        cmd_export(
            &paths,
            ExportFormat::Json,
            Some(100),
            Some(200),
            false,
            Some(&json_out),
        )
        .expect("json export");
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&json_out).expect("read json"))
                .expect("parse json");
        assert_eq!(json.as_array().expect("array").len(), 1);
        assert_eq!(json[0]["app_name"], "Notes");

        let csv_out = dir.path().join("spans.csv");
        cmd_export(&paths, ExportFormat::Csv, None, None, true, Some(&csv_out))
            .expect("csv export");
        let csv = fs::read_to_string(&csv_out).expect("read csv");
        assert!(csv.starts_with("id,start_ts,end_ts,duration_secs,bundle_id,app_name"));
        assert!(csv.contains("\"Daily, Notes\""));
        assert!(csv.contains("Idle"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&csv_out).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        cmd_export(&paths, ExportFormat::Json, None, None, false, None).expect("stdout export");
        cmd_export(&paths, ExportFormat::Csv, None, None, false, None).expect("stdout csv export");
    }

    #[test]
    fn cmd_status_handles_success_and_error_status_codes() {
        let dir = tempdir().expect("tmp");
        let paths = test_paths(dir.path());
        let token = load_or_create_token(&paths).expect("token");

        let (port, handle) = spawn_http_once("200 OK", r#"{"status":"running"}"#);
        write_config(&paths, port);
        cmd_status(&paths).expect("status ok");
        let request = handle.join().expect("server");
        assert!(request.starts_with("GET /api/v1/status HTTP/1.1\r\n"));
        assert!(request.contains(&format!("Authorization: Bearer {token}\r\n")));

        let dir = tempdir().expect("tmp");
        let paths = test_paths(dir.path());
        let (port, handle) = spawn_http_once("500 Internal Server Error", "oops");
        write_config(&paths, port);
        let err = cmd_status(&paths).expect_err("status error");
        assert!(err.to_string().contains("unexpected status code 500"));
        handle.join().expect("server");
    }

    #[test]
    fn cmd_status_reports_unreachable_daemon() {
        let dir = tempdir().expect("tmp");
        let paths = test_paths(dir.path());
        paths.ensure_dirs().expect("dirs");
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        write_config(&paths, port);
        let err = cmd_status(&paths).expect_err("unreachable");
        assert!(err.to_string().contains("Time daemon is not reachable"));
    }

    #[test]
    fn cmd_doctor_prints_diagnostics_for_reachable_and_stopped_states() {
        let dir = tempdir().expect("tmp");
        let paths = test_paths(dir.path());
        paths.ensure_dirs().expect("dirs");
        fs::write(&paths.autostart_path, "placeholder").expect("autostart");

        let (port, handle) = spawn_http_once("200 OK", r#"{"status":"ok"}"#);
        write_config(&paths, port);
        cmd_doctor(&paths).expect("doctor reachable");
        let request = handle.join().expect("server");
        assert!(request.starts_with("GET /api/v1/health HTTP/1.1\r\n"));

        cmd_doctor(&paths).expect("doctor stopped");
    }

    #[tokio::test]
    async fn run_cli_dispatches_export_and_doctor_commands() {
        let dir = tempdir().expect("tmp");
        let paths = test_paths(dir.path());
        paths.ensure_dirs().expect("dirs");
        let out = dir.path().join("cli-export.csv");
        let cli = Cli {
            data_dir: Some(dir.path().to_path_buf()),
            command: Commands::Export {
                format: ExportFormat::Csv,
                from: None,
                to: None,
                include_afk: false,
                output: Some(out.clone()),
            },
        };
        run_cli(cli).await.expect("run_cli export");
        assert!(out.exists());

        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        write_config(&paths, port);
        let cli = Cli {
            data_dir: Some(dir.path().to_path_buf()),
            command: Commands::Doctor,
        };
        run_cli(cli).await.expect("run_cli doctor");
    }

    #[tokio::test]
    async fn run_cli_dispatches_status_and_stop_commands() {
        let dir = tempdir().expect("tmp");
        let paths = test_paths(dir.path());
        let (port, handle) = spawn_http_once("200 OK", r#"{"tracking":true}"#);
        write_config(&paths, port);
        let cli = Cli {
            data_dir: Some(dir.path().to_path_buf()),
            command: Commands::Status,
        };
        run_cli(cli).await.expect("run_cli status");
        handle.join().expect("server");

        let cli = Cli {
            data_dir: Some(dir.path().to_path_buf()),
            command: Commands::Stop {
                uninstall_autostart: false,
            },
        };
        run_cli(cli).await.expect("run_cli stop");
        cli_cleanup(&paths);
    }

    fn cli_cleanup(paths: &AppPaths) {
        assert!(!paths.pid_path.exists());
    }
}
