# Batch Report

**Batch**: 214
**Tasks**: AZ-3977_ios_keychain_credentials
**Date**: 2026-12-12
**Tracker**: AZ-3977 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3977_ios_keychain_credentials | Done, device checks not run | `src/mobile/ios/MobileBackup/` (target `BackupHost`: `KeychainSessionStore`, redaction; `BackupHostTests`), `scripts/ci/ios-test.sh`, `scripts/ci/README.md` | `ios-test.sh` on the owner Mac: 8 tests, 7 pass, 1 skipped | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 this device only, not synced | Pass against a recording Keychain; the real Keychain is NOT-RUN | a test bundle without a host app is refused (OSStatus -34018), so the real-Keychain test skips until the app exists (AZ-3980) |
| AC-2 stored before use | Pass (unit) | `save` returns after a slowed write; a failed write is an error and the old pair stays. The core uses the pair only after `save` returns (13) |
| AC-3 kill between rotation and write | NOT-RUN(H-IOS) | needs the app, the server stack and an iPhone |
| AC-4 restored backup is signed out | NOT-RUN(H-IOS) | follows from the attribute of AC-1; not tried |
| AC-5 no token in logs | Pass (unit) for printed text; the run logs are NOT-RUN(H-IOS) | the store logs only the OSStatus number; printing a session or credential shows a placeholder |

The flagged concern "item unreadable before the first unlock": taken as Android's vault does it, an error that ends
the run and keeps the user signed in (never "signed out"). Reversible; no weaker store.
