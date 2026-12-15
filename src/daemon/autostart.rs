use std::fs;
use std::path::Path;
use std::process::Command;

#[cfg(not(windows))]
use anyhow::bail;
use anyhow::{Context, Result};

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

/// Renders a hidden Windows Startup command that launches the daemon.
pub fn render_windows_startup_cmd(exe: &Path, data_dir: &Path) -> String {
    let script = format!(
        "Start-Process -FilePath {exe} -ArgumentList '--data-dir',{data},'daemon' -WindowStyle Hidden",
        exe = ps_single_quote(&exe.display().to_string()),
        data = ps_single_quote(&data_dir.display().to_string()),
    );
    format!(
        "@echo off\r\npowershell.exe -NoProfile -WindowStyle Hidden -EncodedCommand {}\r\n",
        utf16_le_base64(&script)
    )
}

fn ps_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn utf16_le_base64(value: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = value
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    let mut out = String::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | bytes[i + 2] as u32;
        out.push(ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        out.push(ALPHABET[(n & 0x3F) as usize] as char);
        i += 3;
    }
    let rest = bytes.len() - i;
    if rest == 1 {
        let n = (bytes[i] as u32) << 16;
        out.push(ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rest == 2 {
        let n = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8);
        out.push(ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        out.push('=');
    }
    out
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
        if let Some(parent) = paths.autostart_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let cmd = render_windows_startup_cmd(exe, &paths.data_dir);
        fs::write(&paths.autostart_path, cmd)
            .with_context(|| format!("failed to write {}", paths.autostart_path.display()))?;
        Ok(())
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{autostart_label, ps_single_quote, render_windows_startup_cmd, utf16_le_base64};

    #[test]
    fn windows_startup_cmd_hides_the_daemon_and_quotes_paths() {
        let cmd = render_windows_startup_cmd(
            Path::new(r"C:\Program Files\Time\time.exe"),
            Path::new(r"C:\Users\Ada's PC\AppData\Local\time"),
        );
        assert!(cmd.starts_with("@echo off\r\n"));
        assert!(cmd.contains("powershell.exe -NoProfile -WindowStyle Hidden -EncodedCommand "));
        let encoded = cmd
            .lines()
            .nth(1)
            .and_then(|line| line.rsplit(' ').next())
            .expect("encoded command");
        let script = decode_utf16_le_base64(encoded.trim());
        assert!(script.contains(r"'C:\Program Files\Time\time.exe'"));
        assert!(script.contains(r"'C:\Users\Ada''s PC\AppData\Local\time'"));
        assert!(script.contains("'--data-dir'"));
        assert!(script.contains("'daemon'"));
        assert!(script.contains("-WindowStyle Hidden"));
    }

    #[test]
    fn autostart_label_matches_platform() {
        let label = autostart_label();
        if cfg!(target_os = "macos") {
            assert_eq!(label, "LaunchAgent plist");
        } else if cfg!(target_os = "windows") {
            assert_eq!(label, "Windows Startup script");
        } else {
            assert_eq!(label, "systemd user service");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn current_uid_is_a_numeric_string() {
        let uid = super::current_uid();
        assert!(!uid.is_empty());
        assert!(uid.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn helper_quoting_and_base64_cover_padding_paths() {
        assert_eq!(ps_single_quote("plain"), "'plain'");
        assert_eq!(ps_single_quote("Ada's"), "'Ada''s'");
        assert_eq!(ps_single_quote("''"), "''''''");

        // "A" (2 UTF-16LE bytes) exercises the two-byte remainder padding path.
        assert_eq!(utf16_le_base64("A"), "QQA=");
        // "AB" (4 bytes) exercises the one-byte remainder padding path.
        assert_eq!(utf16_le_base64("AB"), "QQBCAA==");
        // "ABC" (6 bytes) fills complete base64 chunks with no padding.
        assert_eq!(utf16_le_base64("ABC"), "QQBCAEMA");
        assert_eq!(utf16_le_base64(""), "");
    }

    fn decode_utf16_le_base64(value: &str) -> String {
        fn val(byte: u8) -> u8 {
            match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => 0,
            }
        }
        let bytes: Vec<u8> = value.bytes().filter(|byte| *byte != b'=').collect();
        let mut raw = Vec::new();
        let mut i = 0;
        while i + 4 <= bytes.len() {
            let n = ((val(bytes[i]) as u32) << 18)
                | ((val(bytes[i + 1]) as u32) << 12)
                | ((val(bytes[i + 2]) as u32) << 6)
                | val(bytes[i + 3]) as u32;
            raw.push((n >> 16) as u8);
            raw.push((n >> 8) as u8);
            raw.push(n as u8);
            i += 4;
        }
        if bytes.len() - i == 2 {
            let n = ((val(bytes[i]) as u32) << 18) | ((val(bytes[i + 1]) as u32) << 12);
            raw.push((n >> 16) as u8);
        } else if bytes.len() - i == 3 {
            let n = ((val(bytes[i]) as u32) << 18)
                | ((val(bytes[i + 1]) as u32) << 12)
                | ((val(bytes[i + 2]) as u32) << 6);
            raw.push((n >> 16) as u8);
            raw.push((n >> 8) as u8);
        }
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        String::from_utf16(&units).expect("utf16 script")
    }
}
