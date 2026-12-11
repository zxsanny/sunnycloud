import 'package:flutter_test/flutter_test.dart';
import 'package:sunnycloud_mobile/src/app.dart';

import 'native_side.dart';

void main() {
  testWidgets('a phone without a session starts with the sign-in', (WidgetTester tester) async {
    // Arrange
    NativeSide(statusEvent({'signed_in': false, 'server_url': null}));

    // Act
    await tester.pumpWidget(SunnyCloudApp());
    await tester.pumpAndSettle();

    // Assert
    expect(find.text('Sign in with browser'), findsOneWidget);
  });
}
