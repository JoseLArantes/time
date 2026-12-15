import XCTest
@testable import TimeCore

final class TimeCoreTests: XCTestCase {
    func testRoundingPolicies() {
        XCTAssertEqual(RoundingPolicy.none.apply(seconds: 61), 61)
        XCTAssertEqual(RoundingPolicy.up5m.apply(seconds: 61), 300)
        XCTAssertEqual(RoundingPolicy.up5m.apply(seconds: 300), 300)
        XCTAssertEqual(RoundingPolicy.up6m.apply(seconds: 361), 720)
        XCTAssertEqual(RoundingPolicy.up15m.apply(seconds: 901), 1800)
        XCTAssertEqual(RoundingPolicy.nearest15m.apply(seconds: 449), 0)
        XCTAssertEqual(RoundingPolicy.nearest15m.apply(seconds: 450), 900)
        XCTAssertEqual(RoundingPolicy.up15m.apply(seconds: 0), 0)
    }

    func testMergeSequentialCombinesIdenticalAdjacentSpans() {
        let entries = [
            TimelineEntry(
                id: 1, startTs: 100, endTs: 120, durationSecs: 20,
                bundleId: "com.apple.Safari", appName: "Safari", windowTitle: "Docs",
                domain: nil, isAfk: false, categoryId: 1, categoryName: "Dev", productivityScore: 2
            ),
            TimelineEntry(
                id: 2, startTs: 120, endTs: 150, durationSecs: 30,
                bundleId: "com.apple.Safari", appName: "Safari", windowTitle: "Docs",
                domain: nil, isAfk: false, categoryId: 1, categoryName: "Dev", productivityScore: 2
            ),
            TimelineEntry(
                id: 3, startTs: 150, endTs: 180, durationSecs: 30,
                bundleId: "dev.zed.Zed", appName: "Zed", windowTitle: "main.rs",
                domain: nil, isAfk: false, categoryId: 1, categoryName: "Dev", productivityScore: 2
            )
        ]

        let merged = TimelineEntry.mergeSequential(entries)
        XCTAssertEqual(merged.count, 2)
        XCTAssertEqual(merged[0].durationSecs, 50)
        XCTAssertEqual(merged[0].startTs, 100)
        XCTAssertEqual(merged[0].endTs, 150)
        XCTAssertEqual(merged[1].appName, "Zed")
    }

    func testSpanQueryFilterRespectsAfkCategoryAndSearch() {
        let entries = [
            TimelineEntry(
                id: 1, startTs: 100, endTs: 160, durationSecs: 60,
                bundleId: nil, appName: "Idle", windowTitle: nil,
                domain: nil, isAfk: true, categoryId: nil, categoryName: "Uncategorized", productivityScore: 0
            ),
            TimelineEntry(
                id: 2, startTs: 160, endTs: 260, durationSecs: 100,
                bundleId: "dev.zed.Zed", appName: "Zed", windowTitle: "ReportEngine.swift",
                domain: nil, isAfk: false, categoryId: 1, categoryName: "Engineering", productivityScore: 2
            )
        ]

        let filtered = SpanQueryFilter.filterTimeline(
            entries,
            selectedCategory: "Engineering",
            showAfk: false,
            searchQuery: "reportengine"
        )
        XCTAssertEqual(filtered.count, 1)
        XCTAssertEqual(filtered[0].appName, "Zed")
    }

    func testReportEngineBuildsSnapshotWithRoundingAndBilling() {
        let categories = [
            Category(id: 1, name: "Engineering", productivityScore: 2, color: "#10b981")
        ]
        let manual = [
            ManualEntry(
                id: 10, description: "Architecture sprint", categoryId: 1,
                categoryName: "Engineering", categoryColor: nil,
                startTs: 1_000, endTs: 1_600, durationSecs: 600
            )
        ]
        let auto = [
            TimelineEntry(
                id: 1, startTs: 2_000, endTs: 2_900, durationSecs: 900,
                bundleId: "dev.zed.Zed", appName: "Zed", windowTitle: "Models.swift",
                domain: nil, isAfk: false, categoryId: 1, categoryName: "Engineering", productivityScore: 2
            ),
            TimelineEntry(
                id: 2, startTs: 3_000, endTs: 3_300, durationSecs: 300,
                bundleId: nil, appName: "Idle", windowTitle: nil,
                domain: nil, isAfk: true, categoryId: nil, categoryName: "Uncategorized", productivityScore: 0
            )
        ]

        let spec = ReportFilterSpec(
            source: .combined,
            grouping: .category,
            rounding: .up15m,
            selectedCategory: "all",
            productivityFilter: .all,
            includeAfk: false,
            searchQuery: "",
            fromTs: 1_000,
            toTs: 3_300
        )

        let snap = ReportEngine.buildSnapshot(
            timeline: auto,
            manualEntries: manual,
            categories: categories,
            nowEpoch: 4_000,
            spec: spec
        )

        XCTAssertEqual(snap.lineItems.count, 2)
        XCTAssertEqual(snap.totalExactSecs, 1_500)
        // 600s -> 900s (15m), 900s -> 900s (15m) = 1800s (0.5h)
        XCTAssertEqual(snap.totalRoundedSecs, 1_800)
        XCTAssertEqual(snap.billableHours, 0.5, accuracy: 0.0001)
        XCTAssertEqual(snap.totalAmount(hourlyRate: 120.0), 60.0, accuracy: 0.0001)
        XCTAssertEqual(snap.groupedRows.count, 1)
        XCTAssertEqual(snap.groupedRows[0].label, "Engineering")
    }

    func testFormattersDurationAndCurrency() {
        XCTAssertEqual(Formatters.duration(45), "45s")
        XCTAssertEqual(Formatters.duration(125), "2m 05s")
        XCTAssertEqual(Formatters.duration(3_665), "1h 01m")
        XCTAssertEqual(Formatters.currency(125.5, symbol: "$"), "$125.50")
    }
}
