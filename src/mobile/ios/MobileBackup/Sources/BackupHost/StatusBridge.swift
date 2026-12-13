import Foundation
import MobileBackup

/// A command or a status read that failed, by the names of `status_channel.md`.
public struct ChannelFailure: Error, Equatable {
    public let code: String
    public var message: String?
    public var details: [String: String]?

    public init(_ code: String, message: String? = nil, details: [String: String]? = nil) {
        self.code = code
        self.message = message
        self.details = details
    }
}

/// What a command needs from the app's screen and its triggers.
public struct BridgeActions {
    var signIn: @MainActor (_ serverURL: String, _ deviceLabel: String) async throws -> Void
    var requestPhotoAccess: @MainActor () -> Void
    /// Asks the user first; `Declined` when the answer is no.
    var exportDiagnostics: @MainActor () async throws -> Void
    var signedIn: @MainActor () -> Void
    var settingsChanged: @MainActor () -> Void
}

/// The Swift half of `status_channel.md`, without Flutter: every event is a full snapshot read when it is sent. No
/// token, code or verifier is read here. The app target passes it to the two Flutter channels.
@MainActor
public final class StatusBridge {
    public typealias Sink = @MainActor (Result<[String: Any], ChannelFailure>) -> Void

    private let core: any BackupCoreProtocol
    private let sessions: any SessionStore
    private let settings: AppSettings
    private let suggestedLabel: String?
    private let actions: BridgeActions
    private var sink: Sink?
    private var server: (url: String, trust: ServerTrust)?
    private var running = false
    private var progress: Task<Void, Never>?

    init(
        core: any BackupCoreProtocol, sessions: any SessionStore, settings: AppSettings, suggestedLabel: String?,
        actions: BridgeActions
    ) {
        self.core = core
        self.sessions = sessions
        self.settings = settings
        self.suggestedLabel = suggestedLabel.flatMap { isValidDeviceLabel(label: $0) ? $0 : nil }
        self.actions = actions
    }

    public func listen(_ sink: @escaping Sink) {
        self.sink = sink
        publish()
    }

    public func stopListening() {
        sink = nil
    }

    public func publish() {
        guard let sink else { return }
        do {
            sink(.success(try snapshot()))
        } catch {
            sink(.failure(Self.failure(of: error)))
        }
    }

    /// The counts move all the time during a run and the core has no change callback, so a run publishes on a step.
    func setRunning(_ now: Bool) {
        running = now
        progress?.cancel()
        progress = nil
        publish()
        guard now else { return }
        progress = Task { [weak self] in
            while !Task.isCancelled {
                do {
                    try await Task.sleep(nanoseconds: 2_000_000_000)
                } catch {
                    return
                }
                self?.publish()
            }
        }
    }

    func snapshot() throws -> [String: Any] {
        let status = try core.status()
        let session = try sessions.load()
        let url = session?.serverUrl ?? server?.url
        let trust = session != nil ? status.serverTrust : server.flatMap { $0.url == url ? $0.trust : nil }
        return [
            "signed_in": session != nil,
            "server_url": url ?? NSNull(),
            "server_trust": trust.map(Self.wire) ?? NSNull(),
            "device_label": session?.deviceLabel ?? suggestedLabel ?? NSNull(),
            "running": running,
            "paused": status.paused.map(Self.wire) ?? NSNull(),
            "visible": Int64(status.visible),
            "visible_now": status.visibleNow.map { Int64($0) } ?? NSNull(),
            "uploaded": Int64(status.uploaded),
            "pending": Int64(status.pending),
            "needs_download": Int64(status.needsDownload),
            "needs_space": Int64(status.needsSpace),
            "skipped": [
                "gone": Int64(status.skipped.gone), "name": Int64(status.skipped.name),
                "size": Int64(status.skipped.size), "failed": Int64(status.skipped.failed),
            ],
            "last_error": status.lastError.map { ["message": $0.message, "correlation_id": $0.correlationId] }
                ?? NSNull(),
            "access_level": Self.wire(status.accessLevel),
            "location_redacted": status.locationRedacted,
            // iOS has no battery optimisation to be exempt from.
            "battery_exempt": true,
            "settings": settings.wire,
            "last_backup_at": status.lastBackupMs ?? NSNull(),
            "account_name": status.accountName ?? NSNull(),
            "storage": status.storage.map { ["used": Int64($0.used), "total": Int64($0.total)] } ?? NSNull(),
        ]
    }

    /// One command of the contract; the result is what Dart gets, nil for none.
    public func call(_ method: String, _ arguments: Any?) async throws -> Any? {
        do {
            return try await perform(method, arguments as? [String: Any] ?? [:])
        } catch {
            throw Self.failure(of: error)
        }
    }

    private func perform(_ method: String, _ arguments: [String: Any]) async throws -> Any? {
        switch method {
        case "setServer":
            guard let url = arguments["url"] as? String else { throw Self.invalid("url") }
            let check = try await core.setServer(url: url)
            server = (url, check.trust)
            publish()
            return ["trust": Self.wire(check.trust)]
        case "signIn":
            guard let label = arguments["device_label"] as? String, isValidDeviceLabel(label: label) else {
                throw Self.invalid("device_label")
            }
            guard let url = try server?.url ?? sessions.load()?.serverUrl else { throw Self.invalid("url") }
            try await actions.signIn(url, label)
            publish()
            actions.signedIn()
        case "signOut":
            try await core.signOut()
            publish()
        case "updateSettings":
            guard let unmetered = arguments["unmetered_only"] as? Bool else { throw Self.invalid("unmetered_only") }
            guard let charging = arguments["charging_only"] as? Bool else { throw Self.invalid("charging_only") }
            let icloud = arguments["icloud_download"] as? Bool ?? settings.icloudDownload
            settings.write(unmeteredOnly: unmetered, chargingOnly: charging, icloudDownload: icloud)
            actions.settingsChanged()
            publish()
            return settings.wire
        case "listAlbums":
            return ["albums": [[String: Any]]()]
        case "requestPhotoAccess":
            actions.requestPhotoAccess()
        case "exportDiagnostics":
            try await actions.exportDiagnostics()
        case "startLargeBackup":
            throw ChannelFailure("NotAllowed", details: ["reason": "NotSupported"])
        case "requestBatteryExemption":
            break
        default:
            throw ChannelFailure("NotImplemented")
        }
        return nil
    }

    private static func invalid(_ field: String) -> ChannelFailure {
        ChannelFailure("Invalid", details: ["field": field])
    }

    /// `quotaExceeded` is sent as `QuotaExceeded`, the variant name of the contract.
    private static func wire(_ reason: PauseReason) -> String {
        let name = String(describing: reason)
        return name.prefix(1).uppercased() + name.dropFirst()
    }

    private static func wire(_ level: AccessLevel) -> String {
        String(describing: level)
    }

    private static func wire(_ trust: ServerTrust) -> String {
        trust == .userAdded ? "user_added" : "system"
    }

    static func failure(of error: Error) -> ChannelFailure {
        switch error {
        case let failure as ChannelFailure:
            return failure
        case BackupError.UpgradeRequired(let message):
            return ChannelFailure("UpgradeRequired", message: message, details: ["message": message])
        case let error as BackupError:
            // The case names of the bindings are the contract's error names.
            return ChannelFailure(String(describing: error))
        case is SessionStoreError:
            return ChannelFailure("SessionStoreUnavailable")
        case BrowserSignInError.cancelled:
            return ChannelFailure("Cancelled")
        case BrowserSignInError.unexpectedReturn:
            return ChannelFailure("InvalidCode")
        case BrowserSignInError.browserUnavailable:
            return ChannelFailure("NotAllowed", details: ["reason": "NoBrowser"])
        default:
            // The cause stays in the device log; Dart gets no text.
            backupLog.error("unexpected failure on the status channel: \(String(describing: error))")
            return ChannelFailure("Unexpected")
        }
    }
}
