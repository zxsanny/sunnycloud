import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import '../theme.dart';

/// The sign of the vault above the first words of a page.
class VaultSign extends StatelessWidget {
  const VaultSign({super.key});

  @override
  Widget build(BuildContext context) => Align(
    alignment: Alignment.centerLeft,
    child: DecoratedBox(
      decoration: BoxDecoration(color: context.tokens.actionSubtle, borderRadius: BorderRadius.circular(10)),
      child: SizedBox.square(dimension: 56, child: Icon(LucideIcons.lock, color: context.tokens.onActionSubtle)),
    ),
  );
}

/// A line of text with an icon.
class VaultPoint extends StatelessWidget {
  const VaultPoint(this.icon, this.text, {super.key, this.strong});

  final IconData icon;
  final String text;

  /// The first words, in bold.
  final String? strong;

  @override
  Widget build(BuildContext context) => Row(
    crossAxisAlignment: CrossAxisAlignment.start,
    spacing: 12,
    children: [
      Padding(
        padding: const EdgeInsets.only(top: 2),
        child: Icon(icon, size: 20, color: context.tokens.text),
      ),
      Expanded(
        child: Text.rich(
          TextSpan(
            style: context.texts.bodyLarge,
            children: [
              if (strong case final words?) ...[
                TextSpan(
                  text: words,
                  style: const TextStyle(fontVariations: [FontVariation.weight(750)]),
                ),
                const TextSpan(text: ' '),
              ],
              TextSpan(text: text),
            ],
          ),
        ),
      ),
    ],
  );
}

/// A field for a passphrase or a recovery key. The keyboard is asked not to suggest and not to learn what is typed.
class SecretField extends StatelessWidget {
  const SecretField({
    super.key,
    required this.label,
    required this.controller,
    this.error,
    this.hidden = true,
    this.enabled = true,
    this.onChanged,
    this.onSubmitted,
  });

  final String label;
  final TextEditingController controller;
  final String? error;

  /// A recovery key is copied from paper, so it can be read while it is typed.
  final bool hidden;
  final bool enabled;
  final ValueChanged<String>? onChanged;
  final ValueChanged<String>? onSubmitted;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: 6,
    children: [
      ExcludeSemantics(child: Text(label, style: context.texts.titleMedium)),
      // Its own node: without it a screen reader reads the texts around the field as part of the field.
      Semantics(
        container: true,
        label: label,
        child: TextField(
          controller: controller,
          enabled: enabled,
          obscureText: hidden,
          enableSuggestions: false,
          autocorrect: false,
          enableIMEPersonalizedLearning: false,
          textCapitalization: hidden ? TextCapitalization.none : TextCapitalization.characters,
          minLines: hidden ? null : 2,
          maxLines: hidden ? 1 : 3,
          textInputAction: TextInputAction.done,
          style: hidden ? null : context.texts.bodyLarge?.copyWith(fontFamily: 'monospace'),
          decoration: InputDecoration(errorText: error),
          onChanged: onChanged,
          onSubmitted: onSubmitted,
        ),
      ),
    ],
  );
}

/// The one thing to do on a page. While it is [busy] it cannot be pressed again.
class VaultButton extends StatelessWidget {
  const VaultButton(this.label, {super.key, required this.onPressed, this.busy = false, this.icon});

  final String label;
  final VoidCallback? onPressed;
  final bool busy;
  final IconData? icon;

  @override
  Widget build(BuildContext context) => FilledButton.icon(
    onPressed: busy ? null : onPressed,
    icon: busy
        ? const SizedBox.square(dimension: 18, child: CircularProgressIndicator(strokeWidth: 2))
        : icon == null
        ? null
        : Icon(icon),
    label: Text(label),
  );
}
