import Foundation

/// The user settings of the iPhone app. There is no album choice: the whole library is backed up.
public struct AppSettings: @unchecked Sendable {
    private static let unmeteredKey = "unmetered_only"
    private static let chargingKey = "charging_only"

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

    func write(unmeteredOnly: Bool, chargingOnly: Bool) {
        defaults.set(unmeteredOnly, forKey: Self.unmeteredKey)
        defaults.set(chargingOnly, forKey: Self.chargingKey)
    }

    var wire: [String: Any] {
        [Self.unmeteredKey: unmeteredOnly, Self.chargingKey: chargingOnly, "buckets": NSNull()]
    }
}
