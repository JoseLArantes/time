#!/usr/bin/env bash
# Publish the unpackaged WinUI tray app and zip it with the bundled daemon.
#
# Called by scripts/package-release.sh with TARGET, VERSION, and DIST_DIR set.
# x86_64-pc-windows-msvc writes dist/Time-<version>-windows-x86_64.zip.
# Any other Windows target uses the Rust triple in the zip name.
set -euo pipefail

: "${TARGET:?TARGET is required}"
: "${VERSION:?VERSION is required}"
: "${DIST_DIR:?DIST_DIR is required}"

if ! command -v dotnet >/dev/null 2>&1; then
    echo "dotnet SDK was not found on PATH" >&2
    exit 1
fi

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
APP_DIR="$ROOT_DIR/apps/windows/TimeApp"
PUBLISH="$APP_DIR/bin/publish-${TARGET}"
DAEMON="$ROOT_DIR/target/${TARGET}/release/time.exe"

case "$TARGET" in
    x86_64-pc-windows-msvc)
        RID="win-x64"
        ZIP_NAME="Time-${VERSION}-windows-x86_64.zip"
        ;;
    aarch64-pc-windows-msvc)
        RID="win-arm64"
        ZIP_NAME="Time-${VERSION}-${TARGET}.zip"
        ;;
    *)
        echo "No Windows tray runtime for ${TARGET}" >&2
        exit 1
        ;;
esac

if [[ ! -f "$DAEMON" ]]; then
    echo "Daemon binary not found at $DAEMON" >&2
    exit 1
fi

rm -rf "$PUBLISH"
dotnet publish "$APP_DIR/TimeApp.csproj" \
    --configuration Release \
    --runtime "$RID" \
    --self-contained true \
    --output "$PUBLISH"

cp "$DAEMON" "$PUBLISH/time.exe"

mkdir -p "$DIST_DIR"
ARCHIVE="$DIST_DIR/$ZIP_NAME"
rm -f "$ARCHIVE"
tar -C "$PUBLISH" -a -cf "$ARCHIVE" .
if [[ ! -s "$ARCHIVE" ]]; then
    echo "Archive was not created: $ARCHIVE" >&2
    exit 1
fi
echo "==> Wrote $ARCHIVE"
