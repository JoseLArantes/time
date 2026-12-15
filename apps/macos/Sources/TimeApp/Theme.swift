import AppKit
import ApplicationServices
import SwiftUI

enum TimeTheme {
    static let canvas = Color(hex: 0x060709)
    static let rail = Color(hex: 0x090B0F)
    static let panel = Color(hex: 0x0C0E12)
    static let card = Color(hex: 0x11141B)
    static let cardHover = Color(hex: 0x151923)
    static let elevated = Color(hex: 0x171C26)

    static let borderHairline = Color.white.opacity(0.07)
    static let borderSubtle = Color.white.opacity(0.11)
    static let borderGold = Color(hex: 0xE8B86D).opacity(0.38)

    static let textPrimary = Color(hex: 0xF2F4F8)
    static let textSecondary = Color(hex: 0x98A2B3)
    static let textMuted = Color(hex: 0x5D6678)

    static let gold = Color(hex: 0xE8B86D)
    static let emerald = Color(hex: 0x34D399)
    static let coral = Color(hex: 0xE06C75)
    static let blue = Color(hex: 0x60A5FA)

    static func toneColor(score: Int) -> Color {
        if score > 0 { return emerald }
        if score < 0 { return coral }
        return gold
    }

    static func pulseColor(pulse: Double) -> Color {
        if pulse >= 70 { return emerald }
        if pulse >= 45 { return gold }
        return coral
    }

    static func pulseLabel(pulse: Double) -> String {
        if pulse >= 70 { return "High focus" }
        if pulse >= 45 { return "Balanced" }
        return "Distracted"
    }
}

extension Color {
    init(hex: UInt32, opacity: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: opacity)
    }
}

struct ObsidianPanelModifier: ViewModifier {
    var cornerRadius: CGFloat = 14
    var background: Color = TimeTheme.panel

    func body(content: Content) -> some View {
        content
            .background(background)
            .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .stroke(TimeTheme.borderHairline, lineWidth: 1)
            )
    }
}

extension View {
    func obsidianPanel(cornerRadius: CGFloat = 14, background: Color = TimeTheme.panel) -> some View {
        modifier(ObsidianPanelModifier(cornerRadius: cornerRadius, background: background))
    }
}

enum MacPermissions {
    static func isAccessibilityTrusted() -> Bool {
        AXIsProcessTrusted()
    }

    static func openAccessibilitySettings() {
        let opts = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
        _ = AXIsProcessTrustedWithOptions(opts)
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }
}

struct BrandLogoView: View {
    var height: CGFloat = 20

    private var logoImage: NSImage? {
        if let url = Bundle.main.url(forResource: "time_logo_w", withExtension: "png") {
            return NSImage(contentsOf: url)
        }
        if let url = Bundle.main.url(forResource: "time_logo", withExtension: "png") {
            return NSImage(contentsOf: url)
        }
        return nil
    }

    var body: some View {
        if let logoImage {
            Image(nsImage: logoImage)
                .resizable()
                .aspectRatio(contentMode: .fit)
                .frame(height: height)
        } else {
            Image(systemName: "timer")
                .font(.system(size: height * 0.85))
                .foregroundColor(TimeTheme.gold)
        }
    }
}
