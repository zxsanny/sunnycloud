import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sunnycloud_mobile/src/app.dart';
import 'package:sunnycloud_mobile/src/ui/ios_parts.dart';

import 'native_side.dart';

void main() {
  late NativeSide native;
  var now = DateTime(2026, 12, 13, 10);

  Map<String, Object?> running(int uploaded, {bool icloud = false}) => statusEvent({
    'running': true,
    'visible': 1000,
    'uploaded': uploaded,
    'pending': 1000 - uploaded,
    'settings': {'unmetered_only': true, 'charging_only': false, 'buckets': null, 'icloud_download': icloud},
  });

  Future<void> open(WidgetTester tester, Map<String, Object?> status) async {
    tester.view.physicalSize = const Size(1080, 3600);
    tester.view.devicePixelRatio = 3;
    addTearDown(tester.view.reset);
    native = NativeSide(status);
    await tester.pumpWidget(SunnyCloudApp(platform: iosParts(now: () => now)));
    await tester.pumpAndSettle();
  }

  testWidgets('the time left appears from what was uploaded while the app watched', (tester) async {
    // Arrange
    await open(tester, running(100));
    expect(find.text('All photos · keep the app open'), findsOneWidget);

    // Act: 30 photos in a minute, 870 to go.
    now = now.add(const Duration(minutes: 1));
    await native.send(running(130));
    await tester.pump();

    // Assert
    expect(find.text('All photos · about 29 min left · keep the app open'), findsOneWidget);
    expect(find.text('Start large backup'), findsNothing);
  });

  testWidgets('coming back to the app, the estimate starts again', (tester) async {
    // Arrange
    await open(tester, running(100));
    now = now.add(const Duration(minutes: 1));
    await native.send(running(130));
    await tester.pump();

    // Act
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    now = now.add(const Duration(hours: 2));
    await native.send(running(140));
    await tester.pump();

    // Assert
    expect(find.text('All photos · keep the app open'), findsOneWidget);
  });

  testWidgets('photos only in iCloud are named as the reason and left out of the time left', (tester) async {
    // Arrange
    Map<String, Object?> waiting(int uploaded) => {...running(uploaded), 'needs_download': 290};
    await open(tester, waiting(100));

    // Act: 30 photos in a minute, 870 pending of which 290 stay in iCloud.
    now = now.add(const Duration(minutes: 1));
    await native.send(waiting(130));
    await tester.pump();

    // Assert
    expect(
      find.text(
        'All photos · about 19 min left · keep the app open\n290 are only in iCloud: turn on the download in Settings',
      ),
      findsOneWidget,
    );
  });

  testWidgets('photos the iPhone has no room to copy are named and left out of the time left', (tester) async {
    // Arrange
    Map<String, Object?> waiting(int uploaded) => {...running(uploaded), 'needs_space': 290};
    await open(tester, waiting(100));

    // Act: 30 photos in a minute, 870 pending of which 290 wait for room.
    now = now.add(const Duration(minutes: 1));
    await native.send(waiting(130));
    await tester.pump();

    // Assert
    expect(
      find.text('All photos · about 19 min left · keep the app open\n290 wait for free space on this iPhone'),
      findsOneWidget,
    );
  });

  testWidgets('the iCloud download is off until the user turns it on; there are no albums', (tester) async {
    // Arrange
    await open(tester, running(100));
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    expect(tester.widget<Switch>(find.byType(Switch).last).value, isFalse);
    expect(find.text('Albums to back up'), findsNothing);

    // Act
    await tester.tap(find.text('Download originals from iCloud'));
    await tester.pump();

    // Assert
    final sent = native.sent.singleWhere((call) => call.method == 'updateSettings');
    expect((sent.arguments as Map)['icloud_download'], isTrue);
  });
}
