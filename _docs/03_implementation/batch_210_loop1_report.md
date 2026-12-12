# Batch Report

**Batch**: 210
**Tasks**: AZ-4621_mobile_licences_screen
**Date**: 2026-12-12
**Tracker**: AZ-4621 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4621_mobile_licences_screen | Done | `src/mobile/lib/src/licences.dart` (new), `lib/main.dart`, `lib/src/ui/settings_screen.dart`, `pubspec.yaml`, `.gitignore`, `assets/licences/.gitkeep`, `test/licences_test.dart` (new), `test/screens_test.dart`, `scripts/ci/mobile-{setup,build-native,check-apk,common}.sh`, `scripts/ci/README.md`, `tests/README.md`; fix in `scripts/licences/check-notices.sh` (AZ-4619) | `flutter analyze` clean, 58 Flutter tests pass; debug APK built and checked | One, fixed here (below) |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 asset in every APK | Pass (debug) | `mobile-build-native.sh` wrote 106 entries; the debug APK holds `assets/flutter_assets/assets/licences/notices.txt` (200,168 bytes) and `check-notices.sh mobile` passes on it, 5 of 5 runs of `mobile-check-apk.sh`. The release APK is built by CI, not here |
| AC-2 entries parsed | Pass | `licences_test.dart`: three entries with packages and paragraphs; empty file, header only and a missing asset yield none |
| AC-3 screen reachable | Pass | `screens_test.dart`: the Settings row opens `LicensePage`. Not tried on a physical phone |

`check-notices.sh` failed at random with exit 141: `awk` stopped at the first line, the producer got a broken pipe and
`pipefail` failed the script. Fixed (awk reads to the end), 200 of 200 runs pass. `mobile-check-apk.sh` had the same
pattern (`echo | grep >/dev/null`), now a here-string.

iOS: the same Flutter code; its build and Rust graph are `NOT-RUN(H-MAC)` (N15).
