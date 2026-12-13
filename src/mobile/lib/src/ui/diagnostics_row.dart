import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../backup_channel.dart';
import 'messages.dart';
import 'parts.dart';

/// Hands the app's log to the share sheet, after the phone asked.
class DiagnosticsRow extends StatefulWidget {
  const DiagnosticsRow({super.key, required this.channel});

  final BackupChannel channel;

  @override
  State<DiagnosticsRow> createState() => _DiagnosticsRowState();
}

class _DiagnosticsRowState extends State<DiagnosticsRow> {
  var _busy = false;

  /// Native code asks the user first; a "no" needs no message.
  Future<void> _share() async {
    setState(() => _busy = true);
    try {
      await widget.channel.exportDiagnostics();
    } on Declined {
      return;
    } on BackupChannelError catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) => SunnyRow(
    icon: LucideIcons.share2,
    title: 'Share diagnostics',
    subtitle: "The app's log, without photo names. You choose where it goes.",
    onTap: _busy ? null : () => unawaited(_share()),
  );
}
