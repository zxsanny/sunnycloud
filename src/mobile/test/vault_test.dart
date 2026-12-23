import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:sunnycloud_mobile/src/app.dart';

import 'native_side.dart';
import 'vault_side.dart';

void main() {
  late VaultSide vault;

  Future<void> open(WidgetTester tester, VaultSide side) async {
    vault = side;
    tester.view.physicalSize = const Size(1080, 3600);
    tester.view.devicePixelRatio = 3;
    addTearDown(tester.view.reset);
    NativeSide(statusEvent({'vault': true}));
    await tester.pumpWidget(SunnyCloudApp());
    await tester.pumpAndSettle();
    await tester.tap(find.text('Vault'));
    await tester.pumpAndSettle();
  }

  /// Goes from the list to the page of the vault with this name.
  Future<void> choose(WidgetTester tester, String name) async {
    await tester.tap(find.byTooltip('Open $name'));
    await tester.pumpAndSettle();
  }

  Finder field(String label) => find.descendant(
    of: find.byWidgetPredicate((widget) => widget is Semantics && widget.properties.label == label),
    matching: find.byType(TextField),
  );

  Future<void> press(WidgetTester tester, String button) async {
    await tester.tap(find.text(button));
    await tester.pumpAndSettle();
  }

  bool enabled(WidgetTester tester, String button) => tester
      .widget<ButtonStyleButton>(find.ancestor(of: find.text(button), matching: find.bySubtype<ButtonStyleButton>()))
      .enabled;

  testWidgets('only an app with the vault has the tab', (tester) async {
    // Arrange
    NativeSide(statusEvent({}));

    // Act
    await tester.pumpWidget(SunnyCloudApp());
    await tester.pumpAndSettle();

    // Assert
    expect(find.text('Settings'), findsOneWidget);
    expect(find.text('Vault'), findsNothing);
  });

  testWidgets('a new vault: the reason of a refusal comes from native code, the recovery key is shown once', (
    tester,
  ) async {
    // Arrange
    await open(tester, VaultSide(state: 'none'));
    final limit = find.textContaining('One file can be up to 100 MB', findRichText: true);
    expect(limit, findsOneWidget);
    await press(tester, 'Create a vault');

    expect(tester.widget<TextField>(field('Name of the vault')).controller!.text, 'Vault');

    // Act: a weak one first, then the suggestion.
    await tester.enterText(field('Passphrase'), 'summer2026!!');
    await tester.enterText(field('Passphrase again'), 'summer');
    await tester.pump();
    final whileDifferent = enabled(tester, 'Create the vault');
    await tester.enterText(field('Passphrase again'), 'summer2026!!');
    await tester.pump();
    vault.refuse['create'] = refusal('PassphraseTooWeak');
    await press(tester, 'Create the vault');
    final reason = find.text('Too easy to guess. Add more words, or use the suggested one.').evaluate().length;
    await press(tester, 'Use this one');
    await press(tester, 'Create the vault');

    // Assert
    expect(whileDifferent, isFalse);
    expect(reason, 1);
    expect(vault.calls('create').map((call) => (call.arguments as Map)['passphrase']), [
      'summer2026!!',
      VaultSide.suggestion,
    ]);
    expect(find.text('60RK 4CSM 6MV3\nEE1S 78XK RF9Y\n7X04 2GJ3 8H2M\nCHT8 9554 PK2D\n9S7Z 851Y'), findsOneWidget);
    expect(enabled(tester, 'Open the vault'), isFalse);

    // Act: the phone's own way back does not take the key away.
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    await press(tester, 'I have written it down');
    await press(tester, 'Open the vault');

    // Assert
    expect(vault.calls('recoveryKeyClosed'), hasLength(1));
    expect(find.textContaining('60RK'), findsNothing);
    expect(find.text('Add a file'), findsOneWidget);
  });

  testWidgets('own vaults come first, then the shared ones; one in the Trash does not open', (tester) async {
    // Arrange
    final side = VaultSide()
      ..vaults = [
        listed('papers', 'Papers'),
        listed('old', 'Old', inTrash: true),
        listed('share', 'Family', sharedBy: 'Bob', readOnly: true),
        listed('share2', 'Trip', sharedBy: 'Eve'),
      ];
    await open(tester, side);

    // Assert
    double top(String text) => tester.getTopLeft(find.text(text)).dy;
    final order = ['YOUR VAULTS', 'Papers', 'Old', 'SHARED WITH YOU', 'Family', 'Trip', 'New vault'].map(top).toList();
    expect(order, [...order]..sort());
    expect(find.text('Bob · Can view'), findsOneWidget);
    expect(find.text('Eve · Can edit'), findsOneWidget);
    expect(find.textContaining('In the Trash'), findsOneWidget);

    // Act: the one in the Trash, then a shared one and the way back.
    await press(tester, 'Old');
    expect(find.text('The vault is locked'), findsNothing);
    await choose(tester, 'Family');
    await tester.enterText(field('Passphrase'), 'the words of Bob');
    await tester.pump();
    vault.refuse['unlock'] = refusal('WrongPassphrase');
    await press(tester, 'Open');
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();

    // Assert
    expect(vault.calls('unlock').single.arguments, {'id': 'share', 'passphrase': 'the words of Bob'});
    expect(find.text('Papers'), findsOneWidget);
  });

  testWidgets('a further vault needs a name of its own', (tester) async {
    // Arrange
    await open(tester, VaultSide());
    await press(tester, 'New vault');
    await press(tester, 'Use this one');
    final unnamed = enabled(tester, 'Create the vault');

    // Act
    vault.refuse['create'] = refusal('NameTaken');
    await tester.enterText(field('Name of the vault'), ' Papers ');
    await tester.pump();
    await press(tester, 'Create the vault');

    // Assert
    expect(unnamed, isFalse);
    expect((vault.calls('create').single.arguments as Map)['name'], 'Papers');
    expect(find.textContaining('already have a folder with this name'), findsOneWidget);
  });

  testWidgets('a vault that may only be viewed offers no change', (tester) async {
    // Arrange
    final side = VaultSide(state: 'open')..vaults = [listed('share', 'Family', sharedBy: 'Bob', readOnly: true)];
    side.folders['root'] = [row('w', 'Will.odt')];
    await open(tester, side);

    // Act
    await press(tester, 'Will.odt');

    // Assert
    expect(find.text('Family'), findsOneWidget);
    expect(find.text('Save to this phone'), findsOneWidget);
    for (final change in ['Add a file', 'Rename', 'Delete']) {
      expect(find.text(change), findsNothing);
    }
  });

  testWidgets('a vault that is gone leads back to the list, which says so', (tester) async {
    // Arrange
    final side = VaultSide()..vaults = [listed('papers', 'Papers'), listed('share', 'Family', sharedBy: 'Bob')];
    await open(tester, side);
    await choose(tester, 'Family');

    // Act
    side.vaults = [listed('papers', 'Papers')];
    vault.refuse['unlock'] = refusal('NoVault');
    await tester.enterText(field('Passphrase'), 'a passphrase');
    await tester.pump();
    await press(tester, 'Open');

    // Assert
    expect(find.textContaining('“Family” cannot be opened any more.', findRichText: true), findsOneWidget);
    expect(find.text('Papers'), findsOneWidget);
  });

  for (final outcome in ['opens', 'is refused']) {
    testWidgets('a vault that $outcome after the way back to the list leaves the list as it is', (tester) async {
      // Arrange
      await open(tester, VaultSide());
      await choose(tester, 'Papers');
      final answer = vault.hold['unlock'] = Completer<void>();
      await tester.enterText(field('Passphrase'), 'a passphrase');
      await tester.pump();
      await tester.tap(find.text('Open'));
      await tester.pump();

      // Act
      await tester.tap(find.byTooltip('Back'));
      await tester.pump();
      if (outcome == 'is refused') vault.lateRefusal = refusal('NotTheKnownVault');
      answer.complete();
      await tester.pumpAndSettle();

      // Assert
      expect(find.byTooltip('Open Papers'), findsOneWidget);
    });
  }

  testWidgets('a vault that is no longer shared closes, and the list says so', (tester) async {
    // Arrange
    final side = VaultSide(state: 'open')..vaults = [listed('share', 'Family', sharedBy: 'Bob')];
    side.folders['root'] = [row('w', 'Will.odt')];
    await open(tester, side);
    final shown = find.text('Will.odt').evaluate().length;

    // Act: the app comes back to the front.
    side.vaultsOnceLocked = [listed('papers', 'Papers')];
    vault.refuse['list'] = refusal('NotFound');
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pumpAndSettle();

    // Assert
    expect(shown, 1);
    expect(find.text('Will.odt'), findsNothing);
    expect(find.textContaining('cannot be opened any more', findRichText: true), findsOneWidget);
  });

  testWidgets('a wrong passphrase leaves the vault closed, the recovery key opens it', (tester) async {
    // Arrange
    await open(tester, VaultSide());
    await choose(tester, 'Papers');

    // Act
    vault.refuse['unlock'] = refusal('WrongPassphrase');
    await tester.enterText(field('Passphrase'), 'wrong passphrase');
    await tester.pump();
    await press(tester, 'Open');
    final refused = find.text('This passphrase does not open the vault.').evaluate().length;
    expect(tester.getSemantics(field('Passphrase')).label, contains('Passphrase'));
    await press(tester, 'Use the recovery key');
    await tester.enterText(field('Recovery key'), VaultSide.recoveryKey);
    await tester.pump();
    await press(tester, 'Open');

    // Assert
    expect(refused, 1);
    expect((vault.calls('unlockWithRecovery').single.arguments as Map)['recovery_key'], VaultSide.recoveryKey);
    expect(find.text('Lock'), findsOneWidget);
  });

  testWidgets('another vault than before is opened only after the person says it is expected', (tester) async {
    // Arrange
    await open(tester, VaultSide());
    await choose(tester, 'Papers');
    vault.refuse['unlock'] = refusal('NotTheKnownVault');
    await tester.enterText(field('Passphrase'), 'a passphrase');
    await tester.pump();
    await press(tester, 'Open');
    final warned = find.textContaining('This is not the vault you opened here before', findRichText: true);
    expect(warned, findsOneWidget);

    // Act: neither another tab nor time makes the app forget it.
    await press(tester, 'Backup');
    await press(tester, 'Vault');
    expect(warned, findsOneWidget);
    expect(vault.calls('forgetKnownVault'), isEmpty);
    await press(tester, 'The server was restored from a backup');

    // Assert
    expect(vault.calls('forgetKnownVault'), hasLength(1));
    expect(find.text('The vault is locked'), findsOneWidget);
  });

  testWidgets('the rows: folders, files, files on their way and names that cannot be read', (tester) async {
    // Arrange
    final side = VaultSide(state: 'open');
    side.folders['root'] = [row('t', 'Taxes', folder: true), row('p', 'Passport scan.pdf'), row('x', null)];
    side.folders['t'] = [row('i', 'Invoice.pdf')];
    await open(tester, side);

    // Act
    await vault.send(
      transfers: [
        {'id': 1, 'name': 'Medical records.zip', 'adding': true, 'done': 62, 'total': 100},
      ],
    );
    await tester.pumpAndSettle();

    // Assert
    expect(find.text('2.1 MB · Dec 14, 2026'), findsOneWidget);
    expect(find.text('A name that cannot be read'), findsOneWidget);
    expect(tester.widget<LinearProgressIndicator>(find.byType(LinearProgressIndicator)).value, 0.62);

    // Act
    await tester.tap(find.byTooltip('Cancel Medical records.zip'));
    await tester.tap(find.byTooltip('Open Taxes'));
    await tester.pumpAndSettle();
    final inside = find.text('Invoice.pdf').evaluate().length;
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();

    // Assert
    expect((vault.calls('cancelTransfer').single.arguments as Map)['id'], 1);
    expect(inside, 1);
    expect(find.text('Passport scan.pdf'), findsOneWidget);
  });

  testWidgets('a file that is too large or damaged is named with the reason, a closed dialog is not', (tester) async {
    // Arrange
    final side = VaultSide(state: 'open');
    side.folders['root'] = [row('w', 'Will.odt')];
    await open(tester, side);
    final problem = find.textContaining('was not', findRichText: true);

    // Act, Assert
    vault.refuse['addFile'] = refusal('FileTooLarge', {'name': 'Holiday.mov', 'size': 412000000, 'limit': 104857600});
    await press(tester, 'Add a file');
    expect(
      find.text(
        'Holiday.mov was not added. It is 412 MB. A file in the vault can be up to 100 MB.',
        findRichText: true,
      ),
      findsOneWidget,
    );

    vault.refuse['saveFile'] = refusal('FileDamaged', {'name': 'Will.odt'});
    await press(tester, 'Will.odt');
    await press(tester, 'Save to this phone');
    expect(
      find.text('Will.odt was not saved. It was changed or damaged on the server.', findRichText: true),
      findsOneWidget,
    );
    expect(problem, findsOneWidget);

    vault.refuse['addFile'] = refusal('Cancelled');
    await press(tester, 'Add a file');
    expect(problem, findsNothing);
  });

  testWidgets('rename starts from the name and stays open with the reason of a refusal', (tester) async {
    // Arrange
    final side = VaultSide(state: 'open');
    side.folders['root'] = [row('w', 'Will.odt')];
    await open(tester, side);
    await press(tester, 'Will.odt');
    await press(tester, 'Rename');
    expect(find.descendant(of: find.byType(AlertDialog), matching: find.text('Will.odt')), findsOneWidget);

    // Act
    vault.refuse['rename'] = refusal('NameTaken');
    await tester.enterText(field('Name'), 'Passport.pdf');
    await tester.tap(find.widgetWithText(TextButton, 'Rename'));
    await tester.pumpAndSettle();
    final refused = find.text('The folder has this name already.').evaluate().length;
    await tester.tap(find.widgetWithText(TextButton, 'Rename'));
    await tester.pumpAndSettle();

    // Assert
    expect(refused, 1);
    expect(vault.calls('rename').last.arguments, {'id': 'w', 'name': 'Passport.pdf'});
    expect(find.byType(AlertDialog), findsNothing);
  });

  testWidgets('the lock takes every name off the screen, also from an open menu', (tester) async {
    // Arrange
    final side = VaultSide(state: 'open');
    side.folders['root'] = [row('w', 'Will.odt')];
    await open(tester, side);
    await press(tester, 'Will.odt');

    // Act: native code locks it by itself.
    vault.state = 'locked';
    await vault.send();
    await tester.pumpAndSettle();

    // Assert
    expect(find.text('Will.odt'), findsNothing);
    // A screen reader hears the heading by itself, not as a part of the field below it.
    expect(
      tester.getSemantics(find.text('The vault is locked')),
      isSemantics(label: 'The vault is locked', isHeader: true),
    );
  });

  testWidgets('the phone makes no picture of the Vault tab, locked or open, until another tab is chosen', (
    tester,
  ) async {
    // Arrange
    await open(tester, VaultSide());
    await choose(tester, 'Papers');
    final whileLocked = [for (final call in vault.calls('screenShown')) call.arguments];
    await tester.enterText(field('Passphrase'), VaultSide.suggestion);
    await tester.pump();
    await press(tester, 'Open');
    expect(find.text('Lock'), findsOneWidget);

    // Act
    await press(tester, 'Backup');

    // Assert
    expect(whileLocked, [
      {'shown': true},
    ]);
    expect(
      [for (final call in vault.calls('screenShown')) call.arguments],
      [
        {'shown': true},
        {'shown': false},
      ],
    );
  });

  test('no rule for passphrases, no key and no cipher is in the Dart code', () {
    // Arrange
    final sources = Directory('lib')
        .listSync(recursive: true)
        .whereType<File>()
        .where((file) => file.path.endsWith('.dart'));

    // Act
    final found = [
      for (final file in sources)
        for (final pattern in ['zxcvbn', 'package:crypto', 'pointycastle', 'argon', r'\.length\s*[<>]=?\s*12\b'])
          if (RegExp(pattern, caseSensitive: false).hasMatch(file.readAsStringSync())) '${file.path}: $pattern',
    ];

    // Assert
    expect(sources, isNotEmpty);
    expect(found, isEmpty);
  });
}
