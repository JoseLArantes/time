# Time for Windows

The Windows Control Plane is the same Rust app as Linux (`apps/desktop`, binary `time-desktop.exe`). It is not a WinUI or .NET app. `TimeApp/` remains in the tree from the earlier tray experiment and is not part of the release zip.

The window lists Overview, Day, Timer, Timeline, Reports, Categories, Rules & Privacy, and Settings. Colors follow the macOS window: obsidian canvas, gold headings.

## What it talks to

- Daemon: `time.exe --data-dir %LOCALAPPDATA%\time daemon`, started with `CREATE_NO_WINDOW` when `GET /api/v1/health` fails.
- Token: `%LOCALAPPDATA%\time\api_token`.
- API: `http://127.0.0.1:5600`.
- Quit stops only the `time.exe` this process spawned.

**Run app at login** writes `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\TimeDesktop.cmd`. That is separate from the daemon's `Time.cmd`, which `time start --install-autostart` writes.

Invoices export as HTML and plain text in the data directory. Open the text file to print. The zip does not include a PDF runtime, the .NET runtime, or the Windows App SDK.

## Collector

`src/collector/windows.rs` polls the foreground window. Win32 stays behind `PlatformWatcher`. There is no Accessibility prompt. Elevated processes that cannot be opened keep their window title and a fallback app name. Window titles are not logged.

`bundle_id` is the AppUserModelID when the window has one, otherwise the exe file name. New databases load exact `bundle_id` rules at priority 50 (`Code.exe`, `chrome.exe`, Office, Slack, Zoom, and the other Windows counterparts of the macOS catalog). Priority 50 stays under Linux desktop ids (55) and macOS bundle ids (60).

## Build

On Windows, from the repo root:

```bash
cargo build --release --target x86_64-pc-windows-msvc
bash scripts/package-release.sh x86_64-pc-windows-msvc
```

`apps/windows/package.sh` builds `time-desktop.exe` and copies `time.exe` beside it. The zip is `dist/Time-<version>-windows-x86_64.zip`.

A Mac checkout can run `cargo test --manifest-path apps/desktop/Cargo.toml` for the Day engine, reports, and path helpers. Producing the zip needs a Windows toolchain (the GitHub Actions `windows-latest` job, or a Windows VM).
