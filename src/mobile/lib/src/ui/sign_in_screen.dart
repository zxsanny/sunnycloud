import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../backup_channel.dart';
import '../backup_status.dart';
import 'brand_mark.dart';
import 'messages.dart';
import 'theme.dart';
import 'trust_warning.dart';

/// The server's address and the way to its sign-in page. The address is checked in native code, which refuses plain
/// HTTP before anything is sent.
class SignInScreen extends StatefulWidget {
  const SignInScreen({super.key, required this.channel, required this.deviceLabel, this.serverUrl});

  final BackupChannel channel;

  /// The phone's name, which becomes its folder on the server.
  final String deviceLabel;

  /// The server of the last session.
  final String? serverUrl;

  @override
  State<SignInScreen> createState() => _SignInScreenState();
}

class _SignInScreenState extends State<SignInScreen> {
  late final _address = TextEditingController(text: widget.serverUrl ?? 'https://');
  var _busy = false;
  String? _addressError;
  String? _signInError;

  /// The address whose certificate the user was warned about: the next tap with it goes on to the browser.
  String? _warnedFor;

  bool get _warned => _warnedFor != null && _warnedFor == _address.text.trim();

  @override
  void dispose() {
    _address.dispose();
    super.dispose();
  }

  Future<void> _signIn() async {
    setState(() {
      _busy = true;
      _addressError = null;
      _signInError = null;
    });
    final address = _address.text.trim();
    String? addressError;
    String? signInError;
    try {
      final trust = await widget.channel.setServer(address);
      if (trust == ServerTrust.userAdded && _warnedFor != address) {
        if (mounted) {
          setState(() {
            _busy = false;
            _warnedFor = address;
          });
        }
        return;
      }
      try {
        await widget.channel.signIn(widget.deviceLabel);
      } on BackupChannelError catch (e) {
        signInError = errorText(e);
      }
    } on BackupChannelError catch (e) {
      addressError = errorText(e);
    }
    // After a sign-in the next status takes this screen away.
    if (!mounted) return;
    setState(() {
      _busy = false;
      _addressError = addressError;
      _signInError = signInError;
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
        Text('Photos and videos go to your own sunnycloud server.', style: context.texts.bodySmall),
        const SizedBox(height: 24),
        TextField(
          controller: _address,
          enabled: !_busy,
          keyboardType: TextInputType.url,
          autocorrect: false,
          enableSuggestions: false,
          textInputAction: TextInputAction.go,
          onChanged: (_) => setState(() {}),
          onSubmitted: (_) => unawaited(_signIn()),
          decoration: InputDecoration(labelText: 'Server address', errorText: _addressError),
        ),
        if (_warned) ...[const SizedBox(height: 16), const TrustWarning()],
        const SizedBox(height: 16),
        FilledButton.icon(
          onPressed: _busy ? null : () => unawaited(_signIn()),
          icon: _busy
              ? const SizedBox.square(dimension: 18, child: CircularProgressIndicator(strokeWidth: 2))
              : const Icon(LucideIcons.externalLink),
          label: Text(_warned ? 'Sign in anyway' : 'Sign in with browser'),
        ),
        if (_signInError case final message?) ...[
          const SizedBox(height: 12),
          Semantics(
            liveRegion: true,
            child: Text(message, style: context.texts.bodySmall?.copyWith(color: context.tokens.danger)),
          ),
        ],
        const SizedBox(height: 12),
        Text(
          "Your browser opens your server's sign-in page with the options that server offers, such as GitHub or "
          'Google. Then you come back here.',
          style: context.texts.bodySmall,
        ),
      ],
    ),
  );
}
