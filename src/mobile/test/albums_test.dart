import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sunnycloud_mobile/src/app.dart';

import 'native_side.dart';

/// Decision D35: Camera and Screenshots until the user chooses, and the Backup screen names what is left out.
void main() {
  late NativeSide native;

  const camera = {'name': 'Camera', 'count': 12};
  const whatsApp = {'name': 'WhatsApp Images', 'count': 3};
  const defaults = {
    'unmetered_only': true,
    'charging_only': false,
    'buckets': ['Camera', 'Screenshots'],
  };

  Future<void> open(WidgetTester tester, Map<String, Object?> status, {List<Map<String, Object?>>? albums}) async {
    tester.view.physicalSize = const Size(1080, 3600);
    tester.view.devicePixelRatio = 3;
    addTearDown(tester.view.reset);
    native = NativeSide(status)..albums = albums ?? [camera, whatsApp];
    await tester.pumpWidget(SunnyCloudApp());
    await tester.pumpAndSettle();
  }

  Future<void> openAlbums(WidgetTester tester) async {
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Albums to back up'));
    await tester.pumpAndSettle();
  }

  testWidgets('the Backup screen names the albums with photos that stay on the phone', (tester) async {
    // Act
    await open(tester, statusEvent({'settings': defaults}));

    // Assert
    expect(find.text('Not backed up: WhatsApp Images'), findsOneWidget);
  });

  testWidgets('nothing is named while every album is backed up or only shared photos are seen', (tester) async {
    // Arrange
    await open(tester, statusEvent({}));
    final all = find.textContaining('Not backed up').evaluate().length;

    // Act
    await native.send(statusEvent({'settings': defaults, 'access_level': 'limited', 'visible_now': 3}));
    await tester.pumpAndSettle();

    // Assert
    expect((all, find.textContaining('Not backed up').evaluate().length), (0, 0));
  });

  testWidgets('under limited access the banner counts what the phone shows now', (tester) async {
    // Act
    await open(tester, statusEvent({'access_level': 'limited', 'visible': 30, 'visible_now': 20, 'uploaded': 30}));

    // Assert
    expect(find.text('20 photos visible, tap to allow more'), findsOneWidget);
  });

  testWidgets('settings show the default albums, and a tick taken away is stored', (tester) async {
    // Arrange
    await open(tester, statusEvent({'settings': defaults}));
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    final shown = find.text('Camera, Screenshots').evaluate().length;
    await tester.tap(find.text('Albums to back up'));
    await tester.pumpAndSettle();

    // Act
    await tester.tap(find.text('Screenshots'));
    await tester.pumpAndSettle();

    // Assert
    expect(shown, 1);
    expect(native.sent.single.arguments, {
      'unmetered_only': true,
      'charging_only': false,
      'buckets': ['Camera'],
    });
    expect(find.text('0 photos'), findsNothing, reason: 'an album taken out with no photos leaves the list');
  });

  testWidgets('a chosen album without photos yet stays on the list', (tester) async {
    // Arrange
    await open(tester, statusEvent({'settings': defaults}));

    // Act
    await openAlbums(tester);

    // Assert
    expect(find.text('Screenshots'), findsOneWidget);
    expect(tester.widgetList<Checkbox>(find.byType(Checkbox)).map((box) => box.value), [true, false, true]);
  });

  testWidgets('"All albums" stores every album and turning it off keeps each one that is there', (tester) async {
    // Arrange
    await open(tester, statusEvent({'settings': defaults}));
    await openAlbums(tester);

    // Act
    await tester.tap(find.text('All albums'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('All albums'));
    await tester.pumpAndSettle();

    // Assert
    expect(native.sent.map((call) => (call.arguments as Map)['buckets']), [
      null,
      ['Camera', 'WhatsApp Images'],
    ]);
  });

  testWidgets('albums that cannot be listed are named as a failure on their page', (tester) async {
    // Arrange
    await open(tester, statusEvent({'settings': defaults}));
    native.refuse['listAlbums'] = PlatformException(code: 'Unexpected');
    await native.send(statusEvent({'settings': defaults, 'running': true}));
    await tester.pumpAndSettle();

    // Act
    await openAlbums(tester);

    // Assert
    expect(find.byType(Checkbox), findsNothing);
    expect(find.textContaining('Not backed up'), findsNothing);
    expect(native.albumReads, 2);
  });
}
