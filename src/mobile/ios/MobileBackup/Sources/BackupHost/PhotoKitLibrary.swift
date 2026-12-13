import Foundation
import MobileBackup
import Photos
import UniformTypeIdentifiers

/// The phone's photo library. Only the device can check it: its callers are tested over a fake `PhotoLibrary`.
public struct PhotoKitLibrary: PhotoLibrary {
    public init() {}

    public func access() -> AccessLevel {
        Self.level(PHPhotoLibrary.authorizationStatus(for: .readWrite))
    }

    static func level(_ status: PHAuthorizationStatus) -> AccessLevel {
        switch status {
        case .authorized: return .full
        case .limited: return .limited
        default: return .denied
        }
    }

    public func currentToken() throws -> Data {
        try NSKeyedArchiver.archivedData(
            withRootObject: PHPhotoLibrary.shared().currentChangeToken, requiringSecureCoding: true
        )
    }

    public func changed(since token: Data) throws -> [String]? {
        guard
            let since = try NSKeyedUnarchiver.unarchivedObject(ofClass: PHPersistentChangeToken.self, from: token)
        else { return nil }
        do {
            var found = Set<String>()
            for change in try PHPhotoLibrary.shared().fetchPersistentChanges(since: since) {
                let details = try change.changeDetails(for: .asset)
                found.formUnion(details.insertedLocalIdentifiers)
                found.formUnion(details.updatedLocalIdentifiers)
            }
            return Array(found)
        } catch let error as PHPhotosError where error.code == .persistentChangeTokenExpired
            || error.code == .persistentChangeDetailsUnavailable
        {
            return nil
        }
    }

    public func identifiers() throws -> [LibraryIdentifier] {
        let found = PHAsset.fetchAssets(with: Self.photosAndVideos())
        var identifiers: [LibraryIdentifier] = []
        identifiers.reserveCapacity(found.count)
        found.enumerateObjects { asset, _, _ in
            identifiers.append(LibraryIdentifier(identifier: asset.localIdentifier, isVideo: asset.mediaType == .video))
        }
        return identifiers
    }

    public func asset(_ identifier: String) throws -> LibraryAsset? {
        guard let asset = Self.fetch(identifier) else { return nil }
        let created = Self.milliseconds(asset.creationDate)
        return LibraryAsset(
            identifier: identifier,
            createdMs: created,
            modifiedMs: asset.modificationDate.map { Self.milliseconds($0) } ?? created,
            resources: PHAssetResource.assetResources(for: asset).compactMap { resource in
                Self.role(resource.type, isVideo: asset.mediaType == .video).map { role in
                    LibraryResource(
                        role: role,
                        fileName: resource.originalFilename,
                        mime: UTType(resource.uniformTypeIdentifier)?.preferredMIMEType ?? "application/octet-stream"
                    )
                }
            }
        )
    }

    /// Waits for PhotoKit: the core calls from its own thread and reads the file at once.
    public func export(_ identifier: String, _ role: ResourceRole, to destination: URL, download: Bool) throws {
        guard let asset = Self.fetch(identifier),
            let resource = PHAssetResource.assetResources(for: asset).first(where: {
                Self.role($0.type, isVideo: asset.mediaType == .video) == role
            })
        else { throw LibraryError.gone }
        let options = PHAssetResourceRequestOptions()
        options.isNetworkAccessAllowed = download
        let done = DispatchSemaphore(value: 0)
        let result = ExportResult()
        PHAssetResourceManager.default().writeData(for: resource, toFile: destination, options: options) { error in
            result.error = error
            done.signal()
        }
        done.wait()
        if let error = result.error { throw Self.exportFailure(error) }
    }

    /// A lost network and a full phone pass, so the resource waits for them (D43). PhotoKit may hand either on as the
    /// underlying error of one of its own. Anything else is returned as it is: that resource has failed.
    static func exportFailure(_ error: Error) -> Error {
        var next: NSError? = error as NSError
        while let cause = next {
            switch (cause.domain, cause.code) {
            case (PHPhotosErrorDomain, PHPhotosError.Code.networkAccessRequired.rawValue),
                (PHPhotosErrorDomain, PHPhotosError.Code.networkError.rawValue),
                (NSURLErrorDomain, _):
                return LibraryError.needsDownload
            case (PHPhotosErrorDomain, PHPhotosError.Code.notEnoughSpace.rawValue),
                (NSCocoaErrorDomain, NSFileWriteOutOfSpaceError),
                (NSPOSIXErrorDomain, Int(ENOSPC)):
                return LibraryError.noSpace
            default:
                next = cause.userInfo[NSUnderlyingErrorKey] as? NSError
            }
        }
        return error
    }

    /// Edit data (adjustments and their base files) is not backed up: it is no photo.
    static func role(_ type: PHAssetResourceType, isVideo: Bool) -> ResourceRole? {
        switch type {
        case .photo: return isVideo ? nil : .photo
        case .video: return isVideo ? .video : nil
        case .pairedVideo: return .liveVideo
        case .alternatePhoto: return .alternatePhoto
        case .fullSizePhoto: return isVideo ? nil : .editedPhoto
        case .fullSizeVideo, .fullSizePairedVideo: return .editedVideo
        default: return nil
        }
    }

    /// Every frame of a burst and every hidden photo (D44): PhotoKit leaves both out unless asked, and each is a photo
    /// of its own that a phone's owner can delete. iOS still withholds hidden ones while the Hidden album is locked.
    static func everyAsset() -> PHFetchOptions {
        let options = PHFetchOptions()
        options.includeHiddenAssets = true
        options.includeAllBurstAssets = true
        return options
    }

    static func photosAndVideos() -> PHFetchOptions {
        let options = everyAsset()
        options.predicate = NSPredicate(
            format: "mediaType == %d OR mediaType == %d",
            PHAssetMediaType.image.rawValue, PHAssetMediaType.video.rawValue
        )
        return options
    }

    private static func fetch(_ identifier: String) -> PHAsset? {
        PHAsset.fetchAssets(withLocalIdentifiers: [identifier], options: everyAsset()).firstObject
    }

    private static func milliseconds(_ date: Date?) -> Int64 {
        date.map { Int64($0.timeIntervalSince1970 * 1_000) } ?? 0
    }
}

/// The completion handler's error, read after the semaphore says it has run.
private final class ExportResult: @unchecked Sendable {
    var error: Error?
}
