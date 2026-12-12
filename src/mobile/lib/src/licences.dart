import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// The notices of the Rust crates and the hand-written phone entries (owner decision D36), written by
/// scripts/ci/mobile-build-native.sh with scripts/licences/notices.sh. Flutter lists the Dart packages itself.
const noticesAsset = 'assets/licences/notices.txt';

final _rule = '=' * 78;
final _thin = '-' * 78;
const _usedBy = 'Used by: ';

/// Splits the notices file into one entry per licence: a `=` rule, the licence name, `Used by: a 1.0, b 2.0`, a `-`
/// rule, then the licence text. Text before the first rule and a block without a `Used by:` line are not entries.
List<LicenseEntry> parseNotices(String text) {
  final entries = <LicenseEntry>[];
  for (final block in '\n$text'.split('\n$_rule\n').skip(1)) {
    final split = block.indexOf('\n$_thin\n');
    if (split < 0) continue;
    final head = block.substring(0, split).split('\n');
    final usedBy = head.where((line) => line.startsWith(_usedBy)).firstOrNull;
    if (usedBy == null) continue;
    final packages = usedBy
        .substring(_usedBy.length)
        .split(', ')
        .map((name) => name.trim())
        .where((name) => name.isNotEmpty)
        .toList();
    final body = block.substring(split + _thin.length + 2).trimRight();
    if (packages.isEmpty || body.isEmpty) continue;
    entries.add(LicenseEntryWithLineBreaks(packages, body));
  }
  return entries;
}

/// Adds the notices to Flutter's licence page. A build without the asset adds nothing and logs once.
void registerNotices([AssetBundle? bundle]) {
  LicenseRegistry.addLicense(() async* {
    final String text;
    try {
      text = await (bundle ?? rootBundle).loadString(noticesAsset, cache: false);
    } on FlutterError catch (error) {
      debugPrint('third-party notices not in this build ($noticesAsset): ${error.message}');
      return;
    }
    yield* Stream.fromIterable(parseNotices(text));
  });
}
