import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../backup_channel.dart';
import '../backup_status.dart';
import 'messages.dart';
import 'parts.dart';
import 'theme.dart';

/// The Android parts of the Settings screen: the battery state with the makers' help, and the diagnostics.
List<Widget> androidSettingsSections(BackupChannel channel, BackupStatus status) => [
  const SunnyLabel('Battery'),
  SunnyList(
    children: [
      _BatteryRow(channel: channel, exempt: status.batteryExempt),
      Builder(
        builder: (context) => SunnyRow(
          icon: LucideIcons.smartphone,
          title: 'Phone maker settings',
          subtitle: 'Xiaomi, Samsung and Huawei stop apps in the background.',
          trailing: const Icon(LucideIcons.chevronRight, size: 18),
          onTap: () => unawaited(
            Navigator.of(context).push(MaterialPageRoute<void>(builder: (context) => const BatteryHelpPage())),
          ),
        ),
      ),
    ],
  ),
  const SunnyLabel('Help'),
  SunnyList(children: [_DiagnosticsRow(channel: channel)]),
];

class _BatteryRow extends StatelessWidget {
  const _BatteryRow({required this.channel, required this.exempt});

  final BackupChannel channel;
  final bool exempt;

  @override
  Widget build(BuildContext context) => exempt
      ? const SunnyRow(
          icon: LucideIcons.batteryFull,
          title: 'Not battery optimised',
          subtitle: 'Backups run in the background as photos arrive.',
        )
      : SunnyRow(
          icon: LucideIcons.batteryWarning,
          iconColor: context.tokens.warning,
          title: 'Battery optimised',
          subtitle: 'Android may delay backups. Tap, then choose "All apps", sunnycloud and "Don\'t optimise".',
          trailing: const Icon(LucideIcons.chevronRight, size: 18),
          onTap: () => unawaited(_open(context)),
        );

  Future<void> _open(BuildContext context) async {
    try {
      await channel.requestBatteryExemption();
    } on BackupChannelError catch (e) {
      if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    }
  }
}

class _DiagnosticsRow extends StatefulWidget {
  const _DiagnosticsRow({required this.channel});

  final BackupChannel channel;

  @override
  State<_DiagnosticsRow> createState() => _DiagnosticsRowState();
}

class _DiagnosticsRowState extends State<_DiagnosticsRow> {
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

/// The steps one maker's phone needs so that backups are not stopped (component 17 tests.md, IT-17-14).
class MakerSteps {
  const MakerSteps(this.maker, this.steps);

  final String maker;
  final List<String> steps;
}

const makerSteps = [
  MakerSteps('Xiaomi, Redmi, POCO', [
    'Settings → Apps → Manage apps → sunnycloud: turn Autostart on.',
    'In the same place: Battery saver → No restrictions.',
    'In recent apps, hold sunnycloud and tap the lock.',
  ]),
  MakerSteps('Samsung', [
    'Settings → Apps → sunnycloud → Battery: choose Unrestricted.',
    'Settings → Battery → Background usage limits: add sunnycloud to Never sleeping apps.',
    'In the same place: turn off "Put unused apps to sleep".',
  ]),
  MakerSteps('Huawei, Honor', [
    'Settings → Battery → App launch → sunnycloud: choose Manage manually.',
    'Turn on Auto-launch, Secondary launch and Run in background.',
  ]),
];

class BatteryHelpPage extends StatelessWidget {
  const BatteryHelpPage({super.key});

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('Phone maker settings')),
    body: ListView(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
      children: [
        Text(
          'Some phones stop apps in the background even when battery optimisation is off. '
          'On these phones, change these settings too. Names differ a little between versions.',
          style: context.texts.bodyMedium,
        ),
        for (final maker in makerSteps) ...[
          SunnyLabel(maker.maker),
          SunnyCard(
            children: [
              for (final (index, step) in maker.steps.indexed)
                Padding(
                  padding: const EdgeInsets.symmetric(vertical: 4),
                  child: Text('${index + 1}. $step', style: context.texts.bodyMedium),
                ),
            ],
          ),
        ],
      ],
    ),
  );
}
