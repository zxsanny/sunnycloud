import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sunnycloud_mobile/src/app.dart';
import 'package:sunnycloud_mobile/src/ui/android_settings.dart';

import 'native_side.dart';

/// AZ-4001: the battery state with the makers' help, and diagnostics shared only through native code.
void main() {
  late NativeSide native;

  Future<void> openSettings(WidgetTester tester, Map<String, Object?> status) async {
    tester.view.physicalSize = const Size(1080, 3600);
    tester.view.devicePixelRatio = 3;
    addTearDown(tester.view.reset);
    native = NativeSide(status);
    await tester.pumpWidget(SunnyCloudApp(platform: const PlatformParts(settingsSections: androidSettingsSections)));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
  }

  testWidgets('an optimised app says so and its row opens the system battery settings', (tester) async {
    // Arrange
    await openSettings(tester, statusEvent({'battery_exempt': false}));

    // Act
    await tester.tap(find.text('Battery optimised'));
    await tester.pumpAndSettle();

    // Assert
    expect(native.sent.map((call) => call.method), ['requestBatteryExemption']);
  });

  testWidgets('an exempt app shows its state and nothing to tap', (tester) async {
    // Act
    await openSettings(tester, statusEvent({'battery_exempt': true}));

    // Assert
    expect(find.text('Not battery optimised'), findsOneWidget);
    expect(find.text('Battery optimised'), findsNothing);
  });

  testWidgets('the help page shows the recorded steps of Xiaomi, Samsung and Huawei', (tester) async {
    // Arrange
    await openSettings(tester, statusEvent({}));

    // Act
    await tester.tap(find.text('Phone maker settings'));
    await tester.pumpAndSettle();

    // Assert
    for (final maker in makerSteps) {
      expect(find.text(maker.maker.toUpperCase()), findsOneWidget);
      for (final (index, step) in maker.steps.indexed) {
        expect(find.text('${index + 1}. $step'), findsOneWidget);
      }
    }
  });

  testWidgets('a declined export shows nothing and an accepted one asks native code again', (tester) async {
    // Arrange
    await openSettings(tester, statusEvent({}));
    native.refuse['exportDiagnostics'] = PlatformException(code: 'Declined');

    // Act
    await tester.tap(find.text('Share diagnostics'));
    await tester.pumpAndSettle();
    final afterDecline = find.byType(SnackBar).evaluate().length;
    native.refuse.remove('exportDiagnostics');
    await tester.tap(find.text('Share diagnostics'));
    await tester.pumpAndSettle();

    // Assert
    expect(afterDecline, 0);
    expect(native.sent.map((call) => call.method), ['exportDiagnostics', 'exportDiagnostics']);
  });
}
