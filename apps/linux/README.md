# Time for Linux (Planned)

The Linux desktop client will live in this directory and connect to the shared Rust `time` daemon over the local REST API (`http://127.0.0.1:5600/api/v1/*`).

- **Collector backend**: `src/collector/linux.rs` (`LinuxWatcher` — X11 / Wayland active window + idle detection).
- **Data directory**: `$XDG_DATA_HOME/time` (or `~/.local/share/time`).
- **Autostart**: systemd user unit (`~/.config/systemd/user/time.service`).
