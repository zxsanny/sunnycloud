import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../backup_channel.dart';
import '../backup_status.dart';
import 'albums_page.dart';
import 'messages.dart';
import 'parts.dart';
import 'trust_warning.dart';

/// The settings as native code stored them: a switch moves when the new status comes back, not when it is tapped.
class SettingsScreen extends StatefulWidget {
  const SettingsScreen({
    super.key,
    required this.channel,
    required this.status,
    required this.onAlbums,
    this.platformSections = const [],
    this.albums = true,
  });

  final BackupChannel channel;
  final BackupStatus status;

  /// Opens the list of albums to back up.
  final VoidCallback onAlbums;

  /// What only one platform has, such as the battery settings of Android; shown above the account.
  final List<Widget> platformSections;

  /// Whether the phone has albums to choose from.
  final bool albums;

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  var _busy = false;

  Future<void> _command(Future<void> Function() send) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      await send();
    } on BackupChannelError catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  void _store({bool? unmeteredOnly, bool? chargingOnly}) {
    final now = widget.status.settings;
    unawaited(
      _command(
        () => widget.channel.updateSettings(now.copyWith(unmeteredOnly: unmeteredOnly, chargingOnly: chargingOnly)),
      ),
    );
  }

  Future<void> _signOut() async {
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Sign out?'),
        content: const Text('This phone stops backing up. Photos on the server stay there.'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Cancel')),
          TextButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text('Sign out', style: TextStyle(color: Theme.of(context).colorScheme.error)),
          ),
        ],
      ),
    );
    if (sure ?? false) await _command(widget.channel.signOut);
  }

  @override
  Widget build(BuildContext context) {
    final status = widget.status;
    final label = status.deviceLabel;
    return Scaffold(
      appBar: AppBar(title: const Text('Settings')),
      body: ListView(
        padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
        children: [
          for (final part in [
            const SunnyLabel('When to back up'),
            SunnyList(
              children: [
                _SwitchRow(
                  title: 'Wi-Fi only',
                  subtitle: 'Waits for Wi-Fi or another unmetered network.',
                  value: status.settings.unmeteredOnly,
                  onChanged: _busy ? null : (on) => _store(unmeteredOnly: on),
                ),
                _SwitchRow(
                  title: 'Only while charging',
                  value: status.settings.chargingOnly,
                  onChanged: _busy ? null : (on) => _store(chargingOnly: on),
                ),
                if (widget.albums)
                  SunnyRow(
                    title: 'Albums to back up',
                    subtitle: albumsText(status.settings.buckets),
                    onTap: widget.onAlbums,
                    trailing: const Icon(LucideIcons.chevronRight, size: 18),
                  ),
              ],
            ),
            ...widget.platformSections,
            const SunnyLabel('Account'),
            SunnyList(
              children: [
                SunnyRow(icon: LucideIcons.globe, title: 'Server', subtitle: status.serverUrl),
                if (status.accountName != null || label != null)
                  SunnyRow(
                    icon: LucideIcons.user,
                    title: status.accountName ?? 'This phone',
                    subtitle: label == null ? null : 'This phone backs up as $label',
                  ),
                SunnyRow(
                  icon: LucideIcons.logOut,
                  title: 'Sign out',
                  color: Theme.of(context).colorScheme.error,
                  onTap: _busy ? null : () => unawaited(_signOut()),
                ),
              ],
            ),
            if (status.serverTrust == ServerTrust.userAdded) const TrustWarning(),
            const SunnyLabel('About'),
            SunnyList(
              children: [
                SunnyRow(
                  icon: LucideIcons.scale,
                  title: 'Open-source licences',
                  onTap: () => showLicensePage(context: context, applicationName: 'sunnycloud'),
                  trailing: const Icon(LucideIcons.chevronRight, size: 18),
                ),
              ],
            ),
          ])
            Padding(padding: const EdgeInsets.only(bottom: 12), child: part),
        ],
      ),
    );
  }
}

class _SwitchRow extends StatelessWidget {
  const _SwitchRow({required this.title, required this.value, required this.onChanged, this.subtitle});

  final String title;
  final String? subtitle;
  final bool value;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: SunnyRow(
      title: title,
      subtitle: subtitle,
      onTap: onChanged == null ? null : () => onChanged!(!value),
      trailing: Switch(value: value, onChanged: onChanged),
    ),
  );
}
