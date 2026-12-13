import BackupHost
import Foundation
import MobileBackup
import Security
import XCTest

/// A Keychain in memory that records the calls and can be made slow or failing.
private final class FakeKeychain: KeychainAccess, @unchecked Sendable {
    var stored: [String: Any]?
    var writeDelay: TimeInterval = 0
    var writeFinished = false
    var copyStatus: OSStatus?
    var writeStatus: OSStatus?
    var deleteStatus: OSStatus?

    private func write(_ attributes: [String: Any]) -> OSStatus {
        if let writeStatus { return writeStatus }
        Thread.sleep(forTimeInterval: writeDelay)
        stored = (stored ?? [:]).merging(attributes) { _, new in new }
        writeFinished = true
        return errSecSuccess
    }

    func add(_ attributes: [String: Any]) -> OSStatus { write(attributes) }

    func update(_ query: [String: Any], _ attributes: [String: Any]) -> OSStatus {
        stored == nil ? errSecItemNotFound : write(attributes)
    }

    func copy(_ query: [String: Any]) -> (OSStatus, Data?) {
        if let copyStatus { return (copyStatus, nil) }
        guard let stored else { return (errSecItemNotFound, nil) }
        return (errSecSuccess, stored[kSecValueData as String] as? Data)
    }

    func delete(_ query: [String: Any]) -> OSStatus {
        if let deleteStatus { return deleteStatus }
        if stored == nil { return errSecItemNotFound }
        stored = nil
        return errSecSuccess
    }
}

private let session = StoredSession(
    serverUrl: "https://drive.example", deviceLabel: "iPhone",
    credential: Credential(access: "SENTINEL-ACCESS", refresh: "SENTINEL-REFRESH"))

final class KeychainSessionStoreTests: XCTestCase {
    func testASavedSessionIsReadBackByANewStore() throws {
        // Arrange
        let keychain = FakeKeychain()
        try KeychainSessionStore(keychain: keychain).save(session: session)

        // Act
        let loaded = try KeychainSessionStore(keychain: keychain).load()

        // Assert
        XCTAssertEqual(loaded, session)
    }

    func testTheItemIsForThisDeviceOnlyAndNotSynced() throws {
        // Arrange
        let keychain = FakeKeychain()

        // Act
        try KeychainSessionStore(keychain: keychain).save(session: session)

        // Assert
        let item = try XCTUnwrap(keychain.stored)
        XCTAssertEqual(
            item[kSecAttrAccessible as String] as? String,
            kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly as String)
        XCTAssertEqual(item[kSecAttrSynchronizable as String] as? Bool, false)
    }

    func testSaveReturnsOnlyAfterASlowWriteFinished() throws {
        // Arrange
        let keychain = FakeKeychain()
        keychain.writeDelay = 0.2

        // Act
        try KeychainSessionStore(keychain: keychain).save(session: session)

        // Assert
        XCTAssertTrue(keychain.writeFinished)
    }

    func testAFailedWriteIsReportedAndTheOldSessionStays() throws {
        // Arrange
        let keychain = FakeKeychain()
        let store = KeychainSessionStore(keychain: keychain)
        try store.save(session: session)
        keychain.writeStatus = errSecInteractionNotAllowed
        let rotated = StoredSession(
            serverUrl: session.serverUrl, deviceLabel: session.deviceLabel,
            credential: Credential(access: "a2", refresh: "r2"))

        // Act / Assert
        XCTAssertThrowsError(try store.save(session: rotated))
        XCTAssertEqual(try store.load(), session)
    }

    func testAnItemThatCannotBeReadNowIsAnErrorNotSignedOut() throws {
        // Arrange
        let keychain = FakeKeychain()
        keychain.copyStatus = errSecInteractionNotAllowed
        let store = KeychainSessionStore(keychain: keychain)

        // Act / Assert
        XCTAssertThrowsError(try store.load())
    }

    func testClearSignsOutAndIsNotAnErrorWhenNothingIsStored() throws {
        // Arrange
        let keychain = FakeKeychain()
        let store = KeychainSessionStore(keychain: keychain)
        try store.save(session: session)

        // Act
        try store.clear()
        try store.clear()

        // Assert
        XCTAssertNil(try store.load())
        XCTAssertNil(keychain.stored)
    }

    /// A file that does not exist yet, as in the folder of an app that was just installed.
    private func freshMarker() -> URL {
        let marker = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        addTeardownBlock {
            if FileManager.default.fileExists(atPath: marker.path) {
                try FileManager.default.removeItem(at: marker)
            }
        }
        return marker
    }

    func testANewInstallDoesNotTakeOverTheSignInOfAnEarlierOne() throws {
        // Arrange
        let keychain = FakeKeychain()
        try KeychainSessionStore(keychain: keychain, installMarker: freshMarker()).save(session: session)

        // Act
        let loaded = try KeychainSessionStore(keychain: keychain, installMarker: freshMarker()).load()

        // Assert
        XCTAssertNil(loaded)
        XCTAssertNil(keychain.stored)
    }

    func testASignInOfThisInstallSurvivesTheNextLaunch() throws {
        // Arrange: signed in before anything was read.
        let keychain = FakeKeychain()
        let marker = freshMarker()
        try KeychainSessionStore(keychain: keychain, installMarker: marker).save(session: session)

        // Act
        let loaded = try KeychainSessionStore(keychain: keychain, installMarker: marker).load()

        // Assert
        XCTAssertEqual(loaded, session)
    }

    func testAnEarlierSignInThatCannotBeRemovedYetIsAnErrorAndNeverSignedIn() throws {
        // Arrange
        let keychain = FakeKeychain()
        try KeychainSessionStore(keychain: keychain).save(session: session)
        keychain.deleteStatus = errSecInteractionNotAllowed
        let store = KeychainSessionStore(keychain: keychain, installMarker: freshMarker())
        XCTAssertThrowsError(try store.load())

        // Act: the Keychain answers again.
        keychain.deleteStatus = nil

        // Assert
        XCTAssertNil(try store.load())
    }

    func testPrintingASessionShowsNoToken() {
        // Act
        let printed = "\(session) \(session.credential) \(String(reflecting: session))"

        // Assert
        XCTAssertFalse(printed.contains("SENTINEL"), printed)
    }

    /// The real Keychain of the simulator. A test bundle without a host app may be refused there.
    func testTheRealKeychainStoresTheItemWithItsProtection() throws {
        // Arrange
        let service = "org.sunnycloud.backup.test.\(UUID().uuidString)"
        let store = KeychainSessionStore(service: service)
        let query: [String: Any] = [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service]
        let probe = SystemKeychain().add(query.merging([kSecAttrAccount as String: "probe"]) { _, new in new })
        try XCTSkipIf(probe == errSecMissingEntitlement, "no Keychain without a host app (OSStatus -34018)")
        defer { _ = SystemKeychain().delete(query) }

        // Act
        try store.save(session: session)
        var found: CFTypeRef?
        let lookup = query.merging([
            kSecAttrAccount as String: "session", kSecReturnAttributes as String: true,
        ]) { _, new in new }
        let status = SecItemCopyMatching(lookup as CFDictionary, &found)

        // Assert
        XCTAssertEqual(status, errSecSuccess)
        let attributes = try XCTUnwrap(found as? [String: Any])
        XCTAssertEqual(
            attributes[kSecAttrAccessible as String] as? String,
            kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly as String)
        XCTAssertEqual((attributes[kSecAttrSynchronizable as String] as? NSNumber)?.boolValue, false)
        XCTAssertEqual(try KeychainSessionStore(service: service).load(), session)
    }
}
