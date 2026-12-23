import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../vault_channel.dart';
import '../parts.dart';
import '../theme.dart';
import 'vault_parts.dart';
import 'vault_texts.dart';

/// Makes a vault: the passphrase, then the recovery key, which is shown once. There is no way back while the vault is
/// being made or the key is on the screen: nobody can show the key again.
class CreateVaultPage extends StatefulWidget {
  const CreateVaultPage({super.key, required this.channel, required this.name});

  final VaultChannel channel;

  /// What the name of the vault starts from.
  final String name;

  @override
  State<CreateVaultPage> createState() => _CreateVaultPageState();
}

class _CreateVaultPageState extends State<CreateVaultPage> {
  final _passphrase = TextEditingController();
  final _again = TextEditingController();
  late final _name = TextEditingController(text: widget.name);
  String? _nameError;
  String? _suggestion;
  String? _error;
  var _busy = false;
  String? _recoveryKey;
  var _written = false;

  @override
  void initState() {
    super.initState();
    unawaited(_suggest());
  }

  @override
  void dispose() {
    _passphrase.dispose();
    _again.dispose();
    _name.dispose();
    super.dispose();
  }

  Future<void> _suggest() async {
    final String suggestion;
    try {
      suggestion = await widget.channel.suggestPassphrase();
    } on VaultError {
      // The person can still type one; the suggestion is only an offer.
      return;
    }
    if (mounted) setState(() => _suggestion = suggestion);
  }

  void _use() => setState(() {
    _passphrase.text = _again.text = _suggestion ?? '';
    _error = null;
  });

  Future<void> _create() async {
    setState(() {
      _busy = true;
      _error = _nameError = null;
    });
    String? recoveryKey;
    String? error;
    String? nameError;
    try {
      recoveryKey = await widget.channel.create(_passphrase.text, _name.text.trim());
    } on VaultError catch (e) {
      switch (e.code) {
        case 'NameTaken':
          nameError = 'Your files already have a folder with this name. Choose another name for the vault.';
        case 'NameNotAllowed' || 'NameTooLong':
          nameError = vaultErrorText(e);
        default:
          error = vaultErrorText(e);
      }
    }
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = error;
      _nameError = nameError;
      _recoveryKey = recoveryKey;
      if (recoveryKey == null) return;
      _passphrase.clear();
      _again.clear();
      _suggestion = null;
    });
  }

  void _done() {
    setState(() => _recoveryKey = null);
    unawaited(widget.channel.recoveryKeyClosed());
    Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final recoveryKey = _recoveryKey;
    return PopScope(
      canPop: !_busy && recoveryKey == null,
      child: recoveryKey == null ? _form(context) : _key(context, recoveryKey),
    );
  }

  Widget _form(BuildContext context) {
    final differs = _again.text.isNotEmpty && _again.text != _passphrase.text;
    final ready = _name.text.trim().isNotEmpty && _passphrase.text.isNotEmpty && _again.text == _passphrase.text;
    return _Page(
      title: 'New vault',
      children: [
        Text(
          'You type the passphrase each time you open the vault. The easiest strong one is six random words. To share the '
          'vault you tell people its passphrase, so give each vault a passphrase of its own.',
          style: context.texts.bodyLarge,
        ),
        if (_suggestion case final suggestion?)
          SunnyCard(
            children: [
              const SunnyLabel('Suggested for you'),
              Text(suggestion, style: context.texts.bodyLarge?.copyWith(fontFamily: 'monospace')),
              Wrap(
                spacing: 8,
                children: [
                  OutlinedButton(onPressed: _busy ? null : _use, child: const Text('Use this one')),
                  TextButton(onPressed: _busy ? null : () => unawaited(_suggest()), child: const Text('Another')),
                ],
              ),
            ],
          ),
        SecretField(
          label: 'Passphrase',
          controller: _passphrase,
          error: _error,
          enabled: !_busy,
          onChanged: (_) => setState(() => _error = null),
        ),
        SecretField(
          label: 'Passphrase again',
          controller: _again,
          error: differs ? 'The two are not the same.' : null,
          enabled: !_busy,
          onChanged: (_) => setState(() {}),
        ),
        Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: 6,
          children: [
            ExcludeSemantics(child: Text('Name of the vault', style: context.texts.titleMedium)),
            Semantics(
              container: true,
              label: 'Name of the vault',
              child: TextField(
                controller: _name,
                enabled: !_busy,
                textCapitalization: TextCapitalization.sentences,
                decoration: InputDecoration(
                  errorText: _nameError,
                  errorMaxLines: 3,
                  helperText: 'The server can read this name, unlike the names inside the vault.',
                  helperMaxLines: 3,
                ),
                onChanged: (_) => setState(() => _nameError = null),
              ),
            ),
          ],
        ),
        VaultButton('Create the vault', busy: _busy, onPressed: ready ? () => unawaited(_create()) : null),
        Text(
          'At least 12 characters. The check runs on this phone; the passphrase never leaves it.',
          style: context.texts.bodySmall,
        ),
      ],
    );
  }

  Widget _key(BuildContext context, String recoveryKey) => _Page(
    title: 'Recovery key',
    back: false,
    children: [
      Text(
        'It opens the vault if you forget the passphrase. It is shown only now, and nobody can show it again.',
        style: context.texts.bodyLarge,
      ),
      SunnyCard(
        children: [
          Text(
            _lines(recoveryKey),
            style: context.texts.bodyLarge?.copyWith(
              fontFamily: 'monospace',
              fontSize: 17,
              height: 1.9,
              wordSpacing: 6,
            ),
          ),
        ],
      ),
      const VaultPoint(
        LucideIcons.pencil,
        'and keep it away from this phone. Anyone who has it can open the vault.',
        strong: 'Write it on paper',
      ),
      CheckboxListTile(
        value: _written,
        onChanged: (written) => setState(() => _written = written ?? false),
        title: Text('I have written it down', style: context.texts.bodyLarge),
        controlAffinity: ListTileControlAffinity.leading,
        contentPadding: EdgeInsets.zero,
      ),
      VaultButton('Open the vault', onPressed: _written ? _done : null),
    ],
  );

  /// Three groups to a line, as on the drawing: easier to copy by hand and to compare.
  static String _lines(String recoveryKey) {
    final groups = recoveryKey.split('-');
    return [for (var i = 0; i < groups.length; i += 3) groups.skip(i).take(3).join(' ')].join('\n');
  }
}

class _Page extends StatelessWidget {
  const _Page({required this.title, required this.children, this.back = true});

  final String title;
  final bool back;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(
      automaticallyImplyLeading: false,
      leading: back
          ? IconButton(
              icon: const Icon(LucideIcons.chevronLeft),
              tooltip: 'Back',
              onPressed: () => unawaited(Navigator.of(context).maybePop()),
            )
          : null,
      title: Text(title),
    ),
    body: ListView(
      padding: const EdgeInsets.fromLTRB(16, 4, 16, 24),
      children: [for (final child in children) Padding(padding: const EdgeInsets.only(bottom: 16), child: child)],
    ),
  );
}
