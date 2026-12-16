use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `$XDG_DATA_HOME/time`, or `~/.local/share/time`.
pub fn data_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(home).join("time");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/time");
    }
    PathBuf::from(".local/share/time")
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

/// Prefer a `time` binary next to this app, then `time` on `PATH`.
pub fn locate_daemon(current_exe: &Path) -> PathBuf {
    if let Some(dir) = current_exe.parent() {
        let sibling = dir.join("time");
        if sibling.is_file() {
            return sibling;
        }
    }
    PathBuf::from("time")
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
    command
}

pub fn autostart_dir() -> PathBuf {
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(config).join("autostart");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".config/autostart");
    }
    PathBuf::from(".config/autostart")
}

pub fn autostart_path() -> PathBuf {
    autostart_dir().join("time.desktop")
}

pub fn autostart_desktop(exec: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Time\nComment=Time tracker\nExec={exec}\nX-GNOME-Autostart-enabled=true\n"
    )
}

pub fn set_app_autostart(enabled: bool, exec: &Path) -> std::io::Result<()> {
    let path = autostart_path();
    if !enabled {
        if path.exists() {
            fs::remove_file(path)?;
        }
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, autostart_desktop(&exec.display().to_string()))
}

pub fn app_autostart_enabled() -> bool {
    autostart_path().is_file()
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
        let text = autostart_desktop("/usr/bin/time-linux");
        assert!(text.contains("Exec=/usr/bin/time-linux"));
        assert!(text.contains("Type=Application"));
    }

    #[test]
    fn locate_daemon_falls_back_to_path_name() {
        let exe = locate_daemon(Path::new("/definitely/missing/time-linux"));
        assert_eq!(exe, PathBuf::from("time"));
    }
}
