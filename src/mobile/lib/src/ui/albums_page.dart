import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../backup_channel.dart';
import '../backup_status.dart';
import 'format.dart';
import 'messages.dart';
import 'parts.dart';
import 'theme.dart';

/// How the chosen albums are named on the Settings screen.
String albumsText(List<String>? buckets) => switch (buckets) {
  null => 'All albums',
  [] => 'None',
  final names => names.join(', '),
};

/// The albums the backup leaves out that hold photos, for the line on the Backup screen; empty while every album is in.
List<Album> leftOut(List<Album> albums, List<String>? buckets) => buckets == null
    ? const []
    : [
        for (final album in albums)
          if (album.count > 0 && !buckets.contains(album.name)) album,
      ];

/// The albums to back up. Each change is stored natively at once; the page shows what native code stored.
class AlbumsPage extends StatefulWidget {
  const AlbumsPage({super.key, required this.channel, required this.settings, required this.albums});

  final BackupChannel channel;
  final BackupSettings settings;
  final Future<List<Album>> albums;

  @override
  State<AlbumsPage> createState() => _AlbumsPageState();
}

class _AlbumsPageState extends State<AlbumsPage> {
  late var _settings = widget.settings;
  var _busy = false;

  Future<void> _store(List<String>? buckets) async {
    if (_busy) return;
    setState(() => _busy = true);
    try {
      final stored = await widget.channel.updateSettings(
        BackupSettings(
          unmeteredOnly: _settings.unmeteredOnly,
          chargingOnly: _settings.chargingOnly,
          buckets: buckets,
          icloudDownload: _settings.icloudDownload,
        ),
      );
      if (mounted) setState(() => _settings = stored);
    } on BackupChannelError catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(errorText(e))));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('Albums to back up')),
    body: FutureBuilder<List<Album>>(
      future: widget.albums,
      builder: (context, snapshot) {
        if (snapshot.error case final error?) {
          return Center(
            child: Padding(
              padding: const EdgeInsets.all(32),
              child: Text(errorText(error), textAlign: TextAlign.center, style: context.texts.bodyLarge),
            ),
          );
        }
        final albums = snapshot.data;
        if (albums == null) return const Center(child: CircularProgressIndicator());
        return _list(albums);
      },
    ),
  );

  Widget _list(List<Album> albums) {
    final chosen = _settings.buckets;
    final all = chosen == null;
    final listed = {for (final album in albums) album.name};
    // A chosen album without photos yet stays on the list, so that it can be taken out.
    final rows = [
      ...albums,
      for (final name in chosen ?? const <String>[])
        if (!listed.contains(name)) Album(name, 0),
    ];
    return ListView(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
      children: [
        SunnyList(
          children: [
            MergeSemantics(
              child: SunnyRow(
                title: 'All albums',
                subtitle: 'Albums added later are backed up too.',
                onTap: _busy ? null : () => unawaited(_store(all ? _names(rows) : null)),
                trailing: Switch(
                  value: all,
                  onChanged: _busy ? null : (on) => unawaited(_store(on ? null : _names(rows))),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 12),
        if (rows.isEmpty)
          Text('No photos on this phone yet.', style: context.texts.bodyMedium)
        else
          SunnyList(children: [for (final album in rows) _row(album, chosen)]),
      ],
    );
  }

  Widget _row(Album album, List<String>? chosen) {
    final on = chosen == null || chosen.contains(album.name);
    final change = chosen == null || _busy
        ? null
        : (bool? value) => unawaited(
            _store(
              value ?? false
                  ? [...chosen, album.name]
                  : [
                      for (final name in chosen)
                        if (name != album.name) name,
                    ],
            ),
          );
    return MergeSemantics(
      child: SunnyRow(
        icon: album.name == 'Camera' ? LucideIcons.camera : LucideIcons.images,
        title: album.name,
        subtitle: '${count(album.count)} ${album.count == 1 ? 'photo' : 'photos'}',
        onTap: change == null ? null : () => change(!on),
        trailing: Checkbox(value: on, onChanged: change),
      ),
    );
  }

  /// Turning "All albums" off keeps every album that is there now, so nothing stops being backed up by surprise.
  static List<String> _names(List<Album> rows) => [for (final album in rows) album.name];
}
