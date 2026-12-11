import 'package:flutter/material.dart';
import 'package:lucide_icons_flutter/lucide_icons.dart';

import 'parts.dart';
import 'theme.dart';

/// Shown wherever the server is named while only a certificate added on the phone vouches for it (owner decision:
/// such servers are accepted, with this warning). The owner reviews the text.
class TrustWarning extends StatelessWidget {
  const TrustWarning({super.key});

  @override
  Widget build(BuildContext context) => Semantics(
    container: true,
    liveRegion: true,
    child: SunnyCard(
      children: [
        Row(
          spacing: 8,
          children: [
            Icon(LucideIcons.shieldAlert, color: context.tokens.warning),
            Expanded(child: Text('Certificate added on this phone', style: context.texts.titleMedium)),
          ],
        ),
        Text(
          'This phone trusts the server only because a certificate was added in its settings, not one that comes '
          'with the phone. That is normal for a private server with its own certificates. If you did not add it '
          'yourself, do not use this server: whoever issued that certificate can read your photos and your sign-in.',
          style: context.texts.bodySmall,
        ),
      ],
    ),
  );
}
