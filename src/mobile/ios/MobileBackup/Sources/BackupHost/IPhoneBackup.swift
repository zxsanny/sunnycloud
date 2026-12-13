import Foundation
import MobileBackup
import Photos
import PhotosUI
import UIKit

/// The one `BackupCore` of the app and everything that starts its runs. The app target only owns this object and
/// hands its `bridge` to Flutter.
@MainActor
public final class IPhoneBackup {
    public private(set) var bridge: StatusBridge!
    private let core: BackupCore
    private let settings = AppSettings()
    private let logs: URL
    private let screen: () -> UIViewController?
    private var runner: BackupRunner!
    private var background: BackgroundBackup!
    private var watcher: PhotoLibraryWatcher?
    private var observers: [NSObjectProtocol] = []

    /// `screen` is the view controller on which system sheets open.
    public init(screen: @escaping () -> UIViewController?) throws {
        self.screen = screen
        let support = try Self.directory("backup")
        logs = try Self.directory("logs")
        do {
            try initLogging(dir: logs.path)
        } catch {
            backupLog.warning("no log file: \(String(describing: error), privacy: .public)")
        }
        let sessions = KeychainSessionStore()
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.0.0"
        core = BackupCore(directory: support.path, clientVersion: version, sessions: sessions, trust: SystemTrustStore())
        let photos = try PhotoAssetSource(
            library: PhotoKitLibrary(),
            exports: FileManager.default.temporaryDirectory.appendingPathComponent("backup-exports"))
        UIDevice.current.isBatteryMonitoringEnabled = true
        let settings = self.settings
        runner = BackupRunner(
            core: core, source: photos,
            network: { NetworkPolicy(wifiOnly: settings.unmeteredOnly, network: await currentNetworkState()) },
            allowed: {
                let unplugged = await MainActor.run { UIDevice.current.batteryState == .unplugged }
                return !(settings.chargingOnly && unplugged)
            },
            running: { [weak self] now in
                if now {
                    let charging = await MainActor.run {
                        [.charging, .full].contains(UIDevice.current.batteryState)
                    }
                    photos.setDownloadAllowed(
                        ICloudDownload.allowed(
                            optIn: settings.icloudDownload, network: await currentNetworkState(), charging: charging))
                }
                await self?.bridge.setRunning(now)
            })
        background = BackgroundBackup(
            runner: runner, arrivals: BackgroundArrivals(file: support.appendingPathComponent("arrivals.tsv")),
            chargingOnly: { settings.chargingOnly })
        bridge = StatusBridge(
            core: core, sessions: sessions, settings: settings, suggestedLabel: UIDevice.current.model,
            actions: BridgeActions(
                signIn: { [weak self] url, label in try await self?.signIn(url, label) },
                requestPhotoAccess: { [weak self] in self?.requestPhotoAccess() },
                exportDiagnostics: { [weak self] in try await self?.exportDiagnostics() },
                signedIn: { [weak self] in self?.ask(.appOpen) },
                settingsChanged: { [weak self] in self?.restart() }))
    }

    /// Before the app has finished launching, as iOS demands for background tasks.
    public func launched() {
        background.register()
        observe(UIApplication.didBecomeActiveNotification) { $0.cameToFront() }
        observe(UIApplication.didEnterBackgroundNotification) { $0.wentToBackground() }
        // Plugged in: a run the settings held back can start.
        observe(UIDevice.batteryStateDidChangeNotification) { $0.ask(.appOpen) }
    }

    private func observe(_ name: Notification.Name, _ act: @escaping @MainActor (IPhoneBackup) -> Void) {
        observers.append(
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated {
                    if let self { act(self) }
                }
            })
    }

    private func cameToFront() {
        watch()
        ask(.appOpen)
        bridge.publish()
    }

    private func wentToBackground() {
        for kind in BackgroundKind.allCases {
            background.submit(kind)
        }
    }

    private func ask(_ trigger: Trigger) {
        let runner = self.runner!
        Task { await runner.ask(trigger) }
    }

    /// A run under the old settings ends and one under the new ones starts.
    private func restart() {
        runner.cancel()
        ask(.appOpen)
    }

    /// Only once the user has allowed access: watching earlier would open the system's question by itself.
    private func watch() {
        let status = PHPhotoLibrary.authorizationStatus(for: .readWrite)
        guard watcher == nil, status == .authorized || status == .limited else { return }
        watcher = PhotoLibraryWatcher { [weak self] in
            Task { @MainActor in self?.ask(.mediaChange) }
        }
    }

    private func signIn(_ url: String, _ label: String) async throws {
        guard let window = screen()?.view.window else { throw BrowserSignInError.browserUnavailable }
        try await BrowserSignIn(core: core, browser: SystemBrowser(anchor: window))
            .signIn(serverURL: url, deviceLabel: label)
    }

    private func requestPhotoAccess() {
        Task {
            switch PHPhotoLibrary.authorizationStatus(for: .readWrite) {
            case .notDetermined:
                _ = await PHPhotoLibrary.requestAuthorization(for: .readWrite)
            case .limited:
                if let screen = screen() {
                    _ = await PHPhotoLibrary.shared().presentLimitedLibraryPicker(from: screen)
                }
            default:
                if let settings = URL(string: UIApplication.openSettingsURLString) {
                    _ = await UIApplication.shared.open(settings)
                }
            }
            watch()
            ask(.catchUp)
            bridge.publish()
        }
    }

    private func exportDiagnostics() async throws {
        guard let screen = screen() else { throw ChannelFailure("Declined") }
        let accepted = await withCheckedContinuation { (answer: CheckedContinuation<Bool, Never>) in
            let alert = UIAlertController(
                title: "Share diagnostics?", message: "The app's log, without photo names.", preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: "Cancel", style: .cancel) { _ in answer.resume(returning: false) })
            alert.addAction(UIAlertAction(title: "Share", style: .default) { _ in answer.resume(returning: true) })
            screen.present(alert, animated: true)
        }
        guard accepted else { throw ChannelFailure("Declined") }
        let sheet = UIActivityViewController(activityItems: [diagnostics(dir: logs.path)], applicationActivities: nil)
        sheet.popoverPresentationController?.sourceView = screen.view
        screen.present(sheet, animated: true)
    }

    /// App files that must not travel to another phone in a backup: the checkpoint and the log.
    private static func directory(_ name: String) throws -> URL {
        var url = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
        ).appendingPathComponent(name, isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try url.setResourceValues(values)
        return url
    }
}
