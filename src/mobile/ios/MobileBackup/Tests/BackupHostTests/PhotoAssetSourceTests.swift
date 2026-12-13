import Foundation
import MobileBackup
import Photos
import XCTest

@testable import BackupHost

private final class FakeLibrary: PhotoLibrary, @unchecked Sendable {
    var level = AccessLevel.full
    var history = Data("h1".utf8)
    var changes: [Data: [String]] = [:]
    var assets: [String: LibraryAsset] = [:]
    var videos: Set<String> = []
    var inCloud: Set<String> = []
    var exportError: Error?

    func add(_ identifier: String, _ resources: [(ResourceRole, String)], modifiedMs: Int64 = 1_000) {
        assets[identifier] = LibraryAsset(
            identifier: identifier, createdMs: 1_000, modifiedMs: modifiedMs,
            resources: resources.map { LibraryResource(role: $0.0, fileName: $0.1, mime: "image/heic") }
        )
    }

    func access() -> AccessLevel { level }
    func currentToken() throws -> Data { history }
    func changed(since token: Data) throws -> [String]? { changes[token] }
    func identifiers() throws -> [LibraryIdentifier] {
        assets.keys.map { LibraryIdentifier(identifier: $0, isVideo: videos.contains($0)) }
    }
    func asset(_ identifier: String) throws -> LibraryAsset? { assets[identifier] }
    func export(_ identifier: String, _ role: ResourceRole, to destination: URL, download: Bool) throws {
        if let exportError { throw exportError }
        if inCloud.contains(identifier) && !download { throw LibraryError.needsDownload }
        try Data("bytes of \(identifier) \(role.rawValue)".utf8).write(to: destination)
    }
}

final class PhotoAssetSourceTests: XCTestCase {
    private var library: FakeLibrary!
    private var exports: URL!

    override func setUp() {
        library = FakeLibrary()
        exports = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    }

    override func tearDownWithError() throws {
        if FileManager.default.fileExists(atPath: exports.path) {
            try FileManager.default.removeItem(at: exports)
        }
    }

    private func source() throws -> PhotoAssetSource {
        try PhotoAssetSource(library: library, exports: exports)
    }

    /// Every descriptor after `token`, paged as the core pages it.
    private func listed(_ source: PhotoAssetSource, after token: Data, limit: UInt32) throws -> [AssetDescriptor] {
        var after = token
        var all: [AssetDescriptor] = []
        while true {
            let page = try source.assetsAfter(token: after, limit: limit)
            guard let last = page.last else { return all }
            XCTAssertLessThanOrEqual(page.count, Int(limit))
            XCTAssertNotEqual(last.changeToken, after)
            all += page
            after = last.changeToken
        }
    }

    func testNoRoomForTheExportLeavesTheResourceWaiting() throws {
        // Arrange
        library.add("A", [(.photo, "a.heic")])
        library.exportError = LibraryError.noSpace
        let photos = try source()

        // Act and assert
        XCTAssertThrowsError(try photos.openRead(assetId: PhotoKeys.assetId("A", .photo))) {
            XCTAssertEqual($0 as? AssetSourceError, .NoSpace)
        }
    }

    func testHiddenPhotosAndEveryFrameOfABurstAreAskedFor() {
        for options in [PhotoKitLibrary.photosAndVideos(), PhotoKitLibrary.everyAsset()] {
            XCTAssertTrue(options.includeHiddenAssets)
            XCTAssertTrue(options.includeAllBurstAssets)
        }
    }

    func testALostNetworkOrAFullPhoneIsNotABrokenPhoto() {
        // Arrange
        func photos(_ code: PHPhotosError.Code) -> NSError {
            NSError(domain: PHPhotosErrorDomain, code: code.rawValue)
        }
        let offline = NSError(domain: NSURLErrorDomain, code: NSURLErrorNotConnectedToInternet)
        let full = NSError(domain: NSPOSIXErrorDomain, code: Int(ENOSPC))
        func wrapped(_ cause: NSError) -> NSError {
            NSError(domain: "CloudPhotoLibraryErrorDomain", code: 1, userInfo: [NSUnderlyingErrorKey: cause])
        }

        // Act
        let waitsForNetwork = [photos(.networkAccessRequired), photos(.networkError), offline, wrapped(offline)]
            .map { PhotoKitLibrary.exportFailure($0) as? LibraryError }
        let waitsForSpace = [
            photos(.notEnoughSpace), NSError(domain: NSCocoaErrorDomain, code: NSFileWriteOutOfSpaceError), full,
            wrapped(full),
        ].map { PhotoKitLibrary.exportFailure($0) as? LibraryError }
        let other = PhotoKitLibrary.exportFailure(photos(.invalidResource))

        // Assert
        XCTAssertEqual(waitsForNetwork, Array(repeating: .needsDownload, count: 4))
        XCTAssertEqual(waitsForSpace, Array(repeating: .noSpace, count: 4))
        XCTAssertNil(other as? LibraryError)
        XCTAssertEqual((other as NSError).code, PHPhotosError.Code.invalidResource.rawValue)
    }

    func testAnEditedLivePhotoIsFourLinkedResourcesAcrossPages() throws {
        // Arrange
        library.add("B", [(.photo, "IMG_2.HEIC")])
        library.add("A", [
            (.editedVideo, "FullSizeRender.MOV"), (.photo, "IMG_1.HEIC"),
            (.liveVideo, "IMG_1.MOV"), (.editedPhoto, "FullSizeRender.heic"),
        ])

        // Act
        let found = try listed(source(), after: Data(), limit: 3)

        // Assert
        XCTAssertEqual(found.map(\.contentIdentifier), [
            "A/photo", "A/live_video", "A/edited_photo", "A/edited_video", "B/photo",
        ])
        XCTAssertEqual(found.map(\.groupId), ["A", "A", "A", "A", "B"])
        XCTAssertEqual(found.map(\.displayName), [
            "IMG_1.HEIC", "IMG_1.MOV", "IMG_1 (edited).heic", "IMG_1 (edited).MOV", "IMG_2.HEIC",
        ])
        XCTAssertEqual(Set(found.map(\.assetId)).count, 5)
    }

    func testOnlyTheAssetsChangedSinceTheStoredTokenAreListed() throws {
        // Arrange
        library.add("A", [(.photo, "a.heic")])
        library.add("B", [(.photo, "b.heic")])
        let photos = try source()
        let stored = try photos.currentToken()
        library.changes[Data("h1".utf8)] = ["B", "gone"]

        // Act
        let found = try listed(photos, after: stored, limit: 500)
        library.history = Data("h2".utf8)
        library.changes[Data("h2".utf8)] = []
        let again = try listed(photos, after: try photos.currentToken(), limit: 500)

        // Assert
        XCTAssertEqual(found.map(\.contentIdentifier), ["B/photo"])
        XCTAssertEqual(again, [])
    }

    func testAnExpiredTokenListsEverythingAndKeepsTheTokenOfAnOriginal() throws {
        // Arrange
        library.add("A", [(.photo, "a.heic"), (.editedPhoto, "FullSizeRender.heic")], modifiedMs: 2_000)
        let before = try listed(source(), after: Data(), limit: 500)
        library.add("A", [(.photo, "a.heic"), (.editedPhoto, "FullSizeRender.heic")], modifiedMs: 3_000)

        // Act: the library no longer knows the token.
        let after = try listed(source(), after: PhotoToken.history(Data("expired".utf8)).data, limit: 500)

        // Assert: only what can change has a new token.
        XCTAssertEqual(after.map(\.assetId), before.map(\.assetId))
        XCTAssertEqual(after[0].changeToken, before[0].changeToken)
        XCTAssertNotEqual(after[1].changeToken, before[1].changeToken)
    }

    func testEveryResourceOfAPhotoThatBecameVisibleCanBeOpened() throws {
        // Arrange: an id of an earlier run made the source index the library while "C" was not visible.
        library.add("A", [(.photo, "a.heic")])
        let photos = try source()
        XCTAssertThrowsError(try photos.openRead(assetId: PhotoKeys.assetId("C", .photo)))
        library.add("C", [(.photo, "c.heic"), (.liveVideo, "c.mov")])

        // Act
        _ = try photos.listVisibleIds(page: 0)

        // Assert: its video still waits from before, and the visible ids name only the still.
        XCTAssertNoThrow(try photos.openRead(assetId: PhotoKeys.assetId("C", .liveVideo)))
    }

    func testAPickedPhotoIsFoundByItsIdAndComesWithEveryResource() throws {
        // Arrange: limited access, one photo picked, then a Live Photo picked too.
        library.level = .limited
        library.add("A", [(.photo, "a.heic")])
        let photos = try source()
        let first = try photos.listVisibleIds(page: 0)
        library.add("C", [(.photo, "c.heic"), (.liveVideo, "c.mov")])

        // Act
        let second = try photos.listVisibleIds(page: 0)
        let described = try photos.describe(assetIds: second.filter { !first.contains($0) })

        // Assert
        XCTAssertEqual(try photos.accessLevel(), .limited)
        XCTAssertEqual(try photos.visibleCount(), 2)
        XCTAssertEqual(second.count, 2)
        XCTAssertEqual(try photos.listVisibleIds(page: 1), [])
        XCTAssertEqual(described.map(\.contentIdentifier), ["C/photo", "C/live_video"])
    }

    func testAnIdOfAnEarlierRunOpensTheSameResource() throws {
        // Arrange
        library.add("A", [(.photo, "a.heic"), (.liveVideo, "a.mov")])
        let id = try listed(source(), after: Data(), limit: 500)[1].assetId

        // Act: a new process has listed nothing.
        let opened = try source().openRead(assetId: id)
        let size = try opened.file.len()
        let bytes = try opened.file.readAt(offset: 6, len: 100)

        // Assert
        XCTAssertEqual(String(decoding: bytes, as: UTF8.self), "of A live_video")
        XCTAssertEqual(size, UInt64("bytes of A live_video".utf8.count))
        XCTAssertEqual(try opened.file.identity().mtimeNs, 1_000_000_000)
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: exports.path), [])
    }

    func testWhatCannotBeOpenedSaysWhy() throws {
        // Arrange
        library.add("A", [(.photo, "a.heic")])
        let photos = try source()
        let id = try listed(photos, after: Data(), limit: 500)[0].assetId
        func failure() -> AssetSourceError? {
            do {
                _ = try photos.openRead(assetId: id)
                return nil
            } catch {
                return error as? AssetSourceError
            }
        }

        // Act
        library.inCloud = ["A"]
        let inCloud = failure()
        library.level = .denied
        let denied = failure()
        library.level = .full
        library.assets = [:]
        let gone = failure()

        // Assert
        XCTAssertEqual(inCloud, .NeedsDownload)
        XCTAssertEqual(denied, .PermissionDenied)
        XCTAssertEqual(gone, .NotFound)
    }

    func testAnOriginalInICloudIsFetchedOnlyByARunThatMayDownload() throws {
        // Arrange
        library.add("A", [(.photo, "IMG_1.HEIC")])
        library.inCloud = ["A"]
        let photos = try source()
        let id = try listed(photos, after: Data(), limit: 500)[0].assetId

        // Act
        photos.setDownloadAllowed(true)
        let opened = try photos.openRead(assetId: id)
        photos.setDownloadAllowed(false)

        // Assert
        XCTAssertGreaterThan(try opened.file.len(), 0)
        XCTAssertThrowsError(try photos.openRead(assetId: id)) {
            XCTAssertEqual($0 as? AssetSourceError, .NeedsDownload)
        }
    }

    func testEveryPhotoKitAuthorizationHasOneAccessLevel() {
        let levels = [PHAuthorizationStatus.authorized, .limited, .denied, .restricted, .notDetermined]
            .map(PhotoKitLibrary.level)

        XCTAssertEqual(levels, [.full, .limited, .denied, .denied, .denied])
    }
}
