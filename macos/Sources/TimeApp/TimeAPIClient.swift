import Foundation
import TimeCore

enum APIError: LocalizedError {
    case invalidURL
    case http(Int, String)

    var errorDescription: String? {
        switch self {
        case .invalidURL: return "Invalid daemon URL"
        case .http(let code, let message): return "HTTP \(code): \(message)"
        }
    }
}

final class TimeAPIClient {
    private let baseURL: String
    private let token: String
    private let session: URLSession

    init(baseURL: String, token: String) {
        self.baseURL = baseURL.trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        self.token = token.trimmingCharacters(in: .whitespacesAndNewlines)
        let config = URLSessionConfiguration.ephemeral
        config.timeoutIntervalForRequest = 4
        self.session = URLSession(configuration: config)
    }

    static func defaultTokenPath() -> URL {
        FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/time/api_token")
    }

    static func readLocalToken() -> String? {
        let url = defaultTokenPath()
        guard let raw = try? String(contentsOf: url, encoding: .utf8) else {
            return nil
        }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }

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
}

private struct EmptyResponse: Decodable {}
