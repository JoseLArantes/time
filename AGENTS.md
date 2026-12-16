# AGENTS.md

Instructions for AI coding agents working in the **Time** repository.

## Project Overview

**Time** is a local-first, privacy-by-design time tracker built in Rust (inspired by RescueTime). It runs as a background daemon, stores activity spans in local SQLite, and serves data over a secure local REST API for external frontends and the CLI. Release 1 targets **macOS**. Linux and Windows share one Rust Control Plane (`apps/desktop`, Slint, binary `time-desktop`) with the same eight sections as the macOS window, including Day. The Windows zip is that binary plus `time.exe`.

Read these baseline documents before making architectural or feature changes:
- [PRODUCT.md](PRODUCT.md) — Product vision, principles, performance targets, and release roadmap.
- [ARCHITECTURE.md](ARCHITECTURE.md) — Module layout, SQLite schema, REST API surface, macOS integration, and security model.

---

## Architectural Invariants

1. **Strict Platform Isolation**
   - All macOS-specific APIs (`NSWorkspace`, `CoreGraphics`, `AXUIElement`, `launchd` helpers) must live behind the `PlatformWatcher` trait inside `src/collector/`.
   - All Win32 APIs (`GetForegroundWindow`, `WTSQuerySessionInformationW`, property stores, version resources) must live in `src/collector/windows.rs` behind the same trait.
   - X11, Wayland, and D-Bus calls stay in `src/collector/linux.rs`. Desktop-id and session helpers that do not touch a display live in `src/collector/linux_identity.rs` and compile on every OS.
   - Never leak OS-specific types into `pipeline`, `storage`, `rules`, or `api`.

2. **Minimal `unsafe` Surface**
   - Avoid `unsafe` outside small, well-documented FFI wrappers in `src/collector/macos.rs` and `src/collector/windows.rs`.
   - Every `unsafe` block must include a `// SAFETY: ...` comment explaining the invariants.

3. **Low Resource Footprint**
   - Keep the daemon lightweight (`< 1%` avg CPU, `< 20 MB` RSS target).
   - Prefer event-driven OS notifications and interval merging over high-frequency polling or redundant DB writes.

---

## Security & Privacy Invariants

1. **Localhost-Only by Default**: Bind the REST API to `127.0.0.1`. Never bind `0.0.0.0` without explicit user configuration and warning.
2. **Auth & CORS**: Enforce bearer token authentication and strict CORS rules on `/api/v1/*` endpoints so arbitrary browser tabs cannot read localhost activity data.
3. **Log Hygiene**: Never log raw `window_title` or URL/domain values at `INFO`, `WARN`, or `ERROR` levels.
4. **Pre-Persistence Redaction**: Evaluate privacy ignore/redaction rules in the pipeline *before* writing anything to SQLite.
5. **File Permissions**: Ensure token, config, and SQLite database files are created with restrictive permissions (`0600` for files, `0700` for directories).

---

## Rust Coding Standards

- Format and lint checks must pass before finishing any code change:
  - `cargo fmt --check`
  - `cargo clippy --all-targets -- -D warnings`
  - `cargo test`
- **Error Handling**:
  - Do not use `.unwrap()` or `.expect()` in daemon, pipeline, storage, or API request paths.
  - Use `thiserror` for structured domain/library errors and `anyhow` at CLI/top-level boundaries.
- **Graceful Degradation**:
  - If macOS Accessibility permission is missing or revoked, fall back to app-level tracking and surface the status cleanly — never panic or crash the daemon.

---

## Documentation Hygiene

- Keep `PRODUCT.md`, `ARCHITECTURE.md`, and `README.md` in sync when adding endpoints, changing the database schema, altering CLI commands, or adjusting release scope.
