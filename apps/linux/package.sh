#!/usr/bin/env bash
# Build the GTK Control Plane and pack it with the time daemon.
#
# Called by scripts/package-release.sh with TARGET, VERSION, and DIST_DIR set.
# The binary links the distro's GTK4 and libadwaita. This archive does not vendor them.
set -euo pipefail

: "${TARGET:?TARGET is required}"
: "${VERSION:?VERSION is required}"
: "${DIST_DIR:?DIST_DIR is required}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

case "$TARGET" in
    x86_64-unknown-linux-gnu) ARCH="x86_64" ;;
    aarch64-unknown-linux-gnu) ARCH="aarch64" ;;
    *) ARCH="$TARGET" ;;
esac

if ! command -v pkg-config >/dev/null 2>&1 || ! pkg-config --exists gtk4 libadwaita-1; then
    echo "GTK4 and libadwaita development packages are required to build time-linux" >&2
    exit 1
fi

cargo build --release --locked --manifest-path "$ROOT_DIR/apps/linux/Cargo.toml" --features ui --target "$TARGET"

APP="$ROOT_DIR/apps/linux/target/${TARGET}/release/time-linux"
DAEMON="$ROOT_DIR/target/${TARGET}/release/time"
if [[ ! -f "$APP" ]]; then
    echo "Linux app binary not found at $APP" >&2
    exit 1
fi
if [[ ! -f "$DAEMON" ]]; then
    echo "Daemon binary not found at $DAEMON" >&2
    exit 1
fi

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
cp "$APP" "$STAGE/time-linux"
cp "$DAEMON" "$STAGE/time"
mkdir -p "$STAGE/gnome-extension"
cp "$ROOT_DIR/apps/linux/gnome-extension/metadata.json" "$STAGE/gnome-extension/metadata.json"
cp "$ROOT_DIR/apps/linux/gnome-extension/extension.js" "$STAGE/gnome-extension/extension.js"

mkdir -p "$DIST_DIR"
ARCHIVE="$DIST_DIR/Time-${VERSION}-linux-${ARCH}.tar.gz"
rm -f "$ARCHIVE"
tar -C "$STAGE" -czf "$ARCHIVE" .
if [[ ! -s "$ARCHIVE" ]]; then
    echo "Archive was not created: $ARCHIVE" >&2
    exit 1
fi
echo "==> Wrote $ARCHIVE"
