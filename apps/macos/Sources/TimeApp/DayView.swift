import SwiftUI
import TimeCore

struct DayView: View {
    @ObservedObject var store: AppStore

    @State private var selectedDayStart: Date = Calendar.current.startOfDay(for: Date())
    @State private var mode: DayViewMode = .smartChunks
    @State private var entries: [TimelineEntry] = []
    @State private var selectedBlockId: String?
    @State private var isLoading: Bool = false

    private var isToday: Bool {
        Calendar.current.isDateInToday(selectedDayStart)
    }

    private var snapshot: DaySnapshot {
        DayTimelineEngine.build(
            entries: entries,
            dayStart: selectedDayStart,
            now: Date(timeIntervalSince1970: TimeInterval(store.nowEpoch)),
            mode: mode
        )
    }

    private var activeBlocks: [DayBlock] {
        snapshot.blocks.filter { $0.kind != .afkBreak }
    }

    private var selectedBlock: DayBlock? {
        if let selectedBlockId, let match = activeBlocks.first(where: { $0.id == selectedBlockId }) {
            return match
        }
        return activeBlocks.last
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            dayControlStrip
            kpiRow(metrics: snapshot.metrics)

            ViewThatFits(in: .horizontal) {
                HStack(alignment: .top, spacing: 14) {
                    nodeTrailPanel(snapshot: snapshot)
                        .frame(minWidth: 460, maxWidth: .infinity)
                    inspectorPanel(block: selectedBlock)
                        .frame(width: 320)
                }

                VStack(alignment: .leading, spacing: 14) {
                    nodeTrailPanel(snapshot: snapshot)
                    inspectorPanel(block: selectedBlock)
                }
            }

            hourlyRhythmBar(snapshot: snapshot)
        }
        .task(id: selectedDayStart) {
            await loadDay()
        }
        .onChange(of: store.status.lastSampleTs) { _ in
            if isToday {
                Task { await loadDay() }
            }
        }
        .onChange(of: store.isLive) { live in
            if live {
                Task { await loadDay() }
            } else {
                entries = []
            }
        }
    }

    private func loadDay() async {
        isLoading = true
        let fetched = await store.fetchDayTimeline(for: selectedDayStart)
        entries = fetched
        isLoading = false
        if let currentId = selectedBlockId, !activeBlocks.contains(where: { $0.id == currentId }) {
            selectedBlockId = nil
        }
    }

    private func shiftDay(by delta: Int) {
        if let next = Calendar.current.date(byAdding: .day, value: delta, to: selectedDayStart) {
            let todayStart = Calendar.current.startOfDay(for: Date())
            if next <= todayStart {
                selectedDayStart = next
                selectedBlockId = nil
            }
        }
    }

    private var formattedDayTitle: String {
        let fmt = DateFormatter()
        fmt.dateFormat = "EEE, MMM d"
        let base = fmt.string(from: selectedDayStart)
        if Calendar.current.isDateInToday(selectedDayStart) {
            return "Today · \(base)"
        }
        if Calendar.current.isDateInYesterday(selectedDayStart) {
            return "Yesterday · \(base)"
        }
        return base
    }

    // MARK: - Top Control Strip

    private var dayControlStrip: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                dayNavigator
                Spacer(minLength: 8)
                modePicker
            }
            VStack(alignment: .leading, spacing: 10) {
                dayNavigator
                modePicker
            }
        }
    }

    private var dayNavigator: some View {
        HStack(spacing: 8) {
            HStack(spacing: 2) {
                Button {
                    shiftDay(by: -1)
                } label: {
                    Image(systemName: "chevron.left")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(TimeTheme.textSecondary)
                        .frame(width: 28, height: 26)
                }
                .buttonStyle(.plain)

                Text(formattedDayTitle)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)
                    .padding(.horizontal, 10)
                    .lineLimit(1)

                Button {
                    shiftDay(by: 1)
                } label: {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundColor(isToday ? TimeTheme.textMuted.opacity(0.4) : TimeTheme.textSecondary)
                        .frame(width: 28, height: 26)
                }
                .buttonStyle(.plain)
                .disabled(isToday)
            }
            .padding(2)
            .obsidianPanel(cornerRadius: 8, background: TimeTheme.panel)

            if !isToday {
                Button {
                    selectedDayStart = Calendar.current.startOfDay(for: Date())
                    selectedBlockId = nil
                } label: {
                    Text("Jump to Today")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(TimeTheme.gold)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .obsidianPanel(cornerRadius: 8, background: TimeTheme.panel)
                }
                .buttonStyle(.plain)
            }

            if isLoading {
                ProgressView()
                    .controlSize(.small)
                    .scaleEffect(0.75)
            }
        }
    }

    private var modePicker: some View {
        HStack(spacing: 2) {
            ForEach(DayViewMode.allCases) { m in
                let active = mode == m
                Button {
                    mode = m
                    selectedBlockId = nil
                } label: {
                    Text(m.rawValue)
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundColor(active ? TimeTheme.textPrimary : TimeTheme.textSecondary)
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(active ? TimeTheme.elevated : Color.clear)
                        .clipShape(RoundedRectangle(cornerRadius: 5, style: .continuous))
                }
                .buttonStyle(.plain)
            }
        }
        .padding(2)
        .obsidianPanel(cornerRadius: 7, background: TimeTheme.panel)
    }

    // MARK: - KPI Row

    private func kpiRow(metrics: DaySummaryMetrics) -> some View {
        let clusterCount = snapshot.blocks.filter { $0.kind == .fragmented }.count
        let focusShare = metrics.totalActiveSecs > 0
            ? Int((Double(metrics.deepFocusSecs) / Double(metrics.totalActiveSecs) * 100).rounded())
            : 0
        let peakLabel = metrics.peakHour.map { String(format: "%02d:00 – %02d:00", $0, ($0 + 1) % 24) } ?? "—"

        return ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                momentumCard(metrics.momentum)
                dayStatCard(
                    title: "Deep Focus",
                    value: Formatters.duration(metrics.deepFocusSecs),
                    badge: "\(focusShare)% of active",
                    accent: TimeTheme.emerald
                )
                dayStatCard(
                    title: "Fragmented",
                    value: Formatters.duration(metrics.fragmentedSecs),
                    badge: "\(clusterCount) \(clusterCount == 1 ? "cluster" : "clusters")",
                    accent: metrics.fragmentedSecs > 0 ? TimeTheme.coral : TimeTheme.textMuted
                )
                dayStatCard(
                    title: "Peak Hour",
                    value: peakLabel,
                    badge: metrics.totalActiveSecs > 0 ? "Pulse \(Int(metrics.pulse.rounded()))" : "No spans",
                    accent: TimeTheme.pulseColor(pulse: metrics.pulse)
                )
            }

            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 12) {
                momentumCard(metrics.momentum)
                dayStatCard(
                    title: "Deep Focus",
                    value: Formatters.duration(metrics.deepFocusSecs),
                    badge: "\(focusShare)% of active",
                    accent: TimeTheme.emerald
                )
                dayStatCard(
                    title: "Fragmented",
                    value: Formatters.duration(metrics.fragmentedSecs),
                    badge: "\(clusterCount) \(clusterCount == 1 ? "cluster" : "clusters")",
                    accent: metrics.fragmentedSecs > 0 ? TimeTheme.coral : TimeTheme.textMuted
                )
                dayStatCard(
                    title: "Peak Hour",
                    value: peakLabel,
                    badge: metrics.totalActiveSecs > 0 ? "Pulse \(Int(metrics.pulse.rounded()))" : "No spans",
                    accent: TimeTheme.pulseColor(pulse: metrics.pulse)
                )
            }
        }
    }

    private func momentumCard(_ momentum: DayMomentum) -> some View {
        let color: Color = switch momentum.kind {
        case .deepFocus: TimeTheme.emerald
        case .steady: TimeTheme.gold
        case .fragmented: TimeTheme.coral
        case .away, .noData: TimeTheme.textMuted
        }
        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Circle()
                    .fill(color)
                    .frame(width: 7, height: 7)
                Text("Momentum")
                    .font(.system(size: 11))
                    .foregroundColor(TimeTheme.textSecondary)
                Spacer()
            }
            Text(momentum.headline)
                .font(.system(size: 17, weight: .semibold))
                .foregroundColor(TimeTheme.textPrimary)
                .lineLimit(1)
            Text(momentum.detail)
                .font(.system(size: 11))
                .foregroundColor(TimeTheme.textSecondary)
                .lineLimit(1)
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .obsidianPanel(cornerRadius: 12, background: TimeTheme.panel)
    }

    private func dayStatCard(title: String, value: String, badge: String, accent: Color) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(title)
                    .font(.system(size: 11))
                    .foregroundColor(TimeTheme.textSecondary)
                Spacer()
                Text(badge)
                    .font(.system(size: 10, design: .monospaced))
                    .foregroundColor(accent)
                    .lineLimit(1)
            }
            Text(value)
                .font(.system(size: 17, weight: .semibold))
                .foregroundColor(TimeTheme.textPrimary)
                .lineLimit(1)
            Text(" ")
                .font(.system(size: 11))
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .obsidianPanel(cornerRadius: 12, background: TimeTheme.panel)
    }

    // MARK: - Vertical Node Trail

    private func nodeTrailPanel(snapshot: DaySnapshot) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 10) {
                Text(mode == .smartChunks ? "Focus & Cluster Trail" : "Hourly Flow")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)

                Spacer()

                HStack(spacing: 10) {
                    legendDot(color: TimeTheme.emerald, label: "Focus")
                    legendDot(color: TimeTheme.coral, label: "Cluster")
                    legendDot(color: TimeTheme.textMuted, label: "Break")
                }
            }

            if snapshot.blocks.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text(store.isLive ? "No activity recorded for this day." : "Daemon is offline.")
                        .font(.system(size: 13, weight: .medium))
                        .foregroundColor(TimeTheme.textSecondary)
                    Text("Tracked focus blocks and context-switch clusters will appear here automatically.")
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.textMuted)
                }
                .padding(.vertical, 32)
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(snapshot.blocks.enumerated()), id: \.element.id) { idx, block in
                        timelineRow(
                            block: block,
                            isFirst: idx == 0,
                            isLast: idx == snapshot.blocks.count - 1 && !isToday
                        )
                    }

                    if isToday {
                        nowMarkerRow(hasBlocksAbove: !snapshot.blocks.isEmpty)
                    }
                }
            }
        }
        .padding(18)
        .background(
            RadialGradient(
                colors: [TimeTheme.gold.opacity(0.07), Color.clear],
                center: .topLeading,
                startRadius: 10,
                endRadius: 360
            )
        )
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }

    private func legendDot(color: Color, label: String) -> some View {
        HStack(spacing: 5) {
            Circle()
                .fill(color)
                .frame(width: 6, height: 6)
            Text(label)
                .font(.system(size: 10, design: .monospaced))
                .foregroundColor(TimeTheme.textMuted)
        }
    }

    private func timelineRow(block: DayBlock, isFirst: Bool, isLast: Bool) -> some View {
        let query = store.searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let matchesQuery = query.isEmpty
            || block.title.lowercased().contains(query)
            || block.subtitle.lowercased().contains(query)
            || block.apps.contains(where: { $0.appName.lowercased().contains(query) })

        return HStack(alignment: .center, spacing: 12) {
            // Left time rail
            VStack(alignment: .trailing, spacing: 2) {
                Text(Formatters.timeOfDay(block.startTs))
                    .font(.system(size: 11, weight: .medium, design: .monospaced))
                    .foregroundColor(TimeTheme.textSecondary)
                if block.kind != .afkBreak {
                    Text(Formatters.timeOfDay(block.endTs))
                        .font(.system(size: 10, design: .monospaced))
                        .foregroundColor(TimeTheme.textMuted)
                }
            }
            .frame(width: 44, alignment: .trailing)

            // Center node + vertical trail
            nodeColumn(block: block, isFirst: isFirst, isLast: isLast)
                .frame(width: 44)

            // Right card or break pill
            if block.kind == .afkBreak {
                HStack(spacing: 8) {
                    Text("Break · \(Formatters.duration(block.durationSecs))")
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundColor(TimeTheme.textMuted)
                    Spacer()
                }
                .padding(.vertical, 10)
            } else {
                blockCard(block: block)
                    .padding(.vertical, 6)
            }
        }
        .opacity(matchesQuery ? 1.0 : 0.35)
    }

    private func nodeColumn(block: DayBlock, isFirst: Bool, isLast: Bool) -> some View {
        let accent = blockAccent(block)
        let nodeSize = blockNodeSize(block)

        return ZStack {
            // Vertical connector line
            VStack(spacing: 0) {
                Rectangle()
                    .fill(isFirst ? Color.clear : TimeTheme.borderSubtle)
                    .frame(width: 1.5)
                Rectangle()
                    .fill(isLast ? Color.clear : TimeTheme.borderSubtle)
                    .frame(width: 1.5)
            }

            switch block.kind {
            case .focus:
                ZStack {
                    Circle()
                        .fill(accent.opacity(0.14))
                        .frame(width: nodeSize, height: nodeSize)
                    Circle()
                        .stroke(accent.opacity(0.55), lineWidth: 1.2)
                        .frame(width: nodeSize, height: nodeSize)
                    RoundedRectangle(cornerRadius: 3, style: .continuous)
                        .fill(accent)
                        .frame(width: 9, height: 9)
                        .rotationEffect(.degrees(45))
                }
            case .fragmented:
                FragmentedSwarmNode(
                    seed: Int(block.startTs % 10_000),
                    dotCount: min(26, max(10, block.switchCount * 2)),
                    accent: accent,
                    size: nodeSize
                )
                .frame(width: nodeSize, height: nodeSize)
            case .afkBreak:
                Circle()
                    .fill(TimeTheme.panel)
                    .frame(width: 10, height: 10)
                    .overlay(
                        Circle()
                            .stroke(TimeTheme.textMuted.opacity(0.6), lineWidth: 1)
                    )
            }
        }
        .frame(minHeight: block.kind == .afkBreak ? 34 : 68)
    }

    private func nowMarkerRow(hasBlocksAbove: Bool) -> some View {
        HStack(alignment: .center, spacing: 12) {
            Text(Formatters.timeOfDay(store.nowEpoch))
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                .foregroundColor(TimeTheme.gold)
                .frame(width: 44, alignment: .trailing)

            ZStack {
                VStack(spacing: 0) {
                    Rectangle()
                        .fill(hasBlocksAbove ? TimeTheme.borderSubtle : Color.clear)
                        .frame(width: 1.5, height: 14)
                    Spacer()
                }
                Circle()
                    .fill(TimeTheme.gold.opacity(0.22))
                    .frame(width: 18, height: 18)
                Circle()
                    .fill(TimeTheme.gold)
                    .frame(width: 7, height: 7)
            }
            .frame(width: 44, height: 28)

            Text("Now")
                .font(.system(size: 11, weight: .semibold, design: .monospaced))
                .foregroundColor(TimeTheme.gold)
            Spacer()
        }
    }

    private func blockCard(block: DayBlock) -> some View {
        let isSelected = selectedBlock?.id == block.id
        let accent = blockAccent(block)

        return Button {
            selectedBlockId = block.id
        } label: {
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 8) {
                    Text(block.title)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundColor(TimeTheme.textPrimary)
                        .lineLimit(1)

                    Spacer(minLength: 6)

                    Text(block.kind == .fragmented ? "Cluster" : Formatters.scoreShort(block.productivityScore))
                        .font(.system(size: 10, weight: .semibold, design: .monospaced))
                        .foregroundColor(accent)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(accent.opacity(0.14))
                        .clipShape(RoundedRectangle(cornerRadius: 4, style: .continuous))

                    Text(Formatters.duration(block.durationSecs))
                        .font(.system(size: 11, weight: .medium, design: .monospaced))
                        .foregroundColor(TimeTheme.textPrimary)
                }

                Text(block.subtitle)
                    .font(.system(size: 11))
                    .foregroundColor(TimeTheme.textSecondary)
                    .lineLimit(1)

                // Proportional composition bar of top apps in this block
                if !block.apps.isEmpty && block.durationSecs > 0 {
                    GeometryReader { geo in
                        HStack(spacing: 2) {
                            ForEach(Array(block.apps.prefix(4).enumerated()), id: \.element.id) { idx, slice in
                                let fraction = max(0.04, Double(slice.durationSecs) / Double(block.durationSecs))
                                RoundedRectangle(cornerRadius: 2, style: .continuous)
                                    .fill(sliceColor(score: slice.productivityScore, index: idx))
                                    .frame(width: max(4, (geo.size.width - 6) * fraction))
                            }
                        }
                    }
                    .frame(height: 5)
                }
            }
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(isSelected ? TimeTheme.cardHover : TimeTheme.card)
            .clipShape(RoundedRectangle(cornerRadius: 11, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 11, style: .continuous)
                    .stroke(isSelected ? TimeTheme.borderGold : TimeTheme.borderHairline, lineWidth: 1)
            )
        }
        .buttonStyle(.plain)
    }

    // MARK: - Block Inspector

    private func inspectorPanel(block: DayBlock?) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Block Inspector")
                .font(.system(size: 13, weight: .semibold))
                .foregroundColor(TimeTheme.textPrimary)

            if let block {
                let accent = blockAccent(block)
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text(block.kind == .fragmented ? "FRAGMENTED CLUSTER" : "FOCUS BLOCK")
                            .font(.system(size: 10, weight: .semibold, design: .monospaced))
                            .foregroundColor(accent)
                        Spacer()
                        Text("\(Formatters.timeOfDay(block.startTs)) – \(Formatters.timeOfDay(block.endTs))")
                            .font(.system(size: 10, design: .monospaced))
                            .foregroundColor(TimeTheme.textMuted)
                    }

                    Text(block.title)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundColor(TimeTheme.textPrimary)

                    Text("Active \(Formatters.duration(block.durationSecs)) · \(block.rawSpans.count) spans · \(block.switchCount) switches")
                        .font(.system(size: 11))
                        .foregroundColor(TimeTheme.textSecondary)

                    if block.absorbedGlances > 0 {
                        Text("\(block.absorbedGlances) brief \(block.absorbedGlances == 1 ? "glance" : "glances") (<60s) absorbed for readability.")
                            .font(.system(size: 11))
                            .foregroundColor(TimeTheme.gold)
                    }
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .obsidianPanel(cornerRadius: 10, background: TimeTheme.card)

                VStack(alignment: .leading, spacing: 8) {
                    Text("Apps in this block")
                        .font(.system(size: 11, weight: .medium))
                        .foregroundColor(TimeTheme.textSecondary)

                    ForEach(block.apps.prefix(6)) { slice in
                        VStack(alignment: .leading, spacing: 3) {
                            HStack {
                                Circle()
                                    .fill(TimeTheme.toneColor(score: slice.productivityScore))
                                    .frame(width: 6, height: 6)
                                Text(slice.appName)
                                    .font(.system(size: 12, weight: .medium))
                                    .foregroundColor(TimeTheme.textPrimary)
                                    .lineLimit(1)
                                Spacer()
                                Text(Formatters.duration(slice.durationSecs))
                                    .font(.system(size: 11, design: .monospaced))
                                    .foregroundColor(TimeTheme.textSecondary)
                            }
                            if let title = slice.topTitle {
                                Text(title)
                                    .font(.system(size: 10))
                                    .foregroundColor(TimeTheme.textMuted)
                                    .lineLimit(1)
                            }
                        }
                        .padding(.vertical, 3)
                    }
                }

                if !block.rawSpans.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("Underlying spans")
                            .font(.system(size: 11, weight: .medium))
                            .foregroundColor(TimeTheme.textSecondary)

                        ForEach(block.rawSpans.prefix(8)) { span in
                            HStack(spacing: 6) {
                                Text(Formatters.timeOfDay(span.startTs))
                                    .font(.system(size: 10, design: .monospaced))
                                    .foregroundColor(TimeTheme.textMuted)
                                Text(span.appName)
                                    .font(.system(size: 11))
                                    .foregroundColor(TimeTheme.textPrimary)
                                    .lineLimit(1)
                                Spacer()
                                Text(Formatters.duration(span.durationSecs))
                                    .font(.system(size: 10, design: .monospaced))
                                    .foregroundColor(TimeTheme.textSecondary)
                            }
                        }
                    }
                }
            } else {
                Text("Select any focus block or cluster on the timeline to inspect its apps and underlying spans.")
                    .font(.system(size: 12))
                    .foregroundColor(TimeTheme.textMuted)
                    .padding(.vertical, 24)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }

    // MARK: - Bottom Hourly Rhythm Bar

    private func hourlyRhythmBar(snapshot: DaySnapshot) -> some View {
        let activeHours = snapshot.hourlyBuckets.filter { $0.activeSecs > 0 }.map(\.hour)
        let currentHour = Calendar.current.component(.hour, from: Date(timeIntervalSince1970: TimeInterval(store.nowEpoch)))
        let minHour = min(activeHours.min() ?? 8, isToday ? min(8, currentHour) : 8)
        let maxHour = max(activeHours.max() ?? 19, isToday ? max(19, currentHour) : 19)
        let visibleBuckets = snapshot.hourlyBuckets.filter { $0.hour >= minHour && $0.hour <= maxHour }

        return VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Hourly Rhythm")
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundColor(TimeTheme.textPrimary)
                Text("Active density & high-switch hours")
                    .font(.system(size: 11))
                    .foregroundColor(TimeTheme.textMuted)
                Spacer()
                if isToday {
                    Text(String(format: "Now · %02d:%02d", currentHour, Calendar.current.component(.minute, from: Date(timeIntervalSince1970: TimeInterval(store.nowEpoch)))))
                        .font(.system(size: 10, weight: .semibold, design: .monospaced))
                        .foregroundColor(TimeTheme.gold)
                }
            }

            HStack(alignment: .bottom, spacing: 6) {
                ForEach(visibleBuckets) { bucket in
                    let fillFraction = min(1.0, Double(bucket.activeSecs) / 3600.0)
                    let barColor: Color = bucket.activeSecs > 0
                        ? TimeTheme.toneColor(score: bucket.dominantScore).opacity(0.8)
                        : Color.white.opacity(0.06)
                    let isNowHour = isToday && bucket.hour == currentHour

                    Button {
                        selectFirstBlock(inHour: bucket.hour)
                    } label: {
                        VStack(spacing: 4) {
                            ZStack(alignment: .bottom) {
                                RoundedRectangle(cornerRadius: 4, style: .continuous)
                                    .fill(Color.white.opacity(0.04))
                                    .frame(height: 44)

                                RoundedRectangle(cornerRadius: 4, style: .continuous)
                                    .fill(barColor)
                                    .frame(height: bucket.activeSecs > 0 ? max(5, CGFloat(fillFraction) * 44) : 3)
                            }

                            Circle()
                                .fill(isNowHour ? TimeTheme.gold : (bucket.switchCount >= 6 ? TimeTheme.coral.opacity(0.8) : Color.clear))
                                .frame(width: 4, height: 4)

                            Text(String(format: "%02d", bucket.hour))
                                .font(.system(size: 9, design: .monospaced))
                                .foregroundColor(isNowHour ? TimeTheme.gold : TimeTheme.textMuted)
                        }
                        .frame(maxWidth: .infinity)
                    }
                    .buttonStyle(.plain)
                    .help(String(format: "%02d:00 · %@ active · %d switches", bucket.hour, Formatters.duration(bucket.activeSecs), bucket.switchCount))
                }
            }
        }
        .padding(16)
        .obsidianPanel(cornerRadius: 14, background: TimeTheme.panel)
    }

    private func selectFirstBlock(inHour hour: Int) {
        let hourStart = snapshot.dayStartTs + Int64(hour) * 3600
        let hourEnd = hourStart + 3600
        if let match = activeBlocks.first(where: { $0.endTs > hourStart && $0.startTs < hourEnd }) {
            selectedBlockId = match.id
        }
    }

    // MARK: - Visual Helpers

    private func blockAccent(_ block: DayBlock) -> Color {
        switch block.kind {
        case .focus:
            return TimeTheme.toneColor(score: block.productivityScore)
        case .fragmented:
            return TimeTheme.coral
        case .afkBreak:
            return TimeTheme.textMuted
        }
    }

    private func blockNodeSize(_ block: DayBlock) -> CGFloat {
        switch block.kind {
        case .afkBreak:
            return 10
        case .focus, .fragmented:
            let mins = Double(block.durationSecs) / 60.0
            let scaled = 26.0 + min(18.0, mins * 0.25)
            return CGFloat(scaled)
        }
    }

    private func sliceColor(score: Int, index: Int) -> Color {
        let base = TimeTheme.toneColor(score: score)
        return base.opacity(max(0.45, 0.95 - Double(index) * 0.14))
    }
}

private struct FragmentedSwarmNode: View {
    let seed: Int
    let dotCount: Int
    let accent: Color
    let size: CGFloat

    var body: some View {
        Canvas { context, canvasSize in
            let center = CGPoint(x: canvasSize.width / 2, y: canvasSize.height / 2)
            let radius = min(canvasSize.width, canvasSize.height) / 2 - 2

            let halo = CGRect(
                x: center.x - radius,
                y: center.y - radius,
                width: radius * 2,
                height: radius * 2
            )
            context.fill(Path(ellipseIn: halo), with: .color(accent.opacity(0.08)))
            context.stroke(
                Path(ellipseIn: halo),
                with: .color(accent.opacity(0.45)),
                style: StrokeStyle(lineWidth: 1, dash: [2.5, 2.5])
            )

            // Deterministic golden-angle dot swarm inside the halo
            let goldenAngle = 2.39996323
            for i in 0..<dotCount {
                let t = Double(i + 1) / Double(dotCount + 1)
                let r = sqrt(t) * Double(radius - 4)
                let theta = Double(i) * goldenAngle + Double(seed % 17) * 0.37
                let x = center.x + CGFloat(cos(theta) * r)
                let y = center.y + CGFloat(sin(theta) * r)
                let dotRect = CGRect(x: x - 1.3, y: y - 1.3, width: 2.6, height: 2.6)
                context.fill(
                    Path(ellipseIn: dotRect),
                    with: .color(accent.opacity(0.55 + 0.4 * (1.0 - t)))
                )
            }
        }
    }
}
