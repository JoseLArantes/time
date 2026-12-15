# Architecture — Time

## System Overview

Time consists of a lightweight Rust tracking daemon/CLI (`time`) and a native macOS menu bar application (`Time.app` / `TimeApp`). When launched from `Time.app`, the SwiftUI app spawns the bundled `Contents/MacOS/time daemon` directly as a child process so macOS TCC Accessibility permissions are inherited cleanly, and communicates over the local REST API (`127.0.0.1:5600`).

```mermaid
flowchart LR
    Collector["macOS PlatformWatcher"] --> Pipeline["Event Pipeline (Idle/Lock Filter, Privacy Redactor, Interval Merger)"]
    Pipeline --> Storage["SQLite (WAL, v3)"]
    Storage --> Rules["Rule & Aggregation Engine"]
    Rules --> API["Local REST API (127.0.0.1)"]
    API --> Consumers["Time.app (Menu Bar + Control Plane) / CLI"]
```

---

## Stack (Release 1)

- **Daemon & API (Rust)**: `tokio`, `axum` + `tower-http` (CORS, timeouts), `rusqlite` (bundled SQLite, WAL mode), `serde` + `toml`, `tracing`, `clap`, `thiserror`, `anyhow`, `regex`, and direct C/ObjC FFI (`CoreGraphics`, `ApplicationServices`, `AppKit`, `CoreFoundation`) isolated behind `PlatformWatcher`.
- **Native macOS UI (Swift)**: SwiftUI + AppKit (`macOS 13+`, `MenuBarExtra` with `LSUIElement = true`), `URLSession` async API client, and native `NSSavePanel` exports.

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
│   └── macos.rs       # CGWindowList, NSRunningApplication, HID idle, screen lock, AXUIElement
├── config/            # Config loading, defaults, 0700/0600 paths, token management
├── daemon/            # Foreground daemon orchestration, local probe, macOS launchd supervision
├── pipeline/          # Idle/lock filter, privacy redactor, interval merger, SampleOutcome
├── storage/
│   ├── mod.rs         # Storage facade + write-invalidated privacy rule cache
│   ├── migrations.rs  # SQLite WAL setup & v1–v3 migrations
│   ├── seed.rs        # Embedded 16-category macOS seed catalog loader
│   ├── spans.rs       # ActivitySpan persistence & range queries
│   ├── rules.rs       # Category, categorization rule, & privacy rule CRUD
│   ├── manual_entries.rs # Manual timer & entry state transitions
│   └── seed_catalog.tsv # Embedded 16-category macOS seed catalog (include_str!)
├── rules/             # Category & productivity rule matching + pre-persistence privacy
└── api/               # Axum router, bearer auth middleware, CORS, thin v1 handlers

macos/Sources/TimeCore/ # Pure Swift domain models, ReportEngine, SpanQueryFilter, DaemonClient seam
macos/Sources/TimeApp/  # Native SwiftUI + AppKit menu bar app, Control Plane, & LocalDaemonRuntime
macos/Tests/TimeCoreTests/ # XCTest unit suite for TimeCore
scripts/build-macos-app.sh # Builds release Rust + Swift binaries, icons, & signed dist/Time.app
```

**Platform Isolation Rule**: All macOS-specific frameworks (`AppKit`/`NSWorkspace`, `CoreGraphics`, `ApplicationServices`/`AXUIElement`) must reside exclusively in `src/collector/macos.rs` behind the `PlatformWatcher` trait so future Linux/Windows backends can be added without touching the pipeline, storage, or API layers.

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

---

## macOS Integration & Permissions

- **App Focus**: CoreGraphics `CGWindowListCopyWindowInfo` (layer-0 frontmost window owner PID) paired with `NSRunningApplication` for live app detection in headless daemons without an `NSRunLoop`, falling back to `NSWorkspace`.
- **Idle / AFK Detection**: `CGEventSourceSecondsSinceLastEventType` to measure time since last keyboard/mouse event.
- **Screen Lock**: `CGSessionCopyCurrentDictionary` (`CGSSessionScreenIsLocked`) to detect locked-screen sessions.
- **Window Titles & TCC Inheritance**: Accessibility API (`AXUIElement`) for the focused window's title. `Time.app` bundles `time` in `Contents/MacOS/time`, ad-hoc code-signs the bundle (`com.time.tracker.app`), and spawns `time daemon` as a direct child process so macOS TCC attributes Accessibility permission cleanly. If Accessibility permission is denied or revoked, Time falls back to app-level tracking without panicking.
- **Background Execution**: Managed directly by `Time.app` or installed via CLI as a user `launchd` `LaunchAgent` (`~/Library/LaunchAgents/com.time.tracker.plist`).

---

## Security & Privacy Model

- **Localhost Binding**: The HTTP server binds strictly to `127.0.0.1` so it is unreachable from the local network.
- **Authentication**: On first run, Time generates a cryptographically random bearer token stored in the user's config/data directory with `0600` permissions. All API requests (except `/api/v1/health` if desired, returning only non-sensitive liveness info) require `Authorization: Bearer <token>`.
- **CORS Protection**: Strict origin allowlist (disabled or restricted to explicitly configured local frontend origins) to block malicious websites in a browser from querying `127.0.0.1` (localhost snooping).
- **File Permissions**: SQLite database, config, and token files are created with owner-only (`0600`) permissions; parent directories use `0700`.
- **Log Hygiene**: Raw window titles and URLs must never be written to logs at `INFO`, `WARN`, or `ERROR` levels.
