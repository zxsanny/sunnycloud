import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

const _status = 'org.sunnycloud.backup/status';
const _commands = MethodChannel('org.sunnycloud.backup/commands');
const _codec = StandardMethodCodec();

/// The status of a phone that is signed in and up to date, with [changes].
Map<String, Object?> statusEvent(Map<String, Object?> changes) => {
  'signed_in': true,
  'server_url': 'https://cloud.example.org',
  'server_trust': 'system',
  'device_label': 'Pixel 8',
  'running': false,
  'paused': null,
  'visible': 12,
  'uploaded': 12,
  'pending': 0,
  'skipped': {'gone': 0, 'name': 0, 'size': 0, 'failed': 0},
  'last_error': null,
  'access_level': 'full',
  'location_redacted': false,
  'battery_exempt': false,
  'settings': {'unmetered_only': true, 'charging_only': false, 'buckets': null},
  ...changes,
};

/// Plays the native half of the channel in a widget test.
class NativeSide {
  NativeSide(Map<String, Object?> first) {
    _messenger.setMockMessageHandler(_status, (message) async {
      if (_codec.decodeMethodCall(message).method == 'listen') await send(first);
      return _codec.encodeSuccessEnvelope(null);
    });
    _messenger.setMockMethodCallHandler(_commands, (call) async {
      if (call.method == 'listAlbums') {
        albumReads++;
        if (refuse['listAlbums'] case final error?) throw error;
        return {'albums': albums};
      }
      sent.add(call);
      if (refuse[call.method] case final error?) throw error;
      return switch (call.method) {
        'setServer' => {'trust': trust},
        'updateSettings' => call.arguments,
        _ => null,
      };
    });
  }

  /// Every command but `listAlbums`, which the app sends by itself; [albumReads] counts those.
  final sent = <MethodCall>[];
  var albumReads = 0;

  /// What `listAlbums` answers.
  var albums = <Map<String, Object?>>[];

  /// What `setServer` answers.
  var trust = 'system';
  final refuse = <String, PlatformException>{};

  TestDefaultBinaryMessenger get _messenger => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  Future<void> send(Map<String, Object?> status) =>
      _messenger.handlePlatformMessage(_status, _codec.encodeSuccessEnvelope(status), (_) {});
}
