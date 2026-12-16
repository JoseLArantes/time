# Time

[![CI](https://github.com/JoseLArantes/time/actions/workflows/ci.yml/badge.svg)](https://github.com/JoseLArantes/time/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/JoseLArantes/time?style=flat-square&label=release&color=E8B86D)](https://github.com/JoseLArantes/time/releases)
[![Downloads](https://img.shields.io/github/downloads/JoseLArantes/time/total?style=flat-square&label=downloads&color=34D399)](https://github.com/JoseLArantes/time/releases)
![Platforms](https://img.shields.io/badge/platforms-macOS%2013%2B%20%7C%20Windows%2010%2B%20%7C%20Linux-blue?style=flat-square)
![Stack](https://img.shields.io/badge/built%20with-Rust%20%C2%B7%20SwiftUI%20%C2%B7%20Slint-0F172A?style=flat-square)
![Privacy](https://img.shields.io/badge/privacy-100%25%20Local%20%C2%B7%20SQLite-10B981?style=flat-square)

**Time** is a private, automatic time tracker for your computer. It quietly records which apps and projects you spend your time on, lets you start a 1-click manual timer whenever you want, and turns your day into clean reports and client-ready invoices — **without ever sending your data to the cloud**.

---

## Supported Platforms

| Platform | Status | Notes |
| --- | --- | --- |
| **macOS** (13+) | **Available now** | Native menu bar app (`Time.app`) + background tracker |
| **Linux** | **Available now** | Rust Control Plane, tray, and X11/Wayland collector |
| **Windows** (10+) | **Available now** | Rust Control Plane (`time-desktop.exe`) + background daemon |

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

### Windows

1. Download `Time-<version>-windows-x86_64.zip` from a release, or build it with `scripts/package-release.sh` on Windows.
2. Unzip it and run **time-desktop.exe**. The zip is that program and **time.exe** only.
3. The window lists Overview, Day, Timer, Timeline, Reports, Categories, Rules & Privacy, and Settings. It talks to the daemon on `127.0.0.1:5600`. If health fails, it starts `time.exe --data-dir %LOCALAPPDATA%\time daemon` and stops only that child on quit.
4. **Run app at login** writes `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\TimeDesktop.cmd`. **Run daemon at login** runs `time start --install-autostart`, which writes a separate `Time.cmd`.
5. Windows reads the foreground window from the interactive desktop. There is no Accessibility prompt. If an app is running elevated, Time keeps the window title and falls back when the process path cannot be opened. New databases categorize common Windows exe names and AppUserModelIDs.

### Linux

1. Download `Time-<version>-linux-<arch>.tar.gz` from a release, or build it with `scripts/package-release.sh` on Linux.
2. Unpack it and run **time-desktop**. The window lists Overview, Day, Timer, Timeline, Reports, Categories, Rules & Privacy, and Settings. A status icon offers Show, Start daemon, and Quit.
3. The app talks to the daemon on `127.0.0.1:5600`. If health fails, it starts `time --data-dir $XDG_DATA_HOME/time daemon` and stops only that child on quit.
4. **Run app at login** writes `~/.config/autostart/time.desktop`. **Run daemon at login** runs `time start --install-autostart` or `time stop --uninstall-autostart`.
5. X11 and wlroots compositors report the focused window directly. On GNOME, copy `gnome-extension` to `~/.local/share/gnome-shell/extensions/time-tracker@time.local` and enable Time. Without a window source, Time keeps tracking the desktop name, idle, and lock.

---

## What You Can Do With Time

- **Automatic Time Tracking**: Quietly tracks active apps, pauses automatically when you step away or lock your screen, and merges consecutive sessions so your timeline stays clean.
- **1-Click Manual Timer**: Click the menu bar icon, type *"What are you working on?"*, pick a category, and press play — or log and edit past sessions anytime.
- **Reports & Invoices**: Filter your work by date, source (automatic, manual, or combined), and category; apply billing rounding rules; add your name and hourly rate; and export an invoice. macOS writes HTML and PDF. Linux and Windows write HTML and a plain-text file you can print. No PDF runtime is bundled with the desktop app.
- **100% Private & Local**: All history stays on your own computer in a local database. You can also add privacy rules to ignore specific apps or hide sensitive window titles before anything is saved.
- **Smart Categories**: Comes pre-loaded with 16 everyday categories (Development, Design, Browsers, Communication, Entertainment, and more) with productivity weights you can customize anytime.

---

## For Developers & Contributors

### Repository Structure

- `src/` — Cross-platform Rust core (`analytics`, `api`, `cli`, `collector/{macos,linux,windows}`, `config`, `daemon`, `pipeline`, `rules`, `storage`)
- `apps/macos/` — Native SwiftUI + AppKit app (`TimeCore` library, `TimeApp`, and `TimeCoreTests`)
- `apps/desktop/` — Rust Control Plane for Linux and Windows (`time-desktop`, Slint). Sections: Overview, Day, Timer, Timeline, Reports, Categories, Rules & Privacy, Settings
- `apps/linux/` — GNOME Shell extension and the Linux package script
- `apps/windows/` — Windows package script. `TimeApp/` is the previous WinUI project and is not shipped
- `scripts/build-macos-app.sh` — Builds the release Rust binary and signed `dist/Time.app` bundle (`--arch arm64|x86_64`)
- `scripts/package-release.sh` — Builds a versioned CLI archive for one Rust target. On macOS it also builds `Time.app`. On Windows, `apps/windows/package.sh` writes `dist/Time-<version>-windows-x86_64.zip` containing `time-desktop.exe` and `time.exe`. On Linux, `apps/linux/package.sh` packs `time-desktop`, the daemon, and the Shell extension into `dist/Time-<version>-linux-<arch>.tar.gz`.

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

# Desktop Control Plane tests (Day engine, reports, paths). Compiles the Slint window; does not need a display.
cargo test --manifest-path apps/desktop/Cargo.toml
```

### Continuous integration

Pull requests and merges to `main` run `cargo fmt`, Clippy, Rust tests, and the macOS Swift tests. A merge to `main` also builds release packages:

| Target | Archive |
| --- | --- |
| macOS Apple silicon (`aarch64-apple-darwin`) | `time` CLI and `Time.app` |
| macOS Intel (`x86_64-apple-darwin`) | `time` CLI and `Time.app` |
| Linux x86_64 and arm64 | `time` CLI and `Time-<version>-linux-<arch>.tar.gz` |
| Windows x86_64 | `time` CLI and `Time-<version>-windows-x86_64.zip` (`time-desktop.exe` + `time.exe`) |

```bash
bash scripts/package-release.sh x86_64-unknown-linux-gnu
```

### Releases

[release-please](https://github.com/googleapis/release-please) opens a Release PR from [Conventional Commits]

### License

Time is released under the [MIT License](LICENSE). 
Copyright (c) 2026 [Jose Arantes](https://github.com/JoseLArantes).
