import Foundation
import MobileBackup
import XCTest

/// Calls the Rust library without a server (AZ-3975 AC-2). The two host objects do nothing: nothing connects.
final class BackupCoreSmokeTests: XCTestCase {
    private final class NoSession: SessionStore {
        func load() throws -> StoredSession? { nil }
        func save(session: StoredSession) throws {}
        func clear() throws {}
    }

    private final class NoTrust: TrustStore {
        func trustOf(host: String, chain: [Data]) throws -> ServerTrust { .system }
    }

    func testStatusOfANewCheckpointIsEmptyWithoutAServer() throws {
        // Arrange
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer {
            XCTAssertNoThrow(try FileManager.default.removeItem(at: directory))
        }
        let core = BackupCore(directory: directory.path, clientVersion: "1.0.0", sessions: NoSession(), trust: NoTrust())

        // Act
        let status = try core.status()

        // Assert
        XCTAssertEqual(status.visible, 0)
        XCTAssertEqual(status.uploaded, 0)
        XCTAssertEqual(status.pending, 0)
        XCTAssertNil(status.paused)
        XCTAssertNil(status.lastError)
    }
}
