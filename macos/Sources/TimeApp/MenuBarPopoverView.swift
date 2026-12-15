import AppKit
import SwiftUI

struct MenuBarPopoverView: View {
    @ObservedObject var store: AppStore
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            // Header
            HStack {
                HStack(spacing: 8) {
                    BrandLogoView(height: 16)

                    Text("TIME")
                        .font(.system(size: 12, weight: .bold))
                        .tracking(3)
                        .foregroundColor(TimeTheme.textPrimary)
                }

                Spacer()

                HStack(spacing: 6) {
                    Circle()
                        .fill(store.isLive ? TimeTheme.emerald : TimeTheme.coral)
                        .frame(width: 6, height: 6)
                    Text(store.isLive ? "LIVE" : "OFFLINE")
                        .font(.system(size: 10, weight: .medium, design: .monospaced))
                        .foregroundColor(TimeTheme.textSecondary)
                }
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
                .background(TimeTheme.card)
                .clipShape(Capsule())
                .overlay(Capsule().stroke(TimeTheme.borderHairline, lineWidth: 1))
            }

            // Current Active App
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(store.isLive ? (store.status.currentAppName ?? "Idle") : "Daemon Offline")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(TimeTheme.textPrimary)
                    if store.isLive && !store.hasEffectiveAccessibility {
                        Button {
                            MacPermissions.openAccessibilitySettings()
                        } label: {
                            Text("App-only · Grant Accessibility →")
                                .font(.system(size: 11))
                                .foregroundColor(TimeTheme.gold)
                        }
                        .buttonStyle(.plain)
                    } else {
                        Text(
                            store.isLive
                            ? "macOS · Window titles active"
                            : "Click Start Daemon to begin tracking"
                        )
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.textSecondary)
                    }
                }
                Spacer()
                Text(Formatters.relativeAge(store.status.lastSampleTs))
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundColor(TimeTheme.textMuted)
            }
            .padding(10)
            .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)

            // Active Time & Pulse
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("ACTIVE TIME")
                        .font(.system(size: 9, weight: .semibold))
                        .tracking(1)
                        .foregroundColor(TimeTheme.textMuted)
                    Text(Formatters.duration(store.summary.totalActiveSecs))
                        .font(.system(size: 19, weight: .semibold, design: .monospaced))
                        .foregroundColor(TimeTheme.textPrimary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(10)
                .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)

                VStack(alignment: .leading, spacing: 4) {
                    Text("PULSE")
                        .font(.system(size: 9, weight: .semibold))
                        .tracking(1)
                        .foregroundColor(TimeTheme.gold)
                    Text("\(Int(store.summary.productivityPulse.rounded()))")
                        .font(.system(size: 19, weight: .bold, design: .monospaced))
                        .foregroundColor(TimeTheme.textPrimary)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(10)
                .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)
            }

            // Top 3 Categories
            VStack(alignment: .leading, spacing: 8) {
                Text("TOP CATEGORIES")
                    .font(.system(size: 9, weight: .semibold))
                    .tracking(1)
                    .foregroundColor(TimeTheme.textMuted)

                if store.summary.byCategory.isEmpty {
                    Text(store.isLive ? "No activity recorded in range" : "Start daemon to record activity")
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.textMuted)
                        .frame(maxWidth: .infinity, alignment: .leading)
                } else {
                    let denom = max(1, store.summary.totalActiveSecs)
                    ForEach(store.summary.byCategory.prefix(3)) { cat in
                        let pct = Int((Double(cat.durationSecs) / Double(denom) * 100.0).rounded())
                        let filled = max(1, Int((Double(pct) / 100.0 * 14.0).rounded()))
                        let tone = TimeTheme.toneColor(score: cat.productivityScore)

                        HStack(spacing: 8) {
                            Text(cat.categoryName)
                                .font(.system(size: 11))
                                .foregroundColor(TimeTheme.textSecondary)
                                .frame(width: 92, alignment: .leading)
                                .lineLimit(1)

                            HStack(spacing: 2) {
                                ForEach(0..<14, id: \.self) { idx in
                                    RoundedRectangle(cornerRadius: 1)
                                        .fill(idx < filled ? tone.opacity(0.85) : Color.white.opacity(0.08))
                                        .frame(height: 8)
                                }
                            }

                            Text(Formatters.duration(cat.durationSecs))
                                .font(.system(size: 11, design: .monospaced))
                                .foregroundColor(TimeTheme.textPrimary)
                                .frame(width: 58, alignment: .trailing)
                        }
                    }
                }
            }
            .padding(10)
            .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)

            // Actions
            VStack(spacing: 8) {
                Button {
                    dismiss()
                    NSApp.setActivationPolicy(.regular)
                    openWindow(id: "control-plane")
                    NSApp.activate(ignoringOtherApps: true)
                } label: {
                    HStack {
                        Image(systemName: "macwindow")
                        Text("Open Control Plane")
                        Spacer()
                        Image(systemName: "arrow.up.right")
                            .font(.system(size: 10))
                    }
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(Color(hex: 0x090B0F))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(TimeTheme.gold)
                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                }
                .buttonStyle(.plain)

                HStack(spacing: 8) {
                    Button {
                        Task {
                            if store.isLive {
                                await store.stopDaemon()
                            } else {
                                await store.startDaemon()
                            }
                        }
                    } label: {
                        HStack(spacing: 5) {
                            Image(systemName: store.isLive ? "stop.circle" : "play.circle")
                            Text(store.isLive ? "Stop Daemon" : "Start Daemon")
                        }
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(TimeTheme.textPrimary)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 6)
                        .obsidianPanel(cornerRadius: 7, background: TimeTheme.card)
                    }
                    .buttonStyle(.plain)

                    Button {
                        NSApplication.shared.terminate(nil)
                    } label: {
                        Text("Quit Time")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(TimeTheme.textSecondary)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 6)
                            .obsidianPanel(cornerRadius: 7, background: TimeTheme.card)
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(14)
        .frame(width: 332)
        .background(TimeTheme.canvas)
    }
}
