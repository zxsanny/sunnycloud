import 'dart:async';

import 'package:flutter/services.dart';

/// The Dart client of `contracts/17_android_app/vault_channel.md`. Native code owns the vault and its keys. Dart passes a
/// passphrase or a recovery key on and keeps neither, and it never sees the content of a file.
class VaultChannel {
  VaultChannel({MethodChannel? commands, EventChannel? events})
    : _commands = commands ?? const MethodChannel('org.sunnycloud.backup/vault'),
      _events = events ?? const EventChannel('org.sunnycloud.backup/vault_status');

  final MethodChannel _commands;
  final EventChannel _events;

  /// What native code knows without asking the server: when listening starts, and after every change.
  Stream<VaultStatus> get status =>
      _events.receiveBroadcastStream().map((event) => VaultStatus._(event as Map<Object?, Object?>));

  Future<VaultState> state() async {
    final answer = await _call<Map<Object?, Object?>>('state');
    return switch (answer!['state']) {
      'closed' => ClosedVaults([
        for (final vault in answer['vaults']! as List<Object?>) ListedVault._(vault as Map<Object?, Object?>),
      ], answer['max_file_bytes']! as int),
      'open' => OpenVault(ListedVault._(answer['vault']! as Map<Object?, Object?>), answer['root']! as String),
      final other => throw FormatException('unknown state of the vault', other),
    };
  }

  Future<String> suggestPassphrase() async => (await _call<String>('suggestPassphrase'))!;

  /// Answers the recovery key, which is shown once; [recoveryKeyClosed] when it is off the screen again.
  Future<String> create(String passphrase, String name) async =>
      (await _call<String>('create', {'passphrase': passphrase, 'name': name}))!;

  Future<void> recoveryKeyClosed() => _call('recoveryKeyClosed');

  /// Whether the Vault tab is on screen; while it is, the phone makes no picture of it, whatever the vault's state.
  Future<void> screenShown(bool shown) => _call('screenShown', {'shown': shown});

  /// [vault] is the id of one that [state] listed.
  Future<void> unlock(String vault, String passphrase) => _call('unlock', {'id': vault, 'passphrase': passphrase});

  Future<void> unlockWithRecovery(String vault, String recoveryKey) =>
      _call('unlockWithRecovery', {'id': vault, 'recovery_key': recoveryKey});

  Future<void> forgetKnownVault() => _call('forgetKnownVault');

  Future<List<VaultEntry>> list(String folder) async {
    final rows = await _call<List<Object?>>('list', {'folder': folder});
    return [for (final row in rows!) VaultEntry._(row as Map<Object?, Object?>)];
  }

  Future<void> rename(String id, String name) => _call('rename', {'id': id, 'name': name});

  Future<void> delete(String id) => _call('delete', {'id': id});

  /// Opens the phone's file picker; ends when the file is in the vault.
  Future<void> addFile(String folder) => _call('addFile', {'folder': folder});

  /// Asks where to save the file; ends when it is there.
  Future<void> saveFile(String id) => _call('saveFile', {'id': id});

  Future<void> cancelTransfer(int id) => _call('cancelTransfer', {'id': id});

  Future<void> lock() => _call('lock');

  Future<T?> _call<T>(String method, [Object? arguments]) async {
    try {
      return await _commands.invokeMethod<T>(method, arguments);
    } on PlatformException catch (e) {
      throw VaultError._(e);
    }
  }
}

/// A command failed. [code] is the error name of the contract; the screen chooses its words from it.
class VaultError implements Exception {
  VaultError._(PlatformException error) : code = error.code, _details = error.details;

  final String code;
  final Object? _details;

  Object? _detail(String key) => _details is Map ? (_details as Map<Object?, Object?>)[key] : null;

  /// The server's own words, with `UpgradeRequired`.
  String? get message => _detail('message') as String?;

  /// Bytes: of a file with `FileTooLarge`, of a name with `NameTooLong`.
  int? get limit => _detail('limit') as int?;

  /// The file that was to be added or saved, and its size when the other app told it.
  String? get name => _detail('name') as String?;
  int? get size => _detail('size') as int?;
}

sealed class VaultState {
  const VaultState();
}

/// No vault is open. The person's own vaults come first, the oldest at the top, then those that others share with them.
class ClosedVaults extends VaultState {
  const ClosedVaults(this.vaults, this.maxFileBytes);

  final List<ListedVault> vaults;
  final int maxFileBytes;
}

class OpenVault extends VaultState {
  const OpenVault(this.vault, this.root);

  final ListedVault vault;
  final String root;
}

/// One of the vaults the person can open.
class ListedVault {
  ListedVault._(Map<Object?, Object?> map)
    : id = map['id']! as String,
      name = map['name']! as String,
      sharedBy = map['shared_by'] as String?,
      readOnly = map['read_only']! as bool,
      inTrash = map['in_trash']! as bool;

  final String id;
  final String name;

  /// The owner's name when somebody shares the vault with the person.
  final String? sharedBy;

  /// The person may open and save the files and change nothing.
  final bool readOnly;
  final bool inTrash;
}

class VaultStatus {
  VaultStatus._(Map<Object?, Object?> map)
    : open = map['open']! as bool,
      transfers = [
        for (final transfer in map['transfers']! as List<Object?>) VaultTransfer._(transfer as Map<Object?, Object?>),
      ];

  final bool open;
  final List<VaultTransfer> transfers;
}

/// A file on its way into the vault or out of it.
class VaultTransfer {
  VaultTransfer._(Map<Object?, Object?> map)
    : id = map['id']! as int,
      name = map['name']! as String,
      adding = map['adding']! as bool,
      done = map['done']! as int,
      total = map['total']! as int;

  final int id;
  final String name;
  final bool adding;
  final int done;

  /// 0 until the work has begun.
  final int total;
}

/// One row of a folder in the vault.
class VaultEntry {
  VaultEntry._(Map<Object?, Object?> map)
    : id = map['id']! as String,
      folder = map['folder']! as bool,
      name = map['name'] as String?,
      plainName = map['plain_name'] as String?,
      size = map['size'] as int?,
      updatedAt = switch (map['updated_at']) {
        final String text => DateTime.tryParse(text)?.toLocal(),
        _ => null,
      };

  final String id;
  final bool folder;

  /// Null when the name was changed or damaged on the server.
  final String? name;

  /// What a rename starts from: [name] without the suffix of a conflict copy.
  final String? plainName;
  final int? size;
  final DateTime? updatedAt;
}
