---
loop: 1
branch: dev
---
# Phone app: open-source licences screen with the Rust and hand-written notices

**Task**: AZ-4621_mobile_licences_screen
**Name**: Phone licences screen
**Description**: The native build writes the notices of mobile_backup's crates and the hand-written phone entries into a Flutter asset; the app registers them with Flutter's licence registry and the Settings tab opens Flutter's licence page
**Complexity**: 2 points
**Dependencies**: AZ-4619_third_party_notices_source
**Component**: 17 Android app (18 iOS shares the Flutter UI)
**Tracker**: AZ-4621
**Epic**: none (backlog item `apps-show-third-party-attributions`, owner decision D36)
**Ref**: `_docs/02_task_plans/apps-show-third-party-attributions/`

## Outcome

- `scripts/ci/mobile-build-native.sh` writes `src/mobile/assets/licences/notices.txt` (gitignored) with
  `scripts/licences/notices.sh mobile` for `mobile_backup --features uniffi` on the Android targets.
- `pubspec.yaml` declares `assets/licences/`; `lib/src/licences.dart` splits the asset into entries and adds them to
  `LicenseRegistry` (Flutter adds the Dart packages itself); a missing asset adds nothing and logs once.
- The Settings tab gets a row "Open-source licences" that opens `showLicensePage`.
- `scripts/ci/mobile-check-apk.sh` runs `check-notices.sh mobile` on the asset inside the APK.

## Acceptance Criteria

**AC-1: Asset in every APK**
Given `mobile-build-native.sh` then `mobile-build-app.sh debug|release`
When the APK check runs
Then the asset is in the APK and `check-notices.sh mobile` passes (EFF line, Manrope, Android libraries, Rust entries)

**AC-2: Entries parsed**
Given an asset with three entries
When `licences.dart` parses it
Then it yields three `LicenseEntry` values with their package names and paragraphs; an empty or missing asset yields none

**AC-3: Screen reachable**
Given the Settings tab
When the user taps "Open-source licences"
Then Flutter's licence page opens (the Dart packages and the registered entries)

iOS: the same Flutter code; its build and the iOS Rust graph are `NOT-RUN(H-MAC)` until a Mac exists (N15).
