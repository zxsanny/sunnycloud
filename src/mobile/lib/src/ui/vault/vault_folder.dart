import 'dart:async';

import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../vault_channel.dart';
import '../../vault_model.dart';
import '../brand_mark.dart';
import '../format.dart';
import '../parts.dart';
import '../theme.dart';
import 'vault_parts.dart';
import 'vault_texts.dart';

/// A folder of the open vault.
class VaultFolderView extends StatelessWidget {
  const VaultFolderView({super.key, required this.model});

  final VaultModel model;

  @override
  Widget build(BuildContext context) {
    final inside = model.path.length > 1;
    return PopScope(
      canPop: !inside,
      onPopInvokedWithResult: (popped, _) {
        if (!popped) model.up();
      },
      child: Scaffold(
        appBar: AppBar(
          leading: inside
              ? IconButton(icon: const Icon(LucideIcons.chevronLeft), tooltip: 'Back', onPressed: model.up)
              : null,
          title: inside
              ? Text(model.path.last.name)
              : Row(
                  spacing: 12,
                  children: [
                    const BrandMark(),
                    Flexible(child: Text(model.chosen!.name, overflow: TextOverflow.ellipsis)),
                  ],
                ),
          actions: [
            TextButton.icon(
              onPressed: () => unawaited(model.lock()),
              icon: const Icon(LucideIcons.lock, size: 18),
              label: const Text('Lock'),
            ),
            const SizedBox(width: 8),
          ],
        ),
        body: Column(
          children: [
            Expanded(
              child: ListView(
                padding: const EdgeInsets.fromLTRB(16, 4, 16, 16),
                children: [
                  for (final problem in model.problems)
                    Padding(padding: const EdgeInsets.only(bottom: 12), child: ProblemBanner(problem)),
                  ..._rows(context),
                ],
              ),
            ),
            if (!model.chosen!.readOnly)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 16),
                child: VaultButton('Add a file', icon: LucideIcons.plus, onPressed: () => unawaited(model.add())),
              ),
          ],
        ),
      ),
    );
  }

  List<Widget> _rows(BuildContext context) {
    final entries = model.entries;
    final rows = [
      for (final entry in entries ?? const <VaultEntry>[])
        if (entry.name != null) _EntryRow(model: model, entry: entry),
      for (final transfer in model.transfers) _TransferRow(model: model, transfer: transfer),
      for (final entry in entries ?? const <VaultEntry>[])
        if (entry.name == null)
          SunnyRow(
            icon: LucideIcons.circleAlert,
            iconColor: context.tokens.danger,
            title: 'A name that cannot be read',
            subtitle: 'Changed or damaged on the server',
          ),
    ];
    return [
      if (model.listFailure case final failure?) ...[
        SunnyBanner('The folder could not be loaded.', vaultErrorText(failure), danger: true),
        TextButton(onPressed: () => unawaited(model.list()), child: const Text('Try again')),
      ] else if (entries == null)
        const LinearProgressIndicator(semanticsLabel: 'Loading the folder')
      else if (rows.isEmpty)
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 24),
          child: Text(
            model.chosen!.readOnly
                ? 'Nothing here yet.'
                : 'Nothing here yet. A file you add is encrypted on this phone before it is sent.',
            style: context.texts.bodySmall,
          ),
        ),
      if (rows.isNotEmpty) SunnyList(children: rows),
    ];
  }
}

/// Why a file was not added or saved. Nothing of a damaged file was saved, so that one is a danger and not a hint.
class ProblemBanner extends StatelessWidget {
  const ProblemBanner(this.problem, {super.key});

  final VaultProblem problem;

  @override
  Widget build(BuildContext context) {
    final (title, text) = problemText(problem);
    return SunnyBanner(title, text, danger: problem.error.code == 'FileDamaged');
  }
}

class _EntryRow extends StatelessWidget {
  const _EntryRow({required this.model, required this.entry});

  final VaultModel model;
  final VaultEntry entry;

  @override
  Widget build(BuildContext context) {
    final name = entry.name!;
    if (entry.folder) {
      void open() => model.enter(entry);
      return SunnyRow(
        icon: LucideIcons.folder,
        title: name,
        onTap: open,
        trailing: IconButton(icon: const Icon(LucideIcons.chevronRight), tooltip: 'Open $name', onPressed: open),
      );
    }
    void show() => unawaited(_showActions(context));
    return SunnyRow(
      icon: LucideIcons.fileText,
      title: name,
      subtitle: [
        if (entry.size case final size?) bytes(size),
        if (entry.updatedAt case final at?) MaterialLocalizations.of(context).formatShortDate(at),
      ].join(' · '),
      onTap: show,
      trailing: IconButton(icon: const Icon(LucideIcons.ellipsis), tooltip: 'Actions for $name', onPressed: show),
    );
  }

  Future<void> _showActions(BuildContext context) async {
    final danger = context.tokens.danger;
    final chosen = await showModalBottomSheet<Future<void> Function(BuildContext)>(
      context: context,
      showDragHandle: true,
      backgroundColor: context.tokens.raised,
      builder: (context) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 0, 16, 4),
              child: Text(entry.name!, style: context.texts.titleMedium),
            ),
            SunnyRow(
              icon: LucideIcons.download,
              title: 'Save to this phone',
              subtitle: 'Other apps can read the saved file',
              onTap: () => Navigator.pop(context, (_) => model.save(entry)),
            ),
            if (!model.chosen!.readOnly) ...[
              SunnyRow(icon: LucideIcons.pencil, title: 'Rename', onTap: () => Navigator.pop(context, _rename)),
              SunnyRow(
                icon: LucideIcons.trash2,
                title: 'Delete',
                color: danger,
                onTap: () => Navigator.pop(context, _delete),
              ),
            ],
          ],
        ),
      ),
    );
    if (chosen != null && context.mounted) await chosen(context);
  }

  Future<void> _rename(BuildContext context) => showDialog<void>(
    context: context,
    builder: (context) => _RenameDialog(model: model, entry: entry),
  );

  Future<void> _delete(BuildContext context) async {
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Delete this file?'),
        content: Text(entry.name!),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Cancel')),
          TextButton(
            style: TextButton.styleFrom(foregroundColor: context.tokens.danger),
            onPressed: () => Navigator.pop(context, true),
            child: const Text('Delete'),
          ),
        ],
      ),
    );
    if (sure != true || !context.mounted) return;
    final messages = ScaffoldMessenger.of(context);
    final refused = await model.delete(entry);
    if (refused != null) {
      messages.showSnackBar(SnackBar(content: Text('${entry.name} was not deleted. ${vaultErrorText(refused)}')));
    }
  }
}

class _RenameDialog extends StatefulWidget {
  const _RenameDialog({required this.model, required this.entry});

  final VaultModel model;
  final VaultEntry entry;

  @override
  State<_RenameDialog> createState() => _RenameDialogState();
}

class _RenameDialogState extends State<_RenameDialog> {
  late final _name = TextEditingController(text: widget.entry.plainName);
  var _busy = false;
  String? _error;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    setState(() {
      _busy = true;
      _error = null;
    });
    final refused = await widget.model.rename(widget.entry, _name.text);
    if (!mounted) return;
    if (refused == null) return Navigator.pop(context);
    setState(() {
      _busy = false;
      _error = vaultErrorText(refused);
    });
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: const Text('Rename'),
    content: Semantics(
      label: 'Name',
      child: TextField(
        controller: _name,
        autofocus: true,
        enabled: !_busy,
        enableSuggestions: false,
        enableIMEPersonalizedLearning: false,
        decoration: InputDecoration(errorText: _error),
        onSubmitted: (_) => unawaited(_save()),
      ),
    ),
    actions: [
      TextButton(onPressed: () => Navigator.pop(context), child: const Text('Cancel')),
      TextButton(onPressed: _busy ? null : () => unawaited(_save()), child: const Text('Rename')),
    ],
  );
}

class _TransferRow extends StatelessWidget {
  const _TransferRow({required this.model, required this.transfer});

  final VaultModel model;
  final VaultTransfer transfer;

  @override
  Widget build(BuildContext context) {
    final VaultTransfer(:name, :adding, :done, :total) = transfer;
    return SunnyRow(
      icon: adding ? LucideIcons.upload : LucideIcons.download,
      iconColor: context.tokens.action,
      title: name,
      under: Padding(
        padding: const EdgeInsets.only(top: 6),
        child: SunnyProgress(
          done: done,
          total: total,
          label: adding ? 'Encrypting and sending $name' : 'Fetching and decrypting $name',
        ),
      ),
      trailing: IconButton(
        icon: const Icon(LucideIcons.x),
        tooltip: 'Cancel $name',
        onPressed: () => unawaited(model.cancel(transfer)),
      ),
    );
  }
}
