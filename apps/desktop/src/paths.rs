use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Directory that holds the SQLite database and `api_token`.
///
/// Windows uses `%LOCALAPPDATA%\time`. Other systems use `$XDG_DATA_HOME/time`,
/// or `~/.local/share/time`.
pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return windows_data_dir(Path::new(&local));
        }
        return PathBuf::from("time");
    }
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(home).join("time");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local/share/time");
        }
        PathBuf::from(".local/share/time")
    }
}

pub fn windows_data_dir(local_app_data: &Path) -> PathBuf {
    local_app_data.join("time")
}

pub fn token_path() -> PathBuf {
    data_dir().join("api_token")
}

pub fn read_token() -> Option<String> {
    let raw = fs::read_to_string(token_path()).ok()?;
    let token = raw.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

pub fn daemon_file_name() -> &'static str {
    if cfg!(windows) {
        "time.exe"
    } else {
        "time"
    }
}

/// Prefer a `time` / `time.exe` binary next to this app, then the name on `PATH`.
pub fn locate_daemon(current_exe: &Path) -> PathBuf {
    if let Some(dir) = current_exe.parent() {
        let sibling = dir.join(daemon_file_name());
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from(daemon_file_name())
}

pub fn daemon_command(exe: &Path, data_dir: &Path) -> Command {
    let mut command = Command::new(exe);
    command
        .arg("--data-dir")
        .arg(data_dir)
        .arg("daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_console(&mut command);
    command
}

fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

pub fn autostart_dir() -> PathBuf {
    #[cfg(windows)]
    {
        return windows_startup_dir();
    }
    #[cfg(not(windows))]
    {
        if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(config).join("autostart");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config/autostart");
        }
        PathBuf::from(".config/autostart")
    }
}

/// Startup folder command for this Control Plane. The daemon keeps its own `Time.cmd`.
pub fn app_autostart_file_name() -> &'static str {
    if cfg!(windows) {
        "TimeDesktop.cmd"
    } else {
        "time.desktop"
    }
}

pub fn autostart_path() -> PathBuf {
    autostart_dir().join(app_autostart_file_name())
}

pub fn windows_startup_dir_from(app_data: &Path) -> PathBuf {
    app_data
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Startup")
}

#[cfg(windows)]
fn windows_startup_dir() -> PathBuf {
    if let Some(app_data) = std::env::var_os("APPDATA") {
        return windows_startup_dir_from(Path::new(&app_data));
    }
    PathBuf::from("Startup")
}

pub fn daemon_autostart_path() -> PathBuf {
    #[cfg(windows)]
    {
        windows_startup_dir().join("Time.cmd")
    }
    #[cfg(target_os = "linux")]
    {
        let config = if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
            PathBuf::from(config)
        } else if let Some(home) = std::env::var_os("HOME") {
            PathBuf::from(home).join(".config")
        } else {
            PathBuf::from(".config")
        };
        config.join("systemd").join("user").join("time.service")
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        PathBuf::from("time-autostart")
    }
}

pub fn autostart_desktop(exec: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Time\nComment=Time tracker\nExec={exec}\nX-GNOME-Autostart-enabled=true\n"
    )
}

/// Same Startup `.cmd` shape the previous Windows app used for `TimeApp.cmd`.
pub fn windows_app_startup_cmd(exe: &str) -> String {
    let quoted = exe.replace('"', "\"\"");
    format!("@echo off\r\nstart \"\" \"{quoted}\"\r\n")
}

pub fn set_app_autostart(enabled: bool, exec: &Path) -> std::io::Result<()> {
    let path = autostart_path();
    if !enabled {
        if path.exists() {
            fs::remove_file(path)?;
        }
        return Ok(());
    }
    let body = if cfg!(windows) {
        windows_app_startup_cmd(&exec.display().to_string())
    } else {
        autostart_desktop(&exec.display().to_string())
    };
    write_private(&path, body.as_bytes())
}

pub fn app_autostart_enabled() -> bool {
    autostart_path().is_file()
}

pub fn daemon_autostart_enabled() -> bool {
    #[cfg(target_os = "linux")]
    {
        return Command::new("systemctl")
            .args(["--user", "is-enabled", "time.service"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
    }
    #[cfg(not(target_os = "linux"))]
    {
        daemon_autostart_path().is_file()
    }
}

/// Writes `bytes` and, on Unix, restricts the new file to `0600`.
/// A directory this function creates is `0700`.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let created = !parent.exists();
            fs::create_dir_all(parent)?;
            if created {
                set_dir_mode_0700(parent)?;
            }
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(bytes)?;
    }
    #[cfg(not(unix))]
    {
        fs::write(path, bytes)?;
    }
    Ok(())
}

fn set_dir_mode_0700(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daemon_command_passes_data_dir_and_hides_stdio() {
        let command = daemon_command(Path::new("/usr/bin/time"), Path::new("/tmp/time-data"));
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec![
                "--data-dir".to_string(),
                "/tmp/time-data".to_string(),
                "daemon".to_string(),
            ]
        );
        assert_eq!(command.get_program(), "/usr/bin/time");
    }

    #[test]
    fn autostart_desktop_names_the_executable() {
        let text = autostart_desktop("/usr/bin/time-desktop");
        assert!(text.contains("Exec=/usr/bin/time-desktop"));
        assert!(text.contains("Type=Application"));
    }

    #[test]
    fn locate_daemon_falls_back_to_the_platform_file_name() {
        let exe = locate_daemon(Path::new("/definitely/missing/time-desktop"));
        assert_eq!(exe, PathBuf::from(daemon_file_name()));
    }

    #[test]
    fn windows_data_dir_is_local_app_data_time() {
        assert_eq!(
            windows_data_dir(Path::new("/tmp/LocalAppData")),
            PathBuf::from("/tmp/LocalAppData/time")
        );
    }

    #[test]
    fn windows_startup_cmd_quotes_the_executable() {
        let text = windows_app_startup_cmd(r"C:\Program Files\Time\time-desktop.exe");
        assert!(text.starts_with("@echo off\r\n"));
        assert!(text.contains("start \"\" \"C:\\Program Files\\Time\\time-desktop.exe\"\r\n"));
    }

    #[test]
    fn windows_startup_folder_holds_the_desktop_cmd() {
        let dir = windows_startup_dir_from(Path::new("/tmp/AppData/Roaming"));
        assert_eq!(
            dir.join("TimeDesktop.cmd"),
            PathBuf::from("/tmp/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup/TimeDesktop.cmd")
        );
    }

    #[test]
    fn daemon_file_name_is_time_exe_only_on_windows() {
        if cfg!(windows) {
            assert_eq!(daemon_file_name(), "time.exe");
            assert_eq!(app_autostart_file_name(), "TimeDesktop.cmd");
        } else {
            assert_eq!(daemon_file_name(), "time");
            assert_eq!(app_autostart_file_name(), "time.desktop");
        }
    }
}
