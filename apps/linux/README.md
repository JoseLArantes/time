# Time for Linux

The Linux Control Plane is the shared Rust app in `apps/desktop` (binary `time-desktop`). It uses the same `http://127.0.0.1:5600/api/v1/*` boundary as the macOS app. The window lists Overview, Day, Timer, Timeline, Reports, Categories, Rules & Privacy, and Settings.

Slint draws the window with its software renderer. The archive does not vendor GTK. A desktop session already has the small display libraries winit opens.

## Build

The Linux build needs `pkg-config`, `libfontconfig1-dev`, and `libdbus-1-dev`.

```bash
cargo build --manifest-path apps/desktop/Cargo.toml --release
cargo test --manifest-path apps/desktop/Cargo.toml
```

`time-desktop` is the window. Report rounding, grouping, span merge, and the Day engine run without a display. On Linux the build also includes the status-notifier tray (Show, Start daemon, Quit).

## Data and login

- Data directory: `$XDG_DATA_HOME/time`, or `~/.local/share/time`.
- Token file: `api_token` in that directory.
- **Run app at login** writes `~/.config/autostart/time.desktop` (`0600` on the new file).
- **Run daemon at login** calls `time start --install-autostart` or `time stop --uninstall-autostart` (the systemd user unit).

If `GET /api/v1/health` fails, the app spawns `time --data-dir <xdg> daemon`. Quit stops only that child. A daemon started by systemd is left running.

## Focused window

The daemon samples X11 EWMH first, then wlroots `wlr-foreign-toplevel-management`, then the GNOME extension bus `com.time.tracker.Shell`. Idle uses Mutter, then the freedesktop screensaver. Lock uses logind `LockedHint`. Window titles are not logged.

On GNOME, install the extension and enable it:

```bash
mkdir -p ~/.local/share/gnome-shell/extensions/time-tracker@time.local
cp apps/linux/gnome-extension/* ~/.local/share/gnome-shell/extensions/time-tracker@time.local/
```

Then enable **Time** in Extensions. Shell upgrades can turn it off; the collector falls back to the desktop name and keeps idle and lock.

## Reports

Rounding matches the macOS policies (exact, up 5m, up 6m, up 15m, nearest 15m; 0 stays 0). **Export HTML** and **Save text** write `invoice.html` and `invoice.txt` in the data directory. Open the text file to print. No PDF runtime is bundled.

## Package

`scripts/package-release.sh <linux-triple>` builds the daemon, then `apps/linux/package.sh` writes `dist/Time-<version>-linux-<arch>.tar.gz` with `time-desktop`, `time`, and the Shell extension.
