import AppKit
import ApplicationServices
import Foundation
import TimeCore
import UniformTypeIdentifiers

enum StoreError: LocalizedError {
    case daemonOffline

    var errorDescription: String? {
        switch self {
        case .daemonOffline:
            return "Daemon is not running. Start the daemon first."
        }
    }
}

@MainActor
final class AppStore: ObservableObject {
    @Published var selectedSection: NavSection = .overview
    @Published var selectedRange: TimeRange = .day
    @Published var searchQuery: String = ""
    @Published var sidebarCollapsed: Bool = false

    @Published var apiURL: String
    @Published var apiToken: String

    @Published var isLive: Bool = false
    @Published var appAccessibilityGranted: Bool = AXIsProcessTrusted()
    @Published var accessibilityBannerDismissed: Bool = false
    @Published var health: HealthResponse?

    var hasEffectiveAccessibility: Bool {
        status.accessibilityGranted
            || appAccessibilityGranted
            || timeline.contains { !$0.isAfk && !($0.windowTitle ?? "").isEmpty }
    }
    @Published var status: StatusResponse = .disconnected
    @Published var summary: SummaryResponse = .empty
    @Published var timeline: [TimelineEntry] = []
    @Published var categories: [TimeCore.Category] = []
    @Published var categorizationRules: [CategorizationRule] = []
    @Published var privacyRules: [PrivacyRule] = []
    @Published var activeTimer: ManualEntry?
    @Published var manualEntries: [ManualEntry] = []
    @Published var nowEpoch: Int64 = Int64(Date().timeIntervalSince1970)

    @Published var connectionError: String?
    @Published var daemonActionMessage: String?

    private let runtime: DaemonClient
    private var pollTimer: Timer?
    private var tickTimer: Timer?
    private var autoRestartedForAx = false
    private var activeObserver: NSObjectProtocol?

    private enum DefaultsKey {
        static let apiURL = "time_api_url"
        static let apiToken = "time_api_token"
    }

    init(runtime: DaemonClient = LocalDaemonRuntime()) {
        self.runtime = runtime
        let ud = UserDefaults.standard
        let initialURL = ud.string(forKey: DefaultsKey.apiURL) ?? "http://127.0.0.1:5600"
        let savedToken = ud.string(forKey: DefaultsKey.apiToken)
        let initialToken = (savedToken?.isEmpty == false ? savedToken : nil)
            ?? runtime.readLocalToken()
            ?? ""

        self.apiURL = initialURL
        self.apiToken = initialToken
        runtime.updateConnection(baseURL: initialURL, token: initialToken)

        Task { await bootstrapOnLaunch() }
        startPolling()

        activeObserver = NotificationCenter.default.addObserver(
            forName: NSApplication.didBecomeActiveNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in
                await self?.refresh()
            }
        }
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

    private func bootstrapOnLaunch() async {
        await refresh()
        if !isLive, runtime.hasDaemonBinary {
            await startDaemon()
        }
    }

    func setRange(_ range: TimeRange) {
        selectedRange = range
        startPolling()
        Task { await refresh() }
    }

    func refresh() async {
        appAccessibilityGranted = AXIsProcessTrusted()

        if apiToken.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
           let discovered = runtime.readLocalToken() {
            apiToken = discovered
        }

        let trimmedToken = apiToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedToken.isEmpty else {
            clearData(error: "No API token found. Start the daemon or paste api_token in Settings.")
            return
        }

        runtime.updateConnection(baseURL: apiURL, token: trimmedToken)
        let (from, to) = selectedRange.window()

        do {
            async let h = runtime.health()
            async let st = runtime.status()
            async let sum = runtime.summary(from: from, to: to)
            async let tl = runtime.timeline(from: from, to: to)
            async let cats = runtime.listCategories()
            async let rules = runtime.listRules()
            async let timerResp = runtime.getTimer()

            let (healthVal, statusVal, sumVal, tlVal, catsVal, rulesVal, timerVal) =
                try await (h, st, sum, tl, cats, rules, timerResp)
            self.health = healthVal
            self.status = statusVal
            self.summary = sumVal
            self.timeline = tlVal
            self.categories = catsVal
            self.categorizationRules = rulesVal.categorizationRules
            self.privacyRules = rulesVal.privacyRules
            self.activeTimer = timerVal.active
            self.manualEntries = timerVal.entries
            self.nowEpoch = Int64(Date().timeIntervalSince1970)
            self.syncTickTimer()
            self.isLive = true
            self.connectionError = nil

            if appAccessibilityGranted && !statusVal.accessibilityGranted && !autoRestartedForAx {
                autoRestartedForAx = true
                await restartDaemon()
            }
        } catch {
            clearData(error: error.localizedDescription)
        }
    }

    private func clearData(error: String) {
        isLive = false
        health = nil
        status = .disconnected
        summary = .empty
        timeline = []
        categories = []
        categorizationRules = []
        privacyRules = []
        activeTimer = nil
        manualEntries = []
        syncTickTimer()
        connectionError = error
    }

    private func syncTickTimer() {
        if activeTimer != nil {
            if tickTimer == nil {
                tickTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { [weak self] _ in
                    Task { @MainActor in
                        self?.nowEpoch = Int64(Date().timeIntervalSince1970)
                    }
                }
            }
        } else {
            tickTimer?.invalidate()
            tickTimer = nil
        }
    }

    func saveConnection(url: String, token: String) async -> Bool {
        let ud = UserDefaults.standard
        ud.set(url, forKey: DefaultsKey.apiURL)
        ud.set(token, forKey: DefaultsKey.apiToken)

        apiURL = url
        apiToken = token
        runtime.updateConnection(baseURL: url, token: token)

        await refresh()
        return isLive
    }

    func createCategory(name: String, score: Int, color: String?) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        _ = try await runtime.createCategory(NewCategory(name: name, productivityScore: score, color: color))
        await refresh()
    }

    func updateCategory(_ category: TimeCore.Category, score: Int) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        _ = try await runtime.updateCategory(
            id: category.id,
            NewCategory(name: category.name, productivityScore: score, color: category.color)
        )
        await refresh()
    }

    func deleteCategory(id: Int64) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        try await runtime.deleteCategory(id: id)
        await refresh()
    }

    func createCategorizationRule(_ payload: NewCategorizationRule) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        try await runtime.createCategorizationRule(payload)
        await refresh()
    }

    func deleteCategorizationRule(id: Int64) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        try await runtime.deleteCategorizationRule(id: id)
        await refresh()
    }

    func createPrivacyRule(_ payload: NewPrivacyRule) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        try await runtime.createPrivacyRule(payload)
        await refresh()
    }

    func deletePrivacyRule(id: Int64) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        try await runtime.deletePrivacyRule(id: id)
        await refresh()
    }

    func startTimer(description: String, categoryId: Int64?) async throws {
        if !isLive {
            await startDaemon()
        }
        guard isLive else { throw StoreError.daemonOffline }
        let started = try await runtime.startTimer(description: description, categoryId: categoryId)
        activeTimer = started
        nowEpoch = Int64(Date().timeIntervalSince1970)
        syncTickTimer()
        await refresh()
    }

    func stopTimer() async throws {
        guard isLive else { throw StoreError.daemonOffline }
        _ = try await runtime.stopTimer()
        activeTimer = nil
        syncTickTimer()
        await refresh()
    }

    func continueEntry(_ entry: ManualEntry) async throws {
        try await startTimer(description: entry.description, categoryId: entry.categoryId)
    }

    func createManualEntry(description: String, categoryId: Int64?, startTs: Int64, endTs: Int64) async throws {
        if !isLive {
            await startDaemon()
        }
        guard isLive else { throw StoreError.daemonOffline }
        _ = try await runtime.createManualEntry(
            CreateManualEntryPayload(description: description, categoryId: categoryId, startTs: startTs, endTs: endTs)
        )
        await refresh()
    }

    func updateManualEntry(id: Int64, description: String, categoryId: Int64?, startTs: Int64? = nil, endTs: Int64? = nil) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        _ = try await runtime.updateManualEntry(
            id: id,
            payload: UpdateManualEntryPayload(description: description, categoryId: categoryId, startTs: startTs, endTs: endTs)
        )
        await refresh()
    }

    func deleteManualEntry(id: Int64) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        try await runtime.deleteManualEntry(id: id)
        await refresh()
    }

    func exportWithSavePanel(format: String) async {
        guard isLive else {
            daemonActionMessage = StoreError.daemonOffline.localizedDescription
            return
        }

        let (from, to) = selectedRange.window()
        guard let content = try? await runtime.exportData(format: format, from: from, to: to) else {
            daemonActionMessage = "Failed to export data from daemon."
            return
        }

        let panel = NSSavePanel()
        panel.nameFieldStringValue = "time-export.\(format)"
        panel.allowedContentTypes = [format == "csv" ? .commaSeparatedText : .json]
        if panel.runModal() == .OK, let url = panel.url {
            try? content.write(to: url, atomically: true, encoding: .utf8)
        }
    }

    func startDaemon() async {
        do {
            if let discovered = try await runtime.startDaemonProcess() {
                apiToken = discovered
            }
            daemonActionMessage = "Daemon started."
            await refresh()
        } catch {
            daemonActionMessage = "Failed to start daemon: \(error.localizedDescription)"
        }
    }

    func stopDaemon() async {
        guard runtime.hasDaemonBinary else {
            daemonActionMessage = "Could not locate `time` binary."
            return
        }
        await runtime.stopDaemonProcess()
        daemonActionMessage = "Daemon stopped."
        await refresh()
    }

    func restartDaemon() async {
        await stopDaemon()
        await startDaemon()
    }

    func shutdownManagedDaemon() {
        runtime.shutdownManagedDaemon()
    }

    func fetchDayTimeline(for dayStart: Date) async -> [TimelineEntry] {
        guard isLive else { return [] }
        let start = Calendar.current.startOfDay(for: dayStart)
        let from = Int64(start.timeIntervalSince1970)
        let to = from + 86_400
        do {
            return try await runtime.timeline(from: from, to: to, limit: 2000)
        } catch {
            return []
        }
    }

    func fetchReportData(from: Int64, to: Int64) async -> (
        summary: SummaryResponse,
        timeline: [TimelineEntry],
        manualEntries: [ManualEntry]
    ) {
        guard isLive else {
            return (.empty, [], [])
        }
        do {
            async let sum = runtime.summary(from: from, to: to)
            async let tl = runtime.timeline(from: from, to: to, limit: 2000)
            async let tm = runtime.getTimer(from: from, to: to, limit: 500)
            let (s, t, m) = try await (sum, tl, tm)
            return (s, t, m.entries)
        } catch {
            return (.empty, [], [])
        }
    }
}
