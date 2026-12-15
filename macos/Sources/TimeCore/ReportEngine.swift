import Foundation

/// Shared span merging and filtering helpers for Overview and Timeline views.
public enum SpanQueryFilter {
    public static func recentSpans(
        from timeline: [TimelineEntry],
        searchQuery: String,
        limit: Int = 5
    ) -> [TimelineEntry] {
        let q = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let merged = TimelineEntry.mergeSequential(timeline)
        return merged.filter { entry in
            if q.isEmpty { return true }
            return entry.appName.lowercased().contains(q)
                || (entry.windowTitle?.lowercased().contains(q) ?? false)
        }
        .prefix(limit)
        .map { $0 }
    }

    public static func filterTimeline(
        _ timeline: [TimelineEntry],
        selectedCategory: String,
        showAfk: Bool,
        searchQuery: String
    ) -> [TimelineEntry] {
        let q = searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let matched = timeline.filter { item in
            if !showAfk && item.isAfk { return false }
            if selectedCategory != "all" && item.categoryName != selectedCategory { return false }
            if !q.isEmpty {
                let hit = item.appName.lowercased().contains(q)
                    || (item.windowTitle?.lowercased().contains(q) ?? false)
                    || item.categoryName.lowercased().contains(q)
                if !hit { return false }
            }
            return true
        }
        return TimelineEntry.mergeSequential(matched)
    }
}

public struct ReportGroupRow: Identifiable, Equatable {
    public let id: String
    public let label: String
    public let exactSecs: Int64
    public let roundedSecs: Int64
    public let count: Int

    public init(id: String, label: String, exactSecs: Int64, roundedSecs: Int64, count: Int) {
        self.id = id
        self.label = label
        self.exactSecs = exactSecs
        self.roundedSecs = roundedSecs
        self.count = count
    }
}

public struct ReportFilterSpec {
    public let source: ReportSource
    public let grouping: ReportGrouping
    public let rounding: RoundingPolicy
    public let selectedCategory: String
    public let productivityFilter: ProductivityFilter
    public let includeAfk: Bool
    public let searchQuery: String
    public let fromTs: Int64
    public let toTs: Int64

    public init(
        source: ReportSource,
        grouping: ReportGrouping,
        rounding: RoundingPolicy,
        selectedCategory: String,
        productivityFilter: ProductivityFilter,
        includeAfk: Bool,
        searchQuery: String,
        fromTs: Int64,
        toTs: Int64
    ) {
        self.source = source
        self.grouping = grouping
        self.rounding = rounding
        self.selectedCategory = selectedCategory
        self.productivityFilter = productivityFilter
        self.includeAfk = includeAfk
        self.searchQuery = searchQuery
        self.fromTs = fromTs
        self.toTs = toTs
    }
}

/// Immutable snapshot of a filtered, rounded, and grouped report.
public struct ReportSnapshot: Equatable {
    public let source: ReportSource
    public let grouping: ReportGrouping
    public let rounding: RoundingPolicy
    public let fromTs: Int64
    public let toTs: Int64
    public let lineItems: [ReportLineItem]
    public let groupedRows: [ReportGroupRow]
    public let totalExactSecs: Int64
    public let totalRoundedSecs: Int64
    public let billableHours: Double
    public let daySpan: Int
    public let avgSecsPerDay: Int64

    public func totalAmount(hourlyRate: Double) -> Double {
        billableHours * hourlyRate
    }
}

public enum ReportEngine {
    public static func buildSnapshot(
        timeline: [TimelineEntry],
        manualEntries: [ManualEntry],
        categories: [Category],
        nowEpoch: Int64,
        spec: ReportFilterSpec
    ) -> ReportSnapshot {
        let q = spec.searchQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        var items: [ReportLineItem] = []

        if spec.source == .manual || spec.source == .combined {
            for entry in manualEntries {
                let end = entry.endTs ?? nowEpoch
                let exact = max(0, end - entry.startTs)
                let catName = entry.categoryName ?? "Uncategorized"
                let score = categories.first { $0.id == entry.categoryId }?.productivityScore ?? 0

                if spec.selectedCategory != "all" && catName != spec.selectedCategory { continue }
                if !spec.productivityFilter.matches(score: score) { continue }
                if !q.isEmpty {
                    let hit = entry.description.lowercased().contains(q)
                        || catName.lowercased().contains(q)
                    if !hit { continue }
                }

                items.append(
                    ReportLineItem(
                        id: "m-\(entry.id)",
                        sourceLabel: "Manual",
                        startTs: entry.startTs,
                        endTs: end,
                        title: entry.description.isEmpty ? "(No description)" : entry.description,
                        detail: "Manual timer",
                        categoryName: catName,
                        productivityScore: score,
                        exactSecs: exact,
                        roundedSecs: spec.rounding.apply(seconds: exact),
                        isAfk: false
                    )
                )
            }
        }

        if spec.source == .automatic || spec.source == .combined {
            let mergedAuto = TimelineEntry.mergeSequential(timeline)
            for span in mergedAuto {
                if !spec.includeAfk && span.isAfk { continue }
                if spec.selectedCategory != "all" && span.categoryName != spec.selectedCategory { continue }
                if !spec.productivityFilter.matches(score: span.productivityScore) { continue }
                if !q.isEmpty {
                    let hit = span.appName.lowercased().contains(q)
                        || (span.windowTitle?.lowercased().contains(q) ?? false)
                        || span.categoryName.lowercased().contains(q)
                    if !hit { continue }
                }

                items.append(
                    ReportLineItem(
                        id: "a-\(span.id)",
                        sourceLabel: "Auto",
                        startTs: span.startTs,
                        endTs: span.endTs,
                        title: span.appName,
                        detail: span.windowTitle ?? "",
                        categoryName: span.categoryName,
                        productivityScore: span.productivityScore,
                        exactSecs: span.durationSecs,
                        roundedSecs: spec.rounding.apply(seconds: span.durationSecs),
                        isAfk: span.isAfk
                    )
                )
            }
        }

        let sortedItems = items.sorted { $0.startTs > $1.startTs }

        var groupMap: [String: (exact: Int64, rounded: Int64, count: Int)] = [:]
        for item in sortedItems {
            let key: String = switch spec.grouping {
            case .category: item.categoryName
            case .day: Formatters.shortDate(item.startTs)
            case .appOrTask: item.title
            }
            let cur = groupMap[key] ?? (0, 0, 0)
            groupMap[key] = (cur.exact + item.exactSecs, cur.rounded + item.roundedSecs, cur.count + 1)
        }
        let groupedRows = groupMap.map { key, val in
            ReportGroupRow(id: key, label: key, exactSecs: val.exact, roundedSecs: val.rounded, count: val.count)
        }
        .sorted { $0.roundedSecs > $1.roundedSecs }

        let totalExact = sortedItems.reduce(Int64(0)) { $0 + $1.exactSecs }
        let totalRounded = sortedItems.reduce(Int64(0)) { $0 + $1.roundedSecs }
        let billableHours = Double(totalRounded) / 3600.0
        let daySpan = max(1, Int(((spec.toTs - spec.fromTs) / 86_400) + 1))
        let avgSecsPerDay = totalRounded / Int64(daySpan)

        return ReportSnapshot(
            source: spec.source,
            grouping: spec.grouping,
            rounding: spec.rounding,
            fromTs: spec.fromTs,
            toTs: spec.toTs,
            lineItems: sortedItems,
            groupedRows: groupedRows,
            totalExactSecs: totalExact,
            totalRoundedSecs: totalRounded,
            billableHours: billableHours,
            daySpan: daySpan,
            avgSecsPerDay: avgSecsPerDay
        )
    }
}
