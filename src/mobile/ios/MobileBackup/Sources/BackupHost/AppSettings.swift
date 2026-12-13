import Foundation

/// The user settings of the iPhone app. There is no album choice: the whole library is backed up.
public struct AppSettings: @unchecked Sendable {
    private static let unmeteredKey = "unmetered_only"
    private static let chargingKey = "charging_only"
    private static let icloudKey = "icloud_download"

    private let defaults: UserDefaults

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
    }

    public var unmeteredOnly: Bool {
        defaults.object(forKey: Self.unmeteredKey) as? Bool ?? true
    }

    public var chargingOnly: Bool {
        defaults.bool(forKey: Self.chargingKey)
    }

    /// Originals that are only in iCloud are downloaded to be backed up; off unless the user turns it on.
    public var icloudDownload: Bool {
        defaults.bool(forKey: Self.icloudKey)
    }

    func write(unmeteredOnly: Bool, chargingOnly: Bool, icloudDownload: Bool) {
        defaults.set(unmeteredOnly, forKey: Self.unmeteredKey)
        defaults.set(chargingOnly, forKey: Self.chargingKey)
        defaults.set(icloudDownload, forKey: Self.icloudKey)
    }

    var wire: [String: Any] {
        [
            Self.unmeteredKey: unmeteredOnly, Self.chargingKey: chargingOnly, Self.icloudKey: icloudDownload,
            "buckets": NSNull(),
        ]
    }
}
