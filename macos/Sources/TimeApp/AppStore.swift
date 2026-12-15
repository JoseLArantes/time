import AppKit
import Foundation
import UniformTypeIdentifiers

@MainActor
final class AppStore: ObservableObject {
    @Published var selectedSection: NavSection = .overview
    @Published var selectedRange: TimeRange = .day
    @Published var searchQuery: String = ""
    @Published var sidebarCollapsed: Bool = false

    @Published var apiURL: String
    @Published var apiToken: String
    @Published var forceSampleMode: Bool

    @Published var isLive: Bool = false
    @Published var health: HealthResponse? = MockData.health
    @Published var status: StatusResponse = MockData.status
    @Published var summary: SummaryResponse = MockData.summary
    @Published var timeline: [TimelineEntry] = MockData.timeline
    @Published var categories: [Category] = MockData.categories
    @Published var categorizationRules: [CategorizationRule] = MockData.categorizationRules
    @Published var privacyRules: [PrivacyRule] = MockData.privacyRules

    @Published var daemonActionMessage: String?

    private var pollTimer: Timer?

    private enum DefaultsKey {
        static let apiURL = "time_api_url"
        static let apiToken = "time_api_token"
        static let forceSample = "time_force_sample"
    }

    init() {
        let ud = UserDefaults.standard
        self.apiURL = ud.string(forKey: DefaultsKey.apiURL) ?? "http://127.0.0.1:5600"
        let savedToken = ud.string(forKey: DefaultsKey.apiToken)
        self.apiToken = (savedToken?.isEmpty == false ? savedToken : nil)
            ?? TimeAPIClient.readLocalToken()
            ?? ""
        self.forceSampleMode = ud.bool(forKey: DefaultsKey.forceSample)

        Task { await refresh() }
        startPolling()
    }

    func startPolling() {
        pollTimer?.invalidate()
        let interval: TimeInterval = selectedRange == .live ? 5.0 : 10.0
        pollTimer = Timer.scheduledTimer(withTimeInterval: interval, repeats: true) { [weak self] _ in
            Task { @MainActor in
                await self?.refresh()
            }
        }
    }

    func setRange(_ range: TimeRange) {
        selectedRange = range
        startPolling()
        Task { await refresh() }
    }

    func refresh() async {
        // Re-check local token file if token is currently empty
        if apiToken.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
           let discovered = TimeAPIClient.readLocalToken() {
            apiToken = discovered
        }

        guard !forceSampleMode, !apiToken.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            applySampleData()
            return
        }

        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        let (from, to) = selectedRange.window()

        do {
            async let h = client.health()
            async let st = client.status()
            async let sum = client.summary(from: from, to: to)
            async let tl = client.timeline(from: from, to: to)
            async let cats = client.listCategories()
            async let rules = client.listRules()

            let (healthVal, statusVal, sumVal, tlVal, catsVal, rulesVal) = try await (h, st, sum, tl, cats, rules)
            self.health = healthVal
            self.status = statusVal
            self.summary = sumVal
            self.timeline = tlVal
            self.categories = catsVal
            self.categorizationRules = rulesVal.categorizationRules
            self.privacyRules = rulesVal.privacyRules
            self.isLive = true
        } catch {
            applySampleData()
        }
    }

    private func applySampleData() {
        isLive = false
        health = MockData.health
        status = MockData.status
        summary = MockData.summary
        timeline = MockData.timeline
        categories = MockData.categories
        categorizationRules = MockData.categorizationRules
        privacyRules = MockData.privacyRules
    }

    func saveConnection(url: String, token: String, forceSample: Bool) async -> Bool {
        let ud = UserDefaults.standard
        ud.set(url, forKey: DefaultsKey.apiURL)
        ud.set(token, forKey: DefaultsKey.apiToken)
        ud.set(forceSample, forKey: DefaultsKey.forceSample)

        apiURL = url
        apiToken = token
        forceSampleMode = forceSample

        await refresh()
        return isLive
    }

    func createCategory(name: String, score: Int, color: String?) async throws {
        if isLive {
            let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
            _ = try await client.createCategory(NewCategory(name: name, productivityScore: score, color: color))
            await refresh()
        } else {
            let nextID = (categories.map(\.id).max() ?? 0) + 1
            categories.append(Category(id: nextID, name: name, productivityScore: score, color: color))
        }
    }

    func deleteCategory(id: Int64) async throws {
        if isLive {
            let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
            try await client.deleteCategory(id: id)
            await refresh()
        } else {
            categories.removeAll { $0.id == id }
        }
    }

    func createCategorizationRule(_ payload: NewCategorizationRule) async throws {
        if isLive {
            let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
            try await client.createCategorizationRule(payload)
            await refresh()
        } else {
            let nextID = (categorizationRules.map(\.id).max() ?? 0) + 1
            categorizationRules.insert(
                CategorizationRule(
                    id: nextID,
                    categoryId: payload.categoryId,
                    priority: payload.priority,
                    matchField: payload.matchField,
                    matchType: payload.matchType,
                    pattern: payload.pattern
                ),
                at: 0
            )
        }
    }

    func deleteCategorizationRule(id: Int64) async throws {
        if isLive {
            let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
            try await client.deleteCategorizationRule(id: id)
            await refresh()
        } else {
            categorizationRules.removeAll { $0.id == id }
        }
    }

    func createPrivacyRule(_ payload: NewPrivacyRule) async throws {
        if isLive {
            let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
            try await client.createPrivacyRule(payload)
            await refresh()
        } else {
            let nextID = (privacyRules.map(\.id).max() ?? 0) + 1
            privacyRules.append(
                PrivacyRule(
                    id: nextID,
                    action: payload.action,
                    matchField: payload.matchField,
                    matchType: payload.matchType,
                    pattern: payload.pattern
                )
            )
        }
    }

    func deletePrivacyRule(id: Int64) async throws {
        if isLive {
            let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
            try await client.deletePrivacyRule(id: id)
            await refresh()
        } else {
            privacyRules.removeAll { $0.id == id }
        }
    }

    func exportWithSavePanel(format: String) async {
        let content: String
        if isLive {
            let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
            let (from, to) = selectedRange.window()
            content = (try? await client.exportData(format: format, from: from, to: to)) ?? ""
        } else if format == "json" {
            let data = (try? JSONEncoder().encode(timeline)) ?? Data()
            content = String(data: data, encoding: .utf8) ?? "[]"
        } else {
            let header = "id,start_ts,end_ts,duration_secs,app_name,window_title,category,is_afk\n"
            let rows = timeline.map {
                "\($0.id),\($0.startTs),\($0.endTs),\($0.durationSecs),\"\($0.appName)\",\"\($0.windowTitle ?? "")\",\"\($0.categoryName)\",\($0.isAfk)"
            }.joined(separator: "\n")
            content = header + rows
        }

        let panel = NSSavePanel()
        panel.nameFieldStringValue = "time-export.\(format)"
        panel.allowedContentTypes = [format == "csv" ? .commaSeparatedText : .json]
        if panel.runModal() == .OK, let url = panel.url {
            try? content.write(to: url, atomically: true, encoding: .utf8)
        }
    }

    private func resolveDaemonBinary() -> URL? {
        if let bundled = Bundle.main.url(forResource: "time", withExtension: nil),
           FileManager.default.isExecutableFile(atPath: bundled.path) {
            return bundled
        }
        let cwd = FileManager.default.currentDirectoryPath
        let candidates = [
            URL(fileURLWithPath: cwd).appendingPathComponent("target/release/time"),
            URL(fileURLWithPath: cwd).appendingPathComponent("../target/release/time"),
            URL(fileURLWithPath: "/usr/local/bin/time"),
        ]
        return candidates.first { FileManager.default.isExecutableFile(atPath: $0.path) }
    }

    func startDaemon() async {
        guard let bin = resolveDaemonBinary() else {
            daemonActionMessage = "Could not locate `time` binary. Run ./scripts/build-macos-app.sh."
            return
        }
        let proc = Process()
        proc.executableURL = bin
        proc.arguments = ["start"]
        let pipe = Pipe()
        proc.standardOutput = pipe
        proc.standardError = pipe
        do {
            try proc.run()
            proc.waitUntilExit()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            daemonActionMessage = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines)
            if let discovered = TimeAPIClient.readLocalToken() {
                apiToken = discovered
            }
            forceSampleMode = false
            await refresh()
        } catch {
            daemonActionMessage = "Failed to start daemon: \(error.localizedDescription)"
        }
    }

    func stopDaemon() async {
        guard let bin = resolveDaemonBinary() else {
            daemonActionMessage = "Could not locate `time` binary."
            return
        }
        let proc = Process()
        proc.executableURL = bin
        proc.arguments = ["stop"]
        let pipe = Pipe()
        proc.standardOutput = pipe
        proc.standardError = pipe
        do {
            try proc.run()
            proc.waitUntilExit()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            daemonActionMessage = String(data: data, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines)
            await refresh()
        } catch {
            daemonActionMessage = "Failed to stop daemon: \(error.localizedDescription)"
        }
    }
}
