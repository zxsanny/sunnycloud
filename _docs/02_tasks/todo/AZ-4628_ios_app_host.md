# iOS app host: Flutter target, Swift status channel, trust store, wiring

**Task**: AZ-4628_ios_app_host
**Name**: iOS app host
**Description**: The iOS app that runs the Swift parts of E-28: a Flutter app target using the Swift package, the status channel in Swift, the trust store, the settings store and the wiring of runs, background tasks, observer and sign-in
**Complexity**: 5 points
**Dependencies**: AZ-3975_ios_uniffi_static_library, AZ-3976_ios_photokit_asset_source, AZ-3977_ios_keychain_credentials, AZ-3978_ios_auth_session_provider_rule, AZ-3979_ios_background_scheduling, AZ-4000_flutter_channel_bridge
**Component**: 18 ios_app [v1.1] (Swift platform layer)
**Tracker**: AZ-4628
**Epic**: AZ-3641 (E-28)

Added 2026-12-13: no task owned this. AZ-4000 leaves "the Swift implementation of the same channel" to E-28, and
AZ-3980 excludes "the channel bridge itself". AZ-3980, AZ-3983 and AZ-3984 need an app to run.

## Dependencies

### Document Dependencies
- `_docs/02_document/contracts/17_android_app/status_channel.md` (the same channel, names and errors).
- `_docs/02_document/components/18_ios_app/description.md` §2, §5.

## Scope

### Included
- A Flutter iOS app target under `src/mobile/ios/` that links the `MobileBackup` and `BackupHost` products.
- The status channel in Swift: full snapshots, and `setServer`, `signIn`, `signOut`, `updateSettings`, `listAlbums`, `requestPhotoAccess`, `exportDiagnostics`. `startLargeBackup` answers `NotAllowed` and `requestBatteryExemption` does nothing: iOS has neither.
- An iOS `TrustStore` (the system's verdict) and the settings store (`unmetered_only` on, `charging_only` off by default).
- Wiring: the core with the Keychain store, `BackupRunner`, `BackgroundBackup` registered at launch, `PhotoLibraryWatcher`, an app-open run, and the `Info.plist` entries they need.

### Excluded
- iOS screens, banner, ETA and help (AZ-3980); signing and store upload.

## Acceptance Criteria

**AC-1: The app builds and starts**
Given the repository on a Mac
When the app is built for the simulator and launched
Then the sign-in screen appears

**AC-2: The channel speaks the contract**
Given the Swift channel
When a snapshot is sent and commands are called
Then field names, types and error names are those of `status_channel.md`, and no field carries a token

**AC-3: Every entry point runs the one loop**
Given a signed-in app
When it comes to the front, the library changes, or a background task starts
Then `BackupRunner` runs it

## Constraints

- No upload code in Swift or Dart; the run is `run_backup` (AC-52).
- The library is backed up as a whole: iOS has no album choice in v1.1 (`listAlbums` answers an empty list).
