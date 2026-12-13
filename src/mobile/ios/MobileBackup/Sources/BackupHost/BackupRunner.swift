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
    /// False while the settings hold runs back ("only while charging").
    private let allowed: @Sendable () async -> Bool
    private let running: @Sendable (Bool) async -> Void
    /// Calls of `run` that have not returned. Counted before the first wait, so that a request made meanwhile is kept.
    private var calls = 0
    private var announced = false
    private var waiting: Trigger?

    public init(
        core: any BackupCoreProtocol, source: any ForeignAssetSource,
        network: @escaping @Sendable () async -> NetworkPolicy,
        allowed: @escaping @Sendable () async -> Bool = { true },
        running: @escaping @Sendable (Bool) async -> Void = { _ in }
    ) {
        self.core = core
        self.source = source
        self.network = network
        self.allowed = allowed
        self.running = running
    }

    /// One call of `run_backup`; nil when the settings hold it back. While another run goes on the core answers
    /// `Skipped(AlreadyRunning)`.
    @discardableResult
    public func run(_ trigger: Trigger) async throws -> BackupOutcome? {
        calls += 1
        let result: Result<BackupOutcome?, Error>
        if await allowed() {
            if !announced {
                announced = true
                await running(true)
            }
            do {
                let context = RunContext(trigger: trigger, deadline: nil, networkPolicy: await network())
                result = .success(try await core.runBackup(ctx: context, source: source))
            } catch {
                result = .failure(error)
            }
        } else {
            result = .success(nil)
        }
        calls -= 1
        if calls == 0 {
            if announced {
                announced = false
                await running(false)
            }
            if let next = waiting {
                waiting = nil
                Task { await self.ask(next) }
            }
        }
        return try result.get()
    }

    /// The network or the charger changed. A run that the settings would not start now ends `Partial`, and the next
    /// trigger goes on: the core asks about the network only when a run starts.
    public func recheck() async {
        guard calls > 0 else { return }
        let policy = await network()
        let allowedNow = await allowed()
        if !allowedNow || (policy.wifiOnly && policy.network == .metered) {
            core.cancel()
        }
    }

    /// App open and a change of the photo library: a run now, or right after the one that goes on, so that a photo
    /// taken during a run does not wait for the next trigger. A catch-up is never replaced by a lesser request.
    public func ask(_ trigger: Trigger) async {
        guard calls == 0 else {
            if waiting != .catchUp { waiting = trigger }
            return
        }
        do {
            guard let outcome = try await run(trigger) else { return }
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
