import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import 'theme.dart';

/// A framed panel of the status screen.
class SunnyCard extends StatelessWidget {
  const SunnyCard({super.key, required this.children, this.centered = false});

  final List<Widget> children;
  final bool centered;

  @override
  Widget build(BuildContext context) => _Panel(
    padding: EdgeInsets.symmetric(horizontal: 16, vertical: centered ? 32 : 16),
    child: Column(
      spacing: 12,
      crossAxisAlignment: centered ? CrossAxisAlignment.center : CrossAxisAlignment.stretch,
      children: children,
    ),
  );
}

/// Rows in one frame with a line between them.
class SunnyList extends StatelessWidget {
  const SunnyList({super.key, required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => _Panel(
    child: Column(
      children: [
        for (final (i, child) in children.indexed) ...[
          if (i > 0) Divider(height: 1, thickness: 1, color: context.tokens.border),
          child,
        ],
      ],
    ),
  );
}

class _Panel extends StatelessWidget {
  const _Panel({required this.child, this.padding = EdgeInsets.zero});

  final Widget child;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) => Material(
    color: context.tokens.raised,
    clipBehavior: Clip.antiAlias,
    shape: RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(14),
      side: BorderSide(color: context.tokens.border),
    ),
    child: Padding(padding: padding, child: child),
  );
}

class SunnyRow extends StatelessWidget {
  const SunnyRow({
    super.key,
    required this.title,
    this.subtitle,
    this.under,
    this.icon,
    this.iconColor,
    this.trailing,
    this.onTap,
    this.color,
  });

  final String title;
  final String? subtitle;

  /// Under the title, where a line of text is not enough.
  final Widget? under;
  final IconData? icon;
  final Color? iconColor;
  final Widget? trailing;
  final VoidCallback? onTap;
  final Color? color;

  @override
  Widget build(BuildContext context) => InkWell(
    onTap: onTap,
    child: ConstrainedBox(
      constraints: const BoxConstraints(minHeight: 56),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
        child: Row(
          spacing: 12,
          children: [
            if (icon != null) Icon(icon, color: iconColor ?? color ?? context.tokens.textSecondary),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(title, style: context.texts.bodyMedium?.copyWith(color: color)),
                  if (subtitle != null) Text(subtitle!, style: context.texts.bodySmall),
                  ?under,
                ],
              ),
            ),
            ?trailing,
          ],
        ),
      ),
    ),
  );
}

/// The heading above a list.
class SunnyLabel extends StatelessWidget {
  const SunnyLabel(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 4),
    child: Semantics(
      header: true,
      label: text,
      child: ExcludeSemantics(child: Text(text.toUpperCase(), style: context.texts.labelSmall)),
    ),
  );
}

class SunnyChip extends StatelessWidget {
  const SunnyChip(this.text, {super.key, required this.icon, this.warning = false});

  final String text;
  final IconData icon;
  final bool warning;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final ink = warning ? t.onWarningFill : t.text;
    return DecoratedBox(
      decoration: ShapeDecoration(color: warning ? t.warningFill : t.sunken, shape: const StadiumBorder()),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          spacing: 6,
          children: [
            Icon(icon, size: 14, color: ink),
            Text(text, style: context.texts.labelSmall?.copyWith(color: ink, letterSpacing: 0)),
          ],
        ),
      ),
    );
  }
}

class SunnyProgress extends StatelessWidget {
  const SunnyProgress({
    super.key,
    required this.done,
    required this.total,
    this.paused = false,
    this.label = 'Photos backed up',
  });

  final int done;
  final int total;
  final bool paused;
  final String label;

  @override
  Widget build(BuildContext context) => LinearProgressIndicator(
    value: total == 0 ? 0 : done / total,
    minHeight: 6,
    borderRadius: BorderRadius.circular(3),
    backgroundColor: context.tokens.sunken,
    color: paused ? context.tokens.warning : context.tokens.action,
    semanticsLabel: paused ? '$label, paused' : label,
  );
}

/// A message that stands in the page: [title] in bold, then what it means.
class SunnyBanner extends StatelessWidget {
  const SunnyBanner(this.title, this.text, {super.key, this.danger = false});

  final String title;
  final String text;
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final t = context.tokens;
    final ink = danger ? t.onDangerFill : t.onWarningFill;
    return Semantics(
      container: true,
      liveRegion: true,
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: danger ? t.dangerFill : t.warningFill,
          borderRadius: BorderRadius.circular(10),
        ),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: 12,
            children: [
              Icon(LucideIcons.triangleAlert, size: 20, color: ink),
              Expanded(
                child: Text.rich(
                  TextSpan(
                    text: title,
                    style: context.texts.titleMedium?.copyWith(color: ink),
                    children: [
                      TextSpan(
                        text: ' $text',
                        style: context.texts.bodyMedium?.copyWith(color: ink),
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
