use std::path::PathBuf;

use super::*;

#[test]
fn parses_http_response_status_and_body() {
    let raw = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"status\":\"ok\"}";
    let (code, body) = parse_http_response(raw).expect("parse");
    assert_eq!(code, 200);
    assert_eq!(body, "{\"status\":\"ok\"}");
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
    assert!(
        unit.contains("ExecStart=\"/usr/local/bin/time\" --data-dir \"/tmp/time-linux\" daemon")
    );
    assert!(unit.contains("WantedBy=default.target"));
}

#[test]
fn read_pid_file_handles_missing_valid_and_invalid_contents() {
    let dir = tempfile::tempdir().expect("tmp");
    let pid_path = dir.path().join("time.pid");
    assert_eq!(read_pid_file(&pid_path).expect("missing"), None);

    fs::write(&pid_path, "4242\n").expect("write");
    assert_eq!(read_pid_file(&pid_path).expect("valid"), Some(4242));

    fs::write(&pid_path, "not-a-pid\n").expect("write invalid");
    assert!(read_pid_file(&pid_path).is_err());
}

#[test]
fn stop_daemon_handles_missing_invalid_and_stale_pid_files() {
    let dir = tempfile::tempdir().expect("tmp");
    let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
    paths.ensure_dirs().expect("dirs");

    stop_daemon_with_terminate(&paths, false, |_| Ok(false)).expect("missing pid");

    fs::write(&paths.pid_path, "garbage\n").expect("write bad pid");
    assert!(stop_daemon_with_terminate(&paths, false, |_| Ok(false)).is_err());
    fs::remove_file(&paths.pid_path).expect("cleanup");

    fs::write(&paths.pid_path, format!("{}\n", u32::MAX)).expect("write stale pid");
    let mut terminated = None;
    stop_daemon_with_terminate(&paths, false, |pid| {
        terminated = Some(pid);
        Ok(false)
    })
    .expect("stale pid");
    assert_eq!(terminated, Some(u32::MAX));
    assert!(!paths.pid_path.exists());
}

#[tokio::test]
async fn start_background_detects_already_running_daemon() {
    let dir = tempfile::tempdir().expect("tmp");
    let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
    paths.ensure_dirs().expect("dirs");

    start_background_with_probe(&paths, false, |host, port, path, token| {
        assert_eq!(host, "127.0.0.1");
        assert_eq!(port, 5600);
        assert_eq!(path, "/api/v1/health");
        assert_eq!(token, None);
        Ok((200, r#"{"status":"ok"}"#.to_string()))
    })
    .await
    .expect("already running");
}

#[tokio::test]
async fn run_daemon_rejects_invalid_bind_address() {
    let dir = tempfile::tempdir().expect("tmp");
    let paths = AppPaths::resolve(Some(dir.path())).expect("paths");
    paths.ensure_dirs().expect("dirs");
    fs::write(&paths.config_path, "host = \"not a host\"\nport = 5600\n").expect("write config");

    let err = run_daemon(&paths).await.expect_err("invalid address");
    assert!(err.to_string().contains("invalid bind address"));
}
