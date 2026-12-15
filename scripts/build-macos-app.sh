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
cp "$RUST_BIN" "$MACOS_DIR/time"
chmod +x "$MACOS_DIR/TimeApp" "$MACOS_DIR/time"

LOGO_SVG="$ROOT_DIR/assets/time_logo.svg"
LOGO_PNG="$ROOT_DIR/assets/time_logo.png"
if [ -f "$LOGO_PNG" ]; then
    cp "$LOGO_PNG" "$RESOURCES_DIR/time_logo.png"
fi

if [ -f "$LOGO_SVG" ] || [ -f "$LOGO_PNG" ]; then
    echo "==> Generating AppIcon.icns and MenuBarIcon.png from assets/..."
    TMP_ICON_DIR="$(mktemp -d)"
    RENDERED_PNG=""

    if [ -f "$LOGO_SVG" ]; then
        qlmanage -t -s 1024 -o "$TMP_ICON_DIR" "$LOGO_SVG" >/dev/null 2>&1 || true
        if [ -f "$TMP_ICON_DIR/time_logo.svg.png" ]; then
            RENDERED_PNG="$TMP_ICON_DIR/time_logo.svg.png"
        fi
    fi

    if [ -z "$RENDERED_PNG" ] && [ -f "$LOGO_PNG" ]; then
        RENDERED_PNG="$LOGO_PNG"
    fi

    if [ -n "$RENDERED_PNG" ]; then
        SQUARE_PNG="$TMP_ICON_DIR/square_1024.png"
        # Strip exterior white backdrop (if qlmanage added one) and center-fit onto a transparent 1024x1024 canvas
        CLANG_MODULE_CACHE_PATH="$ROOT_DIR/macos/.build/module-cache" \
        swift - "$RENDERED_PNG" "$SQUARE_PNG" <<'SWIFT'
import AppKit
import Foundation

let srcPath = CommandLine.arguments[1]
let dstPath = CommandLine.arguments[2]
guard let origImg = NSImage(contentsOfFile: srcPath),
      let tiff = origImg.tiffRepresentation,
      let srcRep = NSBitmapImageRep(data: tiff) else { exit(1) }

let w = srcRep.pixelsWide
let h = srcRep.pixelsHigh

// If corner pixel is opaque near-white, flood-fill exterior white pixels to transparent
if let corner = srcRep.colorAt(x: 0, y: 0),
   corner.alphaComponent > 0.9,
   corner.redComponent > 0.94,
   corner.greenComponent > 0.94,
   corner.blueComponent > 0.94 {
    var visited = [Bool](repeating: false, count: w * h)
    var queue: [(Int, Int)] = []
    queue.reserveCapacity(w * 2 + h * 2)

    func enqueue(_ x: Int, _ y: Int) {
        let idx = y * w + x
        if !visited[idx] {
            visited[idx] = true
            queue.append((x, y))
        }
    }

    for x in 0..<w { enqueue(x, 0); enqueue(x, h - 1) }
    for y in 0..<h { enqueue(0, y); enqueue(w - 1, y) }

    var head = 0
    while head < queue.count {
        let (x, y) = queue[head]
        head += 1
        guard let c = srcRep.colorAt(x: x, y: y) else { continue }
        if c.alphaComponent > 0.05 && c.redComponent > 0.93 && c.greenComponent > 0.93 && c.blueComponent > 0.93 {
            srcRep.setColor(NSColor(calibratedWhite: 1.0, alpha: 0.0), atX: x, y: y)
            if x > 0 { enqueue(x - 1, y) }
            if x + 1 < w { enqueue(x + 1, y) }
            if y > 0 { enqueue(x, y - 1) }
            if y + 1 < h { enqueue(x, y + 1) }
        }
    }
}

let cleanImg = NSImage(size: NSSize(width: w, height: h))
cleanImg.addRepresentation(srcRep)

let canvasSize = NSSize(width: 1024, height: 1024)
let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil,
    pixelsWide: 1024,
    pixelsHigh: 1024,
    bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true,
    isPlanar: false,
    colorSpaceName: .deviceRGB,
    bytesPerRow: 0,
    bitsPerPixel: 0
)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSColor.clear.set()
NSRect(origin: .zero, size: canvasSize).fill()

let padding: CGFloat = 96
let maxW = canvasSize.width - padding * 2
let maxH = canvasSize.height - padding * 2
let scale = min(maxW / max(1, cleanImg.size.width), maxH / max(1, cleanImg.size.height))
let drawW = cleanImg.size.width * scale
let drawH = cleanImg.size.height * scale
let drawRect = NSRect(
    x: (canvasSize.width - drawW) / 2,
    y: (canvasSize.height - drawH) / 2,
    width: drawW,
    height: drawH
)
cleanImg.draw(in: drawRect, from: .zero, operation: .sourceOver, fraction: 1.0)
NSGraphicsContext.restoreGraphicsState()

guard let png = rep.representation(using: .png, properties: [:]) else { exit(1) }
try png.write(to: URL(fileURLWithPath: dstPath))
SWIFT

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

        # Use the native transparent assets/time_logo.png for the 22x16pt (@2x = 44x32px) menu bar icon
        if [ -f "$LOGO_PNG" ]; then
            sips -z 32 44 "$LOGO_PNG" --out "$RESOURCES_DIR/MenuBarIcon.png" >/dev/null
        else
            sips -z 32 44 "$SQUARE_PNG" --out "$RESOURCES_DIR/MenuBarIcon.png" >/dev/null
        fi
    else
        echo "Warning: could not render logo from assets/" >&2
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

echo "==> Ad-hoc code-signing $APP_DIR..."
codesign --force --sign - "$MACOS_DIR/time"
codesign --force --sign - "$MACOS_DIR/TimeApp"
codesign --force --sign - --identifier com.time.tracker.app "$APP_DIR"

echo "==> Built $APP_DIR"
echo "Run with: open \"$APP_DIR\""
