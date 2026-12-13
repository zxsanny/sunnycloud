import BackgroundTasks
import Foundation
import MobileBackup

/// The part of a `BGTask` the backup needs.
public protocol BackgroundWindow: AnyObject {
    var expirationHandler: (() -> Void)? { get set }
    func setTaskCompleted(success: Bool)
}

extension BGTask: BackgroundWindow {}

/// The two background tasks; the app lists both identifiers under `BGTaskSchedulerPermittedIdentifiers`.
public enum BackgroundKind: String, CaseIterable, Sendable {
    /// A window of about 30 s: only what is new.
    case refresh = "com.zxsanny.drive.refresh"
    /// Minutes, while the phone rests: the whole library is compared.
    case processing = "com.zxsanny.drive.processing"

    var trigger: Trigger {
        switch self {
        case .refresh: return .mediaChange
        case .processing: return .catchUp
        }
    }
}

/// RESTRICT-27: when the background runs really arrived, for the test report. Nothing is decided by it.
public struct BackgroundArrivals: Sendable {
    let file: URL

    public init(file: URL) {
        self.file = file
    }

    func record(_ arrived: Date, _ kind: BackgroundKind, _ outcome: String) {
        let line = Data("\(ISO8601DateFormatter().string(from: arrived))\t\(kind.rawValue)\t\(outcome)\n".utf8)
        do {
            if FileManager.default.fileExists(atPath: file.path) {
                let handle = try FileHandle(forWritingTo: file)
                defer { try? handle.close() }
                try handle.seekToEnd()
                try handle.write(contentsOf: line)
            } else {
                try line.write(to: file)
            }
        } catch {
            backupLog.warning("the arrival was not recorded: \(String(describing: error), privacy: .public)")
        }
    }
}

/// The background half of the triggers (18 section 2). iOS decides when, and whether, a window comes.
public struct BackgroundBackup: Sendable {
    private let runner: BackupRunner
    private let arrivals: BackgroundArrivals
    private let chargingOnly: @Sendable () -> Bool

    public init(runner: BackupRunner, arrivals: BackgroundArrivals, chargingOnly: @escaping @Sendable () -> Bool) {
        self.runner = runner
        self.arrivals = arrivals
        self.chargingOnly = chargingOnly
    }

    /// Must be called before the app has finished launching, as iOS demands.
    public func register() {
        for kind in BackgroundKind.allCases {
            BGTaskScheduler.shared.register(forTaskWithIdentifier: kind.rawValue, using: nil) { task in
                // iOS gives one window for one request, so the next one is asked for at once.
                submit(kind)
                handle(task, kind: kind)
            }
        }
    }

    /// Asks iOS for a window; a second request of one kind replaces the first.
    public func submit(_ kind: BackgroundKind) {
        let request: BGTaskRequest
        switch kind {
        case .refresh:
            request = BGAppRefreshTaskRequest(identifier: kind.rawValue)
            request.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        case .processing:
            let processing = BGProcessingTaskRequest(identifier: kind.rawValue)
            processing.requiresNetworkConnectivity = true
            processing.requiresExternalPower = chargingOnly()
            request = processing
        }
        do {
            try BGTaskScheduler.shared.submit(request)
        } catch {
            backupLog.warning("no background window asked for: \(String(describing: error), privacy: .public)")
        }
    }

    /// One window from its start to `setTaskCompleted`: the run, and `cancel()` when iOS takes the window back.
    @discardableResult
    func handle(_ window: any BackgroundWindow, kind: BackgroundKind) -> Task<Void, Never> {
        let expired = Expired()
        window.expirationHandler = { [runner] in
            expired.set()
            runner.cancel()
        }
        return Task {
            let arrived = Date()
            var result = "expired before it ran"
            var success = false
            // The core forgets a cancel that came before the run started.
            if !expired.isSet {
                do {
                    if let outcome = try await runner.run(kind.trigger) {
                        result = String(describing: outcome)
                        success = outcome == .completed || outcome == .skipped(.alreadyRunning)
                    } else {
                        result = "held back by the settings"
                        success = true
                    }
                } catch {
                    result = String(describing: error)
                }
            }
            arrivals.record(arrived, kind, result)
            window.setTaskCompleted(success: success)
        }
    }
}

private final class Expired: @unchecked Sendable {
    private let lock = NSLock()
    private var value = false

    var isSet: Bool {
        lock.withLock { value }
    }

    func set() {
        lock.withLock { value = true }
    }
}
