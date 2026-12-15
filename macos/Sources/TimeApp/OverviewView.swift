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
        let merged = TimelineEntry.mergeSequential(store.timeline)
        return merged.filter { entry in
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
                    .lineLimit(1)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .fixedSize(horizontal: true, vertical: false)
                    .background(TimeTheme.gold)
                    .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))

                    Button("Settings") {
                        store.selectedSection = .settings
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundColor(TimeTheme.textPrimary)
                    .lineLimit(1)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                    .fixedSize(horizontal: true, vertical: false)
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

            ViewThatFits(in: .horizontal) {
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 4), spacing: 12) {
                    kpiCards(productiveSecs: productiveSecs, focusRatio: focusRatio)
                }
                .frame(minWidth: 780)

                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 2), spacing: 12) {
                    kpiCards(productiveSecs: productiveSecs, focusRatio: focusRatio)
                }
            }

            // Bottom Telemetry Row (3 equal columns on wide screens, stacked on narrow)
            ViewThatFits(in: .horizontal) {
                Grid(horizontalSpacing: 12, verticalSpacing: 12) {
                    GridRow {
                        bottomTelemetryPanels
                    }
                }
                .frame(minWidth: 920)

                VStack(spacing: 12) {
                    bottomTelemetryPanels
                }
            }
        }
    }

    @ViewBuilder
    private func kpiCards(productiveSecs: Int64, focusRatio: Int) -> some View {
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

    @ViewBuilder
    private var bottomTelemetryPanels: some View {
        ActivityFlowChartPanel(timeline: store.timeline)

        CategorySharePanel(
            categories: store.summary.byCategory,
            totalActiveSecs: store.summary.totalActiveSecs
        )

        RecentSpansPanel(
            spans: recentSpans,
            onViewAll: { store.selectedSection = .timeline }
        )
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
    @State private var hoverIdx: Int?

    private static func buildPath(points: [CGPoint], height: CGFloat, padY: CGFloat) -> (line: Path, area: Path) {
        var line = Path()
        var area = Path()
        for (i, p) in points.enumerated() {
            if i == 0 {
                line.move(to: p)
                area.move(to: CGPoint(x: p.x, y: height - padY))
                area.addLine(to: p)
            } else {
                line.addLine(to: p)
                area.addLine(to: p)
            }
        }
        if let last = points.last {
            area.addLine(to: CGPoint(x: last.x, y: height - padY))
            area.closeSubpath()
        }
        return (line, area)
    }

    var body: some View {
        let active = timeline.filter { !$0.isAfk }
        let totalSecs = active.reduce(Int64(0)) { $0 + $1.durationSecs }
        let minTs = active.map(\.startTs).min() ?? 0
        let maxTs = active.map(\.endTs).max() ?? 1
        let bucketCount = 12
        let span = max(Int64(60), maxTs - minTs)

        var activeBuckets = Array(repeating: 0.0, count: bucketCount)
        var productiveBuckets = Array(repeating: 0.0, count: bucketCount)
        for item in active {
            let mid = (item.startTs + item.endTs) / 2
            let idx = min(bucketCount - 1, max(0, Int((Double(mid - minTs) / Double(span)) * Double(bucketCount))))
            let mins = Double(item.durationSecs) / 60.0
            activeBuckets[idx] += mins
            if item.productivityScore > 0 {
                productiveBuckets[idx] += mins
            }
        }

        let maxVal = max(10.0, activeBuckets.max() ?? 10.0)
        let midVal = maxVal / 2.0
        let midTs = minTs > 0 ? (minTs + maxTs) / 2 : 0

        return VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Text("Activity Flow")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)

                Spacer()

                if let hIdx = hoverIdx, hIdx >= 0, hIdx < bucketCount, minTs > 0 {
                    let bucketTs = minTs + Int64((Double(hIdx) / Double(bucketCount)) * Double(span))
                    Text("\(Formatters.timeOfDay(bucketTs)) · \(Int(activeBuckets[hIdx].rounded()))m active · \(Int(productiveBuckets[hIdx].rounded()))m focused")
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundColor(TimeTheme.gold)
                        .lineLimit(1)
                } else {
                    Text("\(Formatters.duration(totalSecs)) active")
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundColor(TimeTheme.textMuted)
                        .lineLimit(1)
                }
            }

            HStack(spacing: 6) {
                // Y-axis units
                VStack(alignment: .trailing) {
                    Text("\(Int(maxVal.rounded()))m")
                    Spacer()
                    Text("\(Int(midVal.rounded()))m")
                    Spacer()
                    Text("0m")
                }
                .font(.system(size: 9, design: .monospaced))
                .foregroundColor(TimeTheme.textMuted)
                .frame(width: 28, height: 120, alignment: .trailing)

                GeometryReader { geo in
                    Canvas { context, size in
                        let padY: CGFloat = 8

                        // Dashed horizontal reference lines (top, mid, baseline)
                        for ratio in [0.0, 0.5, 1.0] {
                            let y = padY + CGFloat(ratio) * (size.height - padY * 2)
                            var grid = Path()
                            grid.move(to: CGPoint(x: 0, y: y))
                            grid.addLine(to: CGPoint(x: size.width, y: y))
                            context.stroke(
                                grid,
                                with: .color(Color.white.opacity(ratio == 1.0 ? 0.09 : 0.05)),
                                style: StrokeStyle(lineWidth: 1, dash: ratio == 1.0 ? [] : [3, 4])
                            )
                        }

                        let activePts: [CGPoint] = activeBuckets.enumerated().map { idx, val in
                            let x = (CGFloat(idx) / CGFloat(bucketCount - 1)) * size.width
                            let y = size.height - padY - CGFloat(val / maxVal) * (size.height - padY * 2)
                            return CGPoint(x: x, y: y)
                        }
                        let prodPts: [CGPoint] = productiveBuckets.enumerated().map { idx, val in
                            let x = (CGFloat(idx) / CGFloat(bucketCount - 1)) * size.width
                            let y = size.height - padY - CGFloat(val / maxVal) * (size.height - padY * 2)
                            return CGPoint(x: x, y: y)
                        }

                        let activePaths = Self.buildPath(points: activePts, height: size.height, padY: padY)
                        context.fill(
                            activePaths.area,
                            with: .linearGradient(
                                Gradient(colors: [TimeTheme.gold.opacity(0.24), Color.clear]),
                                startPoint: .zero,
                                endPoint: CGPoint(x: 0, y: size.height)
                            )
                        )
                        context.stroke(activePaths.line, with: .color(TimeTheme.gold), style: StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round))

                        let prodPaths = Self.buildPath(points: prodPts, height: size.height, padY: padY)
                        context.fill(
                            prodPaths.area,
                            with: .linearGradient(
                                Gradient(colors: [TimeTheme.emerald.opacity(0.18), Color.clear]),
                                startPoint: .zero,
                                endPoint: CGPoint(x: 0, y: size.height)
                            )
                        )
                        context.stroke(prodPaths.line, with: .color(TimeTheme.emerald), style: StrokeStyle(lineWidth: 1.6, lineCap: .round, lineJoin: .round))

                        if let hIdx = hoverIdx, hIdx >= 0, hIdx < activePts.count {
                            let ap = activePts[hIdx]
                            let pp = prodPts[hIdx]
                            var vline = Path()
                            vline.move(to: CGPoint(x: ap.x, y: padY))
                            vline.addLine(to: CGPoint(x: ap.x, y: size.height - padY))
                            context.stroke(vline, with: .color(Color.white.opacity(0.22)), lineWidth: 1)
                            context.fill(Path(ellipseIn: CGRect(x: ap.x - 3.5, y: ap.y - 3.5, width: 7, height: 7)), with: .color(TimeTheme.gold))
                            context.fill(Path(ellipseIn: CGRect(x: pp.x - 3, y: pp.y - 3, width: 6, height: 6)), with: .color(TimeTheme.emerald))
                        }
                    }
                    .onContinuousHover { phase in
                        switch phase {
                        case .active(let loc):
                            let ratio = max(0, min(1, loc.x / max(1, geo.size.width)))
                            hoverIdx = Int((ratio * CGFloat(bucketCount - 1)).rounded())
                        case .ended:
                            hoverIdx = nil
                        }
                    }
                }
                .frame(height: 120)
            }

            Spacer(minLength: 0)

            HStack {
                HStack(spacing: 10) {
                    HStack(spacing: 4) {
                        Circle().fill(TimeTheme.gold).frame(width: 6, height: 6)
                        Text("Active")
                    }
                    HStack(spacing: 4) {
                        Circle().fill(TimeTheme.emerald).frame(width: 6, height: 6)
                        Text("Productive")
                    }
                }
                Spacer()
                Text(minTs > 0 ? Formatters.timeOfDay(minTs) : "—")
                Spacer()
                Text(midTs > 0 ? Formatters.timeOfDay(midTs) : "")
                Spacer()
                Text(maxTs > 1 ? Formatters.timeOfDay(maxTs) : "now")
            }
            .font(.system(size: 10, design: .monospaced))
            .foregroundColor(TimeTheme.textMuted)
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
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
                        .frame(width: 155, alignment: .leading)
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
                        .lineLimit(1)
                        .frame(width: 92, alignment: .trailing)
                }
            }
            }

            Spacer(minLength: 0)
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }
}

private struct RecentSpansPanel: View {
    let spans: [TimelineEntry]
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
                            ?? (span.isAfk ? "Idle / AFK" : span.categoryName)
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

            Spacer(minLength: 0)
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }
}
