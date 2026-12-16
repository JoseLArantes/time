# Architecture — Time

## System Overview

Time consists of a lightweight Rust tracking daemon/CLI (`time`), a native macOS menu bar application (`Time.app` / `TimeApp`), and one Rust Control Plane for Linux and Windows (`apps/desktop`, binary `time-desktop`). When launched from `Time.app`, the SwiftUI app auto-starts and supervises the bundled `Contents/MacOS/time daemon` directly as a child process via `LocalDaemonRuntime` (allowing macOS TCC Accessibility permissions to be inherited cleanly) and communicates over the local REST API (`127.0.0.1:5600`). The desktop app does the same: on Windows it runs `time.exe --data-dir %LOCALAPPDATA%\time daemon` with `CREATE_NO_WINDOW`, and on Linux `time --data-dir $XDG_DATA_HOME/time daemon`. Quit stops only the child that process spawned.

```mermaid
flowchart LR
    Collector["macOS PlatformWatcher"] --> Pipeline["ActivityPipeline (Idle/Lock Filter, Privacy Redactor, Interval Merger, SampleOutcome)"]
    Pipeline --> Storage["Storage Facade (SQLite WAL v3 + Privacy Rule Cache)"]
    Storage --> Analytics["Analytics & CompiledRuleSet"]
    Analytics --> API["Thin HTTP Adapter (127.0.0.1) / CLI"]
    API --> Consumers["Time.app and time-desktop"]
```

---

## Stack (Release 1)

- **Daemon, Analytics & API (Rust)**: `tokio`, `axum` + `tower-http` (CORS, timeouts), `rusqlite` (bundled SQLite, WAL mode), `serde` + `toml`, `tracing`, `clap`, `thiserror`, `anyhow`, `regex` (pre-compiled in `CompiledRuleSet`), and direct C/ObjC FFI (`CoreGraphics`, `ApplicationServices`, `AppKit`, `CoreFoundation`) isolated behind `PlatformWatcher`.
- **Native macOS UI & Core (Swift)**: `TimeCore` pure Swift library (`Models`, `SpanQueryFilter`, `ReportEngine`, `DaemonClient` protocol seam) + `TimeCoreTests` (`XCTest`), and `TimeApp` SwiftUI + AppKit (`macOS 13+`, `MenuBarExtra` with `LSUIElement = true`), `LocalDaemonRuntime` (single persistent `URLSession` + `Process` supervision), `WebKit` (`WKWebView` PDF report rendering & SVG icon rasterization), and native `NSSavePanel` exports.
- **Linux and Windows Control Plane (Rust + Slint)**: `apps/desktop` is a separate Cargo project (`time-desktop`) so the daemon crate does not link a UI toolkit. Slint's software renderer draws the window. The Slint royalty-free desktop license applies; About shows the `AboutSlint` widget. The window does not link GTK or .NET. Linux also builds a status-notifier tray with `ksni`. Report rounding, span merge, and the Day timeline engine are plain Rust and are covered by `cargo test --manifest-path apps/desktop/Cargo.toml`.

---

## Module Layout

A single Cargo binary crate keeps builds fast and deployment simple in Release 1, while maintaining strict internal boundaries:

```text
src/
├── main.rs            # CLI entrypoint and daemon bootstrap
├── lib.rs             # Library root
├── error.rs           # Structured thiserror domain/rule/storage/API errors
├── analytics/         # Compiled rule matching, summary/timeline aggregation, CSV export
├── cli/               # Thin clap CLI adapter (status, doctor, export, daemon/start/stop dispatch)
├── collector/
│   ├── mod.rs         # PlatformWatcher trait & OS-agnostic ActivitySample
│   ├── macos.rs       # macOS: CGWindowList, NSRunningApplication, HID idle, screen lock, AXUIElement
│   ├── linux.rs       # Linux: X11 EWMH, Wayland foreign-toplevel, GNOME Shell bus, idle, lock
│   ├── linux_identity.rs # Session kind, desktop ids, idle and lock conversions (every OS)
│   ├── win_identity.rs # OS-independent Windows exe, idle, and lock helpers
│   └── windows.rs     # Windows: foreground window, frame host, idle, session lock
├── config/            # Cross-platform config, defaults, 0700/0600 paths, token management
├── daemon/
│   ├── mod.rs         # Foreground daemon orchestration & local HTTP probe
│   └── autostart/     # launchd, systemd, and a hidden Windows Startup command
├── pipeline/          # Idle/lock filter, privacy redactor, interval merger, SampleOutcome
├── storage/
│   ├── mod.rs         # Storage facade + write-invalidated privacy rule cache
│   ├── migrations.rs  # SQLite WAL setup & v1–v3 migrations
│   ├── seed.rs        # Embedded 16-category seed catalog loader
│   ├── spans.rs       # ActivitySpan persistence & range queries
│   ├── rules.rs       # Category, categorization rule, & privacy rule CRUD
│   ├── manual_entries.rs # Manual timer & entry state transitions
│   └── seed_catalog.tsv # macOS bundle ids (60), Linux desktop ids (55), Windows exe/AUMID (50)
├── rules/             # Category & productivity rule matching + pre-persistence privacy
└── api/               # Axum router, bearer auth middleware, CORS, thin v1 handlers

apps/
├── macos/
│   ├── Sources/TimeCore/     # Pure Swift domain models, ReportEngine, DayTimelineEngine, DaemonClient seam
│   ├── Sources/TimeApp/      # Native SwiftUI + AppKit menu bar app, Control Plane, & LocalDaemonRuntime
│   └── Tests/TimeCoreTests/  # XCTest unit suite for TimeCore
├── desktop/                  # Shared Linux and Windows Control Plane (Slint)
│   ├── src/                  # API client, span merge, report math, Day engine, paths, window
│   └── ui/app.slint          # Overview, Day, Timer, Timeline, Reports, Categories, Rules, Settings
├── linux/
│   ├── gnome-extension/      # Publishes the focused window on com.time.tracker.Shell
│   └── package.sh            # Packs time-desktop, time, and the extension into Time-<version>-linux-<arch>.tar.gz
└── windows/
    ├── TimeApp/              # Previous WinUI 3 project, kept in tree, not packaged
    └── package.sh            # Zips time-desktop.exe and time.exe only
scripts/build-macos-app.sh    # Builds release Rust + Swift binaries, icons, & signed dist/Time.app
scripts/package-release.sh    # Versioned CLI archive for one Rust target; macOS also builds Time.app; Windows and Linux then pack time-desktop
```

**Platform Isolation Rule**: macOS frameworks (`AppKit`/`NSWorkspace`, `CoreGraphics`, `ApplicationServices`/`AXUIElement`) stay in `src/collector/macos.rs`. Win32 (`GetForegroundWindow`, process image, `WTSQuerySessionInformationW`, `SHGetPropertyStoreForWindow`, version resources) stays in `src/collector/windows.rs`. X11 (`x11rb`), Wayland (`wayland-client`), and D-Bus (`zbus`) stay in `src/collector/linux.rs`. Desktop-id parsing in `linux_identity.rs` compiles on every OS. All three sit behind `PlatformWatcher`, so the pipeline, storage, and API do not see OS types.

---

## Data Model (SQLite)

SQLite runs with `journal_mode = WAL`, `synchronous = NORMAL`, and `foreign_keys = ON`.

### Core Tables

- **`activity_spans`**
  - `id` (INTEGER PRIMARY KEY)
  - `start_ts` (INTEGER, Unix epoch seconds or milliseconds UTC)
  - `end_ts` (INTEGER, UTC)
  - `bundle_id` (TEXT, nullable)
  - `app_name` (TEXT, NOT NULL)
  - `window_title` (TEXT, nullable — `NULL` when redacted or Accessibility is unavailable)
  - `domain` (TEXT, nullable — reserved for Release 2)
  - `is_afk` (BOOLEAN / INTEGER, NOT NULL DEFAULT 0)
  - Indexed on `(start_ts, end_ts)` and `(app_name, bundle_id)` for fast range queries.

- **`categories`**
  - `id` (INTEGER PRIMARY KEY)
  - `name` (TEXT UNIQUE, NOT NULL)
  - `productivity_score` (INTEGER NOT NULL, `-2` to `+2`)
  - `color` (TEXT, nullable)

- **`categorization_rules`**
  - `id` (INTEGER PRIMARY KEY)
  - `category_id` (INTEGER, FK -> `categories.id`)
  - `priority` (INTEGER, NOT NULL)
  - `match_field` (`bundle_id` | `app_name` | `window_title` | `domain`)
  - `match_type` (`exact` | `contains` | `regex`)
  - `pattern` (TEXT, NOT NULL)

- **`privacy_rules`**
  - `id` (INTEGER PRIMARY KEY)
  - `action` (`ignore` | `redact_title`)
  - `match_field` (`bundle_id` | `app_name` | `window_title`)
  - `match_type` (`exact` | `contains` | `regex`)
  - `pattern` (TEXT, NOT NULL)

- **`manual_entries`**
  - `id` (INTEGER PRIMARY KEY)
  - `description` (TEXT, NOT NULL DEFAULT `''`)
  - `category_id` (INTEGER, nullable FK -> `categories.id`)
  - `start_ts` (INTEGER, UTC)
  - `end_ts` (INTEGER, nullable — `NULL` when timer is currently running)

- **`schema_migrations`**
  - Tracks applied database migrations.

### Heartbeat & Interval Merging

1. When the active app or window changes (via `NSWorkspace` notification or lightweight poll), the pipeline finalizes the current span and starts a new one.
2. On periodic heartbeats (e.g., every 5–10 seconds), if `(bundle_id, app_name, window_title, is_afk)` matches the current open span and the gap is within the merge tolerance, `end_ts` is updated in place rather than inserting a new row.
3. On screen lock, sleep, or daemon shutdown, the open span is flushed immediately with its final `end_ts`.

---

## REST API Surface (v1)

All endpoints are served under `/api/v1` on `127.0.0.1:<port>`.

| Method | Path | Description |
| --- | --- | --- |
| `GET` | `/api/v1/health` | Liveness check and schema/daemon version |
| `GET` | `/api/v1/status` | Tracking state, current active/AFK status, Accessibility permission state |
| `GET` | `/api/v1/summary` | Aggregated totals by category, app, and productivity score for a time range |
| `GET` | `/api/v1/timeline` | Merged activity spans for a time range (supports pagination/filtering) |
| `GET` | `/api/v1/events` | Raw/unaggregated span records for debugging or custom consumers |
| `GET/POST/PUT/DELETE` | `/api/v1/categories` | Manage categories and productivity scores |
| `GET/POST/PUT/DELETE` | `/api/v1/rules` | Manage categorization and privacy rules |
| `GET` | `/api/v1/timer` | Get active manual timer and recent manual entries |
| `POST` | `/api/v1/timer/start` | Start a new manual timer (auto-stops any active timer) |
| `POST` | `/api/v1/timer/stop` | Stop the currently running manual timer |
| `POST/PUT/DELETE` | `/api/v1/timer/entries` | Create, edit, or delete manual time entries |
| `GET` | `/api/v1/export` | Export activity data as JSON or CSV |

### Runtime Performance & Caching

- **Pre-Compiled Categorization (`CompiledRuleSet`)**: `src/analytics/mod.rs` sorts rules once (`priority DESC, id ASC`), compiles `Regex` patterns once, and indexes categories by ID per summary/timeline query rather than recompiling regexes per span.
- **Write-Invalidated Privacy Cache**: `Storage` holds an `Arc<RwLock<Option<Vec<PrivacyRule>>>>` populated on first read and invalidated on `create_privacy_rule`, `update_privacy_rule`, and `delete_privacy_rule`, eliminating SQLite privacy-table queries on every 5-second heartbeat.
- **Canonical `SampleOutcome`**: `ActivityPipeline::process_sample` returns `SampleOutcome` (`is_afk`, `is_screen_locked`, `timestamp`, `app_name`, `ignored`), so `src/daemon/mod.rs` updates `SharedDaemonStatus` without duplicating AFK threshold logic.

### Native macOS App Architecture (`apps/macos/`)

- **`TimeCore` (Pure Library Target)**: Owns `Models`, `Formatters`, `SpanQueryFilter` (shared sequential span merging and search filtering for `OverviewView` and `TimelineView`), `ReportEngine` / `ReportSnapshot` (single source of truth for manual+auto joining, rounding policies, grouping, and invoice billing math), and the `DaemonClient` protocol seam.
- **`TimeApp` (Executable Target)**: Thin SwiftUI views, `ReportExporter` (HTML/PDF rendering from `ReportSnapshot`), `AppStore` (UI state and polling), and `LocalDaemonRuntime` (implements `DaemonClient` with a single persistent `URLSession`, token discovery, and `Process` supervision).

### Automated Verification

- **Rust (`cargo test`)**: unit suites live in sibling `tests.rs` modules (`analytics`, `config`, `pipeline`, `rules`, `storage`, `daemon`, `cli`). API coverage is split across `tests/api_auth_cors.rs`, `tests/api_analytics.rs`, `tests/api_rules_categories.rs`, and `tests/api_timer.rs`, sharing an in-memory `TestHarness` that drives the router with `oneshot` (no sockets). Daemon status, doctor, and background-start tests inject an in-process HTTP probe closure. Stop tests inject a terminate closure and never spawn `kill`. macOS `sample()` stays `#[ignore]` unless a GUI session is present. The Windows job calls `WindowsWatcher::sample()` once and only asserts that it does not panic.
- **Swift (`swift test --package-path apps/macos`)**: 6 `XCTest` unit tests in `TimeCoreTests` covering rounding policies, sequential span merging, `SpanQueryFilter`, `ReportEngine`, `Formatters`, and the `DaemonClient` seam.

---

## macOS Integration & Permissions

- **App Focus**: CoreGraphics `CGWindowListCopyWindowInfo` (layer-0 frontmost window owner PID) paired with `NSRunningApplication` for live app detection in headless daemons without an `NSRunLoop`, falling back to `NSWorkspace`.
- **Idle / AFK Detection**: `CGEventSourceSecondsSinceLastEventType` to measure time since last keyboard/mouse event.
- **Screen Lock**: `CGSessionCopyCurrentDictionary` (`CGSSessionScreenIsLocked`) to detect locked-screen sessions.
- **Window Titles & TCC Inheritance**: Accessibility API (`AXUIElement`) for the focused window's title. `Time.app` bundles `time` in `Contents/MacOS/time`, ad-hoc code-signs the bundle (`com.time.tracker.app`), and spawns `time daemon` as a direct child process so macOS TCC attributes Accessibility permission cleanly. Because ad-hoc builds change the binary CDHash on each rebuild, re-granting Accessibility after rebuilding requires removing and re-adding `dist/Time.app` in **System Settings → Privacy & Security → Accessibility** (or running `tccutil reset Accessibility com.time.tracker.app`). If Accessibility permission is denied or revoked, Time falls back to app-level tracking without panicking.
- **Background Execution**: Managed directly by `Time.app` or installed via CLI as a user `launchd` `LaunchAgent` (`~/Library/LaunchAgents/com.time.tracker.plist`).

---

## Windows Integration

- **Foreground window**: `GetForegroundWindow` normalized with `GetAncestor(GA_ROOT)`. `ApplicationFrameHost.exe` / `ApplicationFrameWindow` is resolved to the hosted `Windows.UI.Core.CoreWindow` child process.
- **Identity**: `bundle_id` is the AppUserModelID from `SHGetPropertyStoreForWindow` when one is present, otherwise the exe file name. `app_name` is the version-resource ProductName, then the exe stem. Window titles are never logged.
- **Elevated apps**: if `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` fails, the sample keeps the window title and uses a fallback app name. It does not panic.
- **Idle and lock**: idle comes from `GetLastInputInfo` (tick wrap handled). Lock comes from `WTSQuerySessionInformationW` session flags, with `LockApp.exe` / `LogonUI.exe` as a fallback.
- **Permissions**: `check_permissions` reports whether an interactive desktop is visible. Windows has no Accessibility prompt.
- **Autostart**: `time start --install-autostart` writes `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Time.cmd`, a hidden PowerShell launch of `time.exe --data-dir <data> daemon`. The Control Plane's **Run app at login** writes a separate `TimeDesktop.cmd` that starts `time-desktop.exe`.
- **Supervision**: on launch the app probes `GET /api/v1/health`. If that fails, it starts the `time.exe` beside `time-desktop.exe` with `CREATE_NO_WINDOW`. Quit stops only that child. The bearer token is read from `%LOCALAPPDATA%\time\api_token`. Window titles are shown in the window and are not written to info, warn, or error logs.

---

## Linux sensing

`LinuxWatcher::sample` runs every 5 seconds and keeps one X11 connection, one session bus, and one system bus. D-Bus calls run on a short-lived thread so the blocking client is not on the Tokio worker. Window titles are never logged. A destroyed X11 window keeps the last app name and clears the title for that tick.

Sensing order:

- **X11:** `_NET_ACTIVE_WINDOW`, `WM_CLASS`, then `_NET_WM_NAME` (UTF-8) with `WM_NAME` as the fallback.
- **Wayland, wlroots family:** `wlr-foreign-toplevel-management` when the compositor advertises it. The focused toplevel's `app_id` and title are used.
- **GNOME:** if `com.time.tracker.Shell` is owned, `GetFocus` returns the focused `app_id` and title. The extension lives in `apps/linux/gnome-extension/` (`time-tracker@time.local`). Shell upgrades can disable it; the watcher then falls through.
- **Fallback:** the app name is `GNOME`, `KDE`, or `Linux`, the title is empty, and `accessibility_granted` is false. `permission_hint` names what is missing. Idle and lock still update.

`bundle_id` is a `.desktop` id from `linux_identity::canonical_desktop_id`. On Windows, `bundle_id` is the AppUserModelID or the exe file name. The seed catalog keeps macOS bundle ids at priority 60, Linux `.desktop` ids at 55, and Windows exe names plus common AUMIDs at 50. Those patterns are exact and do not repeat a macOS bundle id.

Idle comes from Mutter `GetIdletime` (milliseconds), then `org.freedesktop.ScreenSaver.GetSessionIdleTime` (seconds). If neither answers, idle is `0` and the hint says so. Lock is logind `LockedHint` on the active session.

The live `sample()` test is ignored unless an X11 or Wayland session is present. Default `cargo test` does not open a display.

The Control Plane is `apps/desktop`, a separate Cargo project, so root `cargo test` does not compile Slint. Report rounding, grouping, span merge, Day blocks, and path helpers are tested with `cargo test --manifest-path apps/desktop/Cargo.toml`. The window lists Overview, Day, Timer, Timeline, Reports, Categories, Rules & Privacy, and Settings. Linux adds the `ksni` tray. Invoice export writes HTML and plain text under the data directory with `0600` on Unix. GTK print is not used.

---

## Security & Privacy Model

- **Localhost Binding**: The HTTP server binds strictly to `127.0.0.1` so it is unreachable from the local network.
- **Authentication**: On first run, Time generates a cryptographically random bearer token stored in the user's config/data directory with `0600` permissions. All API requests (except `/api/v1/health` if desired, returning only non-sensitive liveness info) require `Authorization: Bearer <token>`.
- **CORS Protection**: Strict origin allowlist (disabled or restricted to explicitly configured local frontend origins) to block malicious websites in a browser from querying `127.0.0.1` (localhost snooping).
- **File Permissions**: SQLite database, config, and token files are created with owner-only (`0600`) permissions; parent directories use `0700`.
- **Log Hygiene**: Raw window titles and URLs must never be written to logs at `INFO`, `WARN`, or `ERROR` levels.
