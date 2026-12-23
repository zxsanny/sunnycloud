import 'dart:async';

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
      if (call.method == 'lock') _locks++;
      final before = _locks;
      await hold[call.method]?.future;
      // As the library does: a lock also ends an opening.
      if (call.method == 'unlock' && before != _locks) throw lateRefusal ?? refusal('Locked');
      if (refuse.remove(call.method) case final error?) throw error;
      switch (call.method) {
        case 'create' || 'unlock' || 'unlockWithRecovery':
          state = 'open';
        case 'lock':
          state = 'locked';
          vaults = vaultsOnceLocked ?? vaults;
          await send();
      }
      return switch (call.method) {
        'state' =>
          state == 'open'
              ? {'state': 'open', 'vault': vaults.first, 'root': 'root'}
              : {'state': 'closed', 'vaults': state == 'none' ? <Object?>[] : vaults, 'max_file_bytes': 104857600},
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

  /// The first one is that whose files are in [folders].
  var vaults = [listed('papers', 'Papers')];
  final sent = <MethodCall>[];

  /// The list has changed while a vault was open.
  List<Map<String, Object?>>? vaultsOnceLocked;
  var _locks = 0;

  /// The answer to an opening that a lock has ended, when it is not `Locked`.
  PlatformException? lateRefusal;

  /// How the next call of a command fails.
  final refuse = <String, PlatformException>{};

  /// The commands that wait with their answer.
  final hold = <String, Completer<void>>{};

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

Map<String, Object?> listed(String id, String name, {String? sharedBy, bool readOnly = false, bool inTrash = false}) =>
    {'id': id, 'name': name, 'shared_by': sharedBy, 'read_only': readOnly, 'in_trash': inTrash};

Map<String, Object?> row(String id, String? name, {bool folder = false}) => {
  'id': id,
  'folder': folder,
  'name': name,
  'plain_name': name,
  'size': folder ? null : 2100000,
  'updated_at': folder ? null : '2026-12-14T10:00:00Z',
};
