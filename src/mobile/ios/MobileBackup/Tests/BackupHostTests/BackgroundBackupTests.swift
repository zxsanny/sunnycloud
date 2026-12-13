import Foundation
import MobileBackup
import XCTest

@testable import BackupHost

private final class NoPhotos: ForeignAssetSource, @unchecked Sendable {
    func assetsAfter(token: ChangeToken, limit: UInt32) throws -> [AssetDescriptor] { [] }
    func currentToken() throws -> ChangeToken { ChangeToken() }
    func listVisibleIds(page: UInt32) throws -> [Int64] { [] }
    func visibleCount() throws -> UInt64 { 0 }
    func describe(assetIds: [Int64]) throws -> [AssetDescriptor] { [] }
    func openRead(assetId: Int64) throws -> ForeignOpened { throw AssetSourceError.NotFound }
    func accessLevel() throws -> AccessLevel { .full }
}

private final class FakeWindow: BackgroundWindow {
    var expirationHandler: (() -> Void)?
    var completed: Bool?

    func setTaskCompleted(success: Bool) {
        completed = success
    }
}

final class BackgroundBackupTests: XCTestCase {
    private let core = FakeCore()
    private let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    private lazy var runner = BackupRunner(core: core, source: NoPhotos()) {
        NetworkPolicy(wifiOnly: true, network: .unmetered)
    }
    private lazy var background = BackgroundBackup(
        runner: runner, arrivals: BackgroundArrivals(file: file), chargingOnly: { false }
    )

    override func tearDownWithError() throws {
        if FileManager.default.fileExists(atPath: file.path) {
            try FileManager.default.removeItem(at: file)
        }
    }

    private func waitUntil(_ reached: @escaping () -> Bool) async throws {
        for _ in 0..<2000 where !reached() {
            try await Task.sleep(nanoseconds: 1_000_000)
        }
        XCTAssertTrue(reached())
    }

    func testEachTriggerRunsTheSharedBackupWithItsKind() async {
        // Act
        await runner.ask(.appOpen)
        await runner.ask(.mediaChange)
        await background.handle(FakeWindow(), kind: .refresh).value
        await background.handle(FakeWindow(), kind: .processing).value

        // Assert
        XCTAssertEqual(core.triggers, [.appOpen, .mediaChange, .mediaChange, .catchUp])
    }

    func testAnExpiredWindowCancelsOnceAndCompletesAfterTheRunReturned() async throws {
        // Arrange
        core.hold()
        let window = FakeWindow()
        let handled = background.handle(window, kind: .processing)
        try await waitUntil { self.core.triggers.count == 1 }

        // Act
        window.expirationHandler?()

        // Assert
        XCTAssertEqual(core.cancels, 1)
        XCTAssertNil(window.completed)
        core.release()
        await handled.value
        XCTAssertEqual(window.completed, false)
        XCTAssertTrue(try String(contentsOf: file, encoding: .utf8).contains("com.zxsanny.drive.processing\tpartial"))
    }

    func testAWindowDuringARunIsSkippedAndDoesNotRunLater() async throws {
        // Arrange
        core.hold()
        let foreground = Task { await runner.ask(.appOpen) }
        try await waitUntil { self.core.triggers.count == 1 }
        let window = FakeWindow()

        // Act
        await background.handle(window, kind: .processing).value

        // Assert
        XCTAssertEqual(core.outcomes, [.skipped(.alreadyRunning)])
        XCTAssertEqual(window.completed, true)
        core.release()
        await foreground.value
        XCTAssertEqual(core.triggers, [.appOpen, .catchUp])
    }

    func testRequestsDuringARunGiveOneRunRightAfterIt() async throws {
        // Arrange
        core.hold()
        let first = Task { await runner.ask(.appOpen) }
        try await waitUntil { self.core.triggers.count == 1 }

        // Act
        await runner.ask(.catchUp)
        await runner.ask(.mediaChange)
        core.release()
        await first.value

        // Assert
        try await waitUntil { self.core.outcomes.count == 2 }
        XCTAssertEqual(core.triggers, [.appOpen, .catchUp])
    }

    func testARequestThatArrivesWhileARunIsStartingIsNotLost() async throws {
        // Arrange: the check of the settings takes a moment, as the battery state does.
        core.hold()
        let slow = BackupRunner(
            core: core, source: NoPhotos(), network: { NetworkPolicy(wifiOnly: true, network: .unmetered) },
            allowed: {
                try? await Task.sleep(nanoseconds: 20_000_000)
                return true
            })

        // Act
        let first = Task { await slow.ask(.appOpen) }
        let second = Task { await slow.ask(.catchUp) }
        try await waitUntil { self.core.triggers.count >= 1 }
        try await Task.sleep(nanoseconds: 100_000_000)
        core.release()
        await first.value
        await second.value

        // Assert
        try await waitUntil { self.core.outcomes.count == 2 }
        XCTAssertEqual(core.outcomes, [.completed, .completed])
    }

    /// A run held open while the settings or the connection change under it.
    private func cancelsAfterAChange(
        wifiOnly: Bool, becomes network: NetworkState, stillAllowed: Bool = true
    ) async throws -> Int {
        let now = Conditions()
        core.hold()
        let changing = BackupRunner(
            core: core, source: NoPhotos(),
            network: { NetworkPolicy(wifiOnly: wifiOnly, network: now.network) },
            allowed: { now.allowed })
        let before = core.triggers.count
        let run = Task { await changing.ask(.appOpen) }
        try await waitUntil { self.core.triggers.count == before + 1 }
        let cancelled = core.cancels
        now.network = network
        now.allowed = stillAllowed
        await changing.recheck()
        core.release()
        await run.value
        return core.cancels - cancelled
    }

    func testARunEndsWhenTheSettingsNoLongerAllowIt() async throws {
        // Act
        let leftWifi = try await cancelsAfterAChange(wifiOnly: true, becomes: .metered)
        let unplugged = try await cancelsAfterAChange(wifiOnly: true, becomes: .unmetered, stillAllowed: false)

        // Assert
        XCTAssertEqual(leftWifi, 1, "Wi-Fi only, and now on mobile data")
        XCTAssertEqual(unplugged, 1, "only while charging, and now unplugged")
    }

    func testARunGoesOnWhileTheSettingsStillAllowIt() async throws {
        // Act
        let mobileDataAllowed = try await cancelsAfterAChange(wifiOnly: false, becomes: .metered)
        let stillWifi = try await cancelsAfterAChange(wifiOnly: true, becomes: .unmetered)

        // Assert
        XCTAssertEqual(mobileDataAllowed, 0)
        XCTAssertEqual(stillWifi, 0)
    }
}

private final class Conditions: @unchecked Sendable {
    private let lock = NSLock()
    private var networkNow = NetworkState.unmetered
    private var allowedNow = true

    var network: NetworkState {
        get { lock.withLock { networkNow } }
        set { lock.withLock { networkNow = newValue } }
    }

    var allowed: Bool {
        get { lock.withLock { allowedNow } }
        set { lock.withLock { allowedNow = newValue } }
    }
}
