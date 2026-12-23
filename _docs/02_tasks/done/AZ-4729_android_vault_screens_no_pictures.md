---
loop: 11
branch: dev
---
# Android: no screenshot or recent-apps picture of the Vault tab

**Task**: AZ-4729_android_vault_screens_no_pictures
**Name**: Android vault screens make no picture
**Description**: The window is secure (`FLAG_SECURE`) while the Vault tab is on screen, not only while the recovery key is shown.
**Complexity**: 2 points
**Dependencies**: None
**Component**: 17 Android app (Kotlin vault channel, Flutter vault screen), contract `17_android_app/vault_channel.md`
**Tracker**: AZ-4729
**Epic**: AZ-3645

## Problem
An open vault's list shows decrypted names, and a screenshot, a screen recording or the recent-apps picture keeps them;
only the recovery key is protected today (security research F32). Plan: `_docs/02_task_plans/android-vault-screens-no-pictures/`.

## Outcome
No picture of the Vault tab in any state; pictures of the Backup and Settings tabs work as before.

## Scope
### Included
- Contract `vault_channel.md` 1.1.0: command `screenShown {shown}` (additive), change log.
- Kotlin `VaultChannel`: the window is secure while `shown` or the recovery key is up; `VaultFront` method renamed for that meaning.
- Dart: `VaultChannel.screenShown`, sent by `VaultScreen` on build and on dispose.
### Excluded
iOS (D57). Other tabs.

## Acceptance Criteria
**AC-1 (VNP-1)**: Given the Vault tab on screen, when the vault is none, locked or open, then the window is secure.
**AC-2 (VNP-2)**: Given the Vault tab on screen, when it leaves (another tab, sign-out, screen closed), then the window is not secure.
**AC-3 (VNP-3)**: Given the recovery key shown, when `screenShown(false)` arrives, then the window stays secure until `recoveryKeyClosed`.

## Unit Tests
| AC | test |
|----|------|
| AC-1, AC-2, AC-3 | Kotlin `VaultChannelTest`: `screenShown` true/false and its combination with `create` / `recoveryKeyClosed` |
| AC-1, AC-2 | Dart `vault_test.dart`: the tab sends `screenShown(true)` when built and `screenShown(false)` when it goes away |

## Blackbox Tests
None (owner 2026-12-02: only core logic is tested).

## Flagged concerns
| concern | policy/owner | status | severity |
|---|---|---|---|
| iPhone cannot forbid screenshots the same way | D57, operator | open (outside this task) | medium |

## Contract
Producer: `_docs/02_document/contracts/17_android_app/vault_channel.md` 1.0.0 → 1.1.0. Consumers: the Dart client; the iOS vault (not built).
