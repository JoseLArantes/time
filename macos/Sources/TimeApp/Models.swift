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
    case timeline = "Timeline"
    case categories = "Categories"
    case rules = "Rules & Privacy"
    case settings = "Settings"

    var id: String { rawValue }

    var icon: String {
        switch self {
        case .overview: return "waveform.path.ecg"
        case .timeline: return "clock"
        case .categories: return "square.grid.2x2"
        case .rules: return "lock.shield"
        case .settings: return "gearshape"
        }
    }

    var eyebrow: String {
        switch self {
        case .overview: return "TELEMETRY"
        case .timeline: return "SPANS"
        case .categories: return "TAXONOMY"
        case .rules: return "ENGINE"
        case .settings: return "CONNECTION"
        }
    }

    var title: String {
        switch self {
        case .overview: return "Activity Control Plane"
        case .timeline: return "Activity Timeline"
        case .categories: return "Categories & Scoring"
        case .rules: return "Rules & Privacy"
        case .settings: return "Daemon & Security"
        }
    }

    var subtitle: String {
        switch self {
        case .overview: return "Local-first macOS focus, application flow, and productivity pulse."
        case .timeline: return "Merged application & window spans with pre-persistence privacy rules."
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
}

enum MockData {
    static let now = Int64(Date().timeIntervalSince1970)

    static let health = HealthResponse(status: "ok", version: "0.1.0", schemaVersion: 1)

    static let status = StatusResponse(
        tracking: true,
        isAfk: false,
        isScreenLocked: false,
        accessibilityGranted: true,
        lastSampleTs: now - 3,
        currentAppName: "Cursor",
        uptimeSecs: 24_810
    )

    static let categories: [Category] = [
        Category(id: 1, name: "Development", productivityScore: 2, color: "#E8B86D"),
        Category(id: 2, name: "Design", productivityScore: 2, color: "#34D399"),
        Category(id: 3, name: "Communication", productivityScore: 0, color: "#60A5FA"),
        Category(id: 4, name: "Browsing", productivityScore: 0, color: "#A78BFA"),
        Category(id: 5, name: "Entertainment", productivityScore: -2, color: "#E06C75"),
        Category(id: 6, name: "Uncategorized", productivityScore: 0, color: "#6B7280"),
    ]

    static let categorizationRules: [CategorizationRule] = [
        CategorizationRule(id: 1, categoryId: 1, priority: 50, matchField: .appName, matchType: .contains, pattern: "Cursor"),
        CategorizationRule(id: 2, categoryId: 1, priority: 50, matchField: .bundleId, matchType: .exact, pattern: "com.apple.Terminal"),
        CategorizationRule(id: 3, categoryId: 2, priority: 40, matchField: .appName, matchType: .contains, pattern: "Figma"),
        CategorizationRule(id: 4, categoryId: 3, priority: 30, matchField: .appName, matchType: .contains, pattern: "Slack"),
        CategorizationRule(id: 5, categoryId: 4, priority: 10, matchField: .bundleId, matchType: .exact, pattern: "com.apple.Safari"),
        CategorizationRule(id: 6, categoryId: 5, priority: 40, matchField: .windowTitle, matchType: .contains, pattern: "YouTube"),
    ]

    static let privacyRules: [PrivacyRule] = [
        PrivacyRule(id: 1, action: .redactTitle, matchField: .appName, matchType: .contains, pattern: "1Password"),
        PrivacyRule(id: 2, action: .redactTitle, matchField: .bundleId, matchType: .exact, pattern: "com.apple.keychainaccess"),
        PrivacyRule(id: 3, action: .ignore, matchField: .windowTitle, matchType: .contains, pattern: "Private Browsing"),
        PrivacyRule(id: 4, action: .ignore, matchField: .windowTitle, matchType: .contains, pattern: "Incognito"),
    ]

    static let summary = SummaryResponse(
        from: now - 86_400,
        to: now,
        totalActiveSecs: 21_420,
        totalAfkSecs: 3_180,
        productivityPulse: 84.6,
        byCategory: [
            CategorySummary(categoryId: 1, categoryName: "Development", productivityScore: 2, durationSecs: 11_880),
            CategorySummary(categoryId: 2, categoryName: "Design", productivityScore: 2, durationSecs: 3_960),
            CategorySummary(categoryId: 3, categoryName: "Communication", productivityScore: 0, durationSecs: 2_640),
            CategorySummary(categoryId: 4, categoryName: "Browsing", productivityScore: 0, durationSecs: 1_920),
            CategorySummary(categoryId: 5, categoryName: "Entertainment", productivityScore: -2, durationSecs: 1_020),
        ],
        byApp: [
            AppSummary(appName: "Cursor", bundleId: "com.todesktop.230313mzl4w4u92", durationSecs: 8_240),
            AppSummary(appName: "Figma", bundleId: "com.figma.Desktop", durationSecs: 3_960),
            AppSummary(appName: "Terminal", bundleId: "com.apple.Terminal", durationSecs: 3_640),
            AppSummary(appName: "Slack", bundleId: "com.tinyspeck.slackmacgap", durationSecs: 2_640),
            AppSummary(appName: "Safari", bundleId: "com.apple.Safari", durationSecs: 1_920),
        ]
    )

    static let timeline: [TimelineEntry] = [
        TimelineEntry(id: 101, startTs: now - 3_200, endTs: now - 40, durationSecs: 3_160, bundleId: "com.todesktop.230313mzl4w4u92", appName: "Cursor", windowTitle: "time — src/api/mod.rs", domain: nil, isAfk: false, categoryId: 1, categoryName: "Development", productivityScore: 2),
        TimelineEntry(id: 100, startTs: now - 4_520, endTs: now - 3_200, durationSecs: 1_320, bundleId: "com.apple.Terminal", appName: "Terminal", windowTitle: "cargo test — zsh", domain: nil, isAfk: false, categoryId: 1, categoryName: "Development", productivityScore: 2),
        TimelineEntry(id: 99, startTs: now - 5_900, endTs: now - 4_520, durationSecs: 1_380, bundleId: "com.figma.Desktop", appName: "Figma", windowTitle: "TIME Control Plane — Dark Telemetry", domain: nil, isAfk: false, categoryId: 2, categoryName: "Design", productivityScore: 2),
        TimelineEntry(id: 98, startTs: now - 6_380, endTs: now - 5_900, durationSecs: 480, bundleId: "com.1password.1password", appName: "1Password", windowTitle: nil, domain: nil, isAfk: false, categoryId: 6, categoryName: "Uncategorized", productivityScore: 0),
        TimelineEntry(id: 97, startTs: now - 7_700, endTs: now - 6_380, durationSecs: 1_320, bundleId: "com.tinyspeck.slackmacgap", appName: "Slack", windowTitle: "#engineering — Time", domain: nil, isAfk: false, categoryId: 3, categoryName: "Communication", productivityScore: 0),
        TimelineEntry(id: 96, startTs: now - 8_720, endTs: now - 7_700, durationSecs: 1_020, bundleId: "com.apple.Safari", appName: "Safari", windowTitle: "docs.rs/axum — Router", domain: nil, isAfk: false, categoryId: 4, categoryName: "Browsing", productivityScore: 0),
        TimelineEntry(id: 95, startTs: now - 9_620, endTs: now - 8_720, durationSecs: 900, bundleId: nil, appName: "Idle", windowTitle: nil, domain: nil, isAfk: true, categoryId: 6, categoryName: "Uncategorized", productivityScore: 0),
        TimelineEntry(id: 94, startTs: now - 10_640, endTs: now - 9_620, durationSecs: 1_020, bundleId: "com.spotify.client", appName: "Spotify", windowTitle: "YouTube — Lo-fi Coding Session", domain: nil, isAfk: false, categoryId: 5, categoryName: "Entertainment", productivityScore: -2),
    ]
}
