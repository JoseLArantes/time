# Architecture — Time

## System Overview

Time is structured as a single Rust binary providing both the background tracking daemon (with embedded REST API server) and a lightweight CLI for lifecycle management, diagnostics, and exports.

```mermaid
flowchart LR
    Collector["macOS PlatformWatcher"] --> Pipeline["Event Pipeline (Idle/Lock Filter, Privacy Redactor, Interval Merger)"]
    Pipeline --> Storage["SQLite (WAL)"]
    Storage --> Rules["Rule & Aggregation Engine"]
    Rules --> API["Local REST API (127.0.0.1)"]
    API --> Consumers["Frontend / CLI"]
```

---

## Recommended Stack (Release 1)

- **Language**: Rust (stable, 2021 or 2024 edition)
- **Async Runtime**: `tokio`
- **HTTP / REST API**: `axum` + `tower-http` (CORS, tracing, timeouts)
- **Database**: SQLite via `rusqlite` or `sqlx` (compiled with bundled SQLite, WAL mode enabled)
- **Configuration**: `serde` + `toml`
- **Logging**: `tracing` + `tracing-subscriber`
- **CLI**: `clap`
- **macOS Integration**: `objc2` / CoreGraphics / Accessibility (`AXUIElement`) bindings isolated behind a platform trait

---

## Module Layout

A single Cargo binary crate keeps builds fast and deployment simple in Release 1, while maintaining strict internal boundaries:

```text
src/
├── main.rs            # CLI entrypoint and daemon bootstrap
├── cli/               # Subcommands: start, stop, status, doctor, export
├── config/            # Config loading, defaults, paths, token management
├── collector/
│   ├── mod.rs         # PlatformWatcher trait & OS-agnostic ActivitySample
│   └── macos.rs       # NSWorkspace, HID idle, screen lock/sleep, AXUIElement
├── pipeline/          # Idle/lock filter, privacy redactor, interval merger
├── storage/           # SQLite pool/connection, migrations, span queries
├── rules/             # Category & productivity rule matching + aggregation
└── api/               # Axum router, auth middleware, CORS, v1 handlers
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
| `GET` | `/api/v1/export` | Export activity data as JSON or CSV |

---

## macOS Integration & Permissions

- **App Focus**: `NSWorkspace` active application notifications (`NSWorkspaceDidActivateApplicationNotification`).
- **Idle / AFK Detection**: `CGEventSourceSecondsSinceLastEventType` to measure time since last keyboard/mouse event.
- **Screen Lock & Sleep**: Distributed notifications (`com.apple.screenIsLocked`, `com.apple.screenIsUnlocked`) and workspace sleep/wake notifications (`NSWorkspaceWillSleepNotification`, `NSWorkspaceDidWakeNotification`).
- **Window Titles**: Accessibility API (`AXUIElement`) for the focused window's title. If Accessibility permission is denied or revoked, Time logs a single warning, reports the degraded state via `/api/v1/status` and `time doctor`, and continues tracking app-level usage without panicking.
- **Background Execution**: Installed as a user `launchd` `LaunchAgent` (`~/Library/LaunchAgents/...`) so it starts on login and restarts cleanly if needed.

---

## Security & Privacy Model

- **Localhost Binding**: The HTTP server binds strictly to `127.0.0.1` so it is unreachable from the local network.
- **Authentication**: On first run, Time generates a cryptographically random bearer token stored in the user's config/data directory with `0600` permissions. All API requests (except `/api/v1/health` if desired, returning only non-sensitive liveness info) require `Authorization: Bearer <token>`.
- **CORS Protection**: Strict origin allowlist (disabled or restricted to explicitly configured local frontend origins) to block malicious websites in a browser from querying `127.0.0.1` (localhost snooping).
- **File Permissions**: SQLite database, config, and token files are created with owner-only (`0600`) permissions; parent directories use `0700`.
- **Log Hygiene**: Raw window titles and URLs must never be written to logs at `INFO`, `WARN`, or `ERROR` levels.
