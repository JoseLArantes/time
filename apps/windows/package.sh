#!/usr/bin/env bash
# Build the shared Rust Control Plane and zip it with time.exe.
#
# Called by scripts/package-release.sh with TARGET, VERSION, and DIST_DIR set.
# x86_64-pc-windows-msvc writes dist/Time-<version>-windows-x86_64.zip.
# The zip contains time-desktop.exe and time.exe only. No .NET runtime, no Windows
# App SDK, and no GTK DLLs.
set -euo pipefail

: "${TARGET:?TARGET is required}"
: "${VERSION:?VERSION is required}"
: "${DIST_DIR:?DIST_DIR is required}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

case "$TARGET" in
    *windows*) ;;
    *)
        echo "No Windows package for ${TARGET}" >&2
        exit 1
        ;;
esac

case "$TARGET" in
    x86_64-pc-windows-msvc)
        ZIP_NAME="Time-${VERSION}-windows-x86_64.zip"
        ;;
    *)
        ZIP_NAME="Time-${VERSION}-${TARGET}.zip"
        ;;
esac

cargo build --release --locked --manifest-path "$ROOT_DIR/apps/desktop/Cargo.toml" --target "$TARGET"

APP="$ROOT_DIR/apps/desktop/target/${TARGET}/release/time-desktop.exe"
DAEMON="$ROOT_DIR/target/${TARGET}/release/time.exe"
if [[ ! -f "$APP" ]]; then
    echo "Desktop binary not found at $APP" >&2
    exit 1
fi
if [[ ! -f "$DAEMON" ]]; then
    echo "Daemon binary not found at $DAEMON" >&2
    exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp "$APP" "$STAGE/time-desktop.exe"
cp "$DAEMON" "$STAGE/time.exe"

mkdir -p "$DIST_DIR"
ARCHIVE="$DIST_DIR/$ZIP_NAME"
rm -f "$ARCHIVE"
tar -C "$STAGE" -a -cf "$ARCHIVE" time-desktop.exe time.exe
if [[ ! -s "$ARCHIVE" ]]; then
    echo "Archive was not created: $ARCHIVE" >&2
    exit 1
fi
echo "==> Wrote $ARCHIVE ($(du -h "$ARCHIVE" | awk '{print $1}'))"
ls -lh "$STAGE"
