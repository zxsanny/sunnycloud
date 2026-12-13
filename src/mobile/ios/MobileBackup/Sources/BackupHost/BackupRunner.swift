import Foundation
import MobileBackup
import Network
import os

let backupLog = Logger(subsystem: "com.zxsanny.drive", category: "backup")

/// The one caller of `run_backup` on the iPhone (AC-52). A background window calls `run`, the open app calls `ask`.
public actor BackupRunner {
    private let core: any BackupCoreProtocol
    private let source: any ForeignAssetSource
    private let network: @Sendable () async -> NetworkPolicy
    /// Calls of `run_backup` that have not returned.
    private var calls = 0
    private var waiting: Trigger?

    public init(
        core: any BackupCoreProtocol, source: any ForeignAssetSource,
        network: @escaping @Sendable () async -> NetworkPolicy
    ) {
        self.core = core
        self.source = source
        self.network = network
    }

    /// One call of `run_backup`. While another run goes on the core answers `Skipped(AlreadyRunning)`.
    public func run(_ trigger: Trigger) async throws -> BackupOutcome {
        calls += 1
        defer {
            calls -= 1
            if calls == 0, let next = waiting {
                waiting = nil
                Task { await self.ask(next) }
            }
        }
        let context = RunContext(trigger: trigger, deadline: nil, networkPolicy: await network())
        return try await core.runBackup(ctx: context, source: source)
    }

    /// App open and a change of the photo library: a run now, or right after the one that goes on, so that a photo
    /// taken during a run does not wait for the next trigger. A catch-up is never replaced by a lesser request.
    public func ask(_ trigger: Trigger) async {
        guard calls == 0 else {
            if waiting != .catchUp { waiting = trigger }
            return
        }
        do {
            let outcome = try await run(trigger)
            backupLog.info("the backup ended: \(String(describing: outcome), privacy: .public)")
        } catch {
            backupLog.warning("the backup ended: \(String(describing: error), privacy: .public)")
        }
    }

    /// Ends the run in progress `Partial`; the next one goes on from the checkpoint.
    public nonisolated func cancel() {
        core.cancel()
    }
}

/// What the phone is connected by now. Low Data Mode counts as metered.
public func currentNetworkState() async -> NetworkState {
    let monitor = NWPathMonitor()
    defer { monitor.cancel() }
    return await withCheckedContinuation { continuation in
        monitor.pathUpdateHandler = { path in
            monitor.pathUpdateHandler = nil
            let metered = path.isExpensive || path.isConstrained
            continuation.resume(returning: path.status != .satisfied ? .offline : metered ? .metered : .unmetered)
        }
        monitor.start(queue: DispatchQueue(label: "com.zxsanny.drive.network"))
    }
}
