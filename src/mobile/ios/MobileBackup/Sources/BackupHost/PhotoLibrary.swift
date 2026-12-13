import Foundation
import MobileBackup

/// What the photo library of the phone holds, as `PhotoAssetSource` needs it. `PhotoKitLibrary` is the real one.
public protocol PhotoLibrary: Sendable {
    func access() -> AccessLevel
    /// The library's current change token, archived. Opaque to everyone but the library.
    func currentToken() throws -> Data
    /// The assets inserted or changed since `token`; `nil` when the library can no longer tell (expired token).
    func changed(since token: Data) throws -> [String]?
    /// Every asset the app may see.
    func identifiers() throws -> [LibraryIdentifier]
    /// `nil` when the asset is gone or no longer shared with the app.
    func asset(_ identifier: String) throws -> LibraryAsset?
    /// Writes the bytes of one resource to `destination`, fetching an original that is only in iCloud when `download`
    /// is true; otherwise such a resource is `needsDownload`.
    func export(_ identifier: String, _ role: ResourceRole, to destination: URL, download: Bool) throws
}

/// Which part of a photo a resource is (`backup_core.md`: the role in `content_identifier`). The order is the order
/// the resources of one asset are listed in; the raw values are stored on the server and never change.
public enum ResourceRole: String, CaseIterable, Sendable {
    case photo
    case video
    case liveVideo = "live_video"
    case alternatePhoto = "alternate_photo"
    case editedPhoto = "edited_photo"
    case editedVideo = "edited_video"

    var order: Int { Self.allCases.firstIndex(of: self)! }
    var isEdited: Bool { self == .editedPhoto || self == .editedVideo }
}

public struct LibraryIdentifier: Sendable, Equatable {
    public var identifier: String
    public var isVideo: Bool

    public init(identifier: String, isVideo: Bool) {
        self.identifier = identifier
        self.isVideo = isVideo
    }

    /// The resource every asset has.
    var primaryRole: ResourceRole { isVideo ? .video : .photo }
}

public struct LibraryResource: Sendable, Equatable {
    public var role: ResourceRole
    public var fileName: String
    public var mime: String

    public init(role: ResourceRole, fileName: String, mime: String) {
        self.role = role
        self.fileName = fileName
        self.mime = mime
    }
}

public struct LibraryAsset: Sendable, Equatable {
    public var identifier: String
    public var createdMs: Int64
    public var modifiedMs: Int64
    public var resources: [LibraryResource]

    public init(identifier: String, createdMs: Int64, modifiedMs: Int64, resources: [LibraryResource]) {
        self.identifier = identifier
        self.createdMs = createdMs
        self.modifiedMs = modifiedMs
        self.resources = resources
    }
}

/// Why a resource could not be read.
public enum LibraryError: Error, Equatable {
    case gone
    /// The original is in iCloud only, or its download lost the network.
    case needsDownload
    /// The iPhone has no room for the exported copy.
    case noSpace
}
