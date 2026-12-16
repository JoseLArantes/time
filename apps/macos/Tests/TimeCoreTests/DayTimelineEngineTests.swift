import XCTest
@testable import TimeCore

final class DayTimelineEngineTests: XCTestCase {
    private var fixedCal: Calendar {
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = TimeZone(secondsFromGMT: 0) ?? .gmt
        return cal
    }

    private func dayStart() -> Date {
        Date(timeIntervalSince1970: 1_700_000_000) // aligned? let's align with fixedCal
    }

    private func alignedDayStart() -> Date {
        fixedCal.startOfDay(for: dayStart())
    }

    private func makeSpan(
        id: Int64,
        startOffset: Int64,
        duration: Int64,
        app: String,
        category: String,
        score: Int,
        isAfk: Bool = false,
        title: String? = nil
    ) -> TimelineEntry {
        let base = Int64(alignedDayStart().timeIntervalSince1970)
        return TimelineEntry(
            id: id,
            startTs: base + startOffset,
            endTs: base + startOffset + duration,
            durationSecs: duration,
            bundleId: "com.example.\(app.lowercased())",
            appName: app,
            windowTitle: title,
            domain: nil,
            isAfk: isAfk,
            categoryId: 1,
            categoryName: category,
            productivityScore: score
        )
    }

    func testMicroGlanceIsAbsorbedIntoSurroundingFocusBlock() {
        let day = alignedDayStart()
        let base = Int64(day.timeIntervalSince1970)
        let entries = [
            makeSpan(id: 1, startOffset: 9 * 3600, duration: 1200, app: "Xcode", category: "Software Development", score: 2),
            makeSpan(id: 2, startOffset: 9 * 3600 + 1200, duration: 25, app: "Slack", category: "Communication", score: 0),
            makeSpan(id: 3, startOffset: 9 * 3600 + 1225, duration: 900, app: "Xcode", category: "Software Development", score: 2),
        ]

        let snapshot = DayTimelineEngine.build(
            entries: entries,
            dayStart: day,
            now: Date(timeIntervalSince1970: TimeInterval(base + 9 * 3600 + 2200)),
            mode: .smartChunks,
            calendar: fixedCal
        )

        XCTAssertEqual(snapshot.blocks.count, 1)
        let block = snapshot.blocks[0]
        XCTAssertEqual(block.kind, .focus)
        XCTAssertEqual(block.dominantCategory, "Software Development")
        XCTAssertEqual(block.absorbedGlances, 1)
        XCTAssertEqual(block.durationSecs, 2125)
        XCTAssertEqual(block.rawSpans.count, 3)
        XCTAssertEqual(snapshot.metrics.momentum.kind, .deepFocus)
    }

    func testRapidShortSwitchesCollapseIntoFragmentedCluster() {
        let day = alignedDayStart()
        let base = Int64(day.timeIntervalSince1970)
        let entries = [
            makeSpan(id: 1, startOffset: 10 * 3600, duration: 90, app: "Slack", category: "Communication", score: 0),
            makeSpan(id: 2, startOffset: 10 * 3600 + 90, duration: 110, app: "Chrome", category: "Browsers", score: -1),
            makeSpan(id: 3, startOffset: 10 * 3600 + 200, duration: 80, app: "Mail", category: "Communication", score: 0),
            makeSpan(id: 4, startOffset: 10 * 3600 + 280, duration: 100, app: "Finder", category: "System", score: 0),
        ]

        let snapshot = DayTimelineEngine.build(
            entries: entries,
            dayStart: day,
            now: Date(timeIntervalSince1970: TimeInterval(base + 10 * 3600 + 400)),
            mode: .smartChunks,
            calendar: fixedCal
        )

        XCTAssertEqual(snapshot.blocks.count, 1)
        let block = snapshot.blocks[0]
        XCTAssertEqual(block.kind, .fragmented)
        XCTAssertEqual(block.switchCount, 3)
        XCTAssertEqual(block.durationSecs, 380)
        XCTAssertEqual(snapshot.metrics.fragmentedSecs, 380)
        XCTAssertEqual(snapshot.metrics.momentum.kind, .fragmented)
    }

    func testGapOfFiveMinutesOrMoreProducesBreakBlock() {
        let day = alignedDayStart()
        let base = Int64(day.timeIntervalSince1970)
        let entries = [
            makeSpan(id: 1, startOffset: 9 * 3600, duration: 600, app: "Xcode", category: "Software Development", score: 2),
            makeSpan(id: 2, startOffset: 9 * 3600 + 1500, duration: 600, app: "Xcode", category: "Software Development", score: 2),
        ]

        let snapshot = DayTimelineEngine.build(
            entries: entries,
            dayStart: day,
            now: Date(timeIntervalSince1970: TimeInterval(base + 9 * 3600 + 2200)),
            mode: .smartChunks,
            calendar: fixedCal
        )

        XCTAssertEqual(snapshot.blocks.count, 3)
        XCTAssertEqual(snapshot.blocks[0].kind, .focus)
        XCTAssertEqual(snapshot.blocks[1].kind, .afkBreak)
        XCTAssertEqual(snapshot.blocks[1].durationSecs, 900)
        XCTAssertEqual(snapshot.blocks[2].kind, .focus)
    }

    func testHourlyModeAndCrossHourBucketSplitting() {
        let day = alignedDayStart()
        let base = Int64(day.timeIntervalSince1970)
        // 30m in hour 9 (09:30-10:00) + 30m in hour 10 (10:00-10:30)
        let entries = [
            makeSpan(id: 1, startOffset: 9 * 3600 + 1800, duration: 3600, app: "Xcode", category: "Software Development", score: 2),
        ]

        let snapshot = DayTimelineEngine.build(
            entries: entries,
            dayStart: day,
            now: Date(timeIntervalSince1970: TimeInterval(base + 11 * 3600)),
            mode: .hourly,
            calendar: fixedCal
        )

        XCTAssertEqual(snapshot.hourlyBuckets[9].activeSecs, 1800)
        XCTAssertEqual(snapshot.hourlyBuckets[10].activeSecs, 1800)
        XCTAssertEqual(snapshot.blocks.count, 1)
        XCTAssertEqual(snapshot.blocks[0].title, "09:00 · Software Development")
        XCTAssertEqual(snapshot.metrics.momentum.kind, .away)
    }

    func testEmptyDayProducesNoDataMomentum() {
        let day = alignedDayStart()
        let snapshot = DayTimelineEngine.build(entries: [], dayStart: day, now: day, mode: .smartChunks, calendar: fixedCal)
        XCTAssertTrue(snapshot.blocks.isEmpty)
        XCTAssertEqual(snapshot.metrics.momentum.kind, .noData)
    }
}
