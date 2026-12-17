# Time desktop

Shared Control Plane for Linux and Windows. The binary is `time-desktop` (`time-desktop.exe` on Windows).

Slint is the UI toolkit. The project stays MIT. Slint is used under its royalty-free desktop license, which allows that, and the About dialog shows `AboutSlint`. The software renderer keeps the program a single Rust binary. GTK is not used: a Windows GTK and libadwaita DLL set is tens of megabytes, far from the small macOS app.

## Sections

Overview, Day, Timer, Timeline, Reports, Categories, Rules & Privacy, Settings.

Day (Smart Chunks and Hourly) follows `apps/macos/Sources/TimeCore/DayTimelineEngine.swift`.

## Layout

- `src/api.rs` — localhost client for `http://127.0.0.1:5600`
- `src/merge.rs` — timeline filter and adjacent-span merge
- `src/report.rs` — grouping, rounding, HTML and plain-text invoices
- `src/day.rs` — Smart Chunks and Hourly
- `src/paths.rs` — data dir, token, daemon spawn, login files
- `src/ui.rs` and `ui/app.slint` — the window
- Linux-only: status-notifier tray (`ksni`)

Windows data lives in `%LOCALAPPDATA%\time`. Linux data lives in `$XDG_DATA_HOME/time`. The token file is `api_token`. The daemon file next to the app is `time.exe` on Windows and `time` elsewhere.

Linux builds link fontconfig and, for the tray, libdbus. Install the dev packages first:

```bash
sudo apt-get install pkg-config libfontconfig1-dev libdbus-1-dev
```

```bash
cargo test --manifest-path apps/desktop/Cargo.toml
cargo build --manifest-path apps/desktop/Cargo.toml --release
```
