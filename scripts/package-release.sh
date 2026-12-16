#!/usr/bin/env bash
# Build a versioned release archive for one Rust target triple.
#
# Usage: scripts/package-release.sh <target-triple>
#
# Always writes dist/time-<version>-<target>.tar.gz (or .zip on Windows targets)
# containing the `time` binary. macOS targets, when packaged on macOS, also
# build Time.app via scripts/build-macos-app.sh.
#
# An executable platform hook runs after the CLI archive when present:
#   apps/windows/package.sh  — Rust Control Plane + time.exe (Time-<version>-windows-x86_64.zip)
#   apps/linux/package.sh    — Rust Control Plane + daemon + GNOME extension
#   apps/macos/package.sh
# The hook receives TARGET, VERSION, and DIST_DIR in the environment and runs
# after the CLI archive (and, on macOS, after Time.app) is produced.
set -euo pipefail

if [[ $# -ne 1 ]]; then
    echo "Usage: scripts/package-release.sh <rust-target-triple>" >&2
    exit 1
fi

TARGET="$1"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
mkdir -p "$DIST_DIR"

VERSION="$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$ROOT_DIR/Cargo.toml" | head -n 1)"
if [[ -z "$VERSION" ]]; then
    echo "Failed to read version from Cargo.toml" >&2
    exit 1
fi

case "$TARGET" in
    *windows*) BIN_NAME="time.exe" ;;
    *) BIN_NAME="time" ;;
esac

if ! rustup target list --installed | grep -Fxq "$TARGET"; then
    rustup target add "$TARGET"
fi

echo "==> Building time ${VERSION} for ${TARGET}"
cargo build --release --locked --manifest-path "$ROOT_DIR/Cargo.toml" --target "$TARGET"

BIN_PATH="$ROOT_DIR/target/${TARGET}/release/${BIN_NAME}"
if [[ ! -f "$BIN_PATH" ]]; then
    echo "Binary not found at $BIN_PATH" >&2
    exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp "$BIN_PATH" "$STAGE/${BIN_NAME}"

case "$TARGET" in
    *windows*)
        ARCHIVE="$DIST_DIR/time-${VERSION}-${TARGET}.zip"
        rm -f "$ARCHIVE"
        tar -C "$STAGE" -a -cf "$ARCHIVE" "$BIN_NAME"
        ;;
    *)
        ARCHIVE="$DIST_DIR/time-${VERSION}-${TARGET}.tar.gz"
        rm -f "$ARCHIVE"
        tar -C "$STAGE" -czf "$ARCHIVE" "$BIN_NAME"
        ;;
esac

if [[ ! -s "$ARCHIVE" ]]; then
    echo "Archive was not created: $ARCHIVE" >&2
    exit 1
fi
echo "==> Wrote $ARCHIVE"

if [[ "$TARGET" == *-apple-darwin && "$(uname -s)" == "Darwin" ]]; then
    case "$TARGET" in
        aarch64-apple-darwin) ARCH="arm64" ;;
        x86_64-apple-darwin) ARCH="x86_64" ;;
        *)
            echo "No Time.app arch mapping for $TARGET" >&2
            exit 1
            ;;
    esac
    "$ROOT_DIR/scripts/build-macos-app.sh" --arch "$ARCH" --skip-rust
elif [[ "$TARGET" == *-apple-darwin ]]; then
    echo "Skipping Time.app: macOS bundles are built on macOS runners."
fi

case "$TARGET" in
    *linux*) PLATFORM_DIR="$ROOT_DIR/apps/linux" ;;
    *windows*) PLATFORM_DIR="$ROOT_DIR/apps/windows" ;;
    *-apple-darwin) PLATFORM_DIR="$ROOT_DIR/apps/macos" ;;
    *) PLATFORM_DIR="" ;;
esac

if [[ -n "$PLATFORM_DIR" && -x "$PLATFORM_DIR/package.sh" ]]; then
    echo "==> Running $PLATFORM_DIR/package.sh"
    TARGET="$TARGET" VERSION="$VERSION" DIST_DIR="$DIST_DIR" "$PLATFORM_DIR/package.sh"
fi
