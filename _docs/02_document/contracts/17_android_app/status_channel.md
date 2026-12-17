# Contract: status_channel — native-to-Flutter status events and commands

**Component**: 17_android_app (Kotlin side and Dart side of the Method/EventChannel; 18 implements the same channel in Swift)
**Producer task**: E-27/c16 — `_docs/02_tasks/done/AZ-4000_flutter_channel_bridge.md`; keys assigned at Step 4
**Consumer tasks**: E-27/c15 (Flutter screens), E-27/c17 (help and diagnostics), E-27/c12 (user-CA warning); E-28/c08 (iOS Flutter UI with the Swift channel, B09-28) and the other E-28 Swift tasks that send status; pipelines AZ-3672, AZ-3673, AZ-3674
**Version**: 1.6.0
**Status**: draft
**Last Updated**: 2026-12-17

## Purpose

Flutter only displays state and sends user commands; the native layer (Kotlin on Android, Swift on iOS) owns the `BackupCore` handle (ADR-013, S4-4). This contract fixes what crosses the channel so the shared Dart screens work on both platforms and no token ever reaches Dart.

Sources: `components/17_android_app/description.md` §2 (Flutter UI, `BackupStatus`), §11; `contracts/17_android_app/backup_core.md`; `ui_mockups/android-backup.html` (approved frames); `ui_mockups/DESIGN.md` line "Not drawn".

## Shape

### Event stream `status` (native → Dart)

Each event is a full snapshot, sent on every change and once when Dart subscribes.

| Field | Type | Required | Description | Source |
|---|---|---|---|---|
| `signed_in` | bool | yes | a session is stored | native credential store |
| `server_url` | string | no | https address when set | `set_server` |
| `server_trust` | `system` \| `user_added` | no | `user_added` shows the persistent warning on the server screens (sign-in, settings) | signed in: `BackupStatus.server_trust`; signed out: `ServerCheck.trust` of the last `setServer` with that address |
| `device_label` | string | no | the phone's folder `Camera Uploads/<device label>/`; while signed out the name a sign-in would give it (the phone's model), null when the model cannot be a folder name | sign-in |
| `running` | bool | yes | a run is active | native |
| `paused` | `PauseReason` name or null | yes | | `BackupStatus.paused` |
| `visible`, `uploaded`, `pending` | int | yes | counts the app can see | `BackupStatus` |
| `skipped` | `{gone, name, size, failed}` ints | yes | per reason | `BackupStatus.skipped` |
| `last_error` | `{message, correlation_id}` or null | yes | | `BackupStatus.last_error` |
| `visible_now` | int | no | how many photos the phone showed at the start of the last run; below `visible` after the access or the albums were narrowed | `BackupStatus.visible_now` |
| `needs_download` | int | no | iOS only: how many of `pending` were only in iCloud at their last try | `BackupStatus.needs_download` |
| `needs_space` | int | no | iOS only: how many of `pending` found no room on the phone for their copy at their last try | `BackupStatus.needs_space` |
| `access_level` | `full` \| `limited` \| `denied` | yes | `limited` shows `"{N} photos visible, tap to allow more"` with N = `visible_now`, or `visible` before the first run | `BackupStatus.access_level` |
| `location_redacted` | bool | yes | originals with location could not be read | `BackupStatus.location_redacted` |
| `battery_exempt` | bool | yes | battery optimisation exemption granted | Android power manager |
| `vault` | bool | no | the app has the encrypted vault and the channel of `vault_channel.md` (from v1.2 on, Android); without it there is no Vault tab | the build |
| `settings` | `{unmetered_only, charging_only, buckets, icloud_download?}` | yes | current user settings; `icloud_download` (bool) is sent by iOS only | native settings store |
| `last_backup_at` | int | no | end of the last run that looked at every photo, also when nothing was new; Unix milliseconds | `BackupStatus.last_backup_ms` |
| `account_name` | string | no | display name of the signed-in account | `BackupStatus.account_name` |
| `storage` | `{used, total}` ints | no | bytes; only while the account's own storage is full, not when the server's disk is | `BackupStatus.storage` |

### Commands (Dart → native, MethodChannel)

| Command | Arguments | Result | Errors |
|---|---|---|---|
| `setServer` | `url` | `{trust}` | `HttpsRequired`, `ServerUnreachable`, `UpgradeRequired{message}` |
| `signIn` | `device_label` | `()` after the browser round trip | `InvalidCode`, `ServerUnreachable`, `UpgradeRequired{message}`, `Cancelled` |
| `signOut` | none | `()` | `SessionStoreUnavailable` (the phone is still signed in) |
| `updateSettings` | `{unmetered_only, charging_only, buckets, icloud_download?}` | the stored settings | `Invalid{field}` |
| `listAlbums` | none | `{albums: [{name, count}]}`: every album the app can see, also those left out, the camera first, then by count | none named; a failure is `Unexpected` |
| `startLargeBackup` | none | `()`; native starts the first-sync job with its notification | `NotAllowed{reason}` |
| `requestPhotoAccess` | none | `()`; opens the system picker or the full-access prompt | none |
| `requestBatteryExemption` | none | `()` | none |
| `exportDiagnostics` | none | `()`; native asks the user to confirm before anything leaves the app | `Declined` |

## Invariants

- No field, argument or result is named like or carries an access token, refresh token, one-time code or PKCE verifier (sentinel check, IT-17-19, ST-17-1).
- Dart never calls Rust; every command is handled by native code that calls `BackupCore` or a platform API.
- `visible = uploaded + pending + skipped.gone + skipped.name + skipped.size + skipped.failed` in every event.
- No event carries a library total; under limited access only `visible_now` (`visible` before the first run) is shown (AC-53).
- Error names are the typed names above; the message shown to the user is chosen in Dart from the name, except `UpgradeRequired`, which shows the server text.

## Non-Goals

- Not covered: screen layout and wording beyond the AC-53 banner (E-27/c15, mockup).
- Not covered: `BackupCore` itself (`backup_core.md`).

## Versioning Rules

- **Breaking**: a field or command removed or renamed, a type changed, an error name changed.
- **Non-breaking**: a new optional field or a new command that older Dart code ignores.

## Test Cases

| Case | Input | Expected | Notes |
|---|---|---|---|
| snapshot-on-subscribe | Dart subscribes after a run | one full event with current counts | |
| scripted-status | uploaded 10, pending 5, paused `QuotaExceeded`, skipped {1, 2, 1, 0}, `last_error` with id `c-81` | every value rendered as sent | IT-17-19 |
| no-token | sign in and a run with sentinel tokens; capture every event and command result | 0 sentinel matches | IT-17-19, ST-17-1 |
| typed-errors | `setServer("http://...")` | `HttpsRequired` | IT-17-6 |
| sum-rule | any event | counts add up | |

## As built (E-27/c16, AZ-4000)

EventChannel `org.sunnycloud.backup/status`; MethodChannel `org.sunnycloud.backup/commands`. Arguments are maps with the names of the tables above; results are maps (`{trust}`, the settings map). An error is a `PlatformException` whose code is the error name; `UpgradeRequired` carries the server text in `message` and `details.message`; `Invalid` carries `details.field`.

- Each event is a full snapshot read from `BackupCore.status()` on the main thread at send time, on subscribe and on every `StatusChannel.publish()`. The core has no change callback, so whoever changes status (sign-in c08, run entry points c10/c11, battery settings return c17) calls `publish()`.
- Optional fields (`server_url`, `server_trust`, `device_label`, `paused`, `last_error`, `last_backup_at`, `account_name`, `storage`, `visible_now`) are sent as null when unset. `paused` uses the PascalCase `PauseReason` name (`QuotaExceeded`); `access_level` and `server_trust` are lowercase (`full`, `user_added`). Counts are integers. `settings.buckets` is a list of selected album names, or null for every album. Until the user chooses, it is `["Camera", "Screenshots"]` (decision D35); "every album" is stored apart from "not chosen yet". `Camera` is every photo under `DCIM/` that is not in a `Screenshots` folder, as makers name the camera folder differently; every other album is its folder's name (`BUCKET_DISPLAY_NAME`). Photos the user picked in the system's picker, with no other photo access, are backed up whatever their album.
- Implemented commands: `setServer` (errors also `InvalidServerUrl` and `Invalid{field=url}`), `updateSettings`, `signOut` (AZ-3992), `requestPhotoAccess` (AZ-3993: one request for photos, videos and their location; it returns when the dialog is asked for, and the answer is in the status after the next run. After two refusals Android shows no dialog any more: the app then opens its page in the system settings, AZ-3999), `requestBatteryExemption` (AZ-4001: opens the system's list of apps whose battery use is optimised; the app holds no `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`; the snapshot sent when the app comes back to the front reads `battery_exempt` anew), `exportDiagnostics` (AZ-4001: a native dialog asks first; the log is read only after a yes and goes as text to the share sheet; a no, or no screen, answers `Declined` and sends nothing), `startLargeBackup` (AZ-3995: it returns once the backup is on its way, then asks for the notification permission on Android 13 and later; without it the backup goes on unseen; `NotAllowed{reason}` with the reason `SignedOut`, or `NotInFront` when Android 14 refuses the job). `signIn` (AZ-4612: opens the sign-in page of the server of `setServer`, or of the session, in the phone's browser and answers when the attempt ends; errors also `NotAllowed{reason=NoBrowser}` and `Invalid{field}` for `device_label` or `url`; `Cancelled` also when the user comes back without an answer), `requestBatteryExemption` and `exportDiagnostics` (c17) answer `notImplemented` until their owners add the native side and the matching Dart method.
- A failed status read arrives as an error event with the code `CheckpointUnavailable` (or `Unexpected`). An unexpected native failure reaches Dart as `Unexpected` with no message; the cause stays in the device log.
- `signed_in`, `device_label` and the `server_url` of a signed-in phone come from the token vault, which publishes a snapshot after every sign-in and sign-out (also when the server refused the session). `running` is the state of `BackupRunner`, which publishes a snapshot when a run starts, every 2 seconds while it goes on, and when it ends; `battery_exempt` is read from `PowerManager.isIgnoringBatteryOptimizations`.
- No-token proof: a reflection check over the wire field and command names, a seeded token field that must fail it, a sentinel scan of every sent payload, and a Dart source scan; a mutation (an error carrying the exception text) failed two tests.
- Open point 2 answered: user settings live natively in `settings.properties` in the app-private files directory, not in the checkpoint DB. Open point 5 answered by the owner (D35, 2026-12-12): Camera and Screenshots until the user chooses, and the Backup screen names the albums with photos that are left out.

## Open points

1. Answered (AZ-3999, decision D36): the last backup time, the account name and the storage of a full account are fields since 1.1.0. The time-left estimate of the mockup is left out: no field carries it and the screen does not show it.
2. Where the user settings are stored (native settings store or the checkpoint DB) is not stated; this contract only fixes that native code owns them.
3. Answered (AZ-3996): the warning "Certificate added on this phone" is in `src/mobile/lib/src/ui/trust_warning.dart`; the owner reviews its text. The sign-in stops once at it for each address ("Sign in anyway"); Settings shows it below the account while `server_trust` is `user_added`.
4. Answered (AZ-3993): photos of albums the user did not select are never listed, so they are not in `visible`. Photos listed before their album was deselected stay counted: as `uploaded`, or as `skipped.gone` when they were still waiting.

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B13) |
| 1.1.0 | 2026-12-11 | Optional `last_backup_at`, `account_name`, `storage`; `device_label` also before the sign-in | AZ-3999 |
| 1.2.0 | 2026-12-11 | `server_trust` of a signed-in phone comes from the checkpoint and survives a restart | AZ-3996 |
| 1.3.0 | 2026-12-12 | Default albums Camera and Screenshots; `listAlbums`; optional `visible_now`, the number of the limited-access banner | AZ-3999 (D35) |
| 1.4.0 | 2026-12-13 | Optional setting `icloud_download` and count `needs_download`, both iOS only | AZ-3980, AZ-3981 |
| 1.5.0 | 2026-12-13 | Optional count `needs_space`, iOS only | D43 |
| 1.6.0 | 2026-12-17 | Optional `vault` | AZ-4027 |
