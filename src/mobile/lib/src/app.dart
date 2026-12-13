import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import 'backup_channel.dart';
import 'backup_status.dart';
import 'ui/albums_page.dart';
import 'ui/backup_screen.dart';
import 'ui/messages.dart';
import 'ui/settings_screen.dart';
import 'ui/sign_in_screen.dart';
import 'ui/theme.dart';

/// What one platform adds to the shared screens (component 18 for iOS).
class PlatformParts {
  const PlatformParts({this.settingsSections = _none, this.albums = true, this.largeBackup = true, this.progressNote});

  final List<Widget> Function(BackupChannel channel, BackupStatus status) settingsSections;

  /// Whether the phone has albums to choose from.
  final bool albums;

  /// Whether the phone can run a large backup of its own.
  final bool largeBackup;

  /// What the platform says about a run, such as the time left.
  final ProgressNote? progressNote;

  static List<Widget> _none(BackupChannel channel, BackupStatus status) => const [];
}

/// A line under the progress of a run. It is told of every status in order, so that it can measure.
abstract class ProgressNote {
  void observe(BackupStatus status);

  /// Forget what was measured: the app was away.
  void reset();

  String? of(BackupStatus status);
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

/// Holds the last status, or the failure that took its place. The albums are listed again when something that changes
/// them happened: the app came back to the front, a run ended, or the settings or the access changed. Native code tells
/// of each in the status; nothing asks on a timer.
class _ShellState extends State<_Shell> with WidgetsBindingObserver {
  late final StreamSubscription<BackupStatus> _listening;
  var _tab = 0;
  BackupStatus? _status;
  Object? _failure;
  Future<List<Album>>? _albums;
  List<Album>? _listed;
  Object? _seen;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _listening = widget.channel.status.listen(
      _statusChanged,
      onError: (Object error) => setState(() => _failure = error),
    );
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    unawaited(_listening.cancel());
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) return;
    widget.platform.progressNote?.reset();
    if (_status?.signedIn ?? false) _listAlbums();
  }

  void _statusChanged(BackupStatus status) {
    widget.platform.progressNote?.observe(status);
    setState(() {
      _status = status;
      _failure = null;
    });
    final seen = (status.signedIn, status.running, status.accessLevel, status.settings);
    if (seen == _seen) return;
    _seen = seen;
    if (status.signedIn) _listAlbums();
  }

  /// The Backup screen leaves its album line out until the list is there, and when it failed.
  void _listAlbums() {
    final albums = widget.channel.listAlbums();
    setState(() {
      _albums = albums;
      _listed = null;
    });
    unawaited(
      albums.then(
        (listed) {
          if (mounted && identical(_albums, albums)) setState(() => _listed = listed);
        },
        // The failure stays in [_albums], where the albums page shows it.
        onError: (Object _) {},
      ),
    );
  }

  void _openAlbums(BackupSettings settings) {
    final albums = _albums ?? widget.channel.listAlbums();
    unawaited(
      Navigator.of(context).push(
        MaterialPageRoute<void>(
          builder: (context) => AlbumsPage(channel: widget.channel, settings: settings, albums: albums),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    if (_failure case final error?) return _Failed(error: error);
    final status = _status;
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
        0 => BackupScreen(
          channel: widget.channel,
          status: status,
          albums: _listed,
          onAlbums: () => _openAlbums(status.settings),
          largeBackup: widget.platform.largeBackup,
          progressNote: widget.platform.progressNote?.of(status),
        ),
        _ => SettingsScreen(
          channel: widget.channel,
          status: status,
          onAlbums: () => _openAlbums(status.settings),
          platformSections: widget.platform.settingsSections(widget.channel, status),
          albums: widget.platform.albums,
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
  }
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
