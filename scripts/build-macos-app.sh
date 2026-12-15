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
LOGO_W_SVG="$ROOT_DIR/assets/time_logo_w.svg"
LOGO_PNG="$ROOT_DIR/assets/time_logo.png"
LOGO_W_PNG="$ROOT_DIR/assets/time_logo_w.png"

if [ -f "$LOGO_SVG" ] || [ -f "$LOGO_W_SVG" ]; then
    echo "==> Rasterizing SVG logos and generating AppIcon.icns..."
    TMP_ICON_DIR="$(mktemp -d)"
    SQUARE_PNG="$TMP_ICON_DIR/square_1024.png"

    CLANG_MODULE_CACHE_PATH="$ROOT_DIR/macos/.build/module-cache" \
    swift - "$LOGO_SVG" "$LOGO_W_SVG" "$RESOURCES_DIR" "$SQUARE_PNG" <<'SWIFT'
import AppKit
import Foundation
import WebKit

final class SvgRenderer: NSObject, WKNavigationDelegate {
    private let webView: WKWebView
    private var done: (() -> Void)?

    init(size: Int) {
        let cfg = WKWebViewConfiguration()
        let frame = NSRect(x: 0, y: 0, width: size, height: size)
        self.webView = WKWebView(frame: frame, configuration: cfg)
        self.webView.setValue(false, forKey: "drawsBackground")
        super.init()
        self.webView.navigationDelegate = self
    }

    func render(svgPath: String, pixelSize: Int) -> NSImage? {
        guard let svg = try? String(contentsOfFile: svgPath, encoding: .utf8) else { return nil }
        let html = """
        <!doctype html><html><head><style>
        html,body{margin:0;padding:0;width:100%;height:100%;background:transparent;display:flex;align-items:center;justify-content:center;overflow:hidden;}
        svg{width:100%;height:100%;display:block;}
        </style></head><body>\(svg)</body></html>
        """

        let sem = DispatchSemaphore(value: 0)
        var resultImage: NSImage?

        DispatchQueue.main.async {
            self.done = {
                let snapCfg = WKSnapshotConfiguration()
                snapCfg.rect = NSRect(x: 0, y: 0, width: pixelSize, height: pixelSize)
                snapCfg.snapshotWidth = NSNumber(value: pixelSize)
                self.webView.takeSnapshot(with: snapCfg) { image, _ in
                    resultImage = image
                    sem.signal()
                }
            }
            self.webView.loadHTMLString(html, baseURL: nil)
        }

        while sem.wait(timeout: .now() + 0.01) == .timedOut {
            RunLoop.current.run(mode: .default, before: Date().addingTimeInterval(0.01))
        }
        return resultImage
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        done?()
        done = nil
    }
}

func savePNG(_ image: NSImage, pixelSize: Int, to path: String) {
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: pixelSize,
        pixelsHigh: pixelSize,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    )!
    rep.size = NSSize(width: pixelSize, height: pixelSize)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSColor.clear.set()
    NSRect(x: 0, y: 0, width: pixelSize, height: pixelSize).fill()
    image.draw(in: NSRect(x: 0, y: 0, width: pixelSize, height: pixelSize), from: .zero, operation: .sourceOver, fraction: 1.0)
    NSGraphicsContext.restoreGraphicsState()
    if let data = rep.representation(using: .png, properties: [:]) {
        try? data.write(to: URL(fileURLWithPath: path))
    }
}

func saveAppIconTile(_ fg: NSImage, to path: String) {
    let size = 1024
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: size,
        pixelsHigh: size,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    )!
    rep.size = NSSize(width: size, height: size)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSColor.clear.set()
    NSRect(x: 0, y: 0, width: size, height: size).fill()

    // macOS dark obsidian squircle tile (#0E1116) with 100px outer margin
    let tileRect = NSRect(x: 100, y: 100, width: 824, height: 824)
    let tilePath = NSBezierPath(roundedRect: tileRect, xRadius: 185, yRadius: 185)
    NSColor(calibratedRed: 14/255, green: 17/255, blue: 22/255, alpha: 1.0).setFill()
    tilePath.fill()

    NSColor(calibratedWhite: 1.0, alpha: 0.10).setStroke()
    tilePath.lineWidth = 3
    tilePath.stroke()

    let logoRect = NSRect(x: 212, y: 212, width: 600, height: 600)
    fg.draw(in: logoRect, from: .zero, operation: .sourceOver, fraction: 1.0)
    NSGraphicsContext.restoreGraphicsState()

    if let data = rep.representation(using: .png, properties: [:]) {
        try? data.write(to: URL(fileURLWithPath: path))
    }
}

let svgPath = CommandLine.arguments[1]
let svgWhitePath = CommandLine.arguments[2]
let resourcesDir = CommandLine.arguments[3]
let squareOut = CommandLine.arguments[4]

let _ = NSApplication.shared

if FileManager.default.fileExists(atPath: svgPath) {
    if let img36 = SvgRenderer(size: 36).render(svgPath: svgPath, pixelSize: 36) {
        savePNG(img36, pixelSize: 36, to: "\(resourcesDir)/MenuBarIcon.png")
    }
    if let img256 = SvgRenderer(size: 256).render(svgPath: svgPath, pixelSize: 256) {
        savePNG(img256, pixelSize: 256, to: "\(resourcesDir)/time_logo.png")
    }
}

let whiteSource = FileManager.default.fileExists(atPath: svgWhitePath) ? svgWhitePath : svgPath
if FileManager.default.fileExists(atPath: whiteSource) {
    if let img256w = SvgRenderer(size: 256).render(svgPath: whiteSource, pixelSize: 256) {
        savePNG(img256w, pixelSize: 256, to: "\(resourcesDir)/time_logo_w.png")
    }
    if let img768w = SvgRenderer(size: 768).render(svgPath: whiteSource, pixelSize: 768) {
        saveAppIconTile(img768w, to: squareOut)
    }
}
SWIFT

    if [ -f "$SQUARE_PNG" ]; then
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
    else
        echo "Warning: failed to rasterize SVG app icon" >&2
    fi
    rm -rf "$TMP_ICON_DIR"
elif [ -f "$LOGO_PNG" ]; then
    cp "$LOGO_PNG" "$RESOURCES_DIR/time_logo.png"
    sips -Z 36 "$LOGO_PNG" --out "$RESOURCES_DIR/MenuBarIcon.png" >/dev/null
    [ -f "$LOGO_W_PNG" ] && cp "$LOGO_W_PNG" "$RESOURCES_DIR/time_logo_w.png"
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
