# Time for Windows

Unpackaged WinUI 3 tray app plus the shared Rust daemon. The macOS-style Control Plane (reports, invoices, rules, and the full window) is later.

`TimeApp.exe` sits in the notification area. The flyout shows whether the daemon is live, starts it when it is down, and offers the quick timer, the current app, and today's active time, pulse, and top categories. Colors match the macOS menu bar: obsidian canvas, gold accent.

## What it talks to

- Daemon: `time.exe --data-dir %LOCALAPPDATA%\time daemon`, started with a hidden window when `GET /api/v1/health` fails.
- Token: `%LOCALAPPDATA%\time\api_token`.
- API: `http://127.0.0.1:5600` (`/api/v1/status`, `/api/v1/summary`, `/api/v1/categories`, `/api/v1/timer/start`, `/api/v1/timer/stop`).
- Quit stops only the `time.exe` this app spawned.

**Run at login** writes `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\TimeApp.cmd`. That is separate from the daemon's `Time.cmd`, which `time start --install-autostart` writes.

## Collector

`src/collector/windows.rs` polls the foreground window. Win32 stays behind `PlatformWatcher`. There is no Accessibility prompt. Elevated processes that cannot be opened keep their window title and a fallback app name. The seed catalog is still macOS bundle IDs, so most Windows apps stay uncategorized until Windows rules exist.

## Build

On Windows, from the repo root:

```bash
cargo build --release --target x86_64-pc-windows-msvc
bash scripts/package-release.sh x86_64-pc-windows-msvc
```

`apps/windows/package.sh` publishes `TimeApp` self-contained for `win-x64` (`net8.0-windows10.0.19041.0`, Windows App SDK, no MSIX) and copies `time.exe` beside it. The zip is `dist/Time-<version>-windows-x86_64.zip`.

The flyout cannot be clicked from a Mac. The Windows GitHub Actions job is what builds it.
