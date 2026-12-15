# Time

[![CI](https://github.com/JoseLArantes/time/actions/workflows/ci.yml/badge.svg)](https://github.com/JoseLArantes/time/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/JoseLArantes/time?style=flat-square&label=release&color=E8B86D)](https://github.com/JoseLArantes/time/releases)
[![Downloads](https://img.shields.io/github/downloads/JoseLArantes/time/total?style=flat-square&label=downloads&color=34D399)](https://github.com/JoseLArantes/time/releases)
![Platforms](https://img.shields.io/badge/platforms-macOS%2013%2B%20%7C%20Linux%20%26%20Windows%20soon-blue?style=flat-square)
![Stack](https://img.shields.io/badge/built%20with-Rust%20%C2%B7%20SwiftUI-0F172A?style=flat-square)
![Privacy](https://img.shields.io/badge/privacy-100%25%20Local%20%C2%B7%20SQLite-10B981?style=flat-square)

**Time** is a private, automatic time tracker for your computer. It quietly records which apps and projects you spend your time on, lets you start a 1-click manual timer whenever you want, and turns your day into clean reports and client-ready invoices — **without ever sending your data to the cloud**.

---

## Supported Platforms

| Platform | Status | Notes |
| --- | --- | --- |
| **macOS** (13+) | **Available now** | Native menu bar app (`Time.app`) + background tracker |
| **Linux** | **Coming soon** | Core engine & systemd autostart ready; desktop app in progress |
| **Windows** | **Coming soon** | Core engine & folder layout ready; desktop app in progress |

---

## Installation

### macOS

1. **Download or build `Time.app`**:
   - If you received a release build, move **`Time.app`** into your **Applications** folder.
   - *(Building from source? See [Build from Source](#build-from-source) below.)*
2. **Open Time**:
   - Double-click **Time** in Applications.
   - A small **Time** icon appears in the top-right macOS menu bar — click it anytime to start a quick timer, see today's focus score, or open the full **Control Plane** window.
3. **Optional: Enable Window & Tab Titles**:
   - By default, macOS lets Time see which app you are using (for example, *Safari* or *Xcode*).
   - If you also want Time to record **window and browser tab titles** (for example, *Client Proposal.docx*), grant Accessibility permission:
     1. Open **System Settings → Privacy & Security → Accessibility**.
     2. Click **`+`** (or toggle **Time** on) and select **Time.app**.
   - You can skip this step anytime — Time still tracks app usage and manual timers without it.

### Linux & Windows

Native desktop installers for **Linux** and **Windows** are coming soon. The shared tracking engine, database, and local API are already structured for cross-platform support.

---

## What You Can Do With Time

- **Automatic Time Tracking**: Quietly tracks active apps, pauses automatically when you step away or lock your screen, and merges consecutive sessions so your timeline stays clean.
- **1-Click Manual Timer**: Click the menu bar icon, type *"What are you working on?"*, pick a category, and press play — or log and edit past sessions anytime.
- **Reports & Invoices**: Filter your work by date, source (automatic, manual, or combined), and category; apply billing rounding rules; add your name and hourly rate; and export clean **HTML** or **PDF** reports and invoices.
- **100% Private & Local**: All history stays on your own computer in a local database. You can also add privacy rules to ignore specific apps or hide sensitive window titles before anything is saved.
- **Smart Categories**: Comes pre-loaded with 16 everyday categories (Development, Design, Browsers, Communication, Entertainment, and more) with productivity weights you can customize anytime.

---

## For Developers & Contributors

### Repository Structure

- `src/` — Cross-platform Rust core (`analytics`, `api`, `cli`, `collector/{macos,linux,windows}`, `config`, `daemon`, `pipeline`, `rules`, `storage`)
- `apps/macos/` — Native SwiftUI + AppKit app (`TimeCore` library, `TimeApp`, and `TimeCoreTests`)
- `apps/linux/` & `apps/windows/` — Upcoming native desktop clients
- `scripts/build-macos-app.sh` — Builds the release Rust binary and signed `dist/Time.app` bundle (`--arch arm64|x86_64`)
- `scripts/package-release.sh` — Builds a versioned CLI archive for one Rust target. On macOS it also builds `Time.app`. An executable `apps/<os>/package.sh` is run when present, so Linux and Windows desktop apps can join the same pipeline later.

### Build from Source

**macOS app bundle** (requires Rust toolchain + Xcode / Swift 5.9+):

```bash
./scripts/build-macos-app.sh
open dist/Time.app
```

**Rust CLI / daemon** (macOS, Linux, Windows):

```bash
cargo build --release
cargo run -- doctor
cargo run -- start        # add --install-autostart to run at login
cargo run -- status
cargo run -- export --format csv
```

### Testing

```bash
# Rust unit + API integration tests
cargo test

# Swift TimeCore unit tests (macOS)
swift test --package-path apps/macos
```

### Continuous integration

Pull requests and merges to `main` run `cargo fmt`, Clippy, Rust tests, and the macOS Swift tests. A merge to `main` also builds release packages:

| Target | Archive |
| --- | --- |
| macOS Apple silicon (`aarch64-apple-darwin`) | `time` CLI and `Time.app` |
| macOS Intel (`x86_64-apple-darwin`) | `time` CLI and `Time.app` |
| Linux x86_64 and arm64 | `time` CLI |
| Windows x86_64 | `time` CLI |

```bash
bash scripts/package-release.sh x86_64-unknown-linux-gnu
```

### Releases

[release-please](https://github.com/googleapis/release-please) opens a Release PR from [Conventional Commits](https://www.conventionalcommits.org/) on `main`. The first release is **v1.0.0** (`release-as` in `release-please-config.json`). After that release is merged, remove `release-as` so later versions bump from commit types (`feat` minor, `fix` patch, `feat!` major). CI fails on `main` once `v1.0.0` exists if `release-as` is still set. Merging the Release PR tags the version and attaches the platform packages to the GitHub release.

### License

Time is released under the [MIT License](LICENSE). Copyright (c) 2026 [Jose Arantes](https://github.com/JoseLArantes).

### Further Reading

- [Product Specification](PRODUCT.md) — Vision, principles, performance targets, and release roadmap.
- [Architecture](ARCHITECTURE.md) — System design, module layout, SQLite schema, REST API surface, and security model.
- [Agent Guidelines](AGENTS.md) — Architectural, security, and Rust coding standards for contributors and AI agents.
