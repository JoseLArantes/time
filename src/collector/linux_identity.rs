/// How the current seat is attached to a display server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    X11,
    Wayland,
    Headless,
}

/// `XDG_SESSION_TYPE` wins. Otherwise a Wayland socket means Wayland, then `DISPLAY` means X11.
pub fn session_kind(
    xdg_session_type: Option<&str>,
    wayland_display: Option<&str>,
    display: Option<&str>,
) -> SessionKind {
    match xdg_session_type
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(kind) if kind.eq_ignore_ascii_case("wayland") => return SessionKind::Wayland,
        Some(kind) if kind.eq_ignore_ascii_case("x11") => return SessionKind::X11,
        _ => {}
    }
    if wayland_display
        .map(str::trim)
        .is_some_and(|value| !value.is_empty())
    {
        return SessionKind::Wayland;
    }
    if display
        .map(str::trim)
        .is_some_and(|value| !value.is_empty())
    {
        return SessionKind::X11;
    }
    SessionKind::Headless
}

/// App name used when no compositor will name the focused window.
pub fn desktop_fallback_name(xdg_current_desktop: Option<&str>) -> &'static str {
    let upper = xdg_current_desktop.unwrap_or("").to_ascii_uppercase();
    if upper.contains("GNOME") {
        "GNOME"
    } else if upper.contains("KDE") || upper.contains("PLASMA") {
        "KDE"
    } else {
        "Linux"
    }
}

/// Stable `bundle_id` for a `WM_CLASS` or Wayland `app_id`.
///
/// Known classes map to their `.desktop` id. Reverse-DNS ids gain a `.desktop` suffix.
/// Unknown short class names stay unchanged so they do not collide with macOS bundle ids.
pub fn canonical_desktop_id(raw: &str) -> String {
    let trimmed = raw.trim();
    let base = trimmed.strip_suffix(".desktop").unwrap_or(trimmed);
    let token = base.rsplit(['/', '\\']).next().unwrap_or(base).trim();
    if token.is_empty() {
        return String::new();
    }
    match token {
        "google-chrome" | "google-chrome-stable" | "Google-chrome" => {
            "google-chrome.desktop".to_string()
        }
        "firefox" | "Firefox" | "Navigator" => "org.mozilla.firefox.desktop".to_string(),
        "code" | "Code" | "code-oss" | "code-url-handler" => "code.desktop".to_string(),
        "slack" | "Slack" => "slack.desktop".to_string(),
        "zoom" | "Zoom" | "zoom.us" => "zoom.desktop".to_string(),
        "obsidian" | "Obsidian" => "md.obsidian.desktop".to_string(),
        "spotify" | "Spotify" => "spotify.desktop".to_string(),
        "docker-desktop" | "Docker Desktop" => "docker-desktop.desktop".to_string(),
        "gnome-terminal-server" | "gnome-terminal" | "org.gnome.Terminal" => {
            "org.gnome.Terminal.desktop".to_string()
        }
        "org.gnome.Nautilus" | "nautilus" | "org.gnome.Files" => {
            "org.gnome.Nautilus.desktop".to_string()
        }
        "dolphin" | "org.kde.dolphin" => "org.kde.dolphin.desktop".to_string(),
        "gimp" | "Gimp" | "org.gimp.GIMP" => "org.gimp.GIMP.desktop".to_string(),
        "vlc" | "Vlc" | "org.videolan.VLC" => "org.videolan.VLC.desktop".to_string(),
        other if other.contains('.') => format!("{other}.desktop"),
        other => other.to_string(),
    }
}

/// Instance and class from an X11 `WM_CLASS` property (two NUL-separated strings).
pub fn parse_wm_class(bytes: &[u8]) -> (String, String) {
    let mut parts = bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty());
    let instance = parts
        .next()
        .map(|part| String::from_utf8_lossy(part).trim().to_string())
        .unwrap_or_default();
    let class = parts
        .next()
        .map(|part| String::from_utf8_lossy(part).trim().to_string())
        .unwrap_or_default();
    (instance, class)
}

/// Prefer the class, then the instance, when choosing a desktop id.
pub fn desktop_id_from_wm_class(bytes: &[u8]) -> String {
    let (instance, class) = parse_wm_class(bytes);
    if !class.is_empty() {
        canonical_desktop_id(&class)
    } else {
        canonical_desktop_id(&instance)
    }
}

/// `Name=` from a `[Desktop Entry]` group, ignoring localized `Name[xx]` keys.
pub fn desktop_entry_name(contents: &str) -> Option<String> {
    let mut in_entry = false;
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line.eq_ignore_ascii_case("[Desktop Entry]");
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "Name" {
            let name = value.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Friendly name: desktop `Name=` when present, otherwise a readable form of the id.
pub fn app_display_name(desktop_name: Option<&str>, desktop_id: &str) -> String {
    if let Some(name) = desktop_name.map(str::trim).filter(|name| !name.is_empty()) {
        return name.to_string();
    }
    let stem = desktop_id
        .trim()
        .strip_suffix(".desktop")
        .unwrap_or(desktop_id.trim());
    let leaf = stem.rsplit('.').next().unwrap_or(stem).trim();
    if leaf.is_empty() {
        "Unknown".to_string()
    } else {
        leaf.to_string()
    }
}

/// `XDG_DATA_HOME` and `XDG_DATA_DIRS` application directories.
pub fn application_dirs(
    data_home: Option<&str>,
    data_dirs: Option<&str>,
    home: Option<&str>,
) -> Vec<String> {
    let mut dirs = Vec::new();
    let home_dir = data_home
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            home.map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|value| format!("{value}/.local/share"))
        });
    if let Some(dir) = home_dir {
        dirs.push(format!("{dir}/applications"));
    }
    let defaults = data_dirs
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("/usr/local/share:/usr/share");
    for dir in defaults
        .split(':')
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
    {
        dirs.push(format!("{dir}/applications"));
    }
    dirs
}

/// File name to look up for a desktop id.
pub fn desktop_file_name(desktop_id: &str) -> String {
    let id = desktop_id.trim();
    if id.is_empty() {
        String::new()
    } else if id.ends_with(".desktop") {
        id.to_string()
    } else {
        format!("{id}.desktop")
    }
}

/// Mutter `GetIdletime` is milliseconds.
pub fn idle_seconds_from_millis(millis: u64) -> f64 {
    millis as f64 / 1000.0
}

/// `org.freedesktop.ScreenSaver.GetSessionIdleTime` is seconds.
pub fn idle_seconds_from_screensaver(seconds: u32) -> f64 {
    f64::from(seconds)
}

/// Missing logind `LockedHint` means the session is not known to be locked.
pub fn locked_from_hint(hint: Option<bool>) -> bool {
    hint.unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_kind_prefers_xdg_then_sockets() {
        assert_eq!(
            session_kind(Some("wayland"), Some(":0"), None),
            SessionKind::Wayland
        );
        assert_eq!(
            session_kind(Some("x11"), Some("wayland-0"), Some(":0")),
            SessionKind::X11
        );
        assert_eq!(
            session_kind(None, Some("wayland-0"), Some(":0")),
            SessionKind::Wayland
        );
        assert_eq!(session_kind(None, None, Some(":0")), SessionKind::X11);
        assert_eq!(session_kind(Some("tty"), None, None), SessionKind::Headless);
    }

    #[test]
    fn fallback_name_detects_gnome_and_kde() {
        assert_eq!(desktop_fallback_name(Some("ubuntu:GNOME")), "GNOME");
        assert_eq!(desktop_fallback_name(Some("KDE")), "KDE");
        assert_eq!(desktop_fallback_name(Some("plasmashell")), "KDE");
        assert_eq!(desktop_fallback_name(None), "Linux");
    }

    #[test]
    fn desktop_ids_map_known_classes_without_touching_short_unknowns() {
        assert_eq!(
            canonical_desktop_id("google-chrome"),
            "google-chrome.desktop"
        );
        assert_eq!(
            canonical_desktop_id("google-chrome.desktop"),
            "google-chrome.desktop"
        );
        assert_eq!(
            canonical_desktop_id("Firefox"),
            "org.mozilla.firefox.desktop"
        );
        assert_eq!(
            canonical_desktop_id("org.gnome.Nautilus"),
            "org.gnome.Nautilus.desktop"
        );
        assert_eq!(canonical_desktop_id("org.foo.Bar"), "org.foo.Bar.desktop");
        assert_eq!(canonical_desktop_id("Alacritty"), "Alacritty");
        assert_eq!(canonical_desktop_id("  "), "");
        assert_ne!(
            canonical_desktop_id("com.microsoft.VSCode"),
            "com.microsoft.VSCode"
        );
    }

    #[test]
    fn wm_class_and_desktop_name_parse() {
        let (instance, class) = parse_wm_class(b"google-chrome\0Google-chrome\0");
        assert_eq!(instance, "google-chrome");
        assert_eq!(class, "Google-chrome");
        assert_eq!(
            desktop_id_from_wm_class(b"google-chrome\0Google-chrome\0"),
            "google-chrome.desktop"
        );
        let contents = "[Desktop Entry]\nName[en]=Ignored\nName=Google Chrome\n";
        assert_eq!(
            desktop_entry_name(contents).as_deref(),
            Some("Google Chrome")
        );
        assert_eq!(
            app_display_name(Some("Google Chrome"), "google-chrome.desktop"),
            "Google Chrome"
        );
        assert_eq!(
            app_display_name(None, "org.mozilla.firefox.desktop"),
            "firefox"
        );
    }

    #[test]
    fn dirs_idle_and_lock_are_pure() {
        let dirs = application_dirs(None, Some("/usr/share"), Some("/home/ada"));
        assert_eq!(
            dirs,
            vec![
                "/home/ada/.local/share/applications".to_string(),
                "/usr/share/applications".to_string(),
            ]
        );
        assert_eq!(desktop_file_name("code.desktop"), "code.desktop");
        assert!((idle_seconds_from_millis(1500) - 1.5).abs() < f64::EPSILON);
        assert!((idle_seconds_from_screensaver(12) - 12.0).abs() < f64::EPSILON);
        assert!(!locked_from_hint(None));
        assert!(locked_from_hint(Some(true)));
    }
}
