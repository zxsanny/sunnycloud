# Batch Report

**Batch**: 218
**Tasks**: AZ-3978_ios_auth_session_provider_rule
**Date**: 2026-12-13
**Tracker**: AZ-3978 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3978_ios_auth_session_provider_rule | Done, device checks not run | Web half in f2e5dd7 (`AppSignInPage.svelte`, its test); `BackupHost/BrowserSignIn.swift` and its tests; 18 section 5 | `ios-test.sh` on the owner Mac: 18 tests, 17 pass, 1 skipped (Keychain); `AppSignIn.test.ts`: 13 pass | `SystemBrowser` (`ASWebAuthenticationSession`) has only been compiled, never opened |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 provider matrix | Pass (web test of the page); XCUITest NOT-RUN(H-IOS) | `AppSignIn.test.ts`, IT-18-1 cases |
| AC-2 list read from the API | Pass (the page reads the list on each open) | same |
| AC-3 sign-in with a one-time code | Pass over a fake browser and core; real server NOT-RUN(H-IOS) | `BrowserSignInTests` |
| AC-4 plain HTTP refused | Pass over a fake core; release build on a phone NOT-RUN(H-IOS) | no page opened, nothing exchanged |
| AC-5 no downgrade on redirect | The shared client follows no redirect (`http_transport.rs`); packet capture NOT-RUN(H-IOS) | |

The provider rule sits in the web page (D31, D32), so the phone has no provider list of its own. No screen calls
`BrowserSignIn` yet: the Flutter screens are AZ-3980.
