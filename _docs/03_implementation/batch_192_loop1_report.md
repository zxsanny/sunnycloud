# Batch Report

**Batch**: 192
**Tasks**: AZ-4612_phone_sign_in_browser_leg (the app half; the web half is commit 37dff12)
**Date**: 2026-12-11
**Tracker**: AZ-4612 → In Testing
**Last cumulative review**: batches 189-191, done with this batch

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4612_phone_sign_in_browser_leg | Done | `src/mobile`, `src/web/src/lib/auth`, `tests/consumer/android` | 4 Kotlin, 2 Dart, 1 on the phone | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 signed in through the phone's own browser | Pass | `test_sign_in.py` on Android 14: Chrome 113, the server's pages, the mock identity provider, back in the app with a stored session; no code in the app's log |
| AC-2 a refusal, and back to the app | Pass | Same test: an account that is not invited sees the reason, "Back to the app" ends the attempt as `SignInCancelled`. "Try again" is the provider button of the same page (`AppSignIn.test.ts`) |
| AC-3 a browser that is already signed in | Pass | Same test: Chrome has a web session of its own first |
| AC-4 only a relative path from the server | Pass | `return_to` is `/app-return`; the app address is a constant of `appSignIn.ts` |

## Design

- The app opens `/app-sign-in` in a Custom Tab, with a plain intent extra and without the AndroidX browser library. Coming back to
  the app closes the tab. A browser that does not know the extra opens an ordinary tab.
- Every attempt ends exactly once. Coming back to the app without an answer ends it as `Cancelled`.
- The button itself comes with the screens (AZ-3999); until then a debug-only receiver plays the tap.

## Found while doing it

- **The sign-in hung for good in Chrome before 120**: `URL.canParse` does not exist there, the page threw, and the button went on
  spinning. The web sign-in uses the same code. `returnPath.ts` no longer uses it.
- The colours of the web app need Chrome 123 (`light-dark()`); before that it is black and white. Entry 3 in `hygiene.md`.
- The browser test needs Chrome 111 or newer (Tailwind CSS 4), so it runs on the Android 14 image only: the images of Android 11
  and 13 have Chrome 83 and 109. A real phone updates its Chrome by itself.
- The virtual phone sometimes had no network because the emulator took `::1` for its modem; IPv6 is off in its container now.

## Cumulative Review of Batches 189-191: PASS

Automatic backup, large first backup and reinstall together: one caller of `run_backup`, one unique work per kind, retries and
edits keep their names over kills. One Low finding, fixed here: after a sign-in to another account the file names listed for the
first one stayed in the checkpoint until the next run (`account_repo.rs`).

## Code Review Verdict: PASS

Reviewed inline.

## Test Suite

Virtual phones: Android 14 17 passed, 1 skipped (on demand); Android 11 and 13 6 passed, 1 skipped each (Chrome too old for the
web app). Web: 1,118 passed, type check and lint clean. The three mobile CI checks and the eleven Rust checks of CI passed.
