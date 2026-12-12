# Batch Report

**Batch**: 213
**Tasks**: AZ-3975_ios_uniffi_static_library
**Date**: 2026-12-12
**Tracker**: AZ-3975 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3975_ios_uniffi_static_library | Done | `src/mobile/ios/` (Swift package `MobileBackup`: generated bindings, smoke test, `.gitignore`), `scripts/ci/ios-{build-native,test,check-licences}.sh` (new), `mobile-check-bindings.sh` (Swift), `mobile-check-no-vault.sh` (iOS targets), `mobile-common.sh`, `scripts/ci/README.md`, `.github/workflows/ci.yml` (licence step) | Built and tested on the owner Mac (macOS 26.6.2, Xcode 27.2, rustc 1.97.1, iOS 27.2 simulator): 1 Swift test passes; shellcheck clean | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 device and simulator libraries | Pass | `ios-build-native.sh`: both static libraries (40 MB, 41 MB) and the xcframework; `ios-test.sh` step 1 links a test bundle for a generic iPhone (unsigned) |
| AC-2 Swift calls the core | Pass | `BackupCoreSmokeTests` on a fresh iPhone 17 simulator: `status()` of an empty checkpoint. The network was not cut; nothing in the test connects |
| AC-3 bindings cannot drift | Pass | real surface passes on Linux and on the Mac; a seeded `BackupCore` method fails |
| AC-4 no GPL crate | Pass | both iOS graphs pass; a seeded `GPL-3.0-only` crate is rejected |
| AC-5 no vault code | Pass | `mobile-check-no-vault.sh` lists both iOS targets; a seeded `vault-core` dependency is reported |

Choices of this batch: minimum iOS 16.0 (no document names one); simulator library for Apple silicon only
(`aarch64-apple-ios-sim`). The build and test scripts run by hand on the Mac, not in CI (no macOS runner).
