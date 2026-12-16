# Time for Linux

GTK4 and libadwaita Control Plane for the local `time` daemon. It uses the same `http://127.0.0.1:5600/api/v1/*` boundary as the macOS and Windows apps.

The crate is not a member of the root workspace, so macOS and Windows `cargo test` stay free of GTK.

## Build

Install `libgtk-4-dev`, `libadwaita-1-dev`, and `pkg-config`, then:

```bash
cargo build --manifest-path apps/linux/Cargo.toml --features ui --release
cargo test --manifest-path apps/linux/Cargo.toml --no-default-features
```

`time-linux` is the window. Report rounding, grouping, and span merge run without a display. The `ui` feature builds the window and the status-notifier tray.

## Data and login

- Data directory: `$XDG_DATA_HOME/time`, or `~/.local/share/time`.
- Token file: `api_token` in that directory.
- **Run app at login** writes `~/.config/autostart/time.desktop`.
- **Run daemon at login** calls `time start --install-autostart` or `time stop --uninstall-autostart` (the systemd user unit).

If `GET /api/v1/health` fails, the app spawns `time --data-dir <xdg> daemon`. Quit stops only that child. A daemon started by systemd is left running.

## Focused window

The daemon samples X11 EWMH first, then wlroots `wlr-foreign-toplevel-management`, then the GNOME extension bus `com.time.tracker.Shell`. Idle uses Mutter, then the freedesktop screensaver. Lock uses logind `LockedHint`.

On GNOME, install the extension and enable it:

```bash
mkdir -p ~/.local/share/gnome-shell/extensions/time-tracker@time.local
cp apps/linux/gnome-extension/* ~/.local/share/gnome-shell/extensions/time-tracker@time.local/
```

Then enable **Time** in Extensions. Shell upgrades can turn it off; the collector falls back to the desktop name and keeps idle and lock.

## Package

`scripts/package-release.sh <linux-triple>` builds the daemon, then `apps/linux/package.sh` writes `dist/Time-<version>-linux-<arch>.tar.gz` with `time-linux`, `time`, and the Shell extension. GTK4 and libadwaita stay on the system. They are not copied into the archive.
