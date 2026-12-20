# Decisions: Android vault screens make no picture (loop 11)

## D1 The unlock page is secure too — auto-applied
The queue item's outcome names "its lock screen with a typed passphrase" as covered, its check says "lock or leave →
secure off". Applied: secure while the Vault tab is on screen in every state; it ends when the tab leaves, not at the lock.
Reversible: yes (a Dart call). If wrong: nothing (screenshots of an unlock page are refused). Standard: `FLAG_SECURE`, as
the recovery key already uses (`AndroidVault.kt:85-91`). Cost: none named. Undo: send `screenShown(false)` on lock.

## D2 Dart says when the Vault tab is on screen — auto-applied
Native code knows open/locked, not which tab is shown (`app.dart:181-189` switches the body by tab). New additive channel
command `screenShown {shown}`, sent by `VaultScreen` when it is built and when it goes away; native keeps the window secure
while `shown` or the recovery key is up. Dart and Kotlin ship in one APK, so no deployed consumer breaks; the iOS vault
(not built, D57) reads the same contract. Reversible: yes. If wrong: nothing worse than today. Standard: the existing
`recoveryKeyClosed` pattern. Undo: remove the command.
