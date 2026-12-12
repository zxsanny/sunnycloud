import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sunnycloud_mobile/src/app.dart';
import 'package:sunnycloud_mobile/src/backup_status.dart';
import 'package:sunnycloud_mobile/src/ui/format.dart';

import 'native_side.dart';

void main() {
  late NativeSide native;

  Future<void> open(WidgetTester tester, Map<String, Object?> status) async {
    tester.view.physicalSize = const Size(1080, 3600);
    tester.view.devicePixelRatio = 3;
    addTearDown(tester.view.reset);
    native = NativeSide(status);
    await tester.pumpWidget(SunnyCloudApp());
    await tester.pumpAndSettle();
  }

  group('backup status', () {
    testWidgets('a paused backup shows every count, the reason and the reference', (tester) async {
      // Act
      await open(
        tester,
        statusEvent({
          'visible': 19,
          'uploaded': 10,
          'pending': 5,
          'paused': 'QuotaExceeded',
          'skipped': {'gone': 1, 'name': 2, 'size': 1, 'failed': 0},
          'last_error': {'message': 'storage quota reached', 'correlation_id': 'c-81'},
        }),
      );

      // Assert
      expect(find.text('10 of 19 backed up · 5 waiting'), findsOneWidget);
      expect(find.textContaining('no room left'), findsOneWidget);
      expect(find.text('SKIPPED · 4'), findsOneWidget);
      expect(_countBeside('Gone before upload'), '1');
      expect(_countBeside('Name refused by the server'), '2');
      expect(_countBeside('Too large'), '1');
      expect(find.text('Failed'), findsNothing);
      expect(find.textContaining('storage quota reached. Reference c-81', findRichText: true), findsOneWidget);
    });

    for (final visible in [1, 20, 412]) {
      testWidgets('limited access names the $visible visible photos and no total', (tester) async {
        // Arrange
        await open(tester, statusEvent({'access_level': 'limited', 'visible': visible, 'uploaded': visible}));

        // Act
        await tester.tap(find.text('$visible photos visible, tap to allow more'));
        await tester.pump();

        // Assert
        expect(native.sent.single.method, 'requestPhotoAccess');
        expect(find.textContaining(RegExp(r'\bof \d'), findRichText: true), findsNothing);
      });
    }

    for (final (reason, shown) in [
      ('NoNetwork', 'No connection'),
      ('MeteredNetwork', 'Waiting for Wi-Fi'),
      ('AccountNotActive', 'Account not active'),
      ('UpgradeRequired', 'Please install version 2.'),
    ]) {
      testWidgets('the pause $reason is explained', (tester) async {
        // Act
        await open(
          tester,
          statusEvent({
            'paused': reason,
            'last_error': {'message': 'Please install version 2.', 'correlation_id': 'c-1'},
          }),
        );

        // Assert
        expect(find.text('Backup paused'), findsOneWidget);
        expect(find.text(shown), findsOneWidget);
      });
    }

    testWidgets('the numbers of the storage are shown when native sends them', (tester) async {
      // Act
      await open(
        tester,
        statusEvent({
          'paused': 'QuotaExceeded',
          'storage': {'used': 99600000000, 'total': 100000000000},
        }),
      );

      // Assert
      expect(find.textContaining('99.6 GB of 100 GB'), findsOneWidget);
    });

    testWidgets('without access the screen asks for it', (tester) async {
      // Arrange
      await open(tester, statusEvent({'access_level': 'denied', 'paused': 'PermissionDenied'}));

      // Act
      await tester.tap(find.text('Allow access'));
      await tester.pump();

      // Assert
      expect(native.sent.single.method, 'requestPhotoAccess');
    });

    testWidgets('many waiting photos offer the large backup until it was started', (tester) async {
      // Arrange
      await open(tester, statusEvent({'visible': 1208, 'uploaded': 342, 'pending': 866, 'running': true}));

      // Act
      await tester.tap(find.text('Start large backup'));
      await tester.pumpAndSettle();

      // Assert
      expect(native.sent.single.method, 'startLargeBackup');
      expect(find.text('Start large backup'), findsNothing);
    });
  });

  group('sign-in', () {
    testWidgets('a plain HTTP address is refused, an https address goes on to the browser', (tester) async {
      // Arrange
      await open(tester, statusEvent({'signed_in': false, 'server_url': null, 'device_label': 'Pixel 9'}));
      native.refuse['setServer'] = PlatformException(code: 'HttpsRequired');

      // Act
      await tester.enterText(find.byType(TextField), 'http://sunnycloud.test:8080');
      await tester.tap(find.text('Sign in with browser'));
      await tester.pumpAndSettle();

      // Assert
      const message = 'Use an address that starts with https://. sunnycloud does not sign in over plain HTTP.';
      expect(find.text(message), findsOneWidget);
      expect(native.sent.map((call) => call.method), ['setServer']);

      // Act
      native.refuse.clear();
      await tester.enterText(find.byType(TextField), 'https://sunnycloud.test');
      await tester.tap(find.text('Sign in with browser'));
      await tester.pumpAndSettle();

      // Assert
      expect(find.text(message), findsNothing);
      expect(native.sent.last.method, 'signIn');
      expect(native.sent.last.arguments, {'device_label': 'Pixel 9'});
    });
  });

  group('certificate added on the phone', () {
    testWidgets('the sign-in stops once at the warning and goes on with the second tap', (tester) async {
      // Arrange
      await open(tester, statusEvent({'signed_in': false, 'server_url': null, 'device_label': 'Pixel 9'}));
      native.trust = 'user_added';
      await tester.enterText(find.byType(TextField), 'https://cloud.home.lan');

      // Act
      await tester.tap(find.text('Sign in with browser'));
      await tester.pumpAndSettle();

      // Assert
      expect(find.text('Certificate added on this phone'), findsOneWidget);
      expect(native.sent.map((call) => call.method), ['setServer']);

      // Act
      await tester.tap(find.text('Sign in anyway'));
      await tester.pumpAndSettle();

      // Assert
      expect(native.sent.map((call) => call.method), ['setServer', 'setServer', 'signIn']);
    });

    testWidgets('another address needs its own warning', (tester) async {
      // Arrange
      await open(tester, statusEvent({'signed_in': false, 'server_url': null, 'device_label': 'Pixel 9'}));
      native.trust = 'user_added';
      await tester.enterText(find.byType(TextField), 'https://cloud.home.lan');
      await tester.tap(find.text('Sign in with browser'));
      await tester.pumpAndSettle();

      // Act
      await tester.enterText(find.byType(TextField), 'https://other.home.lan');
      await tester.pump();

      // Assert
      expect(find.text('Certificate added on this phone'), findsNothing);
      expect(find.text('Sign in with browser'), findsOneWidget);
    });

    for (final (trust, shown) in [('user_added', findsOneWidget), ('system', findsNothing)]) {
      testWidgets('settings warn about the server while it is $trust', (tester) async {
        // Arrange
        await open(tester, statusEvent({'server_trust': trust}));

        // Act
        await tester.tap(find.text('Settings'));
        await tester.pumpAndSettle();

        // Assert
        expect(find.text('Certificate added on this phone'), shown);
      });
    }
  });

  group('settings', () {
    testWidgets('a switch sends the change and shows what native stored', (tester) async {
      // Arrange
      await open(tester, statusEvent({}));
      await tester.tap(find.text('Settings'));
      await tester.pumpAndSettle();

      // Act
      await tester.tap(find.text('Only while charging'));
      await tester.pumpAndSettle();

      // Assert
      expect(native.sent.single.arguments, {'unmetered_only': true, 'charging_only': true, 'buckets': null});
      expect(tester.widgetList<Switch>(find.byType(Switch)).map((s) => s.value), [true, false]);

      // Act
      await native.send(
        statusEvent({
          'settings': {'unmetered_only': true, 'charging_only': true, 'buckets': null},
        }),
      );
      await tester.pumpAndSettle();

      // Assert
      expect(tester.widgetList<Switch>(find.byType(Switch)).map((s) => s.value), [true, true]);
    });

    testWidgets('the licences row opens the licence page', (tester) async {
      // Arrange
      await open(tester, statusEvent({}));
      await tester.tap(find.text('Settings'));
      await tester.pumpAndSettle();

      // Act
      await tester.tap(find.text('Open-source licences'));
      await tester.pumpAndSettle();

      // Assert
      expect(find.byType(LicensePage), findsOneWidget);
    });

    testWidgets('a sign-out is asked for once more', (tester) async {
      // Arrange
      await open(tester, statusEvent({}));
      await tester.tap(find.text('Settings'));
      await tester.pumpAndSettle();

      // Act
      await tester.tap(find.text('Sign out'));
      await tester.pumpAndSettle();
      final before = native.sent.length;
      await tester.tap(find.widgetWithText(TextButton, 'Sign out'));
      await tester.pumpAndSettle();

      // Assert
      expect(before, 0);
      expect(native.sent.single.method, 'signOut');
    });
  });

  test('counts and bytes are written as on the web', () {
    // Act
    final shown = [count(999), count(1208), count(1234567), bytes(999), bytes(1500), bytes(100000000000)];

    // Assert
    expect(shown, ['999', '1,208', '1,234,567', '999 B', '1.5 kB', '100 GB']);
  });

  test('the skipped counts add up', () {
    // Act
    const skipped = SkippedCounts(gone: 1, name: 2, size: 0, failed: 3);

    // Assert
    expect(skipped.total, 6);
    expect(skippedReasons(skipped), '1 gone, 2 names refused by the server, 3 failed');
  });
}

/// The number in the row with the title [reason].
String? _countBeside(String reason) {
  final row = find.ancestor(of: find.text(reason), matching: find.byType(InkWell));
  return (find.descendant(of: row, matching: find.byType(Text)).evaluate().last.widget as Text).data;
}
