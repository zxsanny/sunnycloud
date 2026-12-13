import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../backup_channel.dart';
import '../backup_status.dart';
import 'albums_page.dart';
import 'brand_mark.dart';
import 'format.dart';
import 'messages.dart';
import 'parts.dart';
import 'theme.dart';

/// So many photos take longer than the background runs Android allows, so the screen offers the large backup.
const largeBackupFrom = 200;

/// The status exactly as native code sent it.
class BackupScreen extends StatefulWidget {
  const BackupScreen({
    super.key,
    required this.channel,
    required this.status,
    required this.albums,
    required this.onAlbums,
    this.largeBackup = true,
    this.progressNote,
  });

  final BackupChannel channel;
  final BackupStatus status;

  /// The albums of the phone, once native code listed them; null meanwhile or when they could not be listed.
  final List<Album>? albums;

  /// Opens the list of albums to back up.
  final VoidCallback onAlbums;

  /// Whether the phone can run a large backup of its own.
  final bool largeBackup;

  /// What the platform says under the progress of a run.
  final String? progressNote;

  @override
  State<BackupScreen> createState() => _BackupScreenState();
}

class _BackupScreenState extends State<BackupScreen> {
  var _largeStarted = false;

  BackupStatus get _status => widget.status;

  @override
  void didUpdateWidget(BackupScreen old) {
    super.didUpdateWidget(old);
    if (_status.pending == 0) _largeStarted = false;
  }

  Future<void> _command(Future<void> Function() send, {VoidCallback? done}) async {
    try {
      await send();
      if (mounted) done?.call();
    } on BackupChannelError catch (e) {
      if (!mounted) return;
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    }
  }

  void _allowPhotos() => unawaited(_command(widget.channel.requestPhotoAccess));

  void _startLarge() =>
      unawaited(_command(widget.channel.startLargeBackup, done: () => setState(() => _largeStarted = true)));

  @override
  Widget build(BuildContext context) {
    final denied = _status.accessLevel == AccessLevel.denied || _status.paused == PauseReason.permissionDenied;
    final skipped = _status.skipped.total;
    return Scaffold(
      appBar: AppBar(title: const Row(spacing: 12, children: [BrandMark(), Text('Backup')])),
      body: ListView(
        padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
        children: [
          for (final part in [
            if (_status.accessLevel == AccessLevel.limited)
              _LimitedBanner(visible: _status.visibleNow ?? _status.visible, onTap: _allowPhotos),
            if (denied)
              _DeniedCard(onAllow: _allowPhotos)
            else if (_status.paused case final reason?)
              _PausedCard(status: _status, reason: reason)
            else if (_status.pending > 0)
              _ProgressCard(status: _status, note: widget.progressNote)
            else
              _DoneCard(status: _status),
            if (widget.largeBackup &&
                !denied &&
                _status.paused == null &&
                _status.pending >= largeBackupFrom &&
                !_largeStarted)
              _LargeBackupCard(pending: _status.pending, onStart: _startLarge),
            if (denied || _status.paused == null && _status.pending == 0)
              SunnyList(children: [_uploaded(denied), if (skipped > 0) _skippedRow()])
            else if (skipped > 0 && _status.paused == null)
              SunnyList(children: [_skippedRow()])
            else if (skipped > 0)
              _SkippedList(skipped: _status.skipped),
            if (_status.lastError case final error?) _LastErrorLine(error: error),
            // Under limited access the photos the user shared are backed up whatever their album.
            if (_status.accessLevel == AccessLevel.full)
              if (leftOut(widget.albums ?? const [], _status.settings.buckets) case final albums when albums.isNotEmpty)
                SunnyList(
                  children: [_LeftOutRow(albums: albums, onTap: widget.onAlbums)],
                ),
          ])
            Padding(padding: const EdgeInsets.only(bottom: 12), child: part),
        ],
      ),
    );
  }

  Widget _uploaded(bool denied) {
    final backedUp = '${count(_status.uploaded)} backed up';
    final at = _status.lastBackupAt;
    if (denied && at != null) {
      return SunnyRow(icon: LucideIcons.clock, title: lastBackup(context, at, DateTime.now()), subtitle: backedUp);
    }
    final label = _status.deviceLabel;
    return SunnyRow(
      icon: LucideIcons.circleCheck,
      iconColor: context.tokens.success,
      title: backedUp,
      subtitle: label == null ? null : 'to Camera Uploads/$label',
    );
  }

  Widget _skippedRow() => SunnyRow(
    icon: LucideIcons.info,
    title: '${count(_status.skipped.total)} skipped',
    subtitle: skippedReasons(_status.skipped),
  );
}

/// Decision D35: the user sees which albums stay on the phone only.
class _LeftOutRow extends StatelessWidget {
  const _LeftOutRow({required this.albums, required this.onTap});

  final List<Album> albums;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    const shown = 3;
    final names = albums.take(shown).map((album) => album.name).join(', ');
    final more = albums.length > shown ? ' and ${albums.length - shown} more' : '';
    return SunnyRow(
      icon: LucideIcons.imageOff,
      title: 'Not backed up: $names$more',
      subtitle: 'Choose albums',
      onTap: onTap,
      trailing: const Icon(LucideIcons.chevronRight, size: 18),
    );
  }
}

/// AC-53: exactly this text, and nowhere the number of all photos on the phone.
class _LimitedBanner extends StatelessWidget {
  const _LimitedBanner({required this.visible, required this.onTap});

  final int visible;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final ink = context.tokens.onActionSubtle;
    return Material(
      color: context.tokens.actionSubtle,
      borderRadius: BorderRadius.circular(10),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.all(14),
          child: Row(
            spacing: 12,
            children: [
              Icon(LucideIcons.image, color: ink),
              Expanded(
                child: Text(
                  '$visible photos visible, tap to allow more',
                  style: context.texts.titleMedium?.copyWith(color: ink),
                ),
              ),
              Icon(LucideIcons.chevronRight, size: 18, color: ink),
            ],
          ),
        ),
      ),
    );
  }
}

class _CardTitle extends StatelessWidget {
  const _CardTitle({required this.icon, required this.color, required this.title, this.chip});

  final IconData icon;
  final Color color;
  final String title;
  final Widget? chip;

  @override
  Widget build(BuildContext context) => Wrap(
    alignment: WrapAlignment.spaceBetween,
    crossAxisAlignment: WrapCrossAlignment.center,
    runSpacing: 8,
    children: [
      Row(
        mainAxisSize: MainAxisSize.min,
        spacing: 8,
        children: [
          Icon(icon, color: color),
          Text(title, style: context.texts.titleMedium),
        ],
      ),
      ?chip,
    ],
  );
}

Widget? _wifiChip(BackupStatus status) =>
    status.settings.unmeteredOnly ? const SunnyChip('Wi-Fi only', icon: LucideIcons.wifi) : null;

class _ProgressCard extends StatelessWidget {
  const _ProgressCard({required this.status, this.note});

  final BackupStatus status;
  final String? note;

  @override
  Widget build(BuildContext context) => SunnyCard(
    children: [
      _CardTitle(
        icon: status.running ? LucideIcons.refreshCw : LucideIcons.clock,
        color: status.running ? context.tokens.action : context.tokens.textSecondary,
        title: status.running ? 'Backing up' : 'Waiting to back up',
        chip: _wifiChip(status),
      ),
      Text.rich(
        TextSpan(
          text: '${count(status.uploaded)} ',
          style: context.texts.headlineMedium,
          children: [TextSpan(text: 'of ${count(status.visible)}', style: context.texts.bodySmall)],
        ),
      ),
      SunnyProgress(done: status.uploaded, total: status.visible),
      if (note case final text?) Text(text, style: context.texts.bodySmall),
    ],
  );
}

class _LargeBackupCard extends StatelessWidget {
  const _LargeBackupCard({required this.pending, required this.onStart});

  final int pending;
  final VoidCallback onStart;

  @override
  Widget build(BuildContext context) => SunnyCard(
    children: [
      Text('Large backup', style: context.texts.titleMedium),
      Text(
        '${count(pending)} photos and videos are left. Start a large backup to keep going while you use other apps. '
        'Android shows a notification while it runs.',
        style: context.texts.bodySmall,
      ),
      FilledButton.icon(
        onPressed: onStart,
        icon: const Icon(LucideIcons.upload),
        label: const Text('Start large backup'),
      ),
    ],
  );
}

/// The sun marks good news only.
class _DoneCard extends StatelessWidget {
  const _DoneCard({required this.status});

  final BackupStatus status;

  @override
  Widget build(BuildContext context) => SunnyCard(
    centered: true,
    children: [
      DecoratedBox(
        decoration: BoxDecoration(color: context.tokens.sunFill, shape: BoxShape.circle),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Icon(LucideIcons.sun, size: 40, color: context.tokens.onSun),
        ),
      ),
      Text(status.visible == 0 ? 'No photos to back up yet' : 'Up to date', style: context.texts.titleLarge),
      if (status.lastBackupAt case final at?)
        Text(lastBackup(context, at, DateTime.now()), style: context.texts.bodySmall),
      ?_wifiChip(status),
    ],
  );
}

class _PausedCard extends StatelessWidget {
  const _PausedCard({required this.status, required this.reason});

  final BackupStatus status;
  final PauseReason reason;

  @override
  Widget build(BuildContext context) {
    final pause = PauseText.of(reason, serverText: status.lastError?.message);
    final storage = reason == PauseReason.quotaExceeded ? status.storage : null;
    return SunnyCard(
      children: [
        _CardTitle(
          icon: LucideIcons.pause,
          color: context.tokens.warning,
          title: 'Backup paused',
          chip: SunnyChip(pause.chip, icon: pause.icon, warning: true),
        ),
        Text(
          storage == null
              ? pause.text
              : 'Your storage on the server is full: ${bytes(storage.used)} of ${bytes(storage.total)}. Free up space '
                    'or ask your admin for more. Backup tries again on its next run.',
          style: context.texts.bodySmall,
        ),
        SunnyProgress(done: status.uploaded, total: status.visible, paused: true),
        Text(
          '${count(status.uploaded)} of ${count(status.visible)} backed up · ${count(status.pending)} waiting',
          style: context.texts.bodySmall,
        ),
      ],
    );
  }
}

class _DeniedCard extends StatelessWidget {
  const _DeniedCard({required this.onAllow});

  final VoidCallback onAllow;

  @override
  Widget build(BuildContext context) {
    final pause = PauseText.of(PauseReason.permissionDenied);
    return SunnyCard(
      children: [
        _CardTitle(
          icon: LucideIcons.lock,
          color: context.tokens.warning,
          title: 'Backup paused',
          chip: SunnyChip(pause.chip, icon: pause.icon, warning: true),
        ),
        Text(pause.text, style: context.texts.bodyLarge),
        FilledButton(onPressed: onAllow, child: const Text('Allow access')),
        Text('You can also pick only some photos. Then only those are backed up.', style: context.texts.bodySmall),
      ],
    );
  }
}

class _SkippedList extends StatelessWidget {
  const _SkippedList({required this.skipped});

  final SkippedCounts skipped;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: 8,
    children: [
      SunnyLabel('Skipped · ${count(skipped.total)}'),
      SunnyList(
        children: [
          for (final (reason, n) in [
            ('Gone before upload', skipped.gone),
            ('Name refused by the server', skipped.name),
            ('Too large', skipped.size),
            ('Failed', skipped.failed),
          ])
            if (n > 0)
              SunnyRow(
                title: reason,
                trailing: Text(count(n), style: context.texts.bodySmall),
              ),
        ],
      ),
    ],
  );
}

class _LastErrorLine extends StatelessWidget {
  const _LastErrorLine({required this.error});

  final LastError error;

  @override
  Widget build(BuildContext context) => SelectableText.rich(
    TextSpan(
      text: 'Last error: ${error.message}. Reference ',
      style: context.texts.bodySmall,
      children: [
        TextSpan(
          text: error.correlationId,
          style: TextStyle(fontFamily: 'monospace', color: context.tokens.text),
        ),
      ],
    ),
  );
}
