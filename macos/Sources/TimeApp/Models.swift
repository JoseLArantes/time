import Foundation

struct HealthResponse: Codable {
    let status: String
    let version: String
    let schemaVersion: Int

    enum CodingKeys: String, CodingKey {
        case status, version
        case schemaVersion = "schema_version"
    }
}

struct StatusResponse: Codable {
    let tracking: Bool
    let isAfk: Bool
    let isScreenLocked: Bool
    let accessibilityGranted: Bool
    let lastSampleTs: Int64?
    let currentAppName: String?
    let uptimeSecs: Int64

    enum CodingKeys: String, CodingKey {
        case tracking
        case isAfk = "is_afk"
        case isScreenLocked = "is_screen_locked"
        case accessibilityGranted = "accessibility_granted"
        case lastSampleTs = "last_sample_ts"
        case currentAppName = "current_app_name"
        case uptimeSecs = "uptime_secs"
    }

    static let disconnected = StatusResponse(
        tracking: false,
        isAfk: false,
        isScreenLocked: false,
        accessibilityGranted: false,
        lastSampleTs: nil,
        currentAppName: nil,
        uptimeSecs: 0
    )
}

struct CategorySummary: Codable, Identifiable {
    var id: String { "\(categoryId ?? -1)-\(categoryName)" }
    let categoryId: Int64?
    let categoryName: String
    let productivityScore: Int
    let durationSecs: Int64

    enum CodingKeys: String, CodingKey {
        case categoryId = "category_id"
        case categoryName = "category_name"
        case productivityScore = "productivity_score"
        case durationSecs = "duration_secs"
    }
}

struct AppSummary: Codable, Identifiable {
    var id: String { "\(appName)-\(bundleId ?? "")" }
    let appName: String
    let bundleId: String?
    let durationSecs: Int64

    enum CodingKeys: String, CodingKey {
        case appName = "app_name"
        case bundleId = "bundle_id"
        case durationSecs = "duration_secs"
    }
}

struct SummaryResponse: Codable {
    let from: Int64?
    let to: Int64?
    let totalActiveSecs: Int64
    let totalAfkSecs: Int64
    let productivityPulse: Double
    let byCategory: [CategorySummary]
    let byApp: [AppSummary]

    enum CodingKeys: String, CodingKey {
        case from, to
        case totalActiveSecs = "total_active_secs"
        case totalAfkSecs = "total_afk_secs"
        case productivityPulse = "productivity_pulse"
        case byCategory = "by_category"
        case byApp = "by_app"
    }

    static let empty = SummaryResponse(
        from: nil,
        to: nil,
        totalActiveSecs: 0,
        totalAfkSecs: 0,
        productivityPulse: 0,
        byCategory: [],
        byApp: []
    )
}

struct TimelineEntry: Codable, Identifiable {
    let id: Int64
    let startTs: Int64
    let endTs: Int64
    let durationSecs: Int64
    let bundleId: String?
    let appName: String
    let windowTitle: String?
    let domain: String?
    let isAfk: Bool
    let categoryId: Int64?
    let categoryName: String
    let productivityScore: Int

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

    static func mergeSequential(_ entries: [TimelineEntry]) -> [TimelineEntry] {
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

struct Category: Codable, Identifiable, Hashable {
    let id: Int64
    let name: String
    let productivityScore: Int
    let color: String?

    enum CodingKeys: String, CodingKey {
        case id, name, color
        case productivityScore = "productivity_score"
    }
}

struct NewCategory: Codable {
    let name: String
    let productivityScore: Int
    let color: String?

    enum CodingKeys: String, CodingKey {
        case name, color
        case productivityScore = "productivity_score"
    }
}

enum MatchField: String, Codable, CaseIterable, Identifiable {
    case bundleId = "bundle_id"
    case appName = "app_name"
    case windowTitle = "window_title"
    case domain = "domain"

    var id: String { rawValue }
}

enum MatchType: String, Codable, CaseIterable, Identifiable {
    case exact
    case contains
    case regex

    var id: String { rawValue }
}

enum PrivacyAction: String, Codable, CaseIterable, Identifiable {
    case ignore
    case redactTitle = "redact_title"

    var id: String { rawValue }
}

struct CategorizationRule: Codable, Identifiable {
    let id: Int64
    let categoryId: Int64
    let priority: Int
    let matchField: MatchField
    let matchType: MatchType
    let pattern: String

    enum CodingKeys: String, CodingKey {
        case id, priority, pattern
        case categoryId = "category_id"
        case matchField = "match_field"
        case matchType = "match_type"
    }
}

struct NewCategorizationRule: Codable {
    let kind: String = "categorization"
    let categoryId: Int64
    let priority: Int
    let matchField: MatchField
    let matchType: MatchType
    let pattern: String

    enum CodingKeys: String, CodingKey {
        case kind, priority, pattern
        case categoryId = "category_id"
        case matchField = "match_field"
        case matchType = "match_type"
    }
}

struct PrivacyRule: Codable, Identifiable {
    let id: Int64
    let action: PrivacyAction
    let matchField: MatchField
    let matchType: MatchType
    let pattern: String

    enum CodingKeys: String, CodingKey {
        case id, action, pattern
        case matchField = "match_field"
        case matchType = "match_type"
    }
}

struct NewPrivacyRule: Codable {
    let kind: String = "privacy"
    let action: PrivacyAction
    let matchField: MatchField
    let matchType: MatchType
    let pattern: String

    enum CodingKeys: String, CodingKey {
        case kind, action, pattern
        case matchField = "match_field"
        case matchType = "match_type"
    }
}

struct RulesListResponse: Codable {
    let categorizationRules: [CategorizationRule]
    let privacyRules: [PrivacyRule]

    enum CodingKeys: String, CodingKey {
        case categorizationRules = "categorization_rules"
        case privacyRules = "privacy_rules"
    }
}

struct ManualEntry: Codable, Identifiable {
    let id: Int64
    let description: String
    let categoryId: Int64?
    let categoryName: String?
    let categoryColor: String?
    let startTs: Int64
    let endTs: Int64?
    let durationSecs: Int64

    enum CodingKeys: String, CodingKey {
        case id, description
        case categoryId = "category_id"
        case categoryName = "category_name"
        case categoryColor = "category_color"
        case startTs = "start_ts"
        case endTs = "end_ts"
        case durationSecs = "duration_secs"
    }

    func elapsedSecs(at nowTs: Int64) -> Int64 {
        if let endTs {
            return max(0, endTs - startTs)
        }
        return max(0, nowTs - startTs)
    }
}

struct TimerListResponse: Codable {
    let active: ManualEntry?
    let entries: [ManualEntry]
}

struct StopTimerResponse: Codable {
    let stopped: ManualEntry?
}

struct StartTimerPayload: Codable {
    let description: String
    let categoryId: Int64?

    enum CodingKeys: String, CodingKey {
        case description
        case categoryId = "category_id"
    }
}

struct CreateManualEntryPayload: Codable {
    let description: String
    let categoryId: Int64?
    let startTs: Int64
    let endTs: Int64

    enum CodingKeys: String, CodingKey {
        case description
        case categoryId = "category_id"
        case startTs = "start_ts"
        case endTs = "end_ts"
    }
}

struct UpdateManualEntryPayload: Codable {
    let description: String
    let categoryId: Int64?
    let startTs: Int64?
    let endTs: Int64?

    enum CodingKeys: String, CodingKey {
        case description
        case categoryId = "category_id"
        case startTs = "start_ts"
        case endTs = "end_ts"
    }
}

enum TimeRange: String, CaseIterable, Identifiable {
    case live = "Live"
    case oneHour = "1H"
    case sixHours = "6H"
    case day = "24H"
    case week = "7D"
    case month = "30D"

    var id: String { rawValue }

    func window() -> (from: Int64, to: Int64) {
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

enum NavSection: String, CaseIterable, Identifiable {
    case overview = "Overview"
    case timer = "Timer"
    case timeline = "Timeline"
    case reports = "Reports"
    case categories = "Categories"
    case rules = "Rules & Privacy"
    case settings = "Settings"

    var id: String { rawValue }

    var icon: String {
        switch self {
        case .overview: return "waveform.path.ecg"
        case .timer: return "play.circle"
        case .timeline: return "clock"
        case .reports: return "doc.text.magnifyingglass"
        case .categories: return "square.grid.2x2"
        case .rules: return "lock.shield"
        case .settings: return "gearshape"
        }
    }

    var eyebrow: String {
        switch self {
        case .overview: return "TELEMETRY"
        case .timer: return "MANUAL TRACKING"
        case .timeline: return "SPANS"
        case .reports: return "ANALYTICS & BILLING"
        case .categories: return "TAXONOMY"
        case .rules: return "ENGINE"
        case .settings: return "CONNECTION"
        }
    }

    var title: String {
        switch self {
        case .overview: return "Activity Control Plane"
        case .timer: return "Time Tracker"
        case .timeline: return "Activity Timeline"
        case .reports: return "Reports & Invoices"
        case .categories: return "Categories & Scoring"
        case .rules: return "Rules & Privacy"
        case .settings: return "Daemon & Security"
        }
    }

    var subtitle: String {
        switch self {
        case .overview: return "Focus, application flow, and productivity pulse."
        case .timer: return "Start, stop, and organize manual work sessions in one open view."
        case .timeline: return "Merged application & window spans with pre-persistence privacy rules."
        case .reports: return "Filterable activity & billing reports with HTML/PDF export and invoicing."
        case .categories: return "Retroactive productivity weights (-2 to +2) applied across all history."
        case .rules: return "Priority-ordered categorization rules and pre-persistence redaction."
        case .settings: return "Manage bundled daemon lifecycle, localhost REST API token, and exports."
        }
    }
}

enum Formatters {
    static func duration(_ totalSecs: Int64) -> String {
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

    static func timeOfDay(_ epochSecs: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(epochSecs))
        let fmt = DateFormatter()
        fmt.dateFormat = "HH:mm"
        return fmt.string(from: date)
    }

    static func relativeAge(_ epochSecs: Int64?) -> String {
        guard let epochSecs else { return "—" }
        let diff = max(0, Int64(Date().timeIntervalSince1970) - epochSecs)
        if diff < 5 { return "just now" }
        if diff < 60 { return "\(diff)s ago" }
        if diff < 3600 { return "\(diff / 60)m ago" }
        return "\(diff / 3600)h ago"
    }

    static func scoreShort(_ score: Int) -> String {
        score > 0 ? "+\(score)" : "\(score)"
    }

    static func timerClock(_ totalSecs: Int64) -> String {
        let secs = max(0, totalSecs)
        let h = secs / 3600
        let m = (secs % 3600) / 60
        let s = secs % 60
        return String(format: "%02d:%02d:%02d", h, m, s)
    }

    static func daySectionLabel(_ epochSecs: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(epochSecs))
        let cal = Calendar.current
        if cal.isDateInToday(date) { return "Today" }
        if cal.isDateInYesterday(date) { return "Yesterday" }
        let fmt = DateFormatter()
        fmt.dateFormat = "EEE, MMM d"
        return fmt.string(from: date)
    }

    static func shortDate(_ epochSecs: Int64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(epochSecs))
        let fmt = DateFormatter()
        fmt.dateFormat = "yyyy-MM-dd"
        return fmt.string(from: date)
    }

    static func currency(_ amount: Double, symbol: String) -> String {
        String(format: "%@%.2f", symbol, amount)
    }
}

enum ReportSource: String, CaseIterable, Identifiable {
    case manual = "Manual Entries"
    case automatic = "Automatic Activity"
    case combined = "Combined"
    var id: String { rawValue }
}

enum ReportGrouping: String, CaseIterable, Identifiable {
    case category = "Category"
    case day = "Day"
    case appOrTask = "App / Task"
    var id: String { rawValue }
}

enum ReportDatePreset: String, CaseIterable, Identifiable {
    case today = "Today"
    case yesterday = "Yesterday"
    case thisWeek = "This Week"
    case last7Days = "Last 7D"
    case thisMonth = "This Month"
    case last30Days = "Last 30D"
    case custom = "Custom"
    var id: String { rawValue }

    func dateRange(now: Date = Date()) -> (start: Date, end: Date) {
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

enum ProductivityFilter: String, CaseIterable, Identifiable {
    case all = "All"
    case productive = "Productive (+1/+2)"
    case neutral = "Neutral (0)"
    case distracting = "Distracting (-1/-2)"
    var id: String { rawValue }

    func matches(score: Int) -> Bool {
        switch self {
        case .all: return true
        case .productive: return score > 0
        case .neutral: return score == 0
        case .distracting: return score < 0
        }
    }
}

enum RoundingPolicy: String, CaseIterable, Identifiable {
    case none = "Exact"
    case up5m = "Round up 5m"
    case up6m = "Round up 6m (0.1h)"
    case up15m = "Round up 15m"
    case nearest15m = "Nearest 15m"
    var id: String { rawValue }

    func apply(seconds: Int64) -> Int64 {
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

struct InvoiceConfig {
    var enabled: Bool = false
    var issuerName: String = ""
    var clientName: String = ""
    var invoiceNumber: String = "INV-001"
    var hourlyRate: Double = 100.0
    var currencySymbol: String = "$"
    var notes: String = "Thank you for your business."
}

struct ReportLineItem: Identifiable {
    let id: String
    let sourceLabel: String
    let startTs: Int64
    let endTs: Int64
    let title: String
    let detail: String
    let categoryName: String
    let productivityScore: Int
    let exactSecs: Int64
    let roundedSecs: Int64
    let isAfk: Bool
}
