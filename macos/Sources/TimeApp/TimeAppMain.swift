import AppKit
import SwiftUI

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
        img.size = NSSize(width: 22, height: 16)
        img.isTemplate = false
        return img
    }

    var body: some Scene {
        let _ = { appDelegate.onTerminate = { store.shutdownManagedDaemon() } }()
        MenuBarExtra {
            MenuBarPopoverView(store: store)
                .preferredColorScheme(.dark)
        } label: {
            HStack(spacing: 4) {
                if let menuBarIcon {
                    Image(nsImage: menuBarIcon)
                } else {
                    Image(systemName: "timer")
                }
                if store.isLive {
                    Text("\(Int(store.summary.productivityPulse.rounded()))")
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                }
            }
        }
        .menuBarExtraStyle(.window)

        Window("Time — Activity Control Plane", id: "control-plane") {
            ControlPlaneWindow(store: store)
                .frame(minWidth: 1080, minHeight: 720)
        }
        .defaultSize(width: 1280, height: 820)
    }
}
