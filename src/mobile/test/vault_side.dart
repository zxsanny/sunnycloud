import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

const _status = 'org.sunnycloud.backup/vault_status';
const _commands = MethodChannel('org.sunnycloud.backup/vault');
const _codec = StandardMethodCodec();

/// Plays the native half of the vault channel in a widget test.
class VaultSide {
  VaultSide({this.state = 'locked'}) {
    _messenger.setMockMessageHandler(_status, (message) async {
      if (_codec.decodeMethodCall(message).method == 'listen') await send();
      return _codec.encodeSuccessEnvelope(null);
    });
    _messenger.setMockMethodCallHandler(_commands, (call) async {
      sent.add(call);
      if (refuse.remove(call.method) case final error?) throw error;
      switch (call.method) {
        case 'create' || 'unlock' || 'unlockWithRecovery':
          state = 'open';
        case 'lock':
          state = 'locked';
          await send();
      }
      return switch (call.method) {
        'state' => {
          'state': state,
          if (state == 'none') 'max_file_bytes': 104857600,
          if (state == 'open') 'root': 'root',
        },
        'suggestPassphrase' => suggestion,
        'create' => recoveryKey,
        'list' => folders[(call.arguments as Map)['folder']],
        _ => null,
      };
    });
  }

  static const suggestion = 'cactus ripple harbor unwind tidal mosaic';
  static const recoveryKey = '60RK-4CSM-6MV3-EE1S-78XK-RF9Y-7X04-2GJ3-8H2M-CHT8-9554-PK2D-9S7Z-851Y';

  String state;
  final sent = <MethodCall>[];

  /// How the next call of a command fails.
  final refuse = <String, PlatformException>{};

  /// The rows of each folder.
  final folders = <String, List<Map<String, Object?>>>{'root': []};

  Iterable<MethodCall> calls(String method) => sent.where((call) => call.method == method);

  TestDefaultBinaryMessenger get _messenger => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  Future<void> send({List<Map<String, Object?>> transfers = const []}) => _messenger.handlePlatformMessage(
    _status,
    _codec.encodeSuccessEnvelope({'open': state == 'open', 'transfers': transfers}),
    (_) {},
  );
}

PlatformException refusal(String code, [Map<String, Object?> details = const {}]) =>
    PlatformException(code: code, details: details);

Map<String, Object?> row(String id, String? name, {bool folder = false}) => {
  'id': id,
  'folder': folder,
  'name': name,
  'plain_name': name,
  'size': folder ? null : 2100000,
  'updated_at': folder ? null : '2026-12-14T10:00:00Z',
};
