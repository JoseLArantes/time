# Time for Windows (Planned)

The Windows desktop client will live in this directory and connect to the shared Rust `time` daemon over the local REST API (`http://127.0.0.1:5600/api/v1/*`).

- **Collector backend**: `src/collector/windows.rs` (`WindowsWatcher` — Win32 / UIAutomation foreground window + idle detection).
- **Data directory**: `%LOCALAPPDATA%\time`.
- **Autostart**: Windows Startup (`%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Time.cmd`).
