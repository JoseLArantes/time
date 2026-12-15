#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/Time.app"
CONTENTS_DIR="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"

echo "==> Building Rust daemon (release)..."
cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml"

echo "==> Building native macOS SwiftUI app (release)..."
mkdir -p "$ROOT_DIR/macos/.build/module-cache"
CLANG_MODULE_CACHE_PATH="$ROOT_DIR/macos/.build/module-cache" \
SWIFTPM_MODULECACHE_OVERRIDE="$ROOT_DIR/macos/.build/module-cache" \
swift build --package-path "$ROOT_DIR/macos" -c release --disable-sandbox

SWIFT_BIN="$ROOT_DIR/macos/.build/release/TimeApp"
RUST_BIN="$ROOT_DIR/target/release/time"

echo "==> Assembling $APP_DIR..."
rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"

cp "$SWIFT_BIN" "$MACOS_DIR/TimeApp"
cp "$RUST_BIN" "$RESOURCES_DIR/time"
chmod +x "$MACOS_DIR/TimeApp" "$RESOURCES_DIR/time"

LOGO_SVG="$ROOT_DIR/assets/time_logo.svg"
if [ -f "$LOGO_SVG" ]; then
    echo "==> Generating AppIcon.icns and MenuBarIcon.png from assets/time_logo.svg..."
    TMP_ICON_DIR="$(mktemp -d)"
    qlmanage -t -s 1024 -o "$TMP_ICON_DIR" "$LOGO_SVG" >/dev/null 2>&1 || true
    RENDERED_PNG="$TMP_ICON_DIR/time_logo.svg.png"

    if [ -f "$RENDERED_PNG" ]; then
        # Pad to an exact 1024x1024 square canvas so iconutil accepts every size
        SQUARE_PNG="$TMP_ICON_DIR/square_1024.png"
        sips -z 1024 1024 "$RENDERED_PNG" --out "$SQUARE_PNG" >/dev/null

        ICONSET_DIR="$TMP_ICON_DIR/AppIcon.iconset"
        mkdir -p "$ICONSET_DIR"
        sips -z 16 16     "$SQUARE_PNG" --out "$ICONSET_DIR/icon_16x16.png" >/dev/null
        sips -z 32 32     "$SQUARE_PNG" --out "$ICONSET_DIR/icon_16x16@2x.png" >/dev/null
        sips -z 32 32     "$SQUARE_PNG" --out "$ICONSET_DIR/icon_32x32.png" >/dev/null
        sips -z 64 64     "$SQUARE_PNG" --out "$ICONSET_DIR/icon_32x32@2x.png" >/dev/null
        sips -z 128 128   "$SQUARE_PNG" --out "$ICONSET_DIR/icon_128x128.png" >/dev/null
        sips -z 256 256   "$SQUARE_PNG" --out "$ICONSET_DIR/icon_128x128@2x.png" >/dev/null
        sips -z 256 256   "$SQUARE_PNG" --out "$ICONSET_DIR/icon_256x256.png" >/dev/null
        sips -z 512 512   "$SQUARE_PNG" --out "$ICONSET_DIR/icon_256x256@2x.png" >/dev/null
        sips -z 512 512   "$SQUARE_PNG" --out "$ICONSET_DIR/icon_512x512.png" >/dev/null
        sips -z 1024 1024 "$SQUARE_PNG" --out "$ICONSET_DIR/icon_512x512@2x.png" >/dev/null

        iconutil -c icns "$ICONSET_DIR" -o "$RESOURCES_DIR/AppIcon.icns"
        sips -z 36 36 "$SQUARE_PNG" --out "$RESOURCES_DIR/MenuBarIcon.png" >/dev/null
    else
        echo "Warning: qlmanage did not render $LOGO_SVG" >&2
    fi
    rm -rf "$TMP_ICON_DIR"
fi

cat > "$CONTENTS_DIR/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>TimeApp</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>com.time.tracker.app</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Time</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

touch "$APP_DIR"
echo "==> Built $APP_DIR"
echo "Run with: open \"$APP_DIR\""
