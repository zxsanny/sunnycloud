---
loop: 11
branch: dev
source: queue_item.md (second opinion on D57, 2026-12-19)
---
# Problem: Android makes no picture of an open vault

The Android app blocks pictures of its screen (`FLAG_SECURE`) only while the recovery key is shown. An open vault's file
list shows decrypted names; a screenshot, a screen recording or the recent-apps picture keeps them. The security research
asks for `FLAG_SECURE` on vault screens (`_docs/00_research/raw/b_security.md` F32).

Who: a person with the v1.2 (vault) Android app. When: every time the Vault tab is on screen.

## Code sections / UI locations for this loop
From the queue item: "`AndroidVault.kt` (`showsSecret`), `contracts/17_android_app/vault_channel.md`, the vault screens
of the Flutter app."

## Flagged concerns
| concern | policy / owner | status | severity |
|---|---|---|---|
| iPhone cannot forbid screenshots the same way | D57 (`ios-vault`), operator | open (outside this loop) | medium |

## Out of scope
iOS (D57). The backup and settings tabs. Pictures taken by another device of the phone's screen.
