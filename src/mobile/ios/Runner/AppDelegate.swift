import BackupHost
import Flutter
import UIKit

@main
@objc class AppDelegate: FlutterAppDelegate, FlutterImplicitEngineDelegate {
  private lazy var backup = makeBackup()
  private var channels: StatusChannels?

  override func application(
    _ application: UIApplication,
    didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
  ) -> Bool {
    backup.launched()
    return super.application(application, didFinishLaunchingWithOptions: launchOptions)
  }

  func didInitializeImplicitFlutterEngine(_ engineBridge: FlutterImplicitEngineBridge) {
    GeneratedPluginRegistrant.register(with: engineBridge.pluginRegistry)
    channels = StatusChannels(bridge: backup.bridge, messenger: engineBridge.applicationRegistrar.messenger())
  }

  private func makeBackup() -> IPhoneBackup {
    do {
      return try IPhoneBackup {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap(\.windows).first(where: \.isKeyWindow)?.rootViewController
      }
    } catch {
      // No app without its files: the message goes to the crash report.
      fatalError("the backup could not start: \(error)")
    }
  }
}
