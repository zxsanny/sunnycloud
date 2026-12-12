import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sunnycloud_mobile/src/licences.dart';

final _rule = '=' * 78;
final _thin = '-' * 78;

String _entry(String title, String usedBy, String text) => '$_rule\n$title\nUsed by: $usedBy\n$_thin\n$text\n';

void main() {
  group('parseNotices', () {
    test('three entries yield three licence entries with their packages and paragraphs', () {
      // Arrange
      final text = [
        _entry(
          'MIT License (MIT)',
          'serde 1.0.228, rustls 0.23.31',
          'Permission is hereby granted.\n\nTHE SOFTWARE IS PROVIDED "AS IS".',
        ),
        _entry('Apache License 2.0 (Apache-2.0)', 'ring 0.17.14', 'Licensed under the Apache License, Version 2.0.'),
        _entry('EFF large wordlist', 'EFF large wordlist', 'The EFF large wordlist is used under CC BY 3.0 US.'),
      ].join();

      // Act
      final entries = parseNotices(text);

      // Assert
      expect(entries.map((e) => e.packages.toList()), [
        ['serde 1.0.228', 'rustls 0.23.31'],
        ['ring 0.17.14'],
        ['EFF large wordlist'],
      ]);
      expect(entries.first.paragraphs.map((p) => p.text), [
        'Permission is hereby granted.',
        'THE SOFTWARE IS PROVIDED "AS IS".',
      ]);
    });

    test('an empty file and a header without entries yield none', () {
      // Act
      final fromEmpty = parseNotices('');
      final fromHeader = parseNotices('Third-party software\n');

      // Assert
      expect(fromEmpty, isEmpty);
      expect(fromHeader, isEmpty);
    });
  });

  group('registerNotices', () {
    testWidgets('a build without the asset adds no entry', (tester) async {
      // Arrange
      LicenseRegistry.reset();
      addTearDown(LicenseRegistry.reset);
      registerNotices(_MissingBundle());

      // Act
      final entries = await tester.runAsync(() => LicenseRegistry.licenses.toList());

      // Assert
      expect(entries, isEmpty);
    });
  });
}

class _MissingBundle extends CachingAssetBundle {
  @override
  Future<ByteData> load(String key) async => throw FlutterError('Unable to load asset: "$key".');
}
