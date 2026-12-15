# Time

## What is Time?

Time is a local-first time tracker for your computer. It runs quietly as a background daemon, records how time is spent across applications and windows, supports Toggl-style manual time tracking from the menu bar, and exposes everything through a secure local REST API and native macOS app.

Inspired by RescueTime and Toggl, and built in Rust + SwiftUI, it is designed to be fast, low-resource, reliable, and private by default.

## Key Highlights

- **Local-First & Private**: All activity data stays on your machine in SQLite—no cloud uploads, no telemetry, and pre-persistence ignore/redaction rules.
- **Automatic + Manual Tracking**: Automatic app/window tracking paired with a low-friction Toggl-style timer in the macOS menu bar and Control Plane.
- **Pre-Seeded macOS Catalog**: Ships with a 16-category taxonomy, productivity weights (`-2` to `+2`), and rules for common macOS dev, design, and web tools.
- **Low Resource Footprint**: Interval merging and size-optimized release builds (`~8.7 MB` total for `Time.app` including the bundled Rust daemon).
- **Secure Local REST API**: Binds to `127.0.0.1` with bearer token authentication and strict CORS protection.

## Release 1

Release 1 targets **macOS**.

## Quick Start

```bash
# Build the binary
cargo build --release

# Check permissions, SQLite WAL health, and API status
cargo run -- doctor

# Start the background daemon (or add --install-launchd for login startup)
cargo run -- start

# Check live daemon status
cargo run -- status

# Export recorded spans (json or csv)
cargo run -- export --format csv
```

## Frontend

**Time** includes a native macOS menu bar application (`Time.app`) built with SwiftUI + AppKit (`macos/`). It runs as a top menu bar icon (`LSUIElement = true`), bundles the Rust `time` daemon, and displays the dark Control Plane window on demand:

```bash
./scripts/build-macos-app.sh
open dist/Time.app
```

## Documentation

- [Product Specification](PRODUCT.md) — Vision, principles, performance targets, and release roadmap.
- [Architecture](ARCHITECTURE.md) — System design, module layout, SQLite schema, REST API surface, and security model.
- [Agent Guidelines](AGENTS.md) — Architectural, security, and Rust coding standards for contributors and AI agents.