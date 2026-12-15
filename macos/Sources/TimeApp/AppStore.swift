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

    private var pollTimer: Timer?
    private var tickTimer: Timer?
    private var daemonProcess: Process?
    private var autoRestartedForAx = false
    private var activeObserver: NSObjectProtocol?

    private enum DefaultsKey {
        static let apiURL = "time_api_url"
        static let apiToken = "time_api_token"
    }

    init() {
        let ud = UserDefaults.standard
        self.apiURL = ud.string(forKey: DefaultsKey.apiURL) ?? "http://127.0.0.1:5600"
        let savedToken = ud.string(forKey: DefaultsKey.apiToken)
        self.apiToken = (savedToken?.isEmpty == false ? savedToken : nil)
            ?? TimeAPIClient.readLocalToken()
            ?? ""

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
        if !isLive, resolveDaemonBinary() != nil {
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
           let discovered = TimeAPIClient.readLocalToken() {
            apiToken = discovered
        }

        let trimmedToken = apiToken.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmedToken.isEmpty else {
            clearData(error: "No API token found. Start the daemon or paste api_token in Settings.")
            return
        }

        let client = TimeAPIClient(baseURL: apiURL, token: trimmedToken)
        let (from, to) = selectedRange.window()

        do {
            async let h = client.health()
            async let st = client.status()
            async let sum = client.summary(from: from, to: to)
            async let tl = client.timeline(from: from, to: to)
            async let cats = client.listCategories()
            async let rules = client.listRules()
            async let timerResp = client.getTimer()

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

        await refresh()
        return isLive
    }

    func createCategory(name: String, score: Int, color: String?) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        _ = try await client.createCategory(NewCategory(name: name, productivityScore: score, color: color))
        await refresh()
    }

    func deleteCategory(id: Int64) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        try await client.deleteCategory(id: id)
        await refresh()
    }

    func createCategorizationRule(_ payload: NewCategorizationRule) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        try await client.createCategorizationRule(payload)
        await refresh()
    }

    func deleteCategorizationRule(id: Int64) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        try await client.deleteCategorizationRule(id: id)
        await refresh()
    }

    func createPrivacyRule(_ payload: NewPrivacyRule) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        try await client.createPrivacyRule(payload)
        await refresh()
    }

    func deletePrivacyRule(id: Int64) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        try await client.deletePrivacyRule(id: id)
        await refresh()
    }

    func startTimer(description: String, categoryId: Int64?) async throws {
        if !isLive {
            await startDaemon()
        }
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        let started = try await client.startTimer(description: description, categoryId: categoryId)
        activeTimer = started
        nowEpoch = Int64(Date().timeIntervalSince1970)
        syncTickTimer()
        await refresh()
    }

    func stopTimer() async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        _ = try await client.stopTimer()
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
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        _ = try await client.createManualEntry(
            CreateManualEntryPayload(description: description, categoryId: categoryId, startTs: startTs, endTs: endTs)
        )
        await refresh()
    }

    func updateManualEntry(id: Int64, description: String, categoryId: Int64?, startTs: Int64? = nil, endTs: Int64? = nil) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        _ = try await client.updateManualEntry(
            id: id,
            payload: UpdateManualEntryPayload(description: description, categoryId: categoryId, startTs: startTs, endTs: endTs)
        )
        await refresh()
    }

    func deleteManualEntry(id: Int64) async throws {
        guard isLive else { throw StoreError.daemonOffline }
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        try await client.deleteManualEntry(id: id)
        await refresh()
    }

    func exportWithSavePanel(format: String) async {
        guard isLive else {
            daemonActionMessage = StoreError.daemonOffline.localizedDescription
            return
        }

        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        let (from, to) = selectedRange.window()
        guard let content = try? await client.exportData(format: format, from: from, to: to) else {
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

    private func resolveDaemonBinary() -> URL? {
        let macosHelper = Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/time")
        if FileManager.default.isExecutableFile(atPath: macosHelper.path) {
            return macosHelper
        }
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

    private static func dataDirURL() -> URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/time")
    }

    func startDaemon() async {
        guard let bin = resolveDaemonBinary() else {
            daemonActionMessage = "Could not locate `time` binary. Run ./scripts/build-macos-app.sh."
            return
        }

        // Ensure any previously detached daemon is stopped first so our direct child owns the port & TCC inheritance
        await stopDaemonProcessOnly(bin: bin)

        let dataDir = Self.dataDirURL()
        try? FileManager.default.createDirectory(
            at: dataDir,
            withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )
        let logURL = dataDir.appendingPathComponent("time.log")
        if !FileManager.default.fileExists(atPath: logURL.path) {
            FileManager.default.createFile(atPath: logURL.path, contents: nil)
        }
        let logHandle = try? FileHandle(forWritingTo: logURL)
        logHandle?.seekToEndOfFile()

        let proc = Process()
        proc.executableURL = bin
        proc.arguments = ["daemon"]
        proc.standardInput = FileHandle.nullDevice
        proc.standardOutput = logHandle ?? FileHandle.nullDevice
        proc.standardError = logHandle ?? FileHandle.nullDevice

        do {
            try proc.run()
            self.daemonProcess = proc

            let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
            for _ in 0..<20 {
                try? await Task.sleep(nanoseconds: 150_000_000)
                if (try? await client.health()) != nil {
                    break
                }
            }

            if let discovered = TimeAPIClient.readLocalToken() {
                apiToken = discovered
            }
            daemonActionMessage = "Daemon started."
            await refresh()
        } catch {
            daemonActionMessage = "Failed to start daemon: \(error.localizedDescription)"
        }
    }

    private func stopDaemonProcessOnly(bin: URL) async {
        if let proc = daemonProcess, proc.isRunning {
            proc.terminate()
            for _ in 0..<10 where proc.isRunning {
                try? await Task.sleep(nanoseconds: 100_000_000)
            }
            daemonProcess = nil
        }

        let stopProc = Process()
        stopProc.executableURL = bin
        stopProc.arguments = ["stop"]
        stopProc.standardOutput = FileHandle.nullDevice
        stopProc.standardError = FileHandle.nullDevice
        try? stopProc.run()
        stopProc.waitUntilExit()
    }

    func stopDaemon() async {
        guard let bin = resolveDaemonBinary() else {
            daemonActionMessage = "Could not locate `time` binary."
            return
        }
        await stopDaemonProcessOnly(bin: bin)
        daemonActionMessage = "Daemon stopped."
        await refresh()
    }

    func restartDaemon() async {
        await stopDaemon()
        await startDaemon()
    }

    func shutdownManagedDaemon() {
        if let proc = daemonProcess, proc.isRunning {
            proc.terminate()
            daemonProcess = nil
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
        let client = TimeAPIClient(baseURL: apiURL, token: apiToken)
        do {
            async let sum = client.summary(from: from, to: to)
            async let tl = client.timeline(from: from, to: to, limit: 2000)
            async let tm = client.getTimer(from: from, to: to, limit: 500)
            let (s, t, m) = try await (sum, tl, tm)
            return (s, t, m.entries)
        } catch {
            return (.empty, [], [])
        }
    }
}
