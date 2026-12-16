import Foundation

public struct HealthResponse: Codable {
    public let status: String
    public let version: String
    public let schemaVersion: Int

    public init(status: String, version: String, schemaVersion: Int) {
        self.status = status
        self.version = version
        self.schemaVersion = schemaVersion
    }

    enum CodingKeys: String, CodingKey {
        case status, version
        case schemaVersion = "schema_version"
    }
}

public struct StatusResponse: Codable {
    public let tracking: Bool
    public let isAfk: Bool
    public let isScreenLocked: Bool
    public let accessibilityGranted: Bool
    public let lastSampleTs: Int64?
    public let currentAppName: String?
    public let uptimeSecs: Int64

    public init(
        tracking: Bool,
        isAfk: Bool,
        isScreenLocked: Bool,
        accessibilityGranted: Bool,
        lastSampleTs: Int64?,
        currentAppName: String?,
        uptimeSecs: Int64
    ) {
        self.tracking = tracking
        self.isAfk = isAfk
        self.isScreenLocked = isScreenLocked
        self.accessibilityGranted = accessibilityGranted
        self.lastSampleTs = lastSampleTs
        self.currentAppName = currentAppName
        self.uptimeSecs = uptimeSecs
    }

    enum CodingKeys: String, CodingKey {
        case tracking
        case isAfk = "is_afk"
        case isScreenLocked = "is_screen_locked"
        case accessibilityGranted = "accessibility_granted"
        case lastSampleTs = "last_sample_ts"
        case currentAppName = "current_app_name"
        case uptimeSecs = "uptime_secs"
    }

    public static let disconnected = StatusResponse(
        tracking: false,
        isAfk: false,
        isScreenLocked: false,
        accessibilityGranted: false,
        lastSampleTs: nil,
        currentAppName: nil,
        uptimeSecs: 0
    )
}

public struct CategorySummary: Codable, Identifiable {
    public var id: String { "\(categoryId ?? -1)-\(categoryName)" }
    public let categoryId: Int64?
    public let categoryName: String
    public let productivityScore: Int
    public let durationSecs: Int64

    public init(categoryId: Int64?, categoryName: String, productivityScore: Int, durationSecs: Int64) {
        self.categoryId = categoryId
        self.categoryName = categoryName
        self.productivityScore = productivityScore
        self.durationSecs = durationSecs
    }

    enum CodingKeys: String, CodingKey {
        case categoryId = "category_id"
        case categoryName = "category_name"
        case productivityScore = "productivity_score"
        case durationSecs = "duration_secs"
    }
}

public struct AppSummary: Codable, Identifiable {
    public var id: String { "\(appName)-\(bundleId ?? "")" }
    public let appName: String
    public let bundleId: String?
    public let durationSecs: Int64

    public init(appName: String, bundleId: String?, durationSecs: Int64) {
        self.appName = appName
        self.bundleId = bundleId
        self.durationSecs = durationSecs
    }

    enum CodingKeys: String, CodingKey {
        case appName = "app_name"
        case bundleId = "bundle_id"
        case durationSecs = "duration_secs"
    }
}

public struct SummaryResponse: Codable {
    public let from: Int64?
    public let to: Int64?
    public let totalActiveSecs: Int64
    public let totalAfkSecs: Int64
    public let productivityPulse: Double
    public let byCategory: [CategorySummary]
    public let byApp: [AppSummary]

    public init(
        from: Int64?,
        to: Int64?,
        totalActiveSecs: Int64,
        totalAfkSecs: Int64,
        productivityPulse: Double,
        byCategory: [CategorySummary],
        byApp: [AppSummary]
    ) {
        self.from = from
        self.to = to
        self.totalActiveSecs = totalActiveSecs
        self.totalAfkSecs = totalAfkSecs
        self.productivityPulse = productivityPulse
        self.byCategory = byCategory
        self.byApp = byApp
    }

    enum CodingKeys: String, CodingKey {
        case from, to
        case totalActiveSecs = "total_active_secs"
        case totalAfkSecs = "total_afk_secs"
        case productivityPulse = "productivity_pulse"
        case byCategory = "by_category"
        case byApp = "by_app"
    }

    public static let empty = SummaryResponse(
        from: nil,
        to: nil,
        totalActiveSecs: 0,
        totalAfkSecs: 0,
        productivityPulse: 0,
        byCategory: [],
        byApp: []
    )
}

public struct TimelineEntry: Codable, Identifiable, Equatable {
    public let id: Int64
    public let startTs: Int64
    public let endTs: Int64
    public let durationSecs: Int64
    public let bundleId: String?
    public let appName: String
    public let windowTitle: String?
    public let domain: String?
    public let isAfk: Bool
    public let categoryId: Int64?
    public let categoryName: String
    public let productivityScore: Int

    public init(
        id: Int64,
        startTs: Int64,
        endTs: Int64,
        durationSecs: Int64,
        bundleId: String?,
        appName: String,
        windowTitle: String?,
        domain: String?,
        isAfk: Bool,
        categoryId: Int64?,
        categoryName: String,
        productivityScore: Int
    ) {
        self.id = id
        self.startTs = startTs
        self.endTs = endTs
        self.durationSecs = durationSecs
        self.bundleId = bundleId
        self.appName = appName
        self.windowTitle = windowTitle
        self.domain = domain
        self.isAfk = isAfk
        self.categoryId = categoryId
        self.categoryName = categoryName
        self.productivityScore = productivityScore
    }

    enum CodingKeys: String, CodingKey {
        case id
        case startTs = "start_ts"
        case endTs = "end_ts"
        case durationSecs = "duration_secs"
        case bundleId = "bundle_id"
        case appName = "app_name"
        case windowTitle = "window_title"
        case domain
        case isAfk = "is_afk"
        case categoryId = "category_id"
        case categoryName = "category_name"
        case productivityScore = "productivity_score"
    }

    public static func mergeSequential(_ entries: [TimelineEntry]) -> [TimelineEntry] {
        var result: [TimelineEntry] = []
        for entry in entries {
            if let last = result.last,
               last.appName == entry.appName,
               last.windowTitle == entry.windowTitle,
               last.isAfk == entry.isAfk,
               last.categoryName == entry.categoryName {
                let merged = TimelineEntry(
                    id: last.id,
                    startTs: min(last.startTs, entry.startTs),
                    endTs: max(last.endTs, entry.endTs),
                    durationSecs: last.durationSecs + entry.durationSecs,
                    bundleId: last.bundleId ?? entry.bundleId,
                    appName: last.appName,
                    windowTitle: last.windowTitle,
                    domain: last.domain ?? entry.domain,
                    isAfk: last.isAfk,
                    categoryId: last.categoryId ?? entry.categoryId,
                    categoryName: last.categoryName,
                    productivityScore: last.productivityScore
                )
                result[result.count - 1] = merged
            } else {
                result.append(entry)
            }
        }
        return result
    }
}

public struct Category: Codable, Identifiable, Hashable {
    public let id: Int64
    public let name: String
    public let productivityScore: Int
    public let color: String?

    public init(id: Int64, name: String, productivityScore: Int, color: String?) {
        self.id = id
        self.name = name
        self.productivityScore = productivityScore
        self.color = color
    }

    enum CodingKeys: String, CodingKey {
        case id, name, color
        case productivityScore = "productivity_score"
    }
}

public struct NewCategory: Codable {
    public let name: String
    public let productivityScore: Int
    public let color: String?

    public init(name: String, productivityScore: Int, color: String?) {
        self.name = name
        self.productivityScore = productivityScore
        self.color = color
    }

    enum CodingKeys: String, CodingKey {
        case name, color
        case productivityScore = "productivity_score"
    }
}

public enum MatchField: String, Codable, CaseIterable, Identifiable {
    case bundleId = "bundle_id"
    case appName = "app_name"
    case windowTitle = "window_title"
    case domain = "domain"

    public var id: String { rawValue }
}

public enum MatchType: String, Codable, CaseIterable, Identifiable {
    case exact
    case contains
    case regex

    public var id: String { rawValue }
}

public enum PrivacyAction: String, Codable, CaseIterable, Identifiable {
    case ignore
    case redactTitle = "redact_title"

    public var id: String { rawValue }
}

public struct CategorizationRule: Codable, Identifiable {
    public let id: Int64
    public let categoryId: Int64
    public let priority: Int
    public let matchField: MatchField
    public let matchType: MatchType
    public let pattern: String

    public init(id: Int64, categoryId: Int64, priority: Int, matchField: MatchField, matchType: MatchType, pattern: String) {
        self.id = id
        self.categoryId = categoryId
        self.priority = priority
        self.matchField = matchField
        self.matchType = matchType
        self.pattern = pattern
    }

    enum CodingKeys: String, CodingKey {
        case id, priority, pattern
        case categoryId = "category_id"
        case matchField = "match_field"
        case matchType = "match_type"
    }
}

public struct NewCategorizationRule: Codable {
    public let kind: String = "categorization"
    public let categoryId: Int64
    public let priority: Int
    public let matchField: MatchField
    public let matchType: MatchType
    public let pattern: String

    public init(categoryId: Int64, priority: Int, matchField: MatchField, matchType: MatchType, pattern: String) {
        self.categoryId = categoryId
        self.priority = priority
        self.matchField = matchField
        self.matchType = matchType
        self.pattern = pattern
    }

    enum CodingKeys: String, CodingKey {
        case kind, priority, pattern
        case categoryId = "category_id"
        case matchField = "match_field"
        case matchType = "match_type"
    }
}

public struct PrivacyRule: Codable, Identifiable {
    public let id: Int64
    public let action: PrivacyAction
    public let matchField: MatchField
    public let matchType: MatchType
    public let pattern: String

    public init(id: Int64, action: PrivacyAction, matchField: MatchField, matchType: MatchType, pattern: String) {
        self.id = id
        self.action = action
        self.matchField = matchField
        self.matchType = matchType
        self.pattern = pattern
    }

    enum CodingKeys: String, CodingKey {
        case id, action, pattern
        case matchField = "match_field"
        case matchType = "match_type"
    }
}

public struct NewPrivacyRule: Codable {
    public let kind: String = "privacy"
    public let action: PrivacyAction
    public let matchField: MatchField
    public let matchType: MatchType
    public let pattern: String

    public init(action: PrivacyAction, matchField: MatchField, matchType: MatchType, pattern: String) {
        self.action = action
        self.matchField = matchField
        self.matchType = matchType
        self.pattern = pattern
    }

    enum CodingKeys: String, CodingKey {
        case kind, action, pattern
        case matchField = "match_field"
        case matchType = "match_type"
    }
}

public struct RulesListResponse: Codable {
    public let categorizationRules: [CategorizationRule]
    public let privacyRules: [PrivacyRule]

    public init(categorizationRules: [CategorizationRule], privacyRules: [PrivacyRule]) {
        self.categorizationRules = categorizationRules
        self.privacyRules = privacyRules
    }

    enum CodingKeys: String, CodingKey {
        case categorizationRules = "categorization_rules"
        case privacyRules = "privacy_rules"
    }
}

public struct ManualEntry: Codable, Identifiable {
    public let id: Int64
    public let description: String
    public let categoryId: Int64?
    public let categoryName: String?
    public let categoryColor: String?
    public let startTs: Int64
    public let endTs: Int64?
    public let durationSecs: Int64

    public init(
        id: Int64,
        description: String,
        categoryId: Int64?,
        categoryName: String?,
        categoryColor: String?,
        startTs: Int64,
        endTs: Int64?,
        durationSecs: Int64
    ) {
        self.id = id
        self.description = description
        self.categoryId = categoryId
        self.categoryName = categoryName
        self.categoryColor = categoryColor
        self.startTs = startTs
        self.endTs = endTs
        self.durationSecs = durationSecs
    }

    enum CodingKeys: String, CodingKey {
        case id, description
        case categoryId = "category_id"
        case categoryName = "category_name"
        case categoryColor = "category_color"
        case startTs = "start_ts"
        case endTs = "end_ts"
        case durationSecs = "duration_secs"
    }

    public func elapsedSecs(at nowTs: Int64) -> Int64 {
        if let endTs {
            return max(0, endTs - startTs)
        }
        return max(0, nowTs - startTs)
    }
}

public struct TimerListResponse: Codable {
    public let active: ManualEntry?
    public let entries: [ManualEntry]

    public init(active: ManualEntry?, entries: [ManualEntry]) {
        self.active = active
        self.entries = entries
    }
}

public struct StopTimerResponse: Codable {
    public let stopped: ManualEntry?

    public init(stopped: ManualEntry?) {
        self.stopped = stopped
    }
}

public struct StartTimerPayload: Codable {
    public let description: String
    public let categoryId: Int64?

    public init(description: String, categoryId: Int64?) {
        self.description = description
        self.categoryId = categoryId
    }

    enum CodingKeys: String, CodingKey {
        case description
        case categoryId = "category_id"
    }
}

public struct CreateManualEntryPayload: Codable {
    public let description: String
    public let categoryId: Int64?
    public let startTs: Int64
    public let endTs: Int64

    public init(description: String, categoryId: Int64?, startTs: Int64, endTs: Int64) {
        self.description = description
        self.categoryId = categoryId
        self.startTs = startTs
        self.endTs = endTs
    }

    enum CodingKeys: String, CodingKey {
        case description
        case categoryId = "category_id"
        case startTs = "start_ts"
        case endTs = "end_ts"
    }
}

public struct UpdateManualEntryPayload: Codable {
    public let description: String
    public let categoryId: Int64?
    public let startTs: Int64?
    public let endTs: Int64?

    public init(description: String, categoryId: Int64?, startTs: Int64?, endTs: Int64?) {
        self.description = description
        self.categoryId = categoryId
        self.startTs = startTs
        self.endTs = endTs
    }

    enum CodingKeys: String, CodingKey {
        case description
        case categoryId = "category_id"
        case startTs = "start_ts"
        case endTs = "end_ts"
    }
}

public enum TimeRange: String, CaseIterable, Identifiable {
    case live = "Live"
    case oneHour = "1H"
    case sixHours = "6H"
    case day = "24H"
    case week = "7D"
    case month = "30D"

    public var id: String { rawValue }

    public func window() -> (from: Int64, to: Int64) {
        let to = Int64(Date().timeIntervalSince1970)
        let span: Int64 = switch self {
        case .live, .oneHour: 3_600
        case .sixHours: 21_600
        case .day: 86_400
        case .week: 604_800
        case .month: 2_592_000
        }
        return (to - span, to)
    }
}

public enum NavSection: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case day = "Day"
    case timer = "Timer"
    case timeline = "Timeline"
    case reports = "Reports"
    case categories = "Categories"
    case rules = "Rules & Privacy"
    case settings = "Settings"

    public var id: String { rawValue }

    public var icon: String {
        switch self {
        case .overview: return "waveform.path.ecg"
        case .day: return "calendar.day.timeline.left"
        case .timer: return "play.circle"
        case .timeline: return "clock"
        case .reports: return "doc.text.magnifyingglass"
        case .categories: return "square.grid.2x2"
        case .rules: return "lock.shield"
        case .settings: return "gearshape"
        }
    }

    public var eyebrow: String {
        switch self {
        case .overview: return "TELEMETRY"
        case .day: return "DAILY FLOW"
        case .timer: return "MANUAL TRACKING"
        case .timeline: return "SPANS"
        case .reports: return "ANALYTICS & BILLING"
        case .categories: return "TAXONOMY"
        case .rules: return "ENGINE"
        case .settings: return "CONNECTION"
        }
    }

    public var title: String {
        switch self {
        case .overview: return "Activity Control Plane"
        case .day: return "Day Timeline"
        case .timer: return "Time Tracker"
        case .timeline: return "Activity Timeline"
        case .reports: return "Reports & Invoices"
        case .categories: return "Categories & Scoring"
        case .rules: return "Rules & Privacy"
        case .settings: return "Daemon & Security"
        }
    }

    public var subtitle: String {
        switch self {
        case .overview: return "Focus, application flow, and productivity pulse."
        case .day: return "Your day grouped into focus blocks and context-switch clusters to help you steer your time."
        case .timer: return "Start, stop, and organize manual work sessions in one open view."
        case .timeline: return "Merged application & window spans with pre-persistence privacy rules."
        case .reports: return "Filterable activity & billing reports with HTML/PDF export and invoicing."
        case .categories: return "Retroactive productivity weights (-2 to +2) applied across all history."
        case .rules: return "Priority-ordered categorization rules and pre-persistence redaction."
        case .settings: return "Manage bundled daemon lifecycle, localhost REST API token, and exports."
        }
    }
}

public enum Formatters {
    public static func duration(_ totalSecs: Int64) -> String {
        let secs = max(0, totalSecs)
        let h = secs / 3600
        let m = (secs % 3600) / 60
        let s = secs % 60
        if h > 0 {
            return String(format: "%dh %02dm", h, m)
        }
        if m > 0 {
            return String(format: "%dm %02ds", m, s)
        }
        return "\(s)s"
    }

    public static func timeOfDay(_ epochSecs: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(epochSecs))
        let fmt = DateFormatter()
        fmt.dateFormat = "HH:mm"
        return fmt.string(from: date)
    }

    public static func relativeAge(_ epochSecs: Int64?) -> String {
        guard let epochSecs else { return "—" }
        let diff = max(0, Int64(Date().timeIntervalSince1970) - epochSecs)
        if diff < 5 { return "just now" }
        if diff < 60 { return "\(diff)s ago" }
        if diff < 3600 { return "\(diff / 60)m ago" }
        return "\(diff / 3600)h ago"
    }

    public static func scoreShort(_ score: Int) -> String {
        score > 0 ? "+\(score)" : "\(score)"
    }

    public static func timerClock(_ totalSecs: Int64) -> String {
        let secs = max(0, totalSecs)
        let h = secs / 3600
        let m = (secs % 3600) / 60
        let s = secs % 60
        return String(format: "%02d:%02d:%02d", h, m, s)
    }

    public static func daySectionLabel(_ epochSecs: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(epochSecs))
        let cal = Calendar.current
        if cal.isDateInToday(date) { return "Today" }
        if cal.isDateInYesterday(date) { return "Yesterday" }
        let fmt = DateFormatter()
        fmt.dateFormat = "EEE, MMM d"
        return fmt.string(from: date)
    }

    public static func shortDate(_ epochSecs: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(epochSecs))
        let fmt = DateFormatter()
        fmt.dateFormat = "yyyy-MM-dd"
        return fmt.string(from: date)
    }

    public static func currency(_ amount: Double, symbol: String) -> String {
        String(format: "%@%.2f", symbol, amount)
    }
}

public enum ReportSource: String, CaseIterable, Identifiable {
    case manual = "Manual Entries"
    case automatic = "Automatic Activity"
    case combined = "Combined"
    public var id: String { rawValue }
}

public enum ReportGrouping: String, CaseIterable, Identifiable {
    case category = "Category"
    case day = "Day"
    case appOrTask = "App / Task"
    public var id: String { rawValue }
}

public enum ReportDatePreset: String, CaseIterable, Identifiable {
    case today = "Today"
    case yesterday = "Yesterday"
    case thisWeek = "This Week"
    case last7Days = "Last 7D"
    case thisMonth = "This Month"
    case last30Days = "Last 30D"
    case custom = "Custom"
    public var id: String { rawValue }

    public func dateRange(now: Date = Date()) -> (start: Date, end: Date) {
        let cal = Calendar.current
        let startOfToday = cal.startOfDay(for: now)
        switch self {
        case .today:
            return (startOfToday, now)
        case .yesterday:
            let yStart = cal.date(byAdding: .day, value: -1, to: startOfToday) ?? startOfToday
            let yEnd = startOfToday.addingTimeInterval(-1)
            return (yStart, yEnd)
        case .thisWeek:
            let comps = cal.dateComponents([.yearForWeekOfYear, .weekOfYear], from: now)
            let wStart = cal.date(from: comps) ?? startOfToday
            return (wStart, now)
        case .last7Days:
            let start = cal.date(byAdding: .day, value: -6, to: startOfToday) ?? startOfToday
            return (start, now)
        case .thisMonth:
            let comps = cal.dateComponents([.year, .month], from: now)
            let mStart = cal.date(from: comps) ?? startOfToday
            return (mStart, now)
        case .last30Days:
            let start = cal.date(byAdding: .day, value: -29, to: startOfToday) ?? startOfToday
            return (start, now)
        case .custom:
            let start = cal.date(byAdding: .day, value: -6, to: startOfToday) ?? startOfToday
            return (start, now)
        }
    }
}

public enum ProductivityFilter: String, CaseIterable, Identifiable {
    case all = "All"
    case productive = "Productive (+1/+2)"
    case neutral = "Neutral (0)"
    case distracting = "Distracting (-1/-2)"
    public var id: String { rawValue }

    public func matches(score: Int) -> Bool {
        switch self {
        case .all: return true
        case .productive: return score > 0
        case .neutral: return score == 0
        case .distracting: return score < 0
        }
    }
}

public enum RoundingPolicy: String, CaseIterable, Identifiable {
    case none = "Exact"
    case up5m = "Round up 5m"
    case up6m = "Round up 6m (0.1h)"
    case up15m = "Round up 15m"
    case nearest15m = "Nearest 15m"
    public var id: String { rawValue }

    public func apply(seconds: Int64) -> Int64 {
        let s = max(0, seconds)
        if s == 0 { return 0 }
        switch self {
        case .none:
            return s
        case .up5m:
            return ((s + 299) / 300) * 300
        case .up6m:
            return ((s + 359) / 360) * 360
        case .up15m:
            return ((s + 899) / 900) * 900
        case .nearest15m:
            return ((s + 450) / 900) * 900
        }
    }
}

public struct InvoiceConfig {
    public var enabled: Bool
    public var issuerName: String
    public var clientName: String
    public var invoiceNumber: String
    public var hourlyRate: Double
    public var currencySymbol: String
    public var notes: String

    public init(
        enabled: Bool = false,
        issuerName: String = "",
        clientName: String = "",
        invoiceNumber: String = "INV-001",
        hourlyRate: Double = 100.0,
        currencySymbol: String = "$",
        notes: String = "Thank you for your business."
    ) {
        self.enabled = enabled
        self.issuerName = issuerName
        self.clientName = clientName
        self.invoiceNumber = invoiceNumber
        self.hourlyRate = hourlyRate
        self.currencySymbol = currencySymbol
        self.notes = notes
    }
}

public struct ReportLineItem: Identifiable, Equatable {
    public let id: String
    public let sourceLabel: String
    public let startTs: Int64
    public let endTs: Int64
    public let title: String
    public let detail: String
    public let categoryName: String
    public let productivityScore: Int
    public let exactSecs: Int64
    public let roundedSecs: Int64
    public let isAfk: Bool

    public init(
        id: String,
        sourceLabel: String,
        startTs: Int64,
        endTs: Int64,
        title: String,
        detail: String,
        categoryName: String,
        productivityScore: Int,
        exactSecs: Int64,
        roundedSecs: Int64,
        isAfk: Bool
    ) {
        self.id = id
        self.sourceLabel = sourceLabel
        self.startTs = startTs
        self.endTs = endTs
        self.title = title
        self.detail = detail
        self.categoryName = categoryName
        self.productivityScore = productivityScore
        self.exactSecs = exactSecs
        self.roundedSecs = roundedSecs
        self.isAfk = isAfk
    }
}
