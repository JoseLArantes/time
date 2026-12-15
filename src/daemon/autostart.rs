use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::config::AppPaths;

/// Human-readable name for the OS autostart mechanism.
pub fn autostart_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "LaunchAgent plist"
    } else if cfg!(target_os = "windows") {
        "Windows Startup script"
    } else {
        "systemd user service"
    }
}

/// Renders a macOS launchd LaunchAgent plist for the daemon.
pub fn render_launchd_plist(paths: &AppPaths, exe: &Path) -> String {
    format!(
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
    )
}

/// Renders a Linux systemd user service unit for the daemon.
pub fn render_systemd_unit(paths: &AppPaths, exe: &Path) -> String {
    format!(
        r#"[Unit]
Description=Time local activity tracker daemon
After=graphical-session.target

[Service]
ExecStart="{}" --data-dir "{}" daemon
Restart=on-failure
RestartSec=3

[Install]
WantedBy=default.target
"#,
        exe.display(),
        paths.data_dir.display()
    )
}

/// Installs and enables the OS-specific background autostart service.
pub fn install_autostart(paths: &AppPaths, exe: &Path) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        if let Some(parent) = paths.autostart_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let plist = render_launchd_plist(paths, exe);
        fs::write(&paths.autostart_path, plist)?;

        let uid = current_uid();
        let domain = format!("gui/{uid}");
        let _ = Command::new("launchctl")
            .args(["bootout", &format!("{domain}/com.time.tracker")])
            .status();

        let status = Command::new("launchctl")
            .args(["bootstrap", &domain])
            .arg(&paths.autostart_path)
            .status()
            .context("failed to run launchctl bootstrap")?;

        if !status.success() {
            bail!("launchctl bootstrap failed with exit status {status}");
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(parent) = paths.autostart_path.parent() {
            fs::create_dir_all(parent)?;
        }

        let unit = render_systemd_unit(paths, exe);
        fs::write(&paths.autostart_path, unit)?;

        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .status();

        let status = Command::new("systemctl")
            .args(["--user", "enable", "--now", "time.service"])
            .status()
            .context("failed to run systemctl --user enable --now time.service")?;

        if !status.success() {
            bail!("systemctl enable failed with exit status {status}");
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (paths, exe);
        bail!("Windows autostart installation is not yet implemented");
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (paths, exe);
        bail!("autostart installation is not supported on this operating system");
    }
}

/// Disables and removes the OS-specific background autostart service.
pub fn uninstall_autostart(paths: &AppPaths) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let uid = current_uid();
        let target = format!("gui/{uid}/com.time.tracker");
        let _ = Command::new("launchctl")
            .args(["bootout", &target])
            .status();
        if paths.autostart_path.exists() {
            fs::remove_file(&paths.autostart_path)?;
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "--now", "time.service"])
            .status();
        if paths.autostart_path.exists() {
            fs::remove_file(&paths.autostart_path)?;
        }
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .status();
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        if paths.autostart_path.exists() {
            fs::remove_file(&paths.autostart_path)?;
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = paths;
        bail!("autostart removal is not supported on this operating system");
    }
}

/// Sends a termination signal to a background daemon PID.
pub fn terminate_pid(pid: u32) -> Result<bool> {
    #[cfg(unix)]
    {
        let status = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .context("failed to send SIGTERM")?;
        Ok(status.success())
    }

    #[cfg(windows)]
    {
        let status = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .status()
            .context("failed to run taskkill")?;
        Ok(status.success())
    }
}

#[cfg(target_os = "macos")]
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
