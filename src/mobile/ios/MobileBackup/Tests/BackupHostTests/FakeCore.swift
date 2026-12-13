import Foundation
import MobileBackup

/// The shared core as the Swift side sees it: what was asked, and runs that a test can hold open.
final class FakeCore: BackupCoreProtocol, @unchecked Sendable {
    private let lock = NSLock()
    var calls: [String] = []
    var exchanged: (code: String, verifier: String)?
    var statusNow = BackupStatus(
        visible: 0, visibleNow: nil, uploaded: 0, pending: 0, paused: nil,
        skipped: SkippedCounts(gone: 0, name: 0, size: 0, failed: 0), lastError: nil, accessLevel: .full,
        locationRedacted: false, lastBackupMs: nil, accountName: nil, storage: nil, serverTrust: nil, needsDownload: 0)
    private var triggersSeen: [Trigger] = []
    private var outcomesGiven: [BackupOutcome] = []
    private var cancelCount = 0
    private var held = false
    private var busy = false

    var triggers: [Trigger] { lock.withLock { triggersSeen } }
    var outcomes: [BackupOutcome] { lock.withLock { outcomesGiven } }
    var cancels: Int { lock.withLock { cancelCount } }

    /// The next runs do not return until `release`.
    func hold() { lock.withLock { held = true } }
    func release() { lock.withLock { held = false } }

    func setServer(url: String) async throws -> ServerCheck {
        calls.append("setServer")
        if url.hasPrefix("http:") { throw BackupError.HttpsRequired }
        return ServerCheck(trust: .system)
    }

    func exchangeCode(serverUrl: String, code: String, codeVerifier: String, deviceLabel: String) async throws {
        calls.append("exchangeCode")
        exchanged = (code, codeVerifier)
    }

    /// As the core: a second run while one goes on is skipped.
    func runBackup(ctx: RunContext, source: ForeignAssetSource) async throws -> BackupOutcome {
        let first = lock.withLock {
            triggersSeen.append(ctx.trigger)
            if busy { return false }
            busy = true
            return true
        }
        guard first else { return finished(.skipped(.alreadyRunning)) }
        while lock.withLock({ held }) {
            try await Task.sleep(nanoseconds: 1_000_000)
        }
        lock.withLock { busy = false }
        return finished(cancels == 0 ? .completed : .partial(remaining: 1))
    }

    private func finished(_ outcome: BackupOutcome) -> BackupOutcome {
        lock.withLock { outcomesGiven.append(outcome) }
        return outcome
    }

    func cancel() { lock.withLock { cancelCount += 1 } }
    func refresh() async throws { fatalError("not used") }
    func signOut() async throws { calls.append("signOut") }
    func status() throws -> BackupStatus { statusNow }
}
