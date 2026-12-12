import 'dart:async';

import 'package:flutter/services.dart';

import 'backup_status.dart';

/// A failure of a command or of the status stream, named as in `contracts/17_android_app/status_channel.md`.
/// The screen chooses its text from the type, except [UpgradeRequired], which carries the server's text.
sealed class BackupChannelError implements Exception {
  const BackupChannelError();
}

class HttpsRequired extends BackupChannelError {
  const HttpsRequired();
}

class ServerUnreachable extends BackupChannelError {
  const ServerUnreachable();
}

class InvalidServerUrl extends BackupChannelError {
  const InvalidServerUrl();
}

class UpgradeRequired extends BackupChannelError {
  const UpgradeRequired(this.message);

  final String message;
}

/// A command argument was refused; [field] names it.
class InvalidField extends BackupChannelError {
  const InvalidField(this.field);

  final String field;
}

/// The checkpoint database could not be read, so no status can be sent.
class CheckpointUnavailable extends BackupChannelError {
  const CheckpointUnavailable();
}

/// The phone's secure store could not be read or changed; after a failed sign-out the phone is still signed in.
class SessionStoreUnavailable extends BackupChannelError {
  const SessionStoreUnavailable();
}

/// Android does not allow it; [reason] is `SignedOut` or `NotInFront` for the large backup, `NoBrowser` for a sign-in.
class NotAllowed extends BackupChannelError {
  const NotAllowed(this.reason);

  final String reason;
}

/// The user came back from the browser without a sign-in.
class Cancelled extends BackupChannelError {
  const Cancelled();
}

/// The user said no to sharing the diagnostics; nothing left the app.
class Declined extends BackupChannelError {
  const Declined();
}

/// The server does not accept the one-time code any more; the user signs in again.
class InvalidCode extends BackupChannelError {
  const InvalidCode();
}

/// Native code failed in a way the contract does not name; the cause is in the device log, never in this object.
class UnexpectedNativeError extends BackupChannelError {
  const UnexpectedNativeError(this.code);

  final String code;
}

/// The Dart client of the status channel. Native code owns the backup library; this class only listens and sends the
/// commands of the contract. Native-side channel names are in `ChannelContract.kt`.
class BackupChannel {
  BackupChannel({
    MethodChannel? commands,
    EventChannel? events,
  })  : _commands = commands ?? const MethodChannel('org.sunnycloud.backup/commands'),
        _events = events ?? const EventChannel('org.sunnycloud.backup/status');

  final MethodChannel _commands;
  final EventChannel _events;

  /// A full snapshot when listening starts and after every change. Failures arrive as [BackupChannelError]s on the
  /// stream, a snapshot this version cannot read as a [FormatException].
  Stream<BackupStatus> get status => _events.receiveBroadcastStream().transform(
        StreamTransformer<Object?, BackupStatus>.fromHandlers(
          handleData: (event, sink) {
            if (event is! Map<Object?, Object?>) {
              sink.addError(FormatException('a status event is not a map', event));
              return;
            }
            try {
              sink.add(BackupStatus.fromMap(event));
            } on FormatException catch (e, stack) {
              sink.addError(e, stack);
            }
          },
          handleError: (error, stack, sink) => sink.addError(error is PlatformException ? _typed(error) : error, stack),
        ),
      );

  /// Checks the server address in native code; resolves with how its certificate is trusted.
  Future<ServerTrust> setServer(String url) async {
    final result = await _invoke<Map<Object?, Object?>>('setServer', {'url': url});
    return ServerTrust.fromMap(result);
  }

  /// Signs in through the phone's browser, at the server [setServer] checked; resolves when the browser is back.
  /// [deviceLabel] names the phone's folder on the server.
  Future<void> signIn(String deviceLabel) => _call('signIn', {'device_label': deviceLabel});

  /// Signs out, also when the server cannot be reached; the next status has `signedIn` false.
  Future<void> signOut() => _call('signOut');

  /// Opens the system's permission dialog, or its photo picker while only selected photos are shared. The answer is in
  /// the status after the next run.
  Future<void> requestPhotoAccess() => _call('requestPhotoAccess');

  /// Starts the backup of the whole library, which goes on with a notification until it is done. Only for the user's tap.
  Future<void> startLargeBackup() => _call('startLargeBackup');

  /// Opens the system's list of apps whose battery use is optimised; the exemption shows in the next status.
  Future<void> requestBatteryExemption() => _call('requestBatteryExemption');

  /// Asks the user natively, then hands the app's log to the share sheet; [Declined] when the user said no.
  Future<void> exportDiagnostics() => _call('exportDiagnostics');

  /// Stores the settings natively and resolves with what was stored.
  Future<BackupSettings> updateSettings(BackupSettings settings) async {
    final result = await _invoke<Map<Object?, Object?>>('updateSettings', settings.toMap());
    return BackupSettings.fromMap(result);
  }

  /// Every album of the phone with its number of photos, also those the backup leaves out.
  Future<List<Album>> listAlbums() async => Album.listFrom(await _invoke<Map<Object?, Object?>>('listAlbums', null));

  Future<void> _call(String method, [Object? arguments]) async {
    try {
      await _commands.invokeMethod<void>(method, arguments);
    } on PlatformException catch (e) {
      throw _typed(e);
    }
  }

  Future<T> _invoke<T>(String method, Object? arguments) async {
    try {
      final result = await _commands.invokeMethod<T>(method, arguments);
      return result ?? (throw FormatException('command "$method" returned no result'));
    } on PlatformException catch (e) {
      throw _typed(e);
    }
  }
}

BackupChannelError _typed(PlatformException error) {
  final details = error.details;
  String? detail(String key) {
    final value = details is Map ? details[key] : null;
    return value is String ? value : null;
  }

  final message = detail('message');
  final field = detail('field');
  final reason = detail('reason');
  return switch (error.code) {
    'HttpsRequired' => const HttpsRequired(),
    'ServerUnreachable' => const ServerUnreachable(),
    'InvalidServerUrl' => const InvalidServerUrl(),
    'Cancelled' => const Cancelled(),
    'Declined' => const Declined(),
    'InvalidCode' => const InvalidCode(),
    'CheckpointUnavailable' => const CheckpointUnavailable(),
    'SessionStoreUnavailable' => const SessionStoreUnavailable(),
    'UpgradeRequired' when message != null => UpgradeRequired(message),
    'NotAllowed' when reason != null => NotAllowed(reason),
    'Invalid' when field != null => InvalidField(field),
    _ => UnexpectedNativeError(error.code),
  };
}
