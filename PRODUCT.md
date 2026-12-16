# Product Specification — Time

## Vision & Positioning

**Time** is a local-first, privacy-by-design, ultra-lightweight time tracker built in Rust with a native macOS menu bar app (`Time.app`) and one Rust Control Plane for Linux and Windows. Combining **RescueTime-style automatic activity tracking** with **Toggl-style manual time tracking**, it runs silently in the background, stores all data locally in SQLite, and serves both automatic spans and manual entries over a secure local REST API.

Unlike cloud-first trackers, Time keeps 100% of your behavioral data on your machine, consumes minimal CPU and memory, and separates data collection from presentation.

---

## Current Product Stage (v0.1.0 — Release 1 Implemented)

Release 1 for **macOS** is implemented and bundled as **`dist/Time.app`** (`~8.7 MB` total, bundling both the `~5.3 MB` Rust `time` daemon and the `~2.3 MB` native SwiftUI `TimeApp`):

- **Rust Background Daemon & CLI (`time`)**:
  - Live frontmost app detection via CoreGraphics (`CGWindowListCopyWindowInfo` + `NSRunningApplication`), HID idle detection, screen-lock detection, and `AXUIElement` window-title capture with graceful app-only fallback.
  - Pre-persistence privacy filtering (`ignore` and `redact_title`), interval merging, and SQLite WAL storage (`schema_version = 3`).
  - Embedded 16-category seed catalog (`src/storage/seed_catalog.tsv`) with productivity weights (`-2` to `+2`), macOS `bundle_id` rules at priority 60, Linux `.desktop` ids at 55, Windows exe names and AppUserModelIDs at 50, `app_name` fallbacks, and browser `window_title` heuristics.
  - Secure `127.0.0.1:5600` REST API (`/api/v1/*`) with `0600` bearer token auth, strict CORS, and manual timer endpoints (`/api/v1/timer/*`).
- **Native macOS Menu Bar App (`Time.app`, SwiftUI + AppKit + `TimeCore`)**:
  - Auto-starts and supervises the bundled Rust daemon via `LocalDaemonRuntime` on launch.
  - Runs as a top menu bar icon (`LSUIElement = true`) with a live `HH:MM:SS` timer readout when a manual timer is active.
  - **Menu Bar Popover**: Quick Toggl-style `"What are you working on?"` input, 1-click start/stop/resume, active app & Accessibility status, today's Active Time & Pulse, and top 3 categories.
  - **Activity Control Plane Window**: Responsive dark obsidian + champagne-gold desktop UI with **Overview** (Activity Flow canvas, KPI strip, area chart with active/productive legends, category shares, equal-height telemetry panels, sequential-merged recent spans), **Day** (Smart Chunks and Hourly), **Timer** (daily grouped entries, 1-click category pills, inline description edit, Toggl-style start/end/date popover, manual entry logging), **Timeline** (filters + JSON/CSV export), **Reports & Invoices** (multi-source & productivity filters, grouping, rounding policies, invoice builder with issuer/client/rate, HTML & `WKWebView` PDF export), **Categories**, **Rules & Privacy**, and **Settings**.
- **Linux and Windows Control Plane (`time-desktop`, Rust + Slint)**:
  - The same window on both desktops: **Overview**, **Day**, **Timer**, **Timeline**, **Reports**, **Categories**, **Rules & Privacy**, and **Settings**.
  - Supervises a bundled `time` / `time.exe` and talks only to `127.0.0.1:5600`. Quit stops the child this process spawned.
  - Reports use the same rounding as macOS. Invoices export as HTML and plain text. There is no bundled PDF runtime and no .NET runtime.
  - The Windows zip is those two Rust binaries. GTK is not the Windows UI, because shipping GTK and libadwaita DLLs would be tens of megabytes.
  - Linux keeps a status-notifier menu (Show, Start daemon, Quit) and the GNOME Shell extension. Windows login writes `Startup\TimeDesktop.cmd`. The daemon's own script stays `Time.cmd`.
  - Foreground-window collector (`GetForegroundWindow`, UWP frame-host resolution, idle, and session lock) with an app-level fallback when an elevated process cannot be opened.
  - New databases seed Windows exe names and AppUserModelIDs at priority 50, under Linux desktop ids (55) and macOS bundle ids (60).

---

## Core Product Principles

1. **Privacy by Default**
   - 100% local storage in SQLite; zero cloud uploads, zero telemetry, zero external network calls.
   - Configurable ignore and redaction rules (e.g., drop or mask private browsing windows, password managers, or sensitive title patterns before persistence).

2. **Low Resource Footprint**
   - Lightweight heartbeat and interval merging: consecutive samples in the same active context extend the current span instead of writing redundant rows.
   - Size-optimized release binary (`strip = true`, `lto = "thin"`, `codegen-units = 1`).

3. **Accuracy & Reliability**
   - True active-time tracking via HID idle/AFK detection and screen-lock detection.
   - Crash-safe persistence using SQLite WAL mode so unexpected reboots or force-quits do not corrupt history.
   - Graceful degradation when macOS Accessibility permission is not granted.

4. **Retroactive Categorization**
   - Raw activity spans are stored independently of category assignments.
   - Categorization rules and productivity scores (`-2` to `+2`) are evaluated at query/aggregation time, so updating a rule immediately updates historical reports.

5. **Secure Local API**
   - Binds strictly to `127.0.0.1` (never `0.0.0.0` by default).
   - Protected by a per-installation bearer token (`0600`) and strict CORS rules to prevent arbitrary browser tabs from reading localhost activity data.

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

### Release 1 — macOS MVP (`Implemented`)
- **Background Daemon & Bundled App**: Direct child-process management from `Time.app` (for macOS TCC Accessibility inheritance) plus CLI `launchd` (`LaunchAgent`) support.
- **macOS Activity Collection**: CoreGraphics + `NSRunningApplication` active app detection and `AXUIElement` window titles with app-only fallback.
- **Idle & Lock Accuracy**: Configurable AFK/idle threshold (default 120s) and automatic screen-lock detection.
- **Local Storage & Seed Catalog**: SQLite WAL (`v3`), interval merging, and 16-category macOS seed catalog (`seed_catalog.tsv`).
- **Toggl-Style Manual Time Tracking**: Menu bar quick timer + Control Plane `Timer` view with inline editing and date/time popover.
- **Categorization, Privacy, Reports & Exports**: Compiled priority-ordered rules, pre-persistence redaction/ignore with write-invalidated caching, `/api/v1/*` REST API, CLI (`start`, `stop`, `status`, `doctor`, `export`), JSON/CSV export, and Reports & Invoices with HTML/PDF export.

### Release 2 — Rich Context & Insights
- Opt-in browser domain/URL extraction (without full page content).
- Live Server-Sent Events (SSE) stream for real-time updates.
- Focus goals, daily targets, and streak tracking.
- Optional media/call-aware idle suppression (e.g., avoid marking video calls or presentations as AFK).
- Interactive OpenAPI documentation.

### Release 3 — Cross-Platform & Ecosystem (`Windows and Linux Control Plane shipped`)
- Windows collector (`src/collector/windows.rs`) and the Rust Control Plane (`apps/desktop`, binary `time-desktop`). The Windows archive is `time-desktop.exe` and `time.exe`.
- Linux collector (`src/collector/linux.rs`) and the same Control Plane. X11, wlroots foreign-toplevel, and the GNOME Shell extension supply the focused window, with an app-level fallback when none of them answer.
- Windows categorization rules for exe names and AppUserModelIDs at priority 50. Linux `.desktop` ids stay at 55. macOS bundle ids stay at 60.
- IDE / Git repository / project-level context detection.
- Optional end-to-end encrypted sync between user-owned devices.

---

## Release 1 Non-Goals

- Cloud sync, user accounts, or hosted dashboards.
- AI/LLM-based automatic categorization.
