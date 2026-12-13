import Foundation
import MobileBackup
import os

/// The `AssetSource` of the iPhone (`backup_core.md`, 18 §2): every resource of a photo is one asset of the core, so
/// an edited photo and a Live Photo become separate files linked by `group_id`.
public final class PhotoAssetSource: ForeignAssetSource, @unchecked Sendable {
    private static let idPage = 1_000

    private let library: PhotoLibrary
    private let exports: URL
    private let log = Logger(subsystem: "org.sunnycloud.backup", category: "photos")
    private let lock = NSLock()
    /// The assets of the listing that is being paged through, in listing order.
    private var listing: [String]?
    /// The visible assets of the visible-id diff that is being paged through.
    private var visible: [LibraryIdentifier]?
    private var index: [Int64: (identifier: String, role: ResourceRole)] = [:]
    private var indexedLibrary = false
    private var download = false

    /// `exports` holds a resource only while it is being opened; what a crash left there is removed.
    public init(library: PhotoLibrary, exports: URL) throws {
        self.library = library
        self.exports = exports
        if FileManager.default.fileExists(atPath: exports.path) {
            try FileManager.default.removeItem(at: exports)
        }
        try FileManager.default.createDirectory(at: exports, withIntermediateDirectories: true)
    }

    /// Whether the run that starts now may fetch originals from iCloud (`ICloudDownload`).
    public func setDownloadAllowed(_ allowed: Bool) {
        lock.withLock { download = allowed }
    }

    public func accessLevel() throws -> AccessLevel {
        library.access()
    }

    public func currentToken() throws -> ChangeToken {
        try answer("current_token") { PhotoToken.history(try library.currentToken()).data }
    }

    public func assetsAfter(token: ChangeToken, limit: UInt32) throws -> [AssetDescriptor] {
        try answer("assets_after") {
            var after: (identifier: String, order: Int)?
            var assets: [String]
            switch PhotoToken(token) {
            case .resource(_, let identifier, let role):
                after = (identifier, role.order)
                assets = try lock.withLock { try listing ?? everyIdentifier() }
            case .history(let archived):
                assets = try library.changed(since: archived)?.sorted() ?? everyIdentifier()
            case nil:
                assets = try everyIdentifier()
            }
            lock.withLock { listing = assets }
            var found: [AssetDescriptor] = []
            for identifier in assets where after == nil || identifier >= after!.identifier {
                guard let asset = try library.asset(identifier) else { continue }
                for resource in asset.resources.sorted(by: { $0.role.order < $1.role.order }) {
                    if let after, (identifier, resource.role.order) <= (after.identifier, after.order) { continue }
                    if found.count == Int(limit) { return found }
                    found.append(descriptor(asset, resource))
                }
            }
            return found
        }
    }

    public func visibleCount() throws -> UInt64 {
        try answer("visible_count") { UInt64(try library.identifiers().count) }
    }

    /// One id per asset, that of the resource it always has: enough to find an asset that became visible, and cheap.
    public func listVisibleIds(page: UInt32) throws -> [Int64] {
        try answer("list_visible_ids") {
            let assets = try lock.withLock {
                if page == 0 || visible == nil {
                    visible = try library.identifiers().sorted { $0.identifier < $1.identifier }
                }
                return visible!
            }
            let start = Int(page) * Self.idPage
            guard start < assets.count else { return [] }
            return assets[start..<min(start + Self.idPage, assets.count)].map { asset in
                // Every resource, not only the one listed: a pending one is opened by its id.
                lock.withLock { remember(asset.identifier) }
                return PhotoKeys.assetId(asset.identifier, asset.primaryRole)
            }
        }
    }

    /// The id of a primary resource answers with every resource of its asset, so a newly picked Live Photo comes whole.
    public func describe(assetIds: [Int64]) throws -> [AssetDescriptor] {
        try answer("describe") {
            var found: [AssetDescriptor] = []
            for id in assetIds {
                guard let entry = try resolve(id), let asset = try library.asset(entry.identifier) else { continue }
                let primary = entry.role == .photo || entry.role == .video
                found += asset.resources
                    .filter { primary || $0.role == entry.role }
                    .map { descriptor(asset, $0) }
            }
            return found
        }
    }

    public func openRead(assetId: Int64) throws -> ForeignOpened {
        guard library.access() != .denied else { throw AssetSourceError.PermissionDenied }
        do {
            guard let entry = try resolve(assetId), let asset = try library.asset(entry.identifier),
                asset.resources.contains(where: { $0.role == entry.role })
            else { throw LibraryError.gone }
            let destination = exports.appendingPathComponent(UUID().uuidString)
            defer {
                // Gone already when the export was opened.
                if FileManager.default.fileExists(atPath: destination.path) {
                    remove(destination)
                }
            }
            try library.export(entry.identifier, entry.role, to: destination, download: lock.withLock { download })
            let file = try ExportedFile(taking: destination, mtimeMs: stamp(asset, entry.role) ?? asset.createdMs)
            return ForeignOpened(file: file, locationRedacted: false)
        } catch LibraryError.gone {
            throw AssetSourceError.NotFound
        } catch LibraryError.needsDownload {
            throw AssetSourceError.NeedsDownload
        } catch LibraryError.noSpace {
            throw AssetSourceError.NoSpace
        } catch {
            log.error("open_read failed: \(String(describing: type(of: error)), privacy: .public)")
            throw AssetSourceError.Failed
        }
    }

    private func remove(_ file: URL) {
        do {
            try FileManager.default.removeItem(at: file)
        } catch {
            log.error("an export could not be removed: \((error as NSError).code, privacy: .public)")
        }
    }

    private func everyIdentifier() throws -> [String] {
        try library.identifiers().map(\.identifier).sorted()
    }

    /// The modification time of what can change; `nil` for an original, which never does.
    private func stamp(_ asset: LibraryAsset, _ role: ResourceRole) -> Int64? {
        role.isEdited ? asset.modifiedMs : nil
    }

    private func descriptor(_ asset: LibraryAsset, _ resource: LibraryResource) -> AssetDescriptor {
        let id = PhotoKeys.assetId(asset.identifier, resource.role)
        lock.withLock { index[id] = (asset.identifier, resource.role) }
        return AssetDescriptor(
            assetId: id,
            changeToken: PhotoToken.resource(
                stamp: stamp(asset, resource.role) ?? 0, identifier: asset.identifier, role: resource.role
            ).data,
            displayName: name(asset, resource),
            mime: resource.mime,
            // PhotoKit has no public size before the export, and the core takes the size from the opened file.
            size: 0,
            dateTaken: asset.createdMs,
            relativePath: "",
            groupId: asset.identifier,
            contentIdentifier: PhotoKeys.contentIdentifier(asset.identifier, resource.role)
        )
    }

    /// PhotoKit calls every edited render `FullSizeRender`, so it takes the name of its original (D40).
    private func name(_ asset: LibraryAsset, _ resource: LibraryResource) -> String {
        guard resource.role.isEdited else { return resource.fileName }
        let original = asset.resources.first { $0.role == .photo || $0.role == .video }?.fileName ?? resource.fileName
        let stem = (original as NSString).deletingPathExtension
        let suffix = (resource.fileName as NSString).pathExtension
        return suffix.isEmpty ? "\(stem) (edited)" : "\(stem) (edited).\(suffix)"
    }

    /// An id of an earlier run is not in the index: it is then built once from the whole library. Everything listed
    /// later is indexed as it is listed, so an id that is still unknown is gone.
    private func resolve(_ id: Int64) throws -> (identifier: String, role: ResourceRole)? {
        let (known, complete) = lock.withLock { (index[id], indexedLibrary) }
        if known != nil || complete { return known }
        let assets = try library.identifiers()
        return lock.withLock {
            for asset in assets { remember(asset.identifier) }
            indexedLibrary = true
            return index[id]
        }
    }

    /// Under `lock`.
    private func remember(_ identifier: String) {
        for role in ResourceRole.allCases {
            index[PhotoKeys.assetId(identifier, role)] = (identifier, role)
        }
    }

    /// The core only learns that there is no answer, so the kind of failure is logged here.
    private func answer<T>(_ call: StaticString, _ read: () throws -> T) throws -> T {
        do {
            return try read()
        } catch {
            log.error("\(String(describing: call), privacy: .public) failed: \(String(describing: type(of: error)), privacy: .public)")
            throw AssetSourceError.Failed
        }
    }
}
