import CryptoKit
import Foundation

/// The ids and tokens the Rust core stores for a PhotoKit resource.
enum PhotoKeys {
    static func contentIdentifier(_ identifier: String, _ role: ResourceRole) -> String {
        "\(identifier)/\(role.rawValue)"
    }

    /// 63 bits of a hash of the content identifier: the same after a reinstall, with nothing stored on the phone.
    static func assetId(_ identifier: String, _ role: ResourceRole) -> Int64 {
        let digest = SHA256.hash(data: Data(contentIdentifier(identifier, role).utf8))
        let bits = digest.prefix(8).reduce(UInt64(0)) { $0 << 8 | UInt64($1) }
        return Int64(bits & UInt64(Int64.max))
    }
}

/// A change token as the core keeps it: either a point in the library's history, or one listed resource. The second
/// form is what tells the core that a resource changed, so it moves only when the bytes may have: an original never
/// changes, an edited render changes with the asset. It also says where the listing of this run goes on.
enum PhotoToken: Equatable {
    case history(Data)
    case resource(stamp: Int64, identifier: String, role: ResourceRole)

    var data: Data {
        switch self {
        case .history(let archived):
            return Data([1]) + archived
        case .resource(let stamp, let identifier, let role):
            let stampBytes = withUnsafeBytes(of: stamp.bigEndian) { Data($0) }
            return Data([2]) + stampBytes + Data("\(identifier)\n\(role.rawValue)".utf8)
        }
    }

    /// `nil` for the empty token and for bytes this version does not know: the listing starts over.
    init?(_ data: Data) {
        let bytes = Data(data)
        switch bytes.first {
        case 1:
            self = .history(bytes.dropFirst())
        case 2 where bytes.count > 9:
            let stamp = bytes[1..<9].reduce(Int64(0)) { $0 << 8 | Int64($1) }
            let parts = String(decoding: bytes[9...], as: UTF8.self).split(separator: "\n", maxSplits: 1)
            guard parts.count == 2, let role = ResourceRole(rawValue: String(parts[1])) else { return nil }
            self = .resource(stamp: stamp, identifier: String(parts[0]), role: role)
        default:
            return nil
        }
    }
}
