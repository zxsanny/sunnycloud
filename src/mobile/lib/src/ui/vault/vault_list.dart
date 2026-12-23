import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../../vault_channel.dart';
import '../../vault_model.dart';
import '../parts.dart';
import '../theme.dart';
import 'vault_parts.dart';

/// The vaults the person can open, in the words and the order of the web's Vaults page.
class VaultListView extends StatelessWidget {
  const VaultListView({super.key, required this.model, required this.onCreate});

  final VaultModel model;
  final VoidCallback onCreate;

  @override
  Widget build(BuildContext context) {
    final own = [
      for (final vault in model.vaults)
        if (vault.sharedBy == null) vault,
    ];
    final shared = [
      for (final vault in model.vaults)
        if (vault.sharedBy != null) vault,
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 16,
      children: [
        if (model.gone case final name?) GoneVaultBanner(name),
        if (own.isNotEmpty) ..._group('Your vaults', own),
        if (shared.isNotEmpty) ..._group('Shared with you', shared),
        VaultButton('New vault', icon: LucideIcons.plus, onPressed: onCreate),
        Text(
          'Nobody can reset a vault. If you lose both its passphrase and its recovery key, its files are gone.',
          style: context.texts.bodySmall,
        ),
      ],
    );
  }

  List<Widget> _group(String title, List<ListedVault> vaults) => [
    SunnyLabel(title),
    SunnyList(children: [for (final vault in vaults) _row(vault)]),
  ];

  Widget _row(ListedVault vault) {
    final open = vault.inTrash ? null : () => model.choose(vault);
    return SunnyRow(
      icon: LucideIcons.lock,
      title: vault.name,
      subtitle: switch (vault) {
        ListedVault(inTrash: true) => 'In the Trash. Restore it on the web page.',
        ListedVault(sharedBy: final owner?, :final readOnly) => '$owner · ${readOnly ? 'Can view' : 'Can edit'}',
        _ => null,
      },
      onTap: open,
      trailing: open == null
          ? null
          : IconButton(icon: const Icon(LucideIcons.chevronRight), tooltip: 'Open ${vault.name}', onPressed: open),
    );
  }
}

/// The vault that the person wanted to open was erased, or its owner stopped sharing it.
class GoneVaultBanner extends StatelessWidget {
  const GoneVaultBanner(this.name, {super.key});

  final String name;

  @override
  Widget build(BuildContext context) =>
      SunnyBanner('“$name” cannot be opened any more.', 'It was deleted, or it is no longer shared with you.');
}
