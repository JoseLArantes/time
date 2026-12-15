import AppKit
import SwiftUI
import TimeCore

final class AppDelegate: NSObject, NSApplicationDelegate {
    var onTerminate: (() -> Void)?

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.setActivationPolicy(.accessory)
        if let iconURL = Bundle.main.url(forResource: "AppIcon", withExtension: "icns"),
           let appIcon = NSImage(contentsOf: iconURL) {
            NSApp.applicationIconImage = appIcon
        }
    }

    func applicationWillTerminate(_ notification: Notification) {
        onTerminate?()
    }
}

@main
struct TimeAppMain: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate
    @StateObject private var store = AppStore()

    private var menuBarIcon: NSImage? {
        guard let url = Bundle.main.url(forResource: "MenuBarIcon", withExtension: "png"),
              let img = NSImage(contentsOf: url) else {
            return nil
        }
        let raw = img.size
        let targetHeight: CGFloat = 18
        let targetWidth = raw.height > 0 ? targetHeight * (raw.width / raw.height) : targetHeight
        img.size = NSSize(width: targetWidth, height: targetHeight)
        img.isTemplate = true
        return img
    }

    var body: some Scene {
        let _ = { appDelegate.onTerminate = { store.shutdownManagedDaemon() } }()
        MenuBarExtra {
            MenuBarPopoverView(store: store)
                .preferredColorScheme(.dark)
        } label: {
            HStack(spacing: 5) {
                if let menuBarIcon {
                    Image(nsImage: menuBarIcon)
                } else {
                    Image(systemName: "timer")
                }
                if let active = store.activeTimer {
                    Text(Formatters.timerClock(active.elapsedSecs(at: store.nowEpoch)))
                        .font(.system(size: 11, weight: .semibold, design: .monospaced))
                } else if store.isLive {
                    Text("\(Int(store.summary.productivityPulse.rounded()))")
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                }
            }
        }
        .menuBarExtraStyle(.window)

        Window("Time — Activity Control Plane", id: "control-plane") {
            ControlPlaneWindow(store: store)
                .frame(minWidth: 820, minHeight: 620)
        }
        .defaultSize(width: 1280, height: 820)
    }
}
