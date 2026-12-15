import Foundation
import TimeCore

enum DaemonRuntimeError: LocalizedError {
    case binaryNotFound

    var errorDescription: String? {
        switch self {
        case .binaryNotFound:
            return "Could not locate `time` binary. Run ./scripts/build-macos-app.sh."
        }
    }
}

/// Deep adapter owning a single reusable URLSession, token discovery, and child-process supervision.
final class LocalDaemonRuntime: DaemonClient {
    private var baseURL: String
    private var token: String
    private let session: URLSession
    private var daemonProcess: Process?

    init(baseURL: String = "http://127.0.0.1:5600", token: String = "") {
        self.baseURL = Self.normalizeBaseURL(baseURL)
        self.token = token.trimmingCharacters(in: .whitespacesAndNewlines)
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 4
        self.session = URLSession(configuration: config)
    }

    deinit {
        session.invalidateAndCancel()
    }

    private static func normalizeBaseURL(_ url: String) -> String {
        url.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
    }

    func updateConnection(baseURL: String, token: String) {
        self.baseURL = Self.normalizeBaseURL(baseURL)
        self.token = token.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    var hasDaemonBinary: Bool {
        resolveDaemonBinary() != nil
    }

    private static func dataDirURL() -> URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/time")
    }

    func readLocalToken() -> String? {
        let url = Self.dataDirURL().appendingPathComponent("api_token")
        guard let raw = try? String(contentsOf: url, encoding: .utf8) else {
            return nil
        }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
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

    // MARK: - HTTP Transport

    private func request<T: Decodable>(
        _ path: String,
        method: String = "GET",
        body: Data? = nil,
        auth: Bool = true
    ) async throws -> T {
        guard let url = URL(string: "\(baseURL)\(path)") else {
            throw APIError.invalidURL
        }
        var req = URLRequest(url: url)
        req.httpMethod = method
        if auth && !token.isEmpty {
            req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        if let body {
            req.httpBody = body
            req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        }

        let (data, response) = try await session.data(for: req)
        guard let http = response as? HTTPURLResponse else {
            throw APIError.http(0, "No HTTP response")
        }
        guard (200...299).contains(http.statusCode) else {
            let msg = (try? JSONDecoder().decode([String: String].self, from: data))?["error"]
                ?? HTTPURLResponse.localizedString(forStatusCode: http.statusCode)
            throw APIError.http(http.statusCode, msg)
        }
        if T.self == EmptyResponse.self {
            return EmptyResponse() as! T
        }
        return try JSONDecoder().decode(T.self, from: data)
    }

    func health() async throws -> HealthResponse {
        try await request("/api/v1/health", auth: false)
    }

    func status() async throws -> StatusResponse {
        try await request("/api/v1/status")
    }

    func summary(from: Int64, to: Int64) async throws -> SummaryResponse {
        try await request("/api/v1/summary?from=\(from)&to=\(to)")
    }

    func timeline(from: Int64, to: Int64, limit: Int = 250) async throws -> [TimelineEntry] {
        try await request("/api/v1/timeline?from=\(from)&to=\(to)&include_afk=true&limit=\(limit)")
    }

    func listCategories() async throws -> [TimeCore.Category] {
        try await request("/api/v1/categories")
    }

    func createCategory(_ payload: NewCategory) async throws -> TimeCore.Category {
        let data = try JSONEncoder().encode(payload)
        return try await request("/api/v1/categories", method: "POST", body: data)
    }

    func updateCategory(id: Int64, _ payload: NewCategory) async throws -> TimeCore.Category {
        let data = try JSONEncoder().encode(payload)
        return try await request("/api/v1/categories/\(id)", method: "PUT", body: data)
    }

    func deleteCategory(id: Int64) async throws {
        let _: EmptyResponse = try await request("/api/v1/categories/\(id)", method: "DELETE")
    }

    func listRules() async throws -> RulesListResponse {
        try await request("/api/v1/rules")
    }

    func createCategorizationRule(_ payload: NewCategorizationRule) async throws {
        let data = try JSONEncoder().encode(payload)
        let _: EmptyResponse = try await request("/api/v1/rules", method: "POST", body: data)
    }

    func deleteCategorizationRule(id: Int64) async throws {
        let _: EmptyResponse = try await request("/api/v1/rules/\(id)?kind=categorization", method: "DELETE")
    }

    func createPrivacyRule(_ payload: NewPrivacyRule) async throws {
        let data = try JSONEncoder().encode(payload)
        let _: EmptyResponse = try await request("/api/v1/rules", method: "POST", body: data)
    }

    func deletePrivacyRule(id: Int64) async throws {
        let _: EmptyResponse = try await request("/api/v1/rules/\(id)?kind=privacy", method: "DELETE")
    }

    func getTimer(from: Int64? = nil, to: Int64? = nil, limit: Int = 100) async throws -> TimerListResponse {
        var qs = ["limit=\(limit)"]
        if let from { qs.append("from=\(from)") }
        if let to { qs.append("to=\(to)") }
        return try await request("/api/v1/timer?\(qs.joined(separator: "&"))")
    }

    func startTimer(description: String, categoryId: Int64?) async throws -> ManualEntry {
        let data = try JSONEncoder().encode(StartTimerPayload(description: description, categoryId: categoryId))
        return try await request("/api/v1/timer/start", method: "POST", body: data)
    }

    func stopTimer() async throws -> StopTimerResponse {
        try await request("/api/v1/timer/stop", method: "POST")
    }

    func createManualEntry(_ payload: CreateManualEntryPayload) async throws -> ManualEntry {
        let data = try JSONEncoder().encode(payload)
        return try await request("/api/v1/timer/entries", method: "POST", body: data)
    }

    func updateManualEntry(id: Int64, payload: UpdateManualEntryPayload) async throws -> ManualEntry {
        let data = try JSONEncoder().encode(payload)
        return try await request("/api/v1/timer/entries/\(id)", method: "PUT", body: data)
    }

    func deleteManualEntry(id: Int64) async throws {
        let _: EmptyResponse = try await request("/api/v1/timer/entries/\(id)", method: "DELETE")
    }

    func exportData(format: String, from: Int64, to: Int64) async throws -> String {
        guard let url = URL(string: "\(baseURL)/api/v1/export?format=\(format)&from=\(from)&to=\(to)&include_afk=true") else {
            throw APIError.invalidURL
        }
        var req = URLRequest(url: url)
        if !token.isEmpty {
            req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        }
        let (data, response) = try await session.data(for: req)
        guard let http = response as? HTTPURLResponse, (200...299).contains(http.statusCode) else {
            throw APIError.http((response as? HTTPURLResponse)?.statusCode ?? 0, "Export failed")
        }
        return String(data: data, encoding: .utf8) ?? ""
    }

    // MARK: - Daemon Child-Process Supervision

    func startDaemonProcess() async throws -> String? {
        guard let bin = resolveDaemonBinary() else {
            throw DaemonRuntimeError.binaryNotFound
        }

        // Ensure any previously detached daemon is stopped first so our direct child owns the port & TCC inheritance.
        await stopDaemonProcessWith(bin: bin)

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

        try proc.run()
        self.daemonProcess = proc

        for _ in 0..<20 {
            try? await Task.sleep(nanoseconds: 150_000_000)
            if (try? await health()) != nil {
                break
            }
        }

        if let discovered = readLocalToken() {
            self.token = discovered
            return discovered
        }
        return nil
    }

    func stopDaemonProcess() async {
        guard let bin = resolveDaemonBinary() else { return }
        await stopDaemonProcessWith(bin: bin)
    }

    private func stopDaemonProcessWith(bin: URL) async {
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

    func shutdownManagedDaemon() {
        if let proc = daemonProcess, proc.isRunning {
            proc.terminate()
            daemonProcess = nil
        }
    }
}

private struct EmptyResponse: Decodable {}
