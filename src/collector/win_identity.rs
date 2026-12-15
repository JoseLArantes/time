/// File name from a Windows or POSIX path. Empty paths become `"Unknown"`.
pub fn exe_file_name(path: &str) -> String {
    let trimmed = path.trim().trim_end_matches(['\\', '/']);
    let name = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
    if name.is_empty() {
        "Unknown".to_string()
    } else {
        name.to_string()
    }
}

/// `ApplicationFrameHost.exe` is the window host for UWP and packaged apps.
pub fn is_frame_host(exe_file: &str) -> bool {
    exe_file.eq_ignore_ascii_case("ApplicationFrameHost.exe")
}

/// Lock-screen processes that should count as a locked session when session flags are unavailable.
pub fn is_lock_screen_process(exe_file: &str) -> bool {
    exe_file.eq_ignore_ascii_case("LockApp.exe") || exe_file.eq_ignore_ascii_case("LogonUI.exe")
}

/// Milliseconds since last input, including a `GetTickCount` wrap.
pub fn idle_seconds(last_input_tick: u32, now_tick: u32) -> f64 {
    now_tick.wrapping_sub(last_input_tick) as f64 / 1000.0
}

/// Interprets `WTSINFOEX_LEVEL1.SessionFlags`.
///
/// `0` is `WTS_SESSIONSTATE_LOCK`, `1` is `WTS_SESSIONSTATE_UNLOCK`.
/// Any other value, including `WTS_SESSIONSTATE_UNKNOWN`, is not a lock answer.
pub fn session_is_locked(flags: i32) -> Option<bool> {
    match flags as u32 {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

/// Friendly app name: version-resource ProductName, otherwise the exe stem.
pub fn app_display_name(product_name: Option<&str>, exe_file: &str) -> String {
    if let Some(name) = product_name.map(str::trim).filter(|name| !name.is_empty()) {
        return name.to_string();
    }
    let stem = exe_file
        .rsplit_once('.')
        .filter(|(_, ext)| ext.eq_ignore_ascii_case("exe"))
        .map(|(stem, _)| stem)
        .unwrap_or(exe_file)
        .trim();
    if stem.is_empty() {
        "Unknown".to_string()
    } else {
        stem.to_string()
    }
}

/// Stable identity stored in `bundle_id`: AppUserModelID when present, otherwise the exe file name.
pub fn bundle_identity(aumid: Option<&str>, exe_file: &str) -> Option<String> {
    if let Some(id) = aumid.map(str::trim).filter(|id| !id.is_empty()) {
        return Some(id.to_string());
    }
    if exe_file.is_empty() || exe_file.eq_ignore_ascii_case("unknown") {
        None
    } else {
        Some(exe_file.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_file_name_reads_windows_and_posix_paths() {
        assert_eq!(exe_file_name(r"C:\Program Files\App\Code.exe"), "Code.exe");
        assert_eq!(exe_file_name("/usr/bin/time"), "time");
        assert_eq!(exe_file_name(r"C:\App\"), "App");
        assert_eq!(exe_file_name("   "), "Unknown");
    }

    #[test]
    fn frame_host_and_lock_screen_match_case_insensitively() {
        assert!(is_frame_host("applicationframehost.exe"));
        assert!(!is_frame_host("Code.exe"));
        assert!(is_lock_screen_process("LockApp.exe"));
        assert!(is_lock_screen_process("logonui.EXE"));
        assert!(!is_lock_screen_process("explorer.exe"));
    }

    #[test]
    fn idle_seconds_handles_tick_wrap() {
        assert!((idle_seconds(1_000, 4_000) - 3.0).abs() < f64::EPSILON);
        let wrapped = idle_seconds(u32::MAX - 500, 500);
        assert!((wrapped - 1.001).abs() < 0.0001);
    }

    #[test]
    fn session_flags_map_lock_and_unlock() {
        assert_eq!(session_is_locked(0), Some(true));
        assert_eq!(session_is_locked(1), Some(false));
        assert_eq!(session_is_locked(-1), None);
    }

    #[test]
    fn display_name_and_bundle_prefer_stable_identity() {
        assert_eq!(
            app_display_name(Some("  Visual Studio Code "), "Code.exe"),
            "Visual Studio Code"
        );
        assert_eq!(app_display_name(None, "notepad.exe"), "notepad");
        assert_eq!(app_display_name(Some("  "), "Code.exe"), "Code");
        assert_eq!(
            bundle_identity(
                Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
                "wt.exe"
            )
            .as_deref(),
            Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App")
        );
        assert_eq!(
            bundle_identity(None, "Code.exe").as_deref(),
            Some("Code.exe")
        );
        assert_eq!(bundle_identity(None, "Unknown"), None);
    }

    #[test]
    fn edge_cases_for_paths_idle_and_names() {
        assert_eq!(exe_file_name(""), "Unknown");
        assert_eq!(exe_file_name("////"), "Unknown");
        assert_eq!(exe_file_name("C:\\App\\\\"), "App");
        assert_eq!(exe_file_name("  C:\\Dir\\app.exe  "), "app.exe");
        assert!((idle_seconds(5_000, 5_000) - 0.0).abs() < f64::EPSILON);

        assert_eq!(app_display_name(None, "README"), "README");
        assert_eq!(app_display_name(None, "TOOL.EXE"), "TOOL");
        assert_eq!(app_display_name(None, "  "), "Unknown");
        assert_eq!(app_display_name(Some(""), "Code.exe"), "Code");

        assert_eq!(
            bundle_identity(Some("  "), "Code.exe").as_deref(),
            Some("Code.exe")
        );
        assert_eq!(bundle_identity(Some("  "), ""), None);
        assert_eq!(bundle_identity(None, "unknown"), None);
        assert_eq!(bundle_identity(None, "UNKNOWN"), None);
    }
}
