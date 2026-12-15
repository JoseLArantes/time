use std::fs;

use anyhow::bail;
use clap::Parser;
use tempfile::tempdir;

use super::*;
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

    let start = Cli::try_parse_from(["time", "start", "--install-launchd"]).expect("start alias");
    assert!(matches!(
        start.command,
        Commands::Start {
            install_autostart: true
        }
    ));

    let stop = Cli::try_parse_from(["time", "stop", "--uninstall-launchd"]).expect("stop alias");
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
    cmd_export(&paths, ExportFormat::Csv, None, None, true, Some(&csv_out)).expect("csv export");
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
}

#[test]
fn cmd_status_handles_success_error_and_unreachable_states() {
    let dir = tempdir().expect("tmp");
    let paths = test_paths(dir.path());
    let expected_token = load_or_create_token(&paths).expect("token");

    cmd_status_with_probe(&paths, |host, port, path, token| {
        assert_eq!(host, "127.0.0.1");
        assert_eq!(port, 5600);
        assert_eq!(path, "/api/v1/status");
        assert_eq!(token, Some(expected_token.as_str()));
        Ok((200, r#"{"status":"running"}"#.to_string()))
    })
    .expect("status ok");

    let err = cmd_status_with_probe(&paths, |_, _, _, _| Ok((500, "oops".to_string())))
        .expect_err("status error");
    assert!(err.to_string().contains("unexpected status code 500"));

    let err = cmd_status_with_probe(&paths, |_, _, _, _| bail!("connection refused"))
        .expect_err("unreachable");
    assert!(err.to_string().contains("Time daemon is not reachable"));
}

#[test]
fn cmd_doctor_prints_diagnostics_for_reachable_and_stopped_states() {
    let dir = tempdir().expect("tmp");
    let paths = test_paths(dir.path());
    paths.ensure_dirs().expect("dirs");
    fs::write(&paths.autostart_path, "placeholder").expect("autostart");

    cmd_doctor_with_probe(&paths, |_, _, path, token| {
        assert_eq!(path, "/api/v1/health");
        assert_eq!(token, None);
        Ok((200, r#"{"status":"ok"}"#.to_string()))
    })
    .expect("doctor reachable");

    cmd_doctor_with_probe(&paths, |_, _, _, _| bail!("stopped")).expect("doctor stopped");
}

#[tokio::test]
async fn run_cli_dispatches_export_and_stop_commands() {
    let dir = tempdir().expect("tmp");
    let out = dir.path().join("cli-export.csv");
    run_cli(Cli {
        data_dir: Some(dir.path().to_path_buf()),
        command: Commands::Export {
            format: ExportFormat::Csv,
            from: None,
            to: None,
            include_afk: false,
            output: Some(out.clone()),
        },
    })
    .await
    .expect("run_cli export");
    assert!(out.exists());

    run_cli(Cli {
        data_dir: Some(dir.path().to_path_buf()),
        command: Commands::Stop {
            uninstall_autostart: false,
        },
    })
    .await
    .expect("run_cli stop");
}
