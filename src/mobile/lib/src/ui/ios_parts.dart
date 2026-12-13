import 'dart:async';

import 'package:flutter/material.dart';

import '../app.dart';
import '../backup_channel.dart';
import '../backup_status.dart';
import 'diagnostics_row.dart';
import 'format.dart';
import 'messages.dart';
import 'parts.dart';
import 'theme.dart';

/// What the iPhone adds to the shared screens (component 18). There are no albums to choose and no large backup: the
/// reliable way is to keep the app open.
PlatformParts iosParts({DateTime Function() now = DateTime.now}) => PlatformParts(
  settingsSections: iosSettingsSections,
  albums: false,
  largeBackup: false,
  progressNote: TimeLeft(now),
);

/// Under the progress: what the app may see and, once enough was uploaded to tell, how long the rest takes. It counts
/// only the time the app watched a run, and never says anything about the time it was away.
class TimeLeft implements ProgressNote {
  TimeLeft(this._now);

  /// The estimate starts once it has this much to go on.
  static const watched = Duration(seconds: 10);
  static const uploads = 2;

  final DateTime Function() _now;
  ({DateTime at, int uploaded})? _start;

  @override
  void observe(BackupStatus status) {
    final start = _start;
    if (!status.running || status.paused != null) {
      _start = null;
    } else if (start == null || status.uploaded < start.uploaded) {
      _start = (at: _now(), uploaded: status.uploaded);
    }
  }

  @override
  void reset() => _start = null;

  @override
  String of(BackupStatus status) {
    final access = status.accessLevel == AccessLevel.limited ? 'Selected photos' : 'All photos';
    final left = _left(status);
    final line = left == null ? '$access · keep the app open' : '$access · $left · keep the app open';
    return [
      line,
      if (status.needsDownload > 0) _inCloud(status),
      if (status.needsSpace > 0) _noSpace(status),
    ].join('\n');
  }

  String _noSpace(BackupStatus status) => status.needsSpace == 1
      ? '1 waits for free space on this iPhone'
      : '${count(status.needsSpace)} wait for free space on this iPhone';

  /// Why some photos wait.
  String _inCloud(BackupStatus status) {
    final only = status.needsDownload == 1
        ? '1 is only in iCloud'
        : '${count(status.needsDownload)} are only in iCloud';
    return status.settings.icloudDownload ?? false
        ? '$only: downloaded on Wi-Fi while charging'
        : '$only: turn on the download in Settings';
  }

  String? _left(BackupStatus status) {
    final start = _start;
    if (start == null || !status.running) return null;
    final elapsed = _now().difference(start.at);
    final done = status.uploaded - start.uploaded;
    // What stays in iCloud, or finds no room, is not part of what this run has left.
    final inCloud = (status.settings.icloudDownload ?? false) ? 0 : status.needsDownload;
    final waiting = status.pending - inCloud - status.needsSpace;
    if (elapsed < watched || done < uploads || waiting <= 0) return null;
    final minutes = (elapsed.inSeconds * waiting / done / 60).round();
    return switch (minutes) {
      < 1 => 'less than a minute left',
      < 90 => 'about $minutes min left',
      _ => 'about ${(minutes / 60).round()} h left',
    };
  }
}

/// The iPhone parts of the Settings screen.
List<Widget> iosSettingsSections(BackupChannel channel, BackupStatus status) => [
  const SunnyLabel('iCloud'),
  SunnyList(
    children: [_IcloudRow(channel: channel, settings: status.settings)],
  ),
  const SunnyLabel('Help'),
  SunnyList(
    children: [
      Builder(
        builder: (context) => Padding(
          padding: const EdgeInsets.all(14),
          child: Text(
            'Keep the app open to back up everything. iOS also lets it work in the background now and then, but '
            'decides when: there is no promise of a time.\n\n'
            'Hidden photos are backed up only while the Hidden album is not locked (Settings, Photos, Use Face ID). '
            'iOS shows a locked album to no app.',
            style: context.texts.bodySmall,
          ),
        ),
      ),
      DiagnosticsRow(channel: channel),
    ],
  ),
];

/// Off unless the user turns it on: iOS keeps some originals only in iCloud ("Optimise iPhone Storage").
class _IcloudRow extends StatelessWidget {
  const _IcloudRow({required this.channel, required this.settings});

  final BackupChannel channel;
  final BackupSettings settings;

  Future<void> _store(BuildContext context, bool on) async {
    try {
      await channel.updateSettings(settings.copyWith(icloudDownload: on));
    } on BackupChannelError catch (e) {
      if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    }
  }

  @override
  Widget build(BuildContext context) {
    final on = settings.icloudDownload ?? false;
    return MergeSemantics(
      child: SunnyRow(
        title: 'Download originals from iCloud',
        subtitle: 'For photos that are no longer on this iPhone. Only on Wi-Fi and while charging.',
        onTap: () => unawaited(_store(context, !on)),
        trailing: Switch(value: on, onChanged: (value) => unawaited(_store(context, value))),
      ),
    );
  }
}
