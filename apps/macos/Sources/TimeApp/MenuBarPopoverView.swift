import AppKit
import SwiftUI
import TimeCore

struct MenuBarPopoverView: View {
    @ObservedObject var store: AppStore
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismiss) private var dismiss

    @State private var quickTask = ""
    @State private var quickCategoryId: Int64?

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

            // Quick Manual Timer (Toggl-style)
            VStack(alignment: .leading, spacing: 8) {
                if let active = store.activeTimer {
                    HStack(spacing: 8) {
                        Circle()
                            .fill(TimeTheme.emerald)
                            .frame(width: 7, height: 7)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(active.description.isEmpty ? "(No description)" : active.description)
                                .font(.system(size: 12, weight: .semibold))
                                .foregroundColor(TimeTheme.textPrimary)
                                .lineLimit(1)
                            if let cat = active.categoryName {
                                Text(cat)
                                    .font(.system(size: 10))
                                    .foregroundColor(TimeTheme.gold)
                            }
                        }
                        Spacer()
                        Text(Formatters.timerClock(active.elapsedSecs(at: store.nowEpoch)))
                            .font(.system(size: 13, weight: .semibold, design: .monospaced))
                            .foregroundColor(TimeTheme.textPrimary)
                        Button {
                            Task { try? await store.stopTimer() }
                        } label: {
                            Image(systemName: "stop.fill")
                                .font(.system(size: 10))
                                .foregroundColor(.white)
                                .padding(6)
                                .background(TimeTheme.coral)
                                .clipShape(Circle())
                        }
                        .buttonStyle(.plain)
                        .help("Stop timer")
                    }
                } else {
                    HStack(spacing: 6) {
                        TextField("What are you working on?", text: $quickTask)
                            .textFieldStyle(.plain)
                            .font(.system(size: 12))
                            .foregroundColor(TimeTheme.textPrimary)
                            .onSubmit { startQuickTimer() }

                        Button {
                            startQuickTimer()
                        } label: {
                            Image(systemName: "play.fill")
                                .font(.system(size: 10))
                                .foregroundColor(Color(hex: 0x090B0F))
                                .padding(6)
                                .background(TimeTheme.gold)
                                .clipShape(Circle())
                        }
                        .buttonStyle(.plain)
                        .help("Start timer")
                    }

                    if !store.categories.isEmpty {
                        let selectedName = store.categories.first { $0.id == quickCategoryId }?.name
                        Menu {
                            Button("No category") { quickCategoryId = nil }
                            Divider()
                            ForEach(store.categories) { cat in
                                Button(cat.name) { quickCategoryId = cat.id }
                            }
                        } label: {
                            HStack(spacing: 4) {
                                Text(selectedName ?? "+ Category")
                                    .font(.system(size: 11, weight: .medium))
                                    .foregroundColor(selectedName != nil ? TimeTheme.gold : TimeTheme.textSecondary)
                                Image(systemName: "chevron.down")
                                    .font(.system(size: 8))
                                    .foregroundColor(TimeTheme.textMuted)
                            }
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(selectedName != nil ? TimeTheme.gold.opacity(0.12) : Color.white.opacity(0.05))
                            .clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous))
                        }
                        .menuStyle(.borderlessButton)
                        .fixedSize(horizontal: true, vertical: false)
                    }
                }

                let recentManual = store.manualEntries.filter { $0.endTs != nil }.prefix(2)
                if !recentManual.isEmpty && store.activeTimer == nil {
                    Divider().background(TimeTheme.borderHairline)
                    ForEach(recentManual) { entry in
                        HStack(spacing: 6) {
                            Text(entry.description.isEmpty ? "(No description)" : entry.description)
                                .font(.system(size: 11))
                                .foregroundColor(TimeTheme.textSecondary)
                                .lineLimit(1)
                            Spacer()
                            Text(Formatters.duration(entry.elapsedSecs(at: store.nowEpoch)))
                                .font(.system(size: 10, design: .monospaced))
                                .foregroundColor(TimeTheme.textMuted)
                            Button {
                                Task { try? await store.continueEntry(entry) }
                            } label: {
                                Image(systemName: "play.fill")
                                    .font(.system(size: 9))
                                    .foregroundColor(TimeTheme.gold)
                            }
                            .buttonStyle(.plain)
                            .help("Resume")
                        }
                    }
                }
            }
            .padding(10)
            .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)

            // Current Active App
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(store.isLive ? (store.status.currentAppName ?? "Idle") : "Daemon Offline")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(TimeTheme.textPrimary)
                    Text(
                        store.isLive
                        ? "Active · Local tracking"
                        : "Click Start Daemon to begin tracking"
                    )
                    .font(.system(size: 11))
                    .foregroundColor(TimeTheme.textSecondary)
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
                        .foregroundColor(TimeTheme.pulseColor(pulse: store.summary.productivityPulse))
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

    private func startQuickTimer() {
        let task = quickTask
        quickTask = ""
        Task {
            try? await store.startTimer(description: task, categoryId: quickCategoryId)
        }
    }
}
