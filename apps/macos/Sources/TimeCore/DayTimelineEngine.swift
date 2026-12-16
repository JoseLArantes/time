import Foundation

public enum DayViewMode: String, CaseIterable, Identifiable {
    case smartChunks = "Smart Chunks"
    case hourly = "Hourly"

    public var id: String { rawValue }
}

public enum DayBlockKind: Equatable {
    case focus
    case fragmented
    case afkBreak
}

public struct DayAppSlice: Identifiable, Equatable {
    public let id: String
    public let appName: String
    public let categoryName: String
    public let productivityScore: Int
    public let durationSecs: Int64
    public let topTitle: String?
    public let spanCount: Int

    public init(
        id: String,
        appName: String,
        categoryName: String,
        productivityScore: Int,
        durationSecs: Int64,
        topTitle: String?,
        spanCount: Int
    ) {
        self.id = id
        self.appName = appName
        self.categoryName = categoryName
        self.productivityScore = productivityScore
        self.durationSecs = durationSecs
        self.topTitle = topTitle
        self.spanCount = spanCount
    }
}

public struct DayBlock: Identifiable, Equatable {
    public let id: String
    public let kind: DayBlockKind
    public let startTs: Int64
    public let endTs: Int64
    public let durationSecs: Int64
    public let title: String
    public let subtitle: String
    public let dominantCategory: String
    public let dominantApp: String
    public let productivityScore: Int
    public let weightedPulse: Double
    public let switchCount: Int
    public let absorbedGlances: Int
    public let apps: [DayAppSlice]
    public let rawSpans: [TimelineEntry]

    public init(
        id: String,
        kind: DayBlockKind,
        startTs: Int64,
        endTs: Int64,
        durationSecs: Int64,
        title: String,
        subtitle: String,
        dominantCategory: String,
        dominantApp: String,
        productivityScore: Int,
        weightedPulse: Double,
        switchCount: Int,
        absorbedGlances: Int,
        apps: [DayAppSlice],
        rawSpans: [TimelineEntry]
    ) {
        self.id = id
        self.kind = kind
        self.startTs = startTs
        self.endTs = endTs
        self.durationSecs = durationSecs
        self.title = title
        self.subtitle = subtitle
        self.dominantCategory = dominantCategory
        self.dominantApp = dominantApp
        self.productivityScore = productivityScore
        self.weightedPulse = weightedPulse
        self.switchCount = switchCount
        self.absorbedGlances = absorbedGlances
        self.apps = apps
        self.rawSpans = rawSpans
    }
}

public struct DayHourBucket: Identifiable, Equatable {
    public let id: Int
    public let hour: Int
    public let activeSecs: Int64
    public let afkSecs: Int64
    public let productiveSecs: Int64
    public let neutralSecs: Int64
    public let distractingSecs: Int64
    public let dominantScore: Int
    public let switchCount: Int
    public let pulse: Double

    public init(
        hour: Int,
        activeSecs: Int64,
        afkSecs: Int64,
        productiveSecs: Int64,
        neutralSecs: Int64,
        distractingSecs: Int64,
        dominantScore: Int,
        switchCount: Int,
        pulse: Double
    ) {
        self.id = hour
        self.hour = hour
        self.activeSecs = activeSecs
        self.afkSecs = afkSecs
        self.productiveSecs = productiveSecs
        self.neutralSecs = neutralSecs
        self.distractingSecs = distractingSecs
        self.dominantScore = dominantScore
        self.switchCount = switchCount
        self.pulse = pulse
    }
}

public enum DayMomentumKind: Equatable {
    case deepFocus
    case steady
    case fragmented
    case away
    case noData
}

public struct DayMomentum: Equatable {
    public let kind: DayMomentumKind
    public let headline: String
    public let detail: String

    public init(kind: DayMomentumKind, headline: String, detail: String) {
        self.kind = kind
        self.headline = headline
        self.detail = detail
    }
}

public struct DaySummaryMetrics: Equatable {
    public let totalActiveSecs: Int64
    public let deepFocusSecs: Int64
    public let fragmentedSecs: Int64
    public let breakSecs: Int64
    public let pulse: Double
    public let peakHour: Int?
    public let momentum: DayMomentum

    public init(
        totalActiveSecs: Int64,
        deepFocusSecs: Int64,
        fragmentedSecs: Int64,
        breakSecs: Int64,
        pulse: Double,
        peakHour: Int?,
        momentum: DayMomentum
    ) {
        self.totalActiveSecs = totalActiveSecs
        self.deepFocusSecs = deepFocusSecs
        self.fragmentedSecs = fragmentedSecs
        self.breakSecs = breakSecs
        self.pulse = pulse
        self.peakHour = peakHour
        self.momentum = momentum
    }
}

public struct DaySnapshot: Equatable {
    public let dayStartTs: Int64
    public let dayEndTs: Int64
    public let blocks: [DayBlock]
    public let hourlyBuckets: [DayHourBucket]
    public let metrics: DaySummaryMetrics

    public init(
        dayStartTs: Int64,
        dayEndTs: Int64,
        blocks: [DayBlock],
        hourlyBuckets: [DayHourBucket],
        metrics: DaySummaryMetrics
    ) {
        self.dayStartTs = dayStartTs
        self.dayEndTs = dayEndTs
        self.blocks = blocks
        self.hourlyBuckets = hourlyBuckets
        self.metrics = metrics
    }
}

public enum DayTimelineEngine {
    private static let microGlanceMaxSecs: Int64 = 60
    private static let focusMinSecs: Int64 = 300
    private static let absorbNeighborMinSecs: Int64 = 180
    private static let breakMinGapSecs: Int64 = 300
    private static let mergeMaxGapSecs: Int64 = 180
    private static let recentMomentumWindowSecs: Int64 = 900

    private struct CategoryRun {
        var categoryName: String
        var spans: [TimelineEntry]
        var absorbedGlances: Int

        var startTs: Int64 { spans.first?.startTs ?? 0 }
        var endTs: Int64 { spans.last?.endTs ?? 0 }
        var durationSecs: Int64 { spans.reduce(0) { $0 + $1.durationSecs } }
    }

    public static func build(
        entries: [TimelineEntry],
        dayStart: Date,
        now: Date = Date(),
        mode: DayViewMode = .smartChunks,
        calendar: Calendar = .current
    ) -> DaySnapshot {
        let startOfDay = calendar.startOfDay(for: dayStart)
        let dayStartTs = Int64(startOfDay.timeIntervalSince1970)
        let dayEndTs = dayStartTs + 86_400

        let clipped = clipAndSort(entries, dayStartTs: dayStartTs, dayEndTs: dayEndTs)
        let hourlyBuckets = buildHourlyBuckets(
            clipped: clipped,
            dayStartTs: dayStartTs,
            calendar: calendar
        )

        let smartBlocks = buildSmartBlocks(from: clipped)
        let blocks: [DayBlock] = switch mode {
        case .smartChunks: smartBlocks
        case .hourly: buildHourlyBlocks(from: clipped, dayStartTs: dayStartTs, calendar: calendar)
        }

        let metrics = computeMetrics(
            clipped: clipped,
            smartBlocks: smartBlocks,
            hourlyBuckets: hourlyBuckets,
            dayStartTs: dayStartTs,
            dayEndTs: dayEndTs,
            nowTs: Int64(now.timeIntervalSince1970)
        )

        return DaySnapshot(
            dayStartTs: dayStartTs,
            dayEndTs: dayEndTs,
            blocks: blocks,
            hourlyBuckets: hourlyBuckets,
            metrics: metrics
        )
    }

    private static func clipAndSort(
        _ entries: [TimelineEntry],
        dayStartTs: Int64,
        dayEndTs: Int64
    ) -> [TimelineEntry] {
        entries.compactMap { entry -> TimelineEntry? in
            let s = max(entry.startTs, dayStartTs)
            let e = min(entry.endTs, dayEndTs)
            let dur = e - s
            guard dur > 0 else { return nil }
            if s == entry.startTs && e == entry.endTs && dur == entry.durationSecs {
                return entry
            }
            return TimelineEntry(
                id: entry.id,
                startTs: s,
                endTs: e,
                durationSecs: dur,
                bundleId: entry.bundleId,
                appName: entry.appName,
                windowTitle: entry.windowTitle,
                domain: entry.domain,
                isAfk: entry.isAfk,
                categoryId: entry.categoryId,
                categoryName: entry.categoryName,
                productivityScore: entry.productivityScore
            )
        }
        .sorted { lhs, rhs in
            if lhs.startTs != rhs.startTs { return lhs.startTs < rhs.startTs }
            return lhs.id < rhs.id
        }
    }

    private static func buildHourlyBuckets(
        clipped: [TimelineEntry],
        dayStartTs: Int64,
        calendar: Calendar
    ) -> [DayHourBucket] {
        var active = Array(repeating: Int64(0), count: 24)
        var afk = Array(repeating: Int64(0), count: 24)
        var prod = Array(repeating: Int64(0), count: 24)
        var neut = Array(repeating: Int64(0), count: 24)
        var dist = Array(repeating: Int64(0), count: 24)
        var weightedScoreSum = Array(repeating: Double(0), count: 24)
        var switches = Array(repeating: 0, count: 24)
        var lastAppInHour = Array<String?>(repeating: nil, count: 24)

        for entry in clipped {
            var cursor = entry.startTs
            while cursor < entry.endTs {
                let hour = min(23, max(0, Int((cursor - dayStartTs) / 3600)))
                let hourEnd = min(dayStartTs + Int64(hour + 1) * 3600, entry.endTs)
                let slice = max(0, hourEnd - cursor)
                if slice > 0 {
                    if entry.isAfk {
                        afk[hour] += slice
                    } else {
                        active[hour] += slice
                        if entry.productivityScore > 0 {
                            prod[hour] += slice
                        } else if entry.productivityScore < 0 {
                            dist[hour] += slice
                        } else {
                            neut[hour] += slice
                        }
                        weightedScoreSum[hour] += Double(entry.productivityScore) * Double(slice)
                        if let prev = lastAppInHour[hour], prev != entry.appName {
                            switches[hour] += 1
                        }
                        lastAppInHour[hour] = entry.appName
                    }
                }
                cursor = hourEnd
            }
        }

        _ = calendar
        return (0..<24).map { h in
            let act = active[h]
            let pulse: Double
            let domScore: Int
            if act > 0 {
                let avgScore = weightedScoreSum[h] / Double(act)
                pulse = ((avgScore + 2.0) / 4.0) * 100.0
                if prod[h] >= neut[h] && prod[h] >= dist[h] && prod[h] > 0 {
                    domScore = 1
                } else if dist[h] > prod[h] && dist[h] >= neut[h] {
                    domScore = -1
                } else {
                    domScore = 0
                }
            } else {
                pulse = 0
                domScore = 0
            }
            return DayHourBucket(
                hour: h,
                activeSecs: act,
                afkSecs: afk[h],
                productiveSecs: prod[h],
                neutralSecs: neut[h],
                distractingSecs: dist[h],
                dominantScore: domScore,
                switchCount: switches[h],
                pulse: pulse
            )
        }
    }

    private static func buildSmartBlocks(from clipped: [TimelineEntry]) -> [DayBlock] {
        let activeEntries = clipped.filter { !$0.isAfk }
        guard !activeEntries.isEmpty else { return [] }

        // Split active entries into islands separated by >= breakMinGapSecs gaps.
        var islands: [[TimelineEntry]] = []
        var current: [TimelineEntry] = []
        for entry in activeEntries {
            if let prev = current.last, entry.startTs - prev.endTs >= breakMinGapSecs {
                islands.append(current)
                current = [entry]
            } else {
                current.append(entry)
            }
        }
        if !current.isEmpty {
            islands.append(current)
        }

        var blocks: [DayBlock] = []
        for (idx, island) in islands.enumerated() {
            if idx > 0, let prevEnd = islands[idx - 1].last?.endTs, let nextStart = island.first?.startTs {
                let gap = nextStart - prevEnd
                if gap >= breakMinGapSecs {
                    blocks.append(makeBreakBlock(startTs: prevEnd, endTs: nextStart, index: idx))
                }
            }
            blocks.append(contentsOf: processIsland(island, totalActiveCount: activeEntries.count))
        }

        // Drop tiny isolated stray blocks only if there are larger meaningful blocks.
        let hasSubstantial = blocks.contains { $0.kind != .afkBreak && $0.durationSecs >= 60 }
        if hasSubstantial {
            blocks.removeAll { $0.kind != .afkBreak && $0.durationSecs < 60 }
        }
        return blocks
    }

    private static func processIsland(_ island: [TimelineEntry], totalActiveCount: Int) -> [DayBlock] {
        // 1. Group into initial same-category runs
        var runs: [CategoryRun] = []
        for entry in island {
            if var last = runs.last, last.categoryName == entry.categoryName {
                last.spans.append(entry)
                runs[runs.count - 1] = last
            } else {
                runs.append(CategoryRun(categoryName: entry.categoryName, spans: [entry], absorbedGlances: 0))
            }
        }

        // 2. Absorb micro-glances (< 60s) into surrounding/adjacent focus runs
        var absorbed: [CategoryRun] = []
        var i = 0
        while i < runs.count {
            let run = runs[i]
            if run.durationSecs < microGlanceMaxSecs {
                // Case A: sandwiched between two runs of the same category
                if let prev = absorbed.last,
                   i + 1 < runs.count,
                   prev.categoryName == runs[i + 1].categoryName {
                    var updated = prev
                    updated.spans.append(contentsOf: run.spans)
                    updated.absorbedGlances += 1 + run.absorbedGlances
                    absorbed[absorbed.count - 1] = updated
                    i += 1
                    continue
                }
                // Case B: adjacent to a substantial (>= 180s) run with small gap
                if let prev = absorbed.last,
                   prev.durationSecs >= absorbNeighborMinSecs,
                   run.startTs - prev.endTs < 120 {
                    var updated = prev
                    updated.spans.append(contentsOf: run.spans)
                    updated.absorbedGlances += 1 + run.absorbedGlances
                    absorbed[absorbed.count - 1] = updated
                    i += 1
                    continue
                }
                if i + 1 < runs.count,
                   runs[i + 1].durationSecs >= absorbNeighborMinSecs,
                   runs[i + 1].startTs - run.endTs < 120 {
                    var nextRun = runs[i + 1]
                    nextRun.spans = run.spans + nextRun.spans
                    nextRun.absorbedGlances += 1 + run.absorbedGlances
                    runs[i + 1] = nextRun
                    i += 1
                    continue
                }
            }
            absorbed.append(run)
            i += 1
        }

        // 3. Re-merge adjacent runs that now share the same category
        var mergedRuns: [CategoryRun] = []
        for run in absorbed {
            if var last = mergedRuns.last,
               last.categoryName == run.categoryName,
               run.startTs - last.endTs < mergeMaxGapSecs {
                last.spans.append(contentsOf: run.spans)
                last.absorbedGlances += run.absorbedGlances
                mergedRuns[mergedRuns.count - 1] = last
            } else {
                mergedRuns.append(run)
            }
        }

        // 4. Classify runs into Focus vs Fragmented clusters
        var result: [DayBlock] = []
        var pendingFragmented: [CategoryRun] = []

        func flushFragmented() {
            guard !pendingFragmented.isEmpty else { return }
            let allSpans = pendingFragmented.flatMap(\.spans)
            let totalDur = allSpans.reduce(0) { $0 + $1.durationSecs }
            let totalAbsorbed = pendingFragmented.reduce(0) { $0 + $1.absorbedGlances }
            if totalDur >= 60 || totalActiveCount == allSpans.count {
                result.append(makeFragmentedBlock(spans: allSpans, absorbedGlances: totalAbsorbed))
            }
            pendingFragmented.removeAll()
        }

        for run in mergedRuns {
            let switches = countAppSwitches(in: run.spans)
            let isFocus = run.durationSecs >= focusMinSecs || (mergedRuns.count == 1 && run.durationSecs >= 60 && switches <= 2)
            if isFocus {
                flushFragmented()
                result.append(makeFocusBlock(run: run))
            } else {
                pendingFragmented.append(run)
            }
        }
        flushFragmented()

        return result
    }

    private static func buildHourlyBlocks(
        from clipped: [TimelineEntry],
        dayStartTs: Int64,
        calendar: Calendar
    ) -> [DayBlock] {
        _ = calendar
        let activeEntries = clipped.filter { !$0.isAfk }
        guard !activeEntries.isEmpty else { return [] }

        var byHour: [Int: [TimelineEntry]] = [:]
        for entry in activeEntries {
            let hour = min(23, max(0, Int((entry.startTs - dayStartTs) / 3600)))
            byHour[hour, default: []].append(entry)
        }

        let totalActive = activeEntries.reduce(0) { $0 + $1.durationSecs }
        let sortedHours = byHour.keys.sorted().filter { h in
            let dur = byHour[h]?.reduce(0) { $0 + $1.durationSecs } ?? 0
            return dur >= 60 || totalActive < 60
        }

        var blocks: [DayBlock] = []
        for (idx, hour) in sortedHours.enumerated() {
            if idx > 0 {
                let prevHour = sortedHours[idx - 1]
                if hour - prevHour > 1,
                   let prevEnd = byHour[prevHour]?.last?.endTs,
                   let nextStart = byHour[hour]?.first?.startTs,
                   nextStart - prevEnd >= breakMinGapSecs {
                    blocks.append(makeBreakBlock(startTs: prevEnd, endTs: nextStart, index: idx))
                }
            }

            let spans = byHour[hour] ?? []
            guard let first = spans.first, let last = spans.last else { continue }
            let apps = aggregateApps(from: spans)
            let totalDur = spans.reduce(0) { $0 + $1.durationSecs }
            let domCat = dominantCategory(from: spans)
            let domCatSecs = spans.filter { $0.categoryName == domCat.name }.reduce(0) { $0 + $1.durationSecs }
            let isFocusedHour = totalDur > 0 && Double(domCatSecs) / Double(totalDur) >= 0.55

            let hourLabel = String(format: "%02d:00", hour)
            let switches = countAppSwitches(in: spans)
            let topAppsSummary = apps.prefix(3).map(\.appName).joined(separator: ", ")

            if isFocusedHour {
                blocks.append(
                    DayBlock(
                        id: "hour-\(hour)",
                        kind: .focus,
                        startTs: first.startTs,
                        endTs: last.endTs,
                        durationSecs: totalDur,
                        title: "\(hourLabel) · \(domCat.name)",
                        subtitle: topAppsSummary,
                        dominantCategory: domCat.name,
                        dominantApp: apps.first?.appName ?? "Unknown",
                        productivityScore: domCat.score,
                        weightedPulse: computePulse(for: spans),
                        switchCount: switches,
                        absorbedGlances: 0,
                        apps: apps,
                        rawSpans: spans
                    )
                )
            } else {
                blocks.append(
                    DayBlock(
                        id: "hour-\(hour)",
                        kind: .fragmented,
                        startTs: first.startTs,
                        endTs: last.endTs,
                        durationSecs: totalDur,
                        title: "\(hourLabel) · Mixed Hour",
                        subtitle: "\(switches) switches · \(topAppsSummary)",
                        dominantCategory: domCat.name,
                        dominantApp: apps.first?.appName ?? "Mixed",
                        productivityScore: domCat.score,
                        weightedPulse: computePulse(for: spans),
                        switchCount: switches,
                        absorbedGlances: 0,
                        apps: apps,
                        rawSpans: spans
                    )
                )
            }
        }
        return blocks
    }

    private static func makeFocusBlock(run: CategoryRun) -> DayBlock {
        let spans = run.spans
        let startTs = spans.first?.startTs ?? 0
        let endTs = spans.last?.endTs ?? startTs
        let totalDur = spans.reduce(0) { $0 + $1.durationSecs }
        let apps = aggregateApps(from: spans)
        let domApp = apps.first?.appName ?? "Unknown"
        let domCat = dominantCategory(from: spans)
        let switches = countAppSwitches(in: spans)
        let topAppsText = apps.prefix(2).map(\.appName).joined(separator: " · ")
        let subtitle: String = if run.absorbedGlances > 0 {
            "\(topAppsText) · \(run.absorbedGlances) brief \(run.absorbedGlances == 1 ? "glance" : "glances") absorbed"
        } else {
            topAppsText
        }

        return DayBlock(
            id: "focus-\(startTs)-\(endTs)",
            kind: .focus,
            startTs: startTs,
            endTs: endTs,
            durationSecs: totalDur,
            title: run.categoryName,
            subtitle: subtitle,
            dominantCategory: run.categoryName,
            dominantApp: domApp,
            productivityScore: domCat.score,
            weightedPulse: computePulse(for: spans),
            switchCount: switches,
            absorbedGlances: run.absorbedGlances,
            apps: apps,
            rawSpans: spans
        )
    }

    private static func makeFragmentedBlock(spans: [TimelineEntry], absorbedGlances: Int) -> DayBlock {
        let startTs = spans.first?.startTs ?? 0
        let endTs = spans.last?.endTs ?? startTs
        let totalDur = spans.reduce(0) { $0 + $1.durationSecs }
        let apps = aggregateApps(from: spans)
        let switches = max(1, countAppSwitches(in: spans))
        let domCat = dominantCategory(from: spans)
        let topAppsText = apps.prefix(3).map(\.appName).joined(separator: ", ")

        return DayBlock(
            id: "cluster-\(startTs)-\(endTs)",
            kind: .fragmented,
            startTs: startTs,
            endTs: endTs,
            durationSecs: totalDur,
            title: "Fragmented · Context Switching",
            subtitle: "\(switches) \(switches == 1 ? "switch" : "switches") · \(topAppsText)",
            dominantCategory: domCat.name,
            dominantApp: apps.first?.appName ?? "Mixed",
            productivityScore: domCat.score,
            weightedPulse: computePulse(for: spans),
            switchCount: switches,
            absorbedGlances: absorbedGlances,
            apps: apps,
            rawSpans: spans
        )
    }

    private static func makeBreakBlock(startTs: Int64, endTs: Int64, index: Int) -> DayBlock {
        let dur = max(0, endTs - startTs)
        return DayBlock(
            id: "break-\(index)-\(startTs)",
            kind: .afkBreak,
            startTs: startTs,
            endTs: endTs,
            durationSecs: dur,
            title: "Break / Away",
            subtitle: "Idle or away from computer",
            dominantCategory: "Break",
            dominantApp: "Away",
            productivityScore: 0,
            weightedPulse: 50,
            switchCount: 0,
            absorbedGlances: 0,
            apps: [],
            rawSpans: []
        )
    }

    private static func aggregateApps(from spans: [TimelineEntry]) -> [DayAppSlice] {
        struct Acc {
            var categoryName: String
            var score: Int
            var durationSecs: Int64
            var spanCount: Int
            var titleDurations: [String: Int64]
        }
        var byApp: [String: Acc] = [:]
        for span in spans {
            var acc = byApp[span.appName] ?? Acc(
                categoryName: span.categoryName,
                score: span.productivityScore,
                durationSecs: 0,
                spanCount: 0,
                titleDurations: [:]
            )
            acc.durationSecs += span.durationSecs
            acc.spanCount += 1
            if let title = span.windowTitle?.trimmingCharacters(in: .whitespacesAndNewlines), !title.isEmpty {
                acc.titleDurations[title, default: 0] += span.durationSecs
            }
            byApp[span.appName] = acc
        }

        return byApp.map { appName, acc in
            let topTitle = acc.titleDurations.max(by: { $0.value < $1.value })?.key
            return DayAppSlice(
                id: appName,
                appName: appName,
                categoryName: acc.categoryName,
                productivityScore: acc.score,
                durationSecs: acc.durationSecs,
                topTitle: topTitle,
                spanCount: acc.spanCount
            )
        }
        .sorted { $0.durationSecs > $1.durationSecs }
    }

    private static func dominantCategory(from spans: [TimelineEntry]) -> (name: String, score: Int) {
        var totals: [String: (secs: Int64, score: Int)] = [:]
        for span in spans {
            let prev = totals[span.categoryName] ?? (0, span.productivityScore)
            totals[span.categoryName] = (prev.secs + span.durationSecs, span.productivityScore)
        }
        if let best = totals.max(by: { $0.value.secs < $1.value.secs }) {
            return (best.key, best.value.score)
        }
        return ("Uncategorized", 0)
    }

    private static func countAppSwitches(in spans: [TimelineEntry]) -> Int {
        var count = 0
        var lastApp: String?
        for span in spans {
            if let prev = lastApp, prev != span.appName {
                count += 1
            }
            lastApp = span.appName
        }
        return count
    }

    private static func computePulse(for spans: [TimelineEntry]) -> Double {
        let total = spans.reduce(0) { $0 + $1.durationSecs }
        guard total > 0 else { return 50 }
        let weighted = spans.reduce(0.0) { $0 + Double($1.productivityScore) * Double($1.durationSecs) }
        let avg = weighted / Double(total)
        return ((avg + 2.0) / 4.0) * 100.0
    }

    private static func computeMetrics(
        clipped: [TimelineEntry],
        smartBlocks: [DayBlock],
        hourlyBuckets: [DayHourBucket],
        dayStartTs: Int64,
        dayEndTs: Int64,
        nowTs: Int64
    ) -> DaySummaryMetrics {
        let activeSpans = clipped.filter { !$0.isAfk }
        let totalActiveSecs = activeSpans.reduce(0) { $0 + $1.durationSecs }
        let deepFocusSecs = smartBlocks
            .filter { $0.kind == .focus && $0.productivityScore > 0 && $0.durationSecs >= focusMinSecs }
            .reduce(0) { $0 + $1.durationSecs }
        let fragmentedSecs = smartBlocks
            .filter { $0.kind == .fragmented }
            .reduce(0) { $0 + $1.durationSecs }
        let breakSecs = smartBlocks
            .filter { $0.kind == .afkBreak }
            .reduce(0) { $0 + $1.durationSecs }
        let pulse = activeSpans.isEmpty ? 0 : computePulse(for: activeSpans)
        let peakHour = hourlyBuckets
            .filter { $0.activeSecs > 0 }
            .max(by: { $0.activeSecs < $1.activeSecs })?.hour

        let isToday = nowTs >= dayStartTs && nowTs < dayEndTs
        let momentum = computeMomentum(
            smartBlocks: smartBlocks,
            deepFocusSecs: deepFocusSecs,
            fragmentedSecs: fragmentedSecs,
            totalActiveSecs: totalActiveSecs,
            isToday: isToday,
            nowTs: nowTs
        )

        return DaySummaryMetrics(
            totalActiveSecs: totalActiveSecs,
            deepFocusSecs: deepFocusSecs,
            fragmentedSecs: fragmentedSecs,
            breakSecs: breakSecs,
            pulse: pulse,
            peakHour: peakHour,
            momentum: momentum
        )
    }

    private static func computeMomentum(
        smartBlocks: [DayBlock],
        deepFocusSecs: Int64,
        fragmentedSecs: Int64,
        totalActiveSecs: Int64,
        isToday: Bool,
        nowTs: Int64
    ) -> DayMomentum {
        let activeBlocks = smartBlocks.filter { $0.kind != .afkBreak }
        guard let latest = activeBlocks.last, totalActiveSecs > 0 else {
            return DayMomentum(
                kind: .noData,
                headline: "No activity yet",
                detail: "Waiting for tracked activity on this day"
            )
        }

        if isToday {
            let idleAge = max(0, nowTs - latest.endTs)
            if idleAge > recentMomentumWindowSecs {
                return DayMomentum(
                    kind: .away,
                    headline: "Away / Break",
                    detail: "Last active \(Formatters.duration(idleAge)) ago"
                )
            }
            switch latest.kind {
            case .focus:
                if latest.productivityScore > 0 {
                    return DayMomentum(
                        kind: .deepFocus,
                        headline: "In Deep Focus",
                        detail: "\(latest.dominantCategory) · \(Formatters.duration(latest.durationSecs))"
                    )
                }
                return DayMomentum(
                    kind: .steady,
                    headline: "Steady Block",
                    detail: "\(latest.dominantCategory) · \(Formatters.duration(latest.durationSecs))"
                )
            case .fragmented:
                return DayMomentum(
                    kind: .fragmented,
                    headline: "Fragmented",
                    detail: "\(latest.switchCount) switches in \(Formatters.duration(latest.durationSecs)) — good time to reset"
                )
            case .afkBreak:
                return DayMomentum(
                    kind: .away,
                    headline: "Away / Break",
                    detail: Formatters.duration(latest.durationSecs)
                )
            }
        }

        if deepFocusSecs >= fragmentedSecs && deepFocusSecs > 0 {
            let share = Int((Double(deepFocusSecs) / Double(max(1, totalActiveSecs)) * 100).rounded())
            return DayMomentum(
                kind: .deepFocus,
                headline: "Focused Day",
                detail: "\(share)% deep focus across the day"
            )
        }
        if fragmentedSecs > deepFocusSecs {
            return DayMomentum(
                kind: .fragmented,
                headline: "Context-Heavy Day",
                detail: "\(Formatters.duration(fragmentedSecs)) spent context-switching"
            )
        }
        return DayMomentum(
            kind: .steady,
            headline: "Balanced Day",
            detail: "\(Formatters.duration(totalActiveSecs)) active"
        )
    }
}
