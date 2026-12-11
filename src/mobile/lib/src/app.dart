import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import 'backup_channel.dart';
import 'backup_status.dart';
import 'ui/backup_screen.dart';
import 'ui/messages.dart';
import 'ui/settings_screen.dart';
import 'ui/sign_in_screen.dart';
import 'ui/theme.dart';

/// What one platform adds to the shared screens (component 18 for iOS).
class PlatformParts {
  const PlatformParts({this.settingsSections = _none});

  final List<Widget> Function(BackupChannel channel, BackupStatus status) settingsSections;

  static List<Widget> _none(BackupChannel channel, BackupStatus status) => const [];
}

/// The shared Flutter shell. The platform layer (Kotlin on Android, Swift on iOS) owns the Rust library; Dart only
/// shows what it is told and never loads native code itself (ADR-013).
class SunnyCloudApp extends StatelessWidget {
  SunnyCloudApp({super.key, BackupChannel? channel, this.platform = const PlatformParts()})
    : channel = channel ?? BackupChannel();

  final BackupChannel channel;
  final PlatformParts platform;

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'sunnycloud',
    theme: sunnyTheme(Brightness.light),
    darkTheme: sunnyTheme(Brightness.dark),
    home: _Shell(channel: channel, platform: platform),
  );
}

class _Shell extends StatefulWidget {
  const _Shell({required this.channel, required this.platform});

  final BackupChannel channel;
  final PlatformParts platform;

  @override
  State<_Shell> createState() => _ShellState();
}

class _ShellState extends State<_Shell> {
  late final _statuses = widget.channel.status;
  var _tab = 0;

  @override
  Widget build(BuildContext context) => StreamBuilder<BackupStatus>(
    stream: _statuses,
    builder: (context, snapshot) {
      if (snapshot.error case final error?) return _Failed(error: error);
      final status = snapshot.data;
      if (status == null) return const Scaffold();
      if (!status.signedIn) {
        return SignInScreen(
          channel: widget.channel,
          deviceLabel: status.deviceLabel ?? 'Phone',
          serverUrl: status.serverUrl,
        );
      }
      return Scaffold(
        body: switch (_tab) {
          0 => BackupScreen(channel: widget.channel, status: status),
          _ => SettingsScreen(
            channel: widget.channel,
            status: status,
            platformSections: widget.platform.settingsSections(widget.channel, status),
          ),
        },
        bottomNavigationBar: NavigationBar(
          selectedIndex: _tab,
          onDestinationSelected: (tab) => setState(() => _tab = tab),
          destinations: const [
            NavigationDestination(icon: Icon(LucideIcons.cloud), label: 'Backup'),
            NavigationDestination(icon: Icon(LucideIcons.slidersHorizontal), label: 'Settings'),
          ],
        ),
      );
    },
  );
}

/// The status could not be read. The next status takes its place.
class _Failed extends StatelessWidget {
  const _Failed({required this.error});

  final Object error;

  @override
  Widget build(BuildContext context) => Scaffold(
    body: Center(
      child: Padding(
        padding: const EdgeInsets.all(32),
        child: Text(errorText(error), textAlign: TextAlign.center, style: context.texts.bodyLarge),
      ),
    ),
  );
}
