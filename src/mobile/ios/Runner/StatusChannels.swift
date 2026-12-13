import BackupHost
import Flutter

/// The two Flutter channels of `status_channel.md`, over the `StatusBridge` that does the work.
final class StatusChannels: NSObject, FlutterStreamHandler {
  private let bridge: StatusBridge

  @MainActor
  init(bridge: StatusBridge, messenger: FlutterBinaryMessenger) {
    self.bridge = bridge
    super.init()
    let commands = FlutterMethodChannel(name: "org.sunnycloud.backup/commands", binaryMessenger: messenger)
    commands.setMethodCallHandler { call, result in
      Task { @MainActor in
        do {
          result(try await bridge.call(call.method, call.arguments))
        } catch let failure as ChannelFailure {
          result(failure.code == "NotImplemented" ? FlutterMethodNotImplemented : Self.error(failure))
        } catch {
          result(FlutterError(code: "Unexpected", message: nil, details: nil))
        }
      }
    }
    FlutterEventChannel(name: "org.sunnycloud.backup/status", binaryMessenger: messenger).setStreamHandler(self)
  }

  func onListen(withArguments arguments: Any?, eventSink events: @escaping FlutterEventSink) -> FlutterError? {
    MainActor.assumeIsolated {
      bridge.listen { snapshot in
        switch snapshot {
        case .success(let status): events(status)
        case .failure(let failure): events(Self.error(failure))
        }
      }
    }
    return nil
  }

  func onCancel(withArguments arguments: Any?) -> FlutterError? {
    MainActor.assumeIsolated { bridge.stopListening() }
    return nil
  }

  private static func error(_ failure: ChannelFailure) -> FlutterError {
    FlutterError(code: failure.code, message: failure.message, details: failure.details)
  }
}
