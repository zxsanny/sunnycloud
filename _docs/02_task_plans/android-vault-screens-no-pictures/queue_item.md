---
kind: queue-item
order: 520
source: second opinion on D57 (iOS vault), 2026-12-19
origin: spec-gap
severity: medium
depends_on: []
status: claimed
tracker: AZ-4729
loop: 11
branch: dev
created: 2026-12-19
---
# Android: no screenshot or recent-apps picture of an open vault

## Problem
The Android app blocks pictures of the screen (`FLAG_SECURE`) only while the recovery key is shown
(`AndroidVault.showsSecret`, `src/mobile/android/app/src/vault/kotlin/org/sunnycloud/backup/AndroidVault.kt`). An open
vault's file list shows decrypted names, and a screenshot, a screen recording or the recent-apps picture keeps them.
The security research asks for `FLAG_SECURE` on vault screens (`_docs/00_research/raw/b_security.md` F32).

## Outcome
While a vault is open on Android (its names, its lock screen with a typed passphrase, the recovery key), the window has
`FLAG_SECURE`; it is cleared when the vault locks or the screen leaves the vault.

## Code sections
`AndroidVault.kt` (`showsSecret`), `contracts/17_android_app/vault_channel.md`, the vault screens of the Flutter app.

## Acceptance checks
A unit test of the vault screen state: open vault → secure on; lock or leave → secure off.

## Needs
none

## Constraints
The iPhone counterpart is D57 (`ios-vault.md` §Decisions); this item is Android only.
