import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../backup_channel.dart';
import '../backup_status.dart';
import '../server_address.dart';
import 'brand_mark.dart';
import 'messages.dart';
import 'theme.dart';
import 'trust_warning.dart';

/// The way to the server's sign-in page. The server is the one of the build; native code checks its address first and
/// refuses plain HTTP before anything is sent.
class SignInScreen extends StatefulWidget {
  const SignInScreen({super.key, required this.channel, required this.deviceLabel});

  final BackupChannel channel;

  /// The phone's name, which becomes its folder on the server.
  final String deviceLabel;

  @override
  State<SignInScreen> createState() => _SignInScreenState();
}

class _SignInScreenState extends State<SignInScreen> {
  var _busy = false;
  String? _error;

  /// The user was warned about the server's certificate: the next tap goes on to the browser.
  var _warned = false;

  Future<void> _signIn() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    String? error;
    try {
      final trust = await widget.channel.setServer(serverAddress);
      if (trust == ServerTrust.userAdded && !_warned) {
        if (mounted) {
          setState(() {
            _busy = false;
            _warned = true;
          });
        }
        return;
      }
      await widget.channel.signIn(widget.deviceLabel);
    } on BackupChannelError catch (e) {
      error = errorText(e);
    }
    // After a sign-in the next status takes this screen away.
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = error;
    });
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Row(spacing: 12, children: [BrandMark(), Text('sunnycloud')])),
    body: ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Text('Back up your photos', style: context.texts.titleLarge),
        const SizedBox(height: 4),
        Text('Photos and videos go to ${Uri.parse(serverAddress).host}.', style: context.texts.bodySmall),
        const SizedBox(height: 24),
        if (_warned) ...[const TrustWarning(), const SizedBox(height: 16)],
        FilledButton.icon(
          onPressed: _busy ? null : () => unawaited(_signIn()),
          icon: _busy
              ? const SizedBox.square(dimension: 18, child: CircularProgressIndicator(strokeWidth: 2))
              : const Icon(LucideIcons.externalLink),
          label: Text(_warned ? 'Sign in anyway' : 'Sign in with browser'),
        ),
        if (_error case final message?) ...[
          const SizedBox(height: 12),
          Semantics(
            liveRegion: true,
            child: Text(message, style: context.texts.bodySmall?.copyWith(color: context.tokens.danger)),
          ),
        ],
        const SizedBox(height: 12),
        Text(
          'Your browser opens the sign-in page with the options the server offers, such as GitHub or Google. Then you '
          'come back here.',
          style: context.texts.bodySmall,
        ),
      ],
    ),
  );
}
