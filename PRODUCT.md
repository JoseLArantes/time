# Product Specification — Time

## Vision & Positioning

**Time** is a local-first, privacy-by-design, ultra-lightweight time tracker built in Rust. Inspired by RescueTime, it runs silently as a background daemon, records where time is spent on your computer, and serves structured activity data over a secure local REST API for any frontend or CLI to consume.

Unlike cloud-first trackers, Time keeps 100% of your behavioral data on your machine, consumes minimal CPU and memory, and separates data collection from presentation.

---

## Core Product Principles

1. **Privacy by Default**
   - 100% local storage in SQLite; zero cloud uploads, zero telemetry, zero external network calls.
   - Configurable ignore and redaction rules (e.g., drop or mask private browsing windows, password managers, or sensitive title patterns before persistence).

2. **Low Resource Footprint**
   - Event-driven macOS workspace/notification listeners paired with a lightweight heartbeat, rather than aggressive polling.
   - Interval merging: consecutive heartbeats in the same active context extend the current span instead of writing redundant rows.

3. **Accuracy & Reliability**
   - True active-time tracking via idle/AFK detection, screen-lock detection, and system sleep/wake handling.
   - Crash-safe persistence using SQLite WAL mode so unexpected reboots or force-quits do not corrupt history.
   - Graceful degradation when optional OS permissions (such as macOS Accessibility for window titles) are not granted.

4. **Retroactive Categorization**
   - Raw activity spans are stored independently of category assignments.
   - Categorization rules and productivity scores (`-2` to `+2`) are evaluated flexibly at query/aggregation time (or via fast re-indexing), so updating a rule immediately updates historical reports.

5. **Secure Local API**
   - Binds strictly to `127.0.0.1` (never `0.0.0.0` by default).
   - Protected by a per-installation bearer token and strict CORS rules to prevent arbitrary websites in a browser from snooping on localhost activity data.

---

## Resource & Performance Targets (Release 1)

| Metric | Target |
| --- | --- |
| Average CPU usage | `< 1%` |
| Resident memory (RSS) | `< 20 MB` |
| API query latency (daily/weekly summary, p95) | `< 50 ms` |
| Data loss on sleep / clean shutdown | `0` completed spans lost |

---

## Release Roadmap

### Release 1 — macOS MVP
- **Background Daemon**: Managed via `launchd` (`LaunchAgent`) with clean start/stop/restart lifecycle.
- **macOS Activity Collection**:
  - Active application (`bundle_id`, `app_name`).
  - Active window title via macOS Accessibility APIs, with automatic fallback to app-only tracking if Accessibility permission is not granted.
- **Idle, Lock & Sleep Accuracy**:
  - Configurable AFK/idle threshold (e.g., default 120s of no HID input).
  - Automatic span closure on screen lock, fast-user-switch, or system sleep.
- **Local Storage & Interval Merging**:
  - SQLite database with WAL mode, schema migrations, and automatic interval merging.
- **Categorization & Productivity Scoring**:
  - Default categories and a 5-point productivity scale (`-2` Very Distracting to `+2` Very Productive).
  - User-defined rules matching `bundle_id`, `app_name`, or `window_title` (substring/regex).
- **Privacy Controls**:
  - Ignore rules (do not record) and redaction rules (record app time without `window_title`).
- **Secure Local REST API (`/api/v1/...`)**:
  - Health, daemon status, summary aggregations, timeline spans, raw events, category/rule CRUD, and JSON/CSV export.
- **CLI**:
  - `time start`, `time stop`, `time status`, `time doctor` (checks permissions, DB health, `launchd`, and API reachability), and `time export`.

### Release 2 — Rich Context & Insights
- Opt-in browser domain/URL extraction (without full page content).
- Live Server-Sent Events (SSE) stream for real-time frontend updates.
- Focus goals, daily targets, and streak tracking.
- Optional media/call-aware idle suppression (e.g., avoid marking video calls or presentations as AFK).
- Interactive OpenAPI documentation for frontend developers.

### Release 3 — Cross-Platform & Ecosystem
- Linux (Wayland & X11) and Windows collectors behind the shared platform abstraction.
- IDE / Git repository / project-level context detection.
- Optional end-to-end encrypted sync between user-owned devices.

---

## Release 1 Non-Goals

- Cloud sync, user accounts, or hosted dashboards.
- Built-in GUI frontend (Time provides the daemon and REST API; frontends are separate consumers).
- Linux and Windows support.
- AI/LLM-based automatic categorization.
