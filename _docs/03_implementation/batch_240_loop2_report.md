# Batch Report

**Batch**: 240
**Tasks**: AZ-4027_mobile_vault_screen
**Date**: 2026-12-17
**Tracker**: In Testing with this commit
**Last cumulative review**: batches 237-239

The Android app of v1.2 has a third tab, Vault: make a vault, open it with the passphrase or the recovery key, add, save, rename
and delete files, lock. The owner approved its screens on 2026-12-17.

## What changed

1. **The screens** (`src/mobile/lib/src/ui/vault/`, `vault_model.dart`, `vault_channel.dart`). Flutter shows what Android tells it
   and sends commands. It has no rule for a passphrase, no key and no cipher, and a test looks for that.
2. **The Android side** (`src/mobile/android/app/src/vault/`): Android's own dialogs for choosing and saving a file, and the
   moments at which the vault locks by itself: the screen is closed, five minutes away from the app, a sign-out.
3. **The contract between the two**: `contracts/17_android_app/vault_channel.md` 1.0.0.
4. **The app without the vault** gets a file with one empty function in its place (`src/noVault/`). Nothing of the Android side
   and no vault library is in that app; the Dart screens are in it and cannot be reached.
5. **The test server** can run a second time beside another one (`E2E_STACK`, `E2E_PROXY_NET` of `tests/run.sh`) and with the
   vault switched on (`E2E_API_VARIANT=vault`).

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4027_mobile_vault_screen | Done; AC-5 is met for the keys, not for the typed texts (below) | `src/mobile/**`, `src/mobile_vault/**`, `tests/**`, `scripts/ci/mobile-test.sh`, `.github/workflows/ci.yml` | 9 Flutter, 8 Kotlin, 4 on the emulator | See "Discovered" |

## AC Coverage

| AC | Test |
|----|------|
| AC-1, AC-2 | `tests/consumer/android/test_vault.py`, on an Android 14 emulator against the real server: two refused passphrases, the suggested one, the recovery key shown once; then opening with a wrong passphrase, the right one and the recovery key |
| AC-3 | The same file: 10 MiB in and out with an equal hash; the server has neither the content nor the name |
| AC-4 | The same file: 101 MiB, and two files that the server exchanged; nothing is left in the folder for saved files |
| AC-5 | By hand, see below |
| AC-6 | The same file: a photo taken with an open vault is backed up outside it |
| AC-7 | `test/vault_test.dart`; the release app of v1.0 was built and has no vault library and no vault channel |

**AC-5 in numbers.** All writable memory of the app except device mappings was copied and searched (debug build, about 880 MiB):

| Searched | Vault open | After the lock | Half a minute later |
|----------|-----------|----------------|---------------------|
| The vault key | 1 | 0 | 0 |
| The typed passphrase | 10 | 10 | 7 |
| The recovery key, shown when the vault was made | 1 | 1 | 1 |

The requirement of the project (NFT-RES-LIM-08) is about the key and is met. This task also asked for 0 copies of the two texts. That
is **not met**: they pass through Flutter's text field and the Android keyboard interface, and neither can wipe a text. The copies end
with the app. It is question 7 for the outside reviewer (`components/19_vault_core/review_package.md`).

## Deliberate breaks

| Break | Outcome |
|-------|---------|
| The heading of the locked page without its own place for a screen reader | `the lock takes every name off the screen` fails |
| A listing that arrives after the lock is handed to the screen | `a_listing_that_comes_after_the_lock_is_not_shown` fails |

## Code Review Verdict: PASS

`reviews/batch_240_loop2_review.md`

## Test Suite

On the workstation, 2026-12-17: `flutter analyze` and 72 Flutter tests, 62 Kotlin tests without the vault and 8 with it, the checks of
the bindings, of the callers, of the one uploader and of the app without the vault, the server test with two phones, the 115 tests of
the test server's control tool. The whole server suite runs at the end of the loop, with batch 241.

## Discovered during implementation

- A folder row shows no number of files: the drawing had "2 files", and the phone's library gives no count.
- A file on its way can stand still while the app is in the background, and it ends when the vault locks after five minutes.
- No button makes a folder in the vault on the phone; the drawing has none. Folders made on the web are shown.
- The vault on the iPhone has no task: `backlog/ios-vault.md`.

## Commit

`[AZ-4027] Vault: the screens of the Android app`

## Next Batch: AZ-3675_pipeline_vault
