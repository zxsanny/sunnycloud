import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../vault_model.dart';
import '../brand_mark.dart';
import '../parts.dart';
import '../theme.dart';
import 'vault_create.dart';
import 'vault_folder.dart';
import 'vault_list.dart';
import 'vault_parts.dart';
import 'vault_texts.dart';

/// The Vault tab of the v1.2 app, as drawn in `ui_mockups/android-vault.html` (approved 2026-12-17).
class VaultScreen extends StatefulWidget {
  const VaultScreen({super.key, required this.model});

  final VaultModel model;

  @override
  State<VaultScreen> createState() => _VaultScreenState();
}

class _VaultScreenState extends State<VaultScreen> {
  late var _open = widget.model.phase == VaultPhase.open;

  @override
  void initState() {
    super.initState();
    widget.model.addListener(_changed);
    unawaited(widget.model.channel.screenShown(true));
    // Another device may have changed something since the tab was open.
    unawaited(widget.model.refresh());
  }

  @override
  void dispose() {
    widget.model.removeListener(_changed);
    unawaited(widget.model.channel.screenShown(false));
    super.dispose();
  }

  /// A menu or a dialog that names a file goes away with the open vault.
  void _changed() {
    final open = widget.model.phase == VaultPhase.open;
    if (_open && !open) Navigator.of(context).popUntil((route) => route.isFirst);
    setState(() => _open = open);
  }

  Future<void> _create() async {
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (context) => CreateVaultPage(
          channel: widget.model.channel,
          // Two folders cannot have one name: only the first vault gets a name to start from.
          name: widget.model.vaults.any((vault) => vault.sharedBy == null) ? '' : 'Vault',
        ),
      ),
    );
    await widget.model.refresh();
  }

  @override
  Widget build(BuildContext context) {
    final model = widget.model;
    return switch (model.phase) {
      VaultPhase.open => VaultFolderView(model: model),
      VaultPhase.loading => const _Page(children: [LinearProgressIndicator(semanticsLabel: 'Looking for your vault')]),
      VaultPhase.none => _Page(children: _none(context, model.maxFileBytes!)),
      VaultPhase.list => _Page(
        children: [VaultListView(model: model, onCreate: () => unawaited(_create()))],
      ),
      VaultPhase.locked => _Page(
        vault: model,
        children: [
          for (final problem in model.problems) ProblemBanner(problem),
          _Locked(key: ValueKey(model.chosen!.id), model: model),
        ],
      ),
      VaultPhase.replaced => _Page(vault: model, children: _replaced(context)),
      VaultPhase.failed => _Page(
        children: [
          SunnyBanner('The vault cannot be shown.', vaultErrorText(model.failure!), danger: true),
          VaultButton('Try again', onPressed: () => unawaited(model.refresh())),
        ],
      ),
    };
  }

  List<Widget> _none(BuildContext context, int limit) => [
    if (widget.model.gone case final name?) GoneVaultBanner(name),
    const VaultSign(),
    Text('Keep some files to yourself', style: context.texts.titleLarge),
    Text(
      'Files in the vault are encrypted on this phone before they are sent. The server keeps them, but it cannot read '
      'their content or their names.',
      style: context.texts.bodyLarge,
    ),
    const VaultPoint(LucideIcons.keyRound, 'You open the vault with a passphrase that only you know.'),
    const VaultPoint(
      LucideIcons.triangleAlert,
      'If you lose both the passphrase and the recovery key, the files are gone.',
      strong: 'Nobody can reset it.',
    ),
    VaultPoint(
      LucideIcons.info,
      'The camera backup never goes into the vault. One file can be up to ${limitText(limit)}.',
    ),
    VaultButton('Create a vault', onPressed: () => unawaited(_create())),
  ];

  List<Widget> _replaced(BuildContext context) => [
    const SunnyBanner(
      'This is not the vault you opened here before.',
      'The server now offers an older copy of it, or a different one. Your passphrase was not tried on it.',
      danger: true,
    ),
    Text(
      'If you did not expect this, stop here and ask the person who runs the server. An old copy could still accept a '
      'passphrase that you have changed.',
      style: context.texts.bodyLarge,
    ),
    Text('It is expected after the server was restored from a backup.', style: context.texts.bodyLarge),
    TextButton(
      style: TextButton.styleFrom(foregroundColor: context.tokens.danger, minimumSize: const Size.fromHeight(44)),
      onPressed: () => unawaited(widget.model.acceptReplaced()),
      child: const Text('The server was restored from a backup', textAlign: TextAlign.center),
    ),
  ];
}

class _Page extends StatelessWidget {
  const _Page({required this.children, this.vault});

  final List<Widget> children;

  /// Set on the page of the chosen vault, from which the way back is the list.
  final VaultModel? vault;

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: vault == null,
    onPopInvokedWithResult: (popped, _) {
      if (!popped) vault?.leave();
    },
    child: Scaffold(
      appBar: AppBar(
        leading: vault == null
            ? null
            : IconButton(icon: const Icon(LucideIcons.chevronLeft), tooltip: 'Back', onPressed: vault!.leave),
        title: vault == null
            ? const Row(spacing: 12, children: [BrandMark(), Text('Vault')])
            : Text(vault!.chosen!.name),
      ),
      body: ListView(
        padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
        children: [for (final child in children) Padding(padding: const EdgeInsets.only(bottom: 16), child: child)],
      ),
    ),
  );
}

class _Locked extends StatefulWidget {
  const _Locked({super.key, required this.model});

  final VaultModel model;

  @override
  State<_Locked> createState() => _LockedState();
}

class _LockedState extends State<_Locked> {
  final _secret = TextEditingController();
  var _recovery = false;
  var _busy = false;
  String? _error;

  @override
  void dispose() {
    _secret.dispose();
    super.dispose();
  }

  Future<void> _open() async {
    if (_secret.text.isEmpty || _busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    final refused = await widget.model.unlock(_secret.text, recovery: _recovery);
    // An open vault has taken this page away.
    if (!mounted) return;
    setState(() {
      _busy = false;
      _error = refused == null ? null : vaultErrorText(refused);
    });
  }

  void _change() => setState(() {
    _recovery = !_recovery;
    _secret.clear();
    _error = null;
  });

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: 16,
    children: [
      const VaultSign(),
      Semantics(container: true, header: true, child: Text('The vault is locked', style: context.texts.titleLarge)),
      SecretField(
        key: ValueKey(_recovery),
        label: _recovery ? 'Recovery key' : 'Passphrase',
        controller: _secret,
        error: _error,
        hidden: !_recovery,
        enabled: !_busy,
        onChanged: (_) => setState(() => _error = null),
        onSubmitted: (_) => unawaited(_open()),
      ),
      VaultButton('Open', busy: _busy, onPressed: _secret.text.isEmpty ? null : () => unawaited(_open())),
      TextButton(
        onPressed: _busy ? null : _change,
        child: Text(_recovery ? 'Use the passphrase' : 'Use the recovery key'),
      ),
      Semantics(
        container: true,
        child: Text(
          'Opening takes a second or two. That is on purpose: it slows down anyone who tries to guess.',
          style: context.texts.bodySmall,
        ),
      ),
    ],
  );
}
