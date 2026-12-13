import Foundation
import MobileBackup
import XCTest

@testable import BackupHost

private final class FakeSessions: SessionStore, @unchecked Sendable {
    var session: StoredSession?

    func load() throws -> StoredSession? { session }
    func save(session: StoredSession) throws { self.session = session }
    func clear() throws { session = nil }
}

@MainActor
final class StatusBridgeTests: XCTestCase {
    private let core = FakeCore()
    private let sessions = FakeSessions()
    private let suite = "bridge-\(UUID().uuidString)"
    private var signIns: [String] = []
    private var restarts = 0
    private lazy var bridge = StatusBridge(
        core: core, sessions: sessions, settings: AppSettings(defaults: UserDefaults(suiteName: suite)!),
        suggestedLabel: "iPhone",
        actions: BridgeActions(
            signIn: { url, label in self.signIns.append("\(url) \(label)") },
            requestPhotoAccess: {}, exportDiagnostics: {}, signedIn: {},
            settingsChanged: { self.restarts += 1 }))

    override func tearDown() async throws {
        UserDefaults().removePersistentDomain(forName: suite)
    }

    private func failure(_ method: String, _ arguments: Any?) async -> ChannelFailure? {
        do {
            _ = try await bridge.call(method, arguments)
            return nil
        } catch {
            return error as? ChannelFailure
        }
    }

    func testASignedInSnapshotCarriesTheCountsAndNoToken() throws {
        // Arrange
        sessions.session = StoredSession(
            serverUrl: "https://cloud.test", deviceLabel: "Anna's iPhone",
            credential: Credential(access: "SENTINEL-ACCESS", refresh: "SENTINEL-REFRESH"))
        core.statusNow.visible = 18
        core.statusNow.uploaded = 10
        core.statusNow.pending = 4
        core.statusNow.needsDownload = 2
        core.statusNow.needsSpace = 1
        core.statusNow.skipped = SkippedCounts(gone: 1, name: 2, size: 1, failed: 0)
        core.statusNow.paused = .quotaExceeded
        core.statusNow.accessLevel = .limited
        core.statusNow.serverTrust = .system

        // Act
        let snapshot = try bridge.snapshot()

        // Assert
        XCTAssertEqual(snapshot["signed_in"] as? Bool, true)
        XCTAssertEqual(snapshot["server_url"] as? String, "https://cloud.test")
        XCTAssertEqual(snapshot["device_label"] as? String, "Anna's iPhone")
        XCTAssertEqual(snapshot["paused"] as? String, "QuotaExceeded")
        XCTAssertEqual(snapshot["access_level"] as? String, "limited")
        XCTAssertEqual(snapshot["server_trust"] as? String, "system")
        XCTAssertEqual(snapshot["visible"] as? Int64, 18)
        XCTAssertEqual(snapshot["needs_download"] as? Int64, 2)
        XCTAssertEqual(snapshot["needs_space"] as? Int64, 1)
        XCTAssertTrue(snapshot["last_error"] is NSNull)
        XCTAssertFalse("\(snapshot)".contains("SENTINEL"))
    }

    func testSignInUsesTheServerThatWasChecked() async throws {
        // Act
        _ = try await bridge.call("setServer", ["url": "https://cloud.test"])
        _ = try await bridge.call("signIn", ["device_label": "iPhone"])

        // Assert
        XCTAssertEqual(signIns, ["https://cloud.test iPhone"])
        XCTAssertEqual(try bridge.snapshot()["signed_in"] as? Bool, false)
    }

    func testErrorsAreTheContractsNames() async {
        let plainHttp = await failure("setServer", ["url": "http://cloud.test"])
        let noServer = await failure("signIn", ["device_label": "iPhone"])
        let badLabel = await failure("signIn", ["device_label": "a/b"])
        let large = await failure("startLargeBackup", nil)

        XCTAssertEqual(plainHttp, ChannelFailure("HttpsRequired"))
        XCTAssertEqual(noServer, ChannelFailure("Invalid", details: ["field": "url"]))
        XCTAssertEqual(badLabel, ChannelFailure("Invalid", details: ["field": "device_label"]))
        XCTAssertEqual(large?.code, "NotAllowed")
        XCTAssertEqual(StatusBridge.failure(of: BackupError.UpgradeRequired(message: "update")).message, "update")
    }

    func testSettingsStartWifiOnlyAndAChangeRestartsTheRun() async throws {
        // Arrange
        let before = try bridge.snapshot()["settings"] as? [String: Any]

        // Act
        _ = try await bridge.call("updateSettings", ["unmetered_only": false, "charging_only": true, "icloud_download": true])
        let after = try bridge.snapshot()["settings"] as? [String: Any]

        // Assert
        XCTAssertEqual(before?["unmetered_only"] as? Bool, true)
        XCTAssertEqual(before?["charging_only"] as? Bool, false)
        XCTAssertEqual(before?["icloud_download"] as? Bool, false)
        XCTAssertEqual(after?["unmetered_only"] as? Bool, false)
        XCTAssertEqual(after?["charging_only"] as? Bool, true)
        XCTAssertEqual(after?["icloud_download"] as? Bool, true)
        XCTAssertEqual(restarts, 1)
    }
}
