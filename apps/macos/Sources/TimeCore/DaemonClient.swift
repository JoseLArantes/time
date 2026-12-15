import Foundation

public enum APIError: LocalizedError, Equatable {
    case invalidURL
    case http(Int, String)

    public var errorDescription: String? {
        switch self {
        case .invalidURL: return "Invalid daemon URL"
        case .http(let code, let message): return "HTTP \(code): \(message)"
        }
    }
}

/// Seam separating UI state from daemon transport and child-process supervision.
public protocol DaemonClient: AnyObject {
    var hasDaemonBinary: Bool { get }
    func updateConnection(baseURL: String, token: String)
    func readLocalToken() -> String?

    func health() async throws -> HealthResponse
    func status() async throws -> StatusResponse
    func summary(from: Int64, to: Int64) async throws -> SummaryResponse
    func timeline(from: Int64, to: Int64, limit: Int) async throws -> [TimelineEntry]
    func listCategories() async throws -> [TimeCore.Category]
    func createCategory(_ payload: NewCategory) async throws -> TimeCore.Category
    func updateCategory(id: Int64, _ payload: NewCategory) async throws -> TimeCore.Category
    func deleteCategory(id: Int64) async throws
    func listRules() async throws -> RulesListResponse
    func createCategorizationRule(_ payload: NewCategorizationRule) async throws
    func deleteCategorizationRule(id: Int64) async throws
    func createPrivacyRule(_ payload: NewPrivacyRule) async throws
    func deletePrivacyRule(id: Int64) async throws
    func getTimer(from: Int64?, to: Int64?, limit: Int) async throws -> TimerListResponse
    func startTimer(description: String, categoryId: Int64?) async throws -> ManualEntry
    func stopTimer() async throws -> StopTimerResponse
    func createManualEntry(_ payload: CreateManualEntryPayload) async throws -> ManualEntry
    func updateManualEntry(id: Int64, payload: UpdateManualEntryPayload) async throws -> ManualEntry
    func deleteManualEntry(id: Int64) async throws
    func exportData(format: String, from: Int64, to: Int64) async throws -> String

    func startDaemonProcess() async throws -> String?
    func stopDaemonProcess() async
    func shutdownManagedDaemon()
}

public extension DaemonClient {
    func timeline(from: Int64, to: Int64) async throws -> [TimelineEntry] {
        try await timeline(from: from, to: to, limit: 250)
    }

    func getTimer() async throws -> TimerListResponse {
        try await getTimer(from: nil, to: nil, limit: 100)
    }
}
