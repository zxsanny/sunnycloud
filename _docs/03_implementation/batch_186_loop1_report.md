# Batch Report

**Batch**: 186
**Tasks**: AZ-4003_android_emulator_harness
**Date**: 2026-12-10
**Tracker**: AZ-4003 → In Testing
**Last cumulative review**: batches 183-185; next after batch 188

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4003_android_emulator_harness | Done; the app half of AC-5 moves to AZ-3992 | `tests/run.sh`, `tests/compose.test.yml`, `tests/consumer/{Dockerfile,android/}`, `tests/tools/build-android-apks.sh`; `src/mobile/android` | 4 on the emulator, 1 of them with a new instrumented test | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 profile starts and tears down | Pass | `tests/run.sh --profile android-emu` (API 34): 4 passed, exit 0, no container left. The test account's purge has no case yet: no test signs in |
| AC-2 media push | Pass | 100 photos in `test_app.py`; 50,000 once by hand: the exact count, 165 s |
| AC-3 ten kills | Pass | `test_the_app_starts_again_after_each_of_ten_kills`; seeded moments, time and pid of each kill in `metrics.json` |
| AC-4 samplers | Pass, once by hand | Memory every 1 s (60 readings) and every 10 s; a packet capture that holds a plain HTTP request sent on purpose (API 30, 33, 34). Bytes per route: the existing e2e-ctl `proxy-bytes`, not run again here |
| AC-5 token fixture and clock | Server half covered before (test clock, 404 on the release image: `core` suites). App half NOT-RUN | The app has no sign-in; handed to AZ-3992 |
| AC-6 API 30 and 33 | Pass | The four tests on each |

## Defects of the app found by the first run on a phone, fixed here

1. **Entering a server address crashed the app.** The coroutine went on inside the Rust library's callback thread; ART
   aborted. `callCore` resumes on a dispatcher; `StatusChannel.set_server` uses it.
2. **No server could be reached.** The Kotlin half of the certificate verifier was not in the APK.
3. **The release build had no `INTERNET` permission**; only the debug and profile manifests did.

None of them shows in the JVM tests. `set_server` now publishes the snapshot before it replies, so the order is fixed.

## Design

- One container holds the emulator, adb, Appium and the tests; nothing listens on the host. The SDK is the host's.
- Every test starts from one snapshot, so there is no cleanup code.
- The phone trusts the stack through a user-added certificate. For that the app's `network_security_config.xml` accepts
  user certificates (owner decision, Step 5), earlier than planned in AZ-3996. The warning belongs to AZ-3996, and its
  spec now says not to release before it.
- Owner, 2026-12-02 (no infrastructure tests): the helpers have no self-tests; the four tests use them.
- Not built: control of WorkManager time (no worker in the app yet; AZ-3994).

## Known limits

- The emulator crashed once (segmentation fault while loading the snapshot, first run of about fifteen). It was not seen
  again and its cause is not known. Such a run fails with the emulator's log; it does not hang.
- Run by hand: CI does not run this profile.

## Code Review Verdict: PASS

Reviewed inline.

## Test Suite

`mobile-build-native.sh`, `mobile-build-app.sh release` with the APK checks, `mobile-test.sh` (32 Kotlin tests and the Dart
tests), `check-pinning`, `check-licence`, shellcheck: PASS. No Rust source changed, so the Rust legs were not repeated.
