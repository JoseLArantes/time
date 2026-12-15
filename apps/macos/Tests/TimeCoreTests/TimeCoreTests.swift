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

    func testDaemonClientSeamSupportsFakeAdapter() async throws {
        let client = FakeDaemonClient()
        client.updateConnection(baseURL: "http://127.0.0.1:5601", token: "test-token")
        XCTAssertEqual(client.lastBaseURL, "http://127.0.0.1:5601")
        XCTAssertEqual(client.lastToken, "test-token")

        let tl = try await client.timeline(from: 100, to: 200)
        XCTAssertEqual(tl.count, 1)
        XCTAssertEqual(client.lastTimelineLimit, 250)

        let timer = try await client.getTimer()
        XCTAssertNil(timer.active)
        XCTAssertEqual(client.lastTimerLimit, 100)

        let updated = try await client.updateCategory(
            id: 1,
            NewCategory(name: "Engineering", productivityScore: -1, color: nil)
        )
        XCTAssertEqual(updated.productivityScore, -1)
    }
}

private final class FakeDaemonClient: DaemonClient {
    var hasDaemonBinary: Bool = false
    var lastBaseURL: String = ""
    var lastToken: String = ""
    var lastTimelineLimit: Int = 0
    var lastTimerLimit: Int = 0

    func updateConnection(baseURL: String, token: String) {
        lastBaseURL = baseURL
        lastToken = token
    }

    func readLocalToken() -> String? { "local-token" }
    func health() async throws -> HealthResponse { HealthResponse(status: "ok", version: "0.1.0", schemaVersion: 3) }
    func status() async throws -> StatusResponse { .disconnected }
    func summary(from: Int64, to: Int64) async throws -> SummaryResponse { .empty }
    func timeline(from: Int64, to: Int64, limit: Int) async throws -> [TimelineEntry] {
        lastTimelineLimit = limit
        return [
            TimelineEntry(
                id: 1, startTs: from, endTs: to, durationSecs: to - from,
                bundleId: nil, appName: "Zed", windowTitle: "AppStore.swift",
                domain: nil, isAfk: false, categoryId: 1, categoryName: "Engineering", productivityScore: 2
            )
        ]
    }
    func listCategories() async throws -> [TimeCore.Category] { [] }
    func createCategory(_ payload: NewCategory) async throws -> TimeCore.Category {
        TimeCore.Category(id: 1, name: payload.name, productivityScore: payload.productivityScore, color: payload.color)
    }
    func updateCategory(id: Int64, _ payload: NewCategory) async throws -> TimeCore.Category {
        TimeCore.Category(id: id, name: payload.name, productivityScore: payload.productivityScore, color: payload.color)
    }
    func deleteCategory(id: Int64) async throws {}
    func listRules() async throws -> RulesListResponse { RulesListResponse(categorizationRules: [], privacyRules: []) }
    func createCategorizationRule(_ payload: NewCategorizationRule) async throws {}
    func deleteCategorizationRule(id: Int64) async throws {}
    func createPrivacyRule(_ payload: NewPrivacyRule) async throws {}
    func deletePrivacyRule(id: Int64) async throws {}
    func getTimer(from: Int64?, to: Int64?, limit: Int) async throws -> TimerListResponse {
        lastTimerLimit = limit
        return TimerListResponse(active: nil, entries: [])
    }
    func startTimer(description: String, categoryId: Int64?) async throws -> ManualEntry {
        ManualEntry(id: 1, description: description, categoryId: categoryId, categoryName: nil, categoryColor: nil, startTs: 100, endTs: nil, durationSecs: 0)
    }
    func stopTimer() async throws -> StopTimerResponse { StopTimerResponse(stopped: nil) }
    func createManualEntry(_ payload: CreateManualEntryPayload) async throws -> ManualEntry {
        ManualEntry(id: 1, description: payload.description, categoryId: payload.categoryId, categoryName: nil, categoryColor: nil, startTs: payload.startTs, endTs: payload.endTs, durationSecs: payload.endTs - payload.startTs)
    }
    func updateManualEntry(id: Int64, payload: UpdateManualEntryPayload) async throws -> ManualEntry {
        ManualEntry(id: id, description: payload.description, categoryId: payload.categoryId, categoryName: nil, categoryColor: nil, startTs: payload.startTs ?? 0, endTs: payload.endTs, durationSecs: 0)
    }
    func deleteManualEntry(id: Int64) async throws {}
    func exportData(format: String, from: Int64, to: Int64) async throws -> String { "" }
    func startDaemonProcess() async throws -> String? { nil }
    func stopDaemonProcess() async {}
    func shutdownManagedDaemon() {}
}
