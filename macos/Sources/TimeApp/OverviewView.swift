import SwiftUI

struct OverviewView: View {
    @ObservedObject var store: AppStore

    private var filteredApps: [AppSummary] {
        let q = store.searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if q.isEmpty { return store.summary.byApp }
        return store.summary.byApp.filter { $0.appName.lowercased().contains(q) }
    }

    private var recentSpans: [TimelineEntry] {
        let q = store.searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return store.timeline.filter { entry in
            if q.isEmpty { return true }
            return entry.appName.lowercased().contains(q)
                || (entry.windowTitle?.lowercased().contains(q) ?? false)
        }.prefix(5).map { $0 }
    }

    var body: some View {
        VStack(spacing: 14) {
            if !store.isLive {
                HStack(spacing: 10) {
                    Text("DAEMON OFFLINE · \(store.connectionError ?? "Local Time daemon is not running.")")
                        .font(.system(size: 12))
                        .foregroundColor(TimeTheme.textSecondary)
                    Spacer()
                    Button("Start Daemon") {
                        Task { await store.startDaemon() }
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(Color(hex: 0x090B0F))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(TimeTheme.gold)
                    .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))

                    Button("Settings") {
                        store.selectedSection = .settings
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundColor(TimeTheme.textPrimary)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .obsidianPanel(cornerRadius: 6, background: TimeTheme.card)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .background(TimeTheme.coral.opacity(0.08))
                .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(TimeTheme.coral.opacity(0.25), lineWidth: 1)
                )
            } else if !store.hasEffectiveAccessibility && !store.accessibilityBannerDismissed {
                HStack(spacing: 10) {
                    Text("APP-ONLY TRACKING · Grant macOS Accessibility permission to Time.app (if already enabled after a rebuild, remove and re-add Time.app in Accessibility).")
                        .font(.system(size: 12))
                        .foregroundColor(TimeTheme.textSecondary)
                    Spacer()
                    Button("Open Accessibility Settings") {
                        MacPermissions.openAccessibilitySettings()
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundColor(Color(hex: 0x090B0F))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .background(TimeTheme.gold)
                    .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))

                    Button {
                        store.accessibilityBannerDismissed = true
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 11, weight: .semibold))
                            .foregroundColor(TimeTheme.textMuted)
                            .padding(5)
                    }
                    .buttonStyle(.plain)
                    .help("Dismiss for this session")
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .background(TimeTheme.gold.opacity(0.08))
                .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(TimeTheme.gold.opacity(0.25), lineWidth: 1)
                )
            }

            FlowCanvasView(
                apps: filteredApps,
                categories: store.summary.byCategory,
                productivityPulse: store.summary.productivityPulse,
                totalActiveSecs: store.summary.totalActiveSecs
            )

            // 4-Card KPI Strip
            let productiveSecs = store.summary.byCategory
                .filter { $0.productivityScore > 0 }
                .reduce(Int64(0)) { $0 + $1.durationSecs }
            let focusRatio = store.summary.totalActiveSecs > 0
                ? Int((Double(productiveSecs) / Double(store.summary.totalActiveSecs) * 100.0).rounded())
                : 0

            HStack(spacing: 12) {
                KpiCard(
                    title: "Active Time",
                    value: Formatters.duration(store.summary.totalActiveSecs),
                    delta: "\(store.summary.byApp.count) apps",
                    tone: TimeTheme.gold,
                    seed: 0
                )
                KpiCard(
                    title: "Productivity Pulse",
                    value: String(format: "%.1f", store.summary.productivityPulse),
                    delta: store.summary.productivityPulse >= 65 ? "High focus" : "Balanced",
                    tone: TimeTheme.emerald,
                    seed: 1
                )
                KpiCard(
                    title: "Focus Ratio",
                    value: "\(focusRatio)%",
                    delta: Formatters.duration(productiveSecs),
                    tone: TimeTheme.emerald,
                    seed: 2
                )
                KpiCard(
                    title: "Idle & AFK",
                    value: Formatters.duration(store.summary.totalAfkSecs),
                    delta: "Filtered out",
                    tone: TimeTheme.coral,
                    seed: 3
                )
            }

            // Bottom 3-Column Telemetry Row
            HStack(alignment: .top, spacing: 12) {
                ActivityFlowChartPanel(timeline: store.timeline)
                    .frame(maxWidth: .infinity)

                CategorySharePanel(
                    categories: store.summary.byCategory,
                    totalActiveSecs: store.summary.totalActiveSecs
                )
                .frame(maxWidth: .infinity)

                RecentSpansPanel(
                    spans: recentSpans,
                    accessibilityGranted: store.hasEffectiveAccessibility,
                    onViewAll: { store.selectedSection = .timeline }
                )
                .frame(maxWidth: .infinity)
            }
        }
    }
}

private struct KpiCard: View {
    let title: String
    let value: String
    let delta: String
    let tone: Color
    let seed: Int

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text(title)
                    .font(.system(size: 11))
                    .foregroundColor(TimeTheme.textSecondary)
                Spacer()
                Text(delta)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundColor(tone)
            }

            HStack(alignment: .bottom) {
                Text(value)
                    .font(.system(size: 21, weight: .semibold, design: .monospaced))
                    .foregroundColor(TimeTheme.textPrimary)
                Spacer()
                MiniSparkline(seed: seed, highlighted: true)
                    .frame(width: 64, height: 18)
            }
        }
        .padding(14)
        .frame(maxWidth: .infinity)
        .obsidianPanel(cornerRadius: 10, background: TimeTheme.panel)
    }
}

private struct ActivityFlowChartPanel: View {
    let timeline: [TimelineEntry]

    var body: some View {
        let active = timeline.filter { !$0.isAfk }
        let totalSecs = active.reduce(Int64(0)) { $0 + $1.durationSecs }
        let minTs = active.map(\.startTs).min() ?? 0
        let maxTs = active.map(\.endTs).max() ?? 1

        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Activity Flow")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)
                Spacer()
                Text("\(Formatters.duration(totalSecs)) active")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundColor(TimeTheme.textMuted)
            }

            Canvas { context, size in
                let bucketCount = 12
                let span = max(Int64(60), maxTs - minTs)
                var buckets = Array(repeating: 0.0, count: bucketCount)
                for item in active {
                    let mid = (item.startTs + item.endTs) / 2
                    let idx = min(bucketCount - 1, max(0, Int((Double(mid - minTs) / Double(span)) * Double(bucketCount))))
                    buckets[idx] += Double(item.durationSecs) / 60.0
                }

                let maxVal = max(10.0, buckets.max() ?? 10.0)
                let padY: CGFloat = 10
                let pts: [CGPoint] = buckets.enumerated().map { idx, val in
                    let x = (CGFloat(idx) / CGFloat(bucketCount - 1)) * size.width
                    let y = size.height - padY - CGFloat(val / maxVal) * (size.height - padY * 2)
                    return CGPoint(x: x, y: y)
                }

                var line = Path()
                var area = Path()
                for (i, p) in pts.enumerated() {
                    if i == 0 {
                        line.move(to: p)
                        area.move(to: CGPoint(x: p.x, y: size.height - padY))
                        area.addLine(to: p)
                    } else {
                        line.addLine(to: p)
                        area.addLine(to: p)
                    }
                }
                if let last = pts.last {
                    area.addLine(to: CGPoint(x: last.x, y: size.height - padY))
                    area.closeSubpath()
                }

                context.fill(
                    area,
                    with: .linearGradient(
                        Gradient(colors: [TimeTheme.gold.opacity(0.28), Color.clear]),
                        startPoint: .zero,
                        endPoint: CGPoint(x: 0, y: size.height)
                    )
                )
                context.stroke(line, with: .color(TimeTheme.gold), style: StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round))
            }
            .frame(height: 120)

            HStack {
                Text(minTs > 0 ? Formatters.timeOfDay(minTs) : "—")
                Spacer()
                Text(maxTs > 1 ? Formatters.timeOfDay(maxTs) : "now")
            }
            .font(.system(size: 10, design: .monospaced))
            .foregroundColor(TimeTheme.textMuted)
        }
        .padding(16)
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }
}

private struct CategorySharePanel: View {
    let categories: [CategorySummary]
    let totalActiveSecs: Int64

    var body: some View {
        let denom = max(Int64(1), totalActiveSecs)
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Category Share")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)
                Spacer()
                Text("share · time")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundColor(TimeTheme.textMuted)
            }

            if categories.isEmpty {
                Text("No category data in selected range.")
                    .font(.system(size: 12))
                    .foregroundColor(TimeTheme.textMuted)
                    .padding(.vertical, 8)
            } else {
                ForEach(categories.prefix(5)) { cat in
                let pct = Int((Double(cat.durationSecs) / Double(denom) * 100.0).rounded())
                let filled = max(1, Int((Double(pct) / 100.0 * 20.0).rounded()))
                let tone = TimeTheme.toneColor(score: cat.productivityScore)

                HStack(spacing: 8) {
                    Text(cat.categoryName)
                        .font(.system(size: 12))
                        .foregroundColor(TimeTheme.textSecondary)
                        .frame(width: 88, alignment: .leading)
                        .lineLimit(1)

                    HStack(spacing: 2) {
                        ForEach(0..<20, id: \.self) { idx in
                            RoundedRectangle(cornerRadius: 1.5)
                                .fill(idx < filled ? tone.opacity(0.85) : Color.white.opacity(0.08))
                                .frame(height: 10)
                        }
                    }

                    Text("\(pct)% · \(Formatters.duration(cat.durationSecs))")
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundColor(TimeTheme.textSecondary)
                        .frame(width: 84, alignment: .trailing)
                }
            }
            }
        }
        .padding(16)
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }
}

private struct RecentSpansPanel: View {
    let spans: [TimelineEntry]
    let accessibilityGranted: Bool
    let onViewAll: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Recent Spans")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)
                Spacer()
                Button("View all", action: onViewAll)
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundColor(TimeTheme.textPrimary)
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .obsidianPanel(cornerRadius: 6, background: TimeTheme.card)
            }

            if spans.isEmpty {
                Text("No activity spans recorded yet.")
                    .font(.system(size: 12))
                    .foregroundColor(TimeTheme.textMuted)
                    .padding(.vertical, 8)
            } else {
                ForEach(spans) { span in
                let dotColor = span.isAfk ? TimeTheme.textMuted : TimeTheme.toneColor(score: span.productivityScore)
                HStack(spacing: 8) {
                    Circle().fill(dotColor).frame(width: 7, height: 7)
                    VStack(alignment: .leading, spacing: 1) {
                        Text("\(span.appName) · \(Formatters.duration(span.durationSecs))")
                            .font(.system(size: 12))
                            .foregroundColor(TimeTheme.textPrimary)
                            .lineLimit(1)
                        Text(
                            span.windowTitle
                            ?? (span.isAfk
                                ? "Idle / AFK"
                                : (accessibilityGranted ? "Redacted title" : "App-only (grant Accessibility)"))
                        )
                            .font(.system(size: 11))
                            .foregroundColor(TimeTheme.textMuted)
                            .lineLimit(1)
                    }
                    Spacer()
                    Text(Formatters.relativeAge(span.endTs))
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundColor(TimeTheme.textMuted)
                }
                .padding(.vertical, 2)
            }
            }
        }
        .padding(16)
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }
}
