# Batch Report

**Batch**: 187
**Tasks**: AZ-3992_android_auth_token_vault
**Date**: 2026-12-10
**Tracker**: AZ-3992 → In Testing; AZ-4612 created (the browser half)
**Last cumulative review**: batches 183-185; next after batch 188

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3992_android_auth_token_vault | Done up to the browser | `src/mobile_backup`, `src/mobile` (Kotlin, Dart, manifest), `tests/consumer/android` | 15 Rust, 10 Kotlin, 1 Dart, 2 on the phone | D31, D32 |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 return validated | Pass, without the browser | `SignInTest` (18 wrong returns ask nothing of the server); on the phone a foreign state, the right return and a second one sent to `AuthReturn` by the system end in one session |
| AC-2 persist before use | Pass in parts | A run after the access token expired rotates and stores the pair (phone, real server). Single flight and "not used before stored" are sync-core's tests (AZ-3966). The 40-minute run with 4 uploads needs the photo source: AZ-3673 |
| AC-3 kill during rotation | Pass | Phone: killed between the server's rotation and the store; a restart at once continues, one after the grace signs out |
| AC-4 rejected refresh | Pass | Same test, and `a_refused_refresh_signs_the_phone_out`, `a_session_refused_during_a_run_signs_the_phone_out` |
| AC-5 no tokens in backups | Pass | Phone: cloud backup "not allowed"; a transfer to a new phone has zero bytes to copy. Control: a build without the rules does copy. Nothing is in the archive, so there was nothing to restore |
| AC-6 tokens only in the vault | Pass | Phone: access and refresh tokens in no file, shared storage or log; the Dart channel by `NoTokenCrossingTest`. Control: a planted token is found |
| AC-7 sign-out offline | Pass, without the screen | Phone with Wi-Fi and data off: the vault file is gone. Screen: AZ-3999 |

The phone tests pass on API 30, 33 and 34.

## Split: AZ-4612

No document says who starts the sign-in in the phone's browser or what leads back to the app. It is authentication, so it is
the owner's decision: D31 (two small web pages, or an API redirect) and D32 (the app's private address), card
`_docs/02_task_plans/az-3992-phone-sign-in/decisions.md`, with a second opinion. Until then `SignIn.begin` is called by the
phone test only. AZ-3999, AZ-3672 and AZ-3978 depend on AZ-4612 now; AZ-3993, AZ-3994 and AZ-3995 do not.

## Design

- One stored record: tokens, the address that issued them, the device label. A token cannot go to another server.
- A rotation that ends after a sign-out cannot bring the session back.
- **Found while designing:** after a sign-in to another account the old checkpoint would have shown every photo as backed up.
  The checkpoint now belongs to one account and is emptied for another.
- `run_backup` is exported here (it waited for the credential store, AZ-3991). One connected client per process.
- The open attempt is in memory only: when Android ends the app while the browser is open, the user starts again.

## Deviations

- `TokenVault.save` takes the session record and no `expires_at`: the rotation does not report it and nothing uses it.
- `exchange_code` takes the server address. Both are in `backup_core.md`.

## Known limits

- Android 11 itself writes the return address with the one-time code into the system log. Only the system and adb can read
  it; the code works once, for two minutes, and needs the verifier.
- The emulator crashed while loading a snapshot in two of fifteen runs (gotcha
  `android-emulator-snapshots-and-backup-answers`).

## Harness fixes

The snapshot `clean` is saved only after the phone reaches the server: on API 33 one run had saved it before and all its
tests failed. Three runs since then passed there.

## Security findings

C6 of `_docs/05_security/static_analysis.md` (no `allowBackup="false"`, no extraction rules) is fixed.

## Code Review Verdict: PASS

Reviewed inline. Fixed on the way: a vault file cut short was a storage error instead of signed out; a sign-in after a
failed read was blocked; the trust note of one server could be shown for another; two checks of the phone test could not fail.

## Test Suite

All 11 legs of the local CI gate: PASS (pinning, licence, the three SQL checks, audit, lint, coverage, vault, test clock, hold).
`mobile-check-bindings.sh`, `mobile-test.sh` (42 Kotlin, 21 Dart), the release APK build: PASS. Phone tests (6): API 30, 33, 34.
