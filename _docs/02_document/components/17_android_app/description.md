# 17_android_app

## 1. High-Level Overview

**Purpose**: The Android client: signs the phone in, shows backup state, and backs up photos and videos in the background through one shared Rust uploader.

**Single responsibility**: Android entry points and UI around a single upload implementation. It contains no second copy of the upload protocol: Kotlin triggers and describes assets, Rust uploads, Flutter displays.

**Architectural pattern**: three thin layers over one library. (1) Flutter UI shows status that Kotlin sends over a Method/EventChannel. (2) Kotlin platform layer (WorkManager workers, MediaStore, permissions, token storage, TLS bridge) is the only code that talks to Android APIs and the only owner of the UniFFI handle to Rust; Flutter never calls Rust. (3) Rust crate `mobile_backup` (owned here, reused by 18; this component owns AC-78 through it) holds the backup run, checkpoint DB and asset-to-node mapping, and calls 13_sync_core for hashing, lanes, resume, commits and token refresh. One cdylib per ABI exposes it through UniFFI (Kotlin). There is no flutter_rust_bridge.

**Upstream dependencies**: 13_sync_core, 11_http_api (runtime), helpers 01, 02, 05 (`client_key`, hashing), 06 (names); 19_vault_core (v1.2, same library).
**Downstream consumers**: the user; 18_ios_app reuses `mobile_backup`.

### Scope
In: sign-in through the system browser with a one-time code (PKCE), 15-minute access token with rotating refresh token, HTTPS-only server address set at build time (`SC_SERVER_URL`, default `https://drive.zxsanny.com`; the app has no address field, owner 2026-12-14), permission states, MediaStore trigger plus periodic catch-up plus app-open plus user-initiated data-transfer job, checkpoint DB, edited-photo linking, reinstall recovery, quota/network pauses, battery-exemption guidance, token storage excluded from backups, status UI and settings. minSdk 30.
Out: the upload protocol (13), file browsing and download on Android (out of v1.0 by owner decision), media rules (compliance bound, remux, poster frame are server side: the app uploads originals unchanged and never transcodes or remuxes), vault (v1.2, camera backup never writes into it), Live Photo pairing (v1.1), iOS code (18), sharing UI (web), cross-device content dedupe (out of scope).

## 2. Internal Interfaces

### Interface: BackupCore (Rust `mobile_backup`; UniFFI to Kotlin)

| Method | Input | Output | Async | Error Types |
|--------|-------|--------|-------|-------------|
| `exchange_code` | `server_url`, `code`, `code_verifier`, device label | `()`; calls 13 `exchange_mobile_code`, stores the tokens through `TokenVault` | Yes | `InvalidCode`, `ServerUnreachable`, `UpgradeRequired` |
| `refresh` | none | `()`; calls 13 `refresh` (single-flight); normally automatic on a 401, exposed so Kotlin can refresh before a run after a long idle | Yes | `NotSignedIn`, `TokenRejected`, `ServerUnreachable` |
| `sign_out` | none | `()`; calls 13 `sign_out` (`DELETE /api/v1/sessions/current`), then clears `TokenVault`; the vault is cleared even if the server is unreachable | Yes | `SessionStoreUnavailable` |
| `run_backup` | `RunContext { trigger, deadline, network_policy }`, `Arc<dyn AssetSource>` | `BackupOutcome::{Completed, Partial{remaining}, Paused(PauseReason), Skipped(AlreadyRunning)}` | Yes | `NotSignedIn`, `ServerUnreachable`, `UpgradeRequired`, `TokenRejected` |
| `set_server` | `url` | `ServerCheck`; validates scheme https (debug-only flag allows http), reachability and `GET /api/v1/server-info` (AC-54) | Yes | `HttpsRequired`, `ServerUnreachable`, `UpgradeRequired` |
| `status` | none | `BackupStatus { visible, uploaded, pending, paused, skipped { gone, name, size, failed }, last_error, access_level, location_redacted: bool, last_backup_ms, account_name, storage {used, total}, needs_download, needs_space }` | No (reads checkpoint) | none |
| `cancel` | none | sets a flag the loop checks between blocks | No | none |

`PauseReason` = `QuotaExceeded`, `NoNetwork`, `MeteredNetwork`, `PermissionDenied`, `LimitedAccess`, `ServerRejectedName`, `UpgradeRequired`, `AccountNotActive`, `SignedOut`.

Wire errors from 13 map to checkpoint states and pauses: `QuotaExceeded` (HTTP 507) pauses; `SizeTooLarge` marks the asset `skipped_size`; `InvalidName` marks it `skipped_name`; `AccountNotActive` pauses; `ParentNotFound`/`ParentGone` recreates the camera folder and retries once; `StagedCapReached` is paced inside 13; `ResyncRequired` does not apply (the app uses no feed).

### Interface: AssetSource (implemented in Kotlin, passed to Rust as a callback trait)
- `assets_after(token: ChangeToken, limit) -> Vec<AssetDescriptor { asset_id, change_token, display_name, mime, size, date_taken, relative_path }>`: visible assets only under limited access; rows with `IS_PENDING = 1` or `IS_TRASHED = 1` are filtered out. `ChangeToken(bytes)` is opaque to Rust (Android encodes the MediaStore version, the generation and the row id, iOS the `PHPersistentChangeToken`); Rust only stores and returns it.
- `current_token() -> ChangeToken`.
- `list_visible_ids(page) -> asset ids`: every asset the app can see now (same filters). A token cannot reveal assets that became visible later (limited-access picks of older photos), so `run_backup` diffs this list against the `asset` table whenever `access_level` or the visible count changed since the last run, and on every catch-up run; unknown ids are queued as `new`, and so are ids whose asset had ended `skipped_gone`.
- `open_read(asset_id) -> ReadableFd` (raises `AssetGone`): opens the original with `MediaStore.setRequireOriginal(uri)` so redacted Exif location is not applied; this needs the `ACCESS_MEDIA_LOCATION` permission, requested together with the photo permission (without it the original is still uploaded, only the location-redacted copy is available and the app says so in status). It applies the same filters as the lists, so a photo that went to the trash or lost its album while it waited is not uploaded.
- `access_level() -> AccessLevel::{Full, Limited, Denied}`.

### Interface: Kotlin entry points (all call `run_backup`; none implements upload)
`BackupWorker` (CoroutineWorker, unique work name `backup`); `MediaTriggerWorker` (WorkManager content-URI trigger on `MediaStore.Images/Video` URIs, re-armed after each run); `CatchUpWorker` (periodic, `android.catchup_interval` 15m, queries MediaStore by change token and runs the visible-id diff, so a missed trigger is healed); `FirstSyncJob` (large first syncs: on Android 14+ a JobScheduler user-initiated data-transfer job with notification; on Android 11 to 13 a foreground service of type dataSync started by the user's tap, with the same notification); `AppOpenKick` (foreground; enqueues `backup` as unique work, never runs a second loop). Constraints from settings: unmetered network by default, optional charging only.

**As built (AZ-3994)**: `BackupRunner` is the only caller of `run_backup`; `BackupSchedule` holds the WorkManager rules; the three workers only ask. `AppOpenKick` is `MainActivity.onResume` (also after the permission dialog), which arms the photo trigger and the catch-up for a signed-in user. A request during a run is remembered and run right after it, a catch-up stays a catch-up. A request while `backup` only waits replaces it: after a killed run WorkManager holds the work back, longer each time, and `KEEP` would turn every new photo away meanwhile. Every start of the app process asks for a backup while the photo trigger is armed: after the user swiped the app away, WorkManager registers all jobs anew at the next process start and so cancels the job of the photo that caused it. A run stops itself after 9 minutes (WorkManager's limit is 10) and goes on in a new work; a changed setting ends it and starts it again under the new conditions. A failed run is retried after 10 seconds and then after longer waits (not when nobody is signed in or the app is too old for the server); a new request ends such a wait. A run that finds nobody signed in ends the trigger and the catch-up; the next sign-in arms them again. The catch-up interval is 15 minutes, the default of `android.catchup_interval` and WorkManager's minimum: a phone has no file to set the key.

**As built (AZ-3995)**: `LargeBackup` starts only with the command `startLargeBackup` (the user's tap). Android 14 and later: `LargeBackupJob`, a user-initiated job in its own JobScheduler namespace, without a time limit; stopped by the user it does not start again. Android 11 to 13: `LargeBackupWorker`, a WorkManager work with a `dataSync` foreground service; when Android refuses the service, because the work started again in the background, it goes on in runs of 9 minutes. Both call `BackupRunner` with the first-sync trigger and no deadline, and show "Backing up n of N" (n = visible minus pending) every 2 seconds. While an automatic run goes on, the large one waits for it and then asks once more. When the app's process dies, Android starts the work again by itself, after longer waits the more often it happens (up to 2 minutes within ten kills); on a phone that nobody uses it can wait longer (15 minutes seen on Android 14). `scripts/ci/mobile-check-one-uploader.sh` (CI job `mobile`) keeps upload routes, HTTP clients and further callers of `run_backup` out of the Kotlin and Dart sources; `scripts/ci/mobile-check-callers.sh` finds the caller of every step of the sign-in and the backup.

### Interface: Flutter UI (Dart; receives `BackupStatus` over an EventChannel from Kotlin, sends commands over a MethodChannel)
Screens: sign-in (names the server, asks for no address); backup status (progress, pause reason, coverage banner, skipped counts with reasons, last error); settings (Wi-Fi only, charging only, which albums: Camera and Screenshots until the user chooses, decision D35, and the backup status names the albums left out); permission help; battery/OEM help (links per vendor: Xiaomi autostart, Samsung, Huawei); about. Text for limited access: `"{N} photos visible, tap to allow more"` (tap opens the system photo picker); no library total is shown because Android 14 hides it. Every asset the app skips is counted and listed by reason (gone, name rejected, too large, failed) so the visible count and the uploaded count always add up with the skipped count.

**As built (AZ-3999)**: `SunnyCloudApp` (`lib/src/app.dart`) shows the sign-in screen while signed out, else the tabs Backup and Settings (`lib/src/ui/`), in the light and dark tokens of `DESIGN.md`. `PlatformParts.settingsSections` is where iOS (AZ-3980) and the battery and diagnostics sections (AZ-4001) add theirs. The large backup is offered from 200 waiting photos. After two refusals of the photo access, "Allow access" opens the app's page in the system settings, where Android lets the user give it.

### Interface: TokenVault (Kotlin)
`SessionStore` of the core: `save(StoredSession)`, `load()`, `clear()`; one record of server address, device label and token pair. Storage: one file in `noBackupFilesDir`, AES-256-GCM with a key of the Android Keystore, replaced atomically; a record that cannot be opened (damaged file, lost key) reads as signed out; manifest `allowBackup="false"` and data-extraction/backup rules excluding the store (all app data is excluded, FT-N-36). A restored app has no token and shows sign-in. The core puts `CredentialProvider` over it: `bearer()` returns the stored pair, `on_rotated(access, refresh)` returns only after `save` has completed (see section 5).

### Interface: AuthReturn (Kotlin Activity)
Receives `com.zxsanny.drive://auth?code=...&state=...`, or `error=access_denied` in place of the code (decision D32; the same address in `16_web_app`), and hands it to `SignIn`, which holds the open attempt (state, PKCE verifier, server, label) in memory only. A return is used once and only with the state of that attempt and one code of 1 to 256 unreserved characters; other parameters are ignored, anything else is dropped before a request. The app opens the server's page `/app-sign-in?client=android&code_challenge&state` in a Custom Tab of the phone's browser (AZ-4612). Every attempt ends exactly once: signed in, a typed error of the exchange, `Cancelled` (the page gave up, or the user came back to the app without an answer) or no browser on the phone. Refuses an address with `http://` unless the debug-only build flag is on (AC-54).

### Interface: TlsTrustBridge
Provides the Android trust store and user-added CAs to rustls through `rustls-platform-verifier`'s Kotlin component, so private-CA self-hosted servers work (owner decision at Step 5: user-added CAs are accepted). When the server certificate chains to a non-system CA, `ServerCheck.trust` is `UserAdded` and the app shows a persistent warning on the server screen. Initialised before the first request in every process (worker or UI). As built (AZ-3996): `PhoneTrustStore` answers the core's `TrustStore` with `X509TrustManagerExtensions` against the store as it is at that moment, so a certificate the user removed ends the connection at the next run; the trust of a signed-in phone is kept in the checkpoint.

## 2a. Ports

Same format as 13 (client-side traits live in `sync-core`; `contracts` is server-only). `AssetSource`, `TokenVault` and `TlsTrustBridge` are Kotlin-side callbacks inside this component, not cross-component ports.

| Direction | Port | Defined in | Counterpart |
|---|---|---|---|
| Provides | `BackupCore` (section 2; UniFFI to Kotlin, Rust crate API to 18) | `mobile_backup` (shared crate; FFI boundary) | Kotlin layer of 17, and 18_ios_app |
| Requires | `SyncApi` | `sync-core` (client crate) | 13_sync_core (`HttpSyncClient`) |
| Provides | `CredentialProvider` (`bearer`, `on_rotated`, over `TokenVault`) | `sync-core` | consumed by 13 |
| Provides | `FileSource` (over `AssetSource::open_read`) | `sync-core` | consumed by 13 |
| Provides | `CheckpointStore` (over the checkpoint DB, incl. batch records) | `sync-core` | consumed by 13 |
| Provides | `ProgressSink` | `sync-core` | consumed by 13 |
| Not used in v1.0 | `DownloadSink` | `sync-core` | no downloads on Android |

## 3. External API
None served. Deep links only (`AuthReturn`).

## 4. Data Access Patterns

**Owned data**: checkpoint DB (SQLite, app-private, WAL, `synchronous=FULL`, `PRAGMA user_version` is the schema version with forward-only migrations at open and a newer file refused untouched; `mobile_backup` is the only writer; Kotlin reads through the core). Outside architecture section 4.

| Table | Content |
|-------|---------|
| `asset (asset_id PK, change_token, size, date_taken, content_hash NULL, upload_name NULL, client_key NULL, node_id NULL, revision_id NULL, state, original_id NULL)` | state: `new, hashing, uploading, uploaded, skipped_gone, skipped_name, skipped_size, failed`; `failures` limits the retries of a `failed` one (`backup_core.md`, D43) |
| `server_file (node_id PK, revision_id NULL, name, content_hash NULL)` | the files of the camera folder that an earlier install left and no asset is linked to yet (AZ-3998) |
| `cursor (key, value)` | last `ChangeToken` per volume, access level and visible count seen, device id, camera folder node id |
| `session (local_key PK, state, session_id NULL, file_hash NULL, commit_id, block_hashes)` | resume record of an interrupted large upload, the shape of sync-core's `UploadCheckpoint` (host traits contract): `state` is `hashing`, `uploading` or `committing`, `block_hashes` the concatenated 32-byte block hashes (changed from `(asset_id, session_id, block_bitmap_hint)` by AZ-3989) |
| `batch (commit_id PK, entries)` | a small-file batch: random UUIDv7 `commit_id` plus the member `staged_key`s (= asset `client_key`s), written before the first `stage_small` of the batch and deleted after the results are stored |

Hash saved after hashing, so 10 forced kills re-hash at most 1% of 50,000 assets (AC-52). Rows only move to `uploaded` after the commit ack; a kill between ack and write is healed by the idempotent upload (below). Estimates: 50,000 assets, about 150 bytes each, under 10 MB.

**Server layout and names (F-10)**: assets go to `Camera Uploads/<device label>/` (device label chosen at sign-in; folders created if missing through 13 `create_folder`, the node id kept in `cursor`). `upload_name` is the MediaStore display name; when another asset in the checkpoint (or, after a reinstall, the rebuilt listing) already uses that name in the folder, the name becomes `<stem> (<asset_id>)<ext>`. The server's own conflict-copy naming is only a last resort, not the plan. The name is chosen when the row is stored (a new row, or one whose change token moved) and kept in `upload_name`, so a retry keeps it; the check compares names with ASCII case folded and ignores the asset's own row. Schema version 2 adds the index `asset_upload_name_lower ON asset (lower(upload_name))` for that check (forward migration, no new column). A folder the server reports missing (`ParentNotFound`, `ParentGone`) is found or created again from the root, its id replaced in `cursor`, and the asset sent once more.

**Reinstall (AC-46)**, as built (AZ-3998): the first run of an install lists the device's camera-backup folder (name, revision and content hash per file) into `server_file`; a photo whose hash is there is linked to that file with 0 bytes uploaded and takes over its name. In a later run `lookup_revisions` first confirms that the file still exists. An asset with the same asset id and a new hash uploads as a new file `<stem> (edited)<ext>` whose `client_meta` names the first revision (`original`); a new asset id is a new unlinked file. Content already stored by another device is not looked for: there is no commit-by-hash. Decisions D33 and D34 in `_docs/02_task_plans/az-3998-reinstall/decisions.md`; details in `backup_core.md`.

## 5. Implementation Details

**One run at a time (AC-78, interaction risk R11)**: three layers, none relied on alone. (1) Kotlin enqueues only the unique work `backup`; a second request while one runs is `KEEP` and raises a "rerun after" flag. (2) `run_backup` takes an in-process Rust mutex (one per process; Android runs the app in one process, and the mutex is released when the run ends or the process dies, so there is no lease to expire or renew); a concurrent call returns `Skipped(AlreadyRunning)`. (3) Every upload is idempotent: the per-asset `client_key` is `derive_client_key(device_id, asset_id, file_hash)` (helper 05; the same asset and hash always give the same key, never a batch id), so a repeated `start_upload` returns the same session or `NothingToSend{revision}`, and a repeated batch gets the stored response (`commit_id` is random and stored in `batch`). Foreground and background therefore create exactly one file even if layers 1 and 2 were bypassed.

**Token lifecycle (F-01)**: the access token lives 15 minutes, the refresh token rotates. A 401 inside a run is refreshed by 13 (single-flight, one refresh per process), the call is repeated, and a block PUT or a batch is not lost. `on_rotated(access, refresh)` is implemented over `TokenVault.save` and returns only after the new pair is stored (Keystore-wrapped write); only then does 13 use the new access token. If the process dies between the server's rotation and the write, the old refresh token is still stored and works for the server's reuse grace (30 s); after that the server revokes the family and the app shows sign-in (accepted risk, section 15). `TokenRejected` (refresh refused) clears the vault and shows sign-in. The Flutter layer never sees either token.

**Loop**: read the `ChangeToken` cursor; ask `AssetSource.assets_after`; run the visible-id diff when `access_level` or the visible count changed, and on catch-up runs; per asset hash with BLAKE3 (saved), upload through 13 (staged single request up to 2 MiB, batch commit for many small assets, otherwise blocks on 4 lanes; `NothingToSend` ends an already-uploaded asset at 0 bytes), update the checkpoint after the ack. Memory at most 150 MB: block buffers (4 x 2 MiB), no whole-file reads. Start within 10 s of a background trigger: the library is loaded once, the DB opened lazily, no Flutter engine is needed.

**Permission states (AC-53)**: `Full` (READ_MEDIA_IMAGES/VIDEO), `Limited` (Android 14 `READ_MEDIA_VISUAL_USER_SELECTED`, shown as "N photos visible, tap to allow more"; the tap opens the picker or offers full access), `Denied` (backup paused with explanation). Access level and visible count are re-read at the start of every run; photos newly picked under limited access are found by the visible-id diff (their change token may be below the cursor). "Select photos" grants can expire; the app asks for full access and checks again.

**Network and quota**: no Wi-Fi/metered per setting means the work waits (WorkManager constraints); `QuotaExceeded` (507) pauses with a visible message and a retry on the next trigger; an asset deleted between listing and upload is `skipped_gone`; a server name rejection is `skipped_name`; `SizeTooLarge` is `skipped_size`; none of these stops the loop and each is counted in `status.skipped`.

**Battery/OEM**: the app sends the user to the system battery-optimisation settings screen (no `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`, Play policy, section 16), shows vendor-specific help for Xiaomi/Huawei/Samsung, and relies on the 15-minute catch-up instead of the trigger alone. An always-on foreground service for automatic backup is not used (Play policy); the large-first-sync job or foreground service is started by the user and shows a notification.

**Native library**: one `.so` per ABI containing `mobile_backup` + 13 (+ 19 in v1.2) with UniFFI exports; built with NDK r28+ for 16 KB page alignment (CI alignment check), JNA at least 5.17.0. Cancellation is manual via `cancel()`.

**Native library — device spike record (AZ-3985, 2026-11-18, x86_64 emulators; the phone leg is `NOT-RUN(HW-DEVICE)`)**:

| Item | Value |
|---|---|
| NDK | r28.2 (28.2.13676358), clang wrappers at API 30, `minSdk 30`, `compileSdk`/`targetSdk` 35; rustc 1.100.1 (the repository pin) |
| ABIs built | `aarch64-linux-android` (arm64-v8a), `armv7-linux-androideabi` (armeabi-v7a), `x86_64-linux-android` (x86_64). Run on device: x86_64 only. arm64-v8a and armeabi-v7a were built and alignment-checked, not run |
| 16 KB link setting | NDK r28 links the 64-bit targets (aarch64, x86_64) with 16 KB alignment by default (a build with no flag gave `0x4000`), but `armeabi-v7a` without the flag gives `0x1000`. So `-C link-arg=-Wl,-z,max-page-size=16384` is set for all three targets in `src/.cargo/config.toml` (AZ-3989). A control build with `max-page-size=4096` gives `0x1000` |
| Alignment check | every `LOAD` segment of every packaged `.so`, ours and `libjnidispatch.so`, must be `>= 0x4000` (`llvm-readelf -lW`, `awk '$1=="LOAD"{print $NF}'`), plus `zipalign -c -P 16 -v 4 app.apk` (`extractNativeLibs=false`). The check passes the three built libraries and fails the 4 KB control |
| Versions | UniFFI 0.32.2 (Kotlin bindings, JNA), JNA 5.17.0 (`@aar`), jni 0.22.4, rusqlite 0.39.0 bundled, WorkManager 2.10.2, AGP 9.1.0, Gradle 9.3.1, JDK 26 |
| Library size, packaged (probe: one export, SQLite, JNI init; the real library will be larger) | arm64-v8a 1.64 MB, armeabi-v7a 1.37 MB, x86_64 1.69 MB (`opt-level=z`, `lto`, `panic=abort`) |
| Load time, first UniFFI call from the UI thread after `System.loadLibrary` (cold process, x86_64 emulator, 5 starts) | 16 KB image 33-50 ms (median 46), 4 KB image 35-41 ms (median 39) |
| Images | Android 15 `google_apis_ps16k` x86_64 (`getconf PAGESIZE` 16384) and Android 14 `google_apis` x86_64 (4096) |
| Load and call | `ping` returned 42 from the UI thread and from a WorkManager worker (`DefaultDispatcher-worker-1`) on both images |
| 4 KB library on the 16 KB image | `UnsatisfiedLinkError: dlopen failed: empty/missing DT_HASH/DT_GNU_HASH` at `System.loadLibrary` and the app dies; the same library loads on the 4 KB image. The message does not mention alignment, so the CI alignment check is the diagnostic, not the device error |
| Forced kills (AC-2) | `kill -9` of the app process, 20 times at random moments (0.1-3 s after the worker's write loop started, which is inside a library call), restarted each time, on each image. Every restart loaded the library, opened the WAL file (`synchronous=FULL`, one commit per row), passed `PRAGMA integrity_check` (`ok`), and `max(id) >= last acknowledged id` with no gaps (43,499 rows on the 16 KB image and 45,481 on the 4 KB image at the end). The acknowledgement is an fsynced line written after the commit |
| Process model (AC-3) | UI and worker share one process (`org.probe`, one pid in `ps` and in both log lines). The merged manifest holds no `android:process` attribute, and WorkManager's `SystemJobService`, receivers and the worker run in the app process by default. Rule for the real app: never set `android:process` on the application, the activity or a WorkManager component, and never use `RemoteWorkManager`; the in-process run mutex then covers the UI path and the worker (AZ-3673 risk 1) |
| Platform verifier init (open point 1) | The mechanism already decided (`TlsTrustBridge.nativeInit(Context)` as an exported JNI function, `sync-core/src/ffi/android.rs`) works in the same `.so` that serves UniFFI through JNA: `System.loadLibrary` plus `nativeInit(applicationContext)` stored the `JavaVM` and a global reference to the context; a later UniFFI call on a coroutine worker thread attached to that VM, read `getPackageName()` and loaded an app class through the context's class loader. Hand-off to E-23/c15: keep the JNI export, call it in the application start-up path and again at the start of every worker (a worker can start in a process the UI never touched) |

Follow-ups: E-27/c05 and c18 take the recipe above (targets, linker wrappers at API 30, explicit page-size flag, the alignment check as a CI step on every packaged `.so`); E-27/c12 keeps `nativeInit` per worker start; E-28/c03 is unaffected by Android settings. Not proven here: arm64-v8a and armeabi-v7a at run time and a physical Pixel (see `_docs/_process_leftovers/2026-11-18_az-3985-phone-leg.md`).

**Project and native library CI (AZ-4002, E-27/c18)**: the Flutter project is `src/mobile/` (Kotlin layer in `android/`, applicationId and package `org.sunnycloud.backup`, minSdk 30, compile and target SDK 35, one process, JNA 5.17.0 `@aar`, AGP 9.1.0, Gradle 9.3.1, Flutter 3.47.7, JDK 21 Temurin for Gradle: a JDK without `jmods` fails AGP's `jlink` step once the project has Java sources). `scripts/ci/mobile-build-native.sh` builds `mobile_backup` with feature `uniffi` for the three ABIs (NDK 28.2.13676358, API 30 wrappers, release) into `android/app/src/main/jniLibs/<abi>/`, where Gradle packages `libmobile_backup.so`; `TlsTrustBridge` loads it once with `System.loadLibrary` and `BackupApplication` calls `nativeInit` at process start (workers call it again, c12). The `mobile` job gates: v1.0 links no `vault-core` (`mobile-check-no-vault.sh`), Kotlin bindings equal the regenerated ones (`mobile-check-bindings.sh`; run `--update` after every Rust surface change; generator is the `uniffi-bindgen` bin behind feature `uniffi-cli`, uniffi 0.32.2), 16 KB alignment of every library in the APKs (`mobile-check-alignment.sh`, `zipalign -P 16`), minSdk 30, no `android:process`, Kotlin unit tests (host build through JNA) and `flutter test`. Release signing uses the gitignored `android/key.properties`; without it the release APK is debug-signed and not shippable (keys: owner, R18). Not proven: the CI runner install path (`mobile-setup.sh`), arm64-v8a and armeabi-v7a at run time. Run on the 16 KB `probe16k` emulator: the release APK started, `nativeInit` answered true, `connectedDebugAndroidTest` passed 2 of 2.

**Status channel (AZ-4000, E-27/c16)**: `StatusChannel` (Kotlin) holds the one `BackupCore` handle owned by `BackupApplication`; whoever changes status calls `StatusChannel.publish()`; `NativeState` supplies `signed_in`, `device_label`, `running` (credential store AZ-3992, run entry points AZ-3994) and `battery_exempt`. Details in `contracts/17_android_app/status_channel.md` section 'As built'.

**Calls into the core from Kotlin (AZ-4003, 2026-12-10, found on the first emulator run)**: every `suspend` call of `BackupCore` goes through `callCore` (`CoreCalls.kt`), which resumes on `Dispatchers.Default`. Resumed on the library's own callback thread, the generated code calls the library again from inside the callback; JNA then detaches a thread that still runs Java code and ART aborts the process (`attempting to detach while still running code`). The JVM tests do not show it. The TLS check needs the Kotlin half of `rustls-platform-verifier` in the APK (`org.rustls:rustls-platform-verifier`, version read from `src/Cargo.lock`, kept by a ProGuard rule); without it every connection ends in `ServerUnreachable`.

**Key dependencies**: Flutter, UniFFI 0.32.2, AndroidX WorkManager, rustls-platform-verifier, rusqlite (bundled), `photo_manager` is not used for background work.

**Error handling**: typed `BackupOutcome` and `PauseReason`; transient network errors back off inside the run; `TokenRejected` clears the token and shows sign-in. No empty catch in Kotlin or Dart; failures reach the status screen with a correlation id.

## 6. Helpers
05_helper_ids_hashing (`client_key` derivation, hashing) through the core; 06_helper_names for display names; 02_helper_error for API errors parsed in Rust.

## 7. Caveats and Edge Cases
- OEM task killers can defer WorkManager until the next app open; catch-up heals it, but AC-9's 60 s is measured only on Pixel; Samsung/Xiaomi p95 at most 5 min with exemption, published per device.
- Android 15 limits dataSync foreground services to 6 h per 24 h; a 150 GB first sync uses the user-initiated job on 14+ (the 11 to 13 fallback has no such cap).
- Two edits of one asset within one change-token tick produce one upload of the latest hash.
- RAW+JPEG are two MediaStore rows and two files; Motion Photo is one file.
- Clock changes do not matter: ordering uses the change token and server order.
- **An edit in place keeps the MediaStore asset ID** (spike AZ-3987, 2026-12-12, emulators `google_apis` x86_64; a throwaway adb probe: put a photo in `DCIM/Camera`, edit it, read the row by its ID and the file's SHA-256):

  | Device | Edit method | Asset ID | `generation_added` | `generation_modified` | Content hash |
  |--------|-------------|----------|--------------------|-----------------------|--------------|
  | Emulator API 34 (Android 14) | write through the content resolver (`content write` to the row's URI) | kept | kept (3) | 4 → 9 | changed |
  | Emulator API 34 | overwrite of the file, then a media scan | kept | 13 → 21 | 14 → 22 | changed |
  | Emulator API 33 (Android 13) | content resolver | kept | kept (3) | 4 → 8 | changed |
  | Emulator API 33 | file overwrite and scan | kept | 12 → 21 | 13 → 22 | changed |
  | Emulator API 30 (Android 11) | content resolver | NOT-RUN: Android 11 refuses the adb shell's write to a media row (`SecurityException ... does not belong to 2000`) | | | |
  | Emulator API 30 | file overwrite and scan | kept | 8 → 14 | 9 → 15 | changed |
  | Emulators | stock gallery editor (Google Photos is installed) | NOT-RUN(UI): needs a person for its first run and its "allow to modify" dialog | | | |
  | Pixel, Samsung, Xiaomi | both methods and the stock gallery | NOT-RUN(HW-DEVICE): no phone of these makers reachable (need N13) | | | |

  The change token the app reads is `generation_modified` (`PhotoSource.kt`), which every edit moved, so the core sees the edit and links it by its ID under AC-46 (the phone test `test_reinstall.py` uploads an overwritten camera photo as `IMG_000003 (edited).jpg`). A file overwrite also moves `generation_added`: MediaStore treats the scan as a new addition of the same row. No device changed the ID; a phone that does would upload its edits as unlinked new files, and that is reported, not worked around.

## 8. Dependency Graph
Must be implemented after: 13_sync_core (core API), 11 OpenAPI, helpers 01, 02, 05, 06. Parallel with: 14, 15, 16. Blocks: 18_ios_app (reuses `mobile_backup`), 19 integration (v1.2).

## 9. Logging
Rust side logs through a bounded ring buffer file in app-private storage and Logcat in debug; INFO: run start/end counts, pause reasons; WARN: skipped assets, permission changes; ERROR: token rejected, DB error. No file names, no tokens; asset ids only at DEBUG. A "share diagnostics" action exports the ring buffer after user confirmation.

**As built (AZ-4001)**: `init_logging` and `diagnostics` of `mobile_backup` (`backup_core.md` § Log): `noBackupFilesDir/logs`, two files of 48 KB, the newest lines kept, set up in `BackupApplication.onCreate`. Logcat gets no Rust line, also in a debug build (no Android logger crate for it); the Kotlin lines there carry class names only. Settings, Android only (`lib/src/ui/android_settings.dart`): the battery row ("Battery optimised" opens the system list; "Not battery optimised" once exempt), "Phone maker settings" with the steps of Xiaomi, Samsung and Huawei (IT-17-14, unverified on a device until need N13), and "Share diagnostics": `MainActivity` asks, then the share sheet gets the text.

## 10. Configuration
`android.catchup_interval` 15m; `android.unmetered_only` true; `android.charging_only` false; `android.batch_commit_max` (server `batch_max_entries`); `android.hash_ahead` 8 assets. Release-fixed: HTTPS required, minSdk 30.

## 11. Security notes
Tokens only in `TokenVault`, excluded from backup, never in Dart, logs or intents. The Flutter layer never sees the access token or the refresh token. Sign-in: system browser, PKCE, one-time code through the custom scheme; `state` checked; the code is single use (AC-76 on the server). Plain-HTTP refused. Deep-link input is validated before use. Camera backup never targets a vault (AC-14).

## 12. Acceptance criteria implemented
AC-9, AC-46, AC-52, AC-53, AC-54 [v1.0 Android]; RESTRICT-33 token exclusion [v1.0]; AC-14 camera-backup half [v1.2].
**Interaction AC folded in**: **AC-78** [v1.0 Android] — when the foreground app and the background worker upload the same asset at once, exactly one server file is created (mechanism in section 5; test FT-P-76: start `AppOpenKick` and `BackupWorker` simultaneously over a 100-asset fixture, assert 100 server files).

## 13. Test scenarios
FT-P-29, FT-P-30, FT-P-32, FT-P-34, FT-P-35, FT-N-26, FT-N-36, NFT-PERF-12, NFT-PERF-22, NFT-PERF-23, NFT-RES-27, NFT-RES-28, NFT-RES-33 (15-minute token fixture), NFT-RES-LIM-03, NFT-SEC-12, NFT-SEC-44, FT-P-76 (AC-78).

## 14. Component acceptance
- Pixel: new photo on the server within 60 s (battery exempt, Wi-Fi); Samsung/Xiaomi p95 at most 5 min, published; no-phone runs recorded as NOT-RUN(HW-DEVICE).
- 50,000-asset first sync survives 10 forced kills: at most 1% re-hashed, 0 duplicate server files, memory at most 150 MB, background start within 10 s.
- A run longer than 15 minutes against the 15-minute-token fixture completes with one refresh per expiry and no lost block.
- Reinstall with 5,000 backed-up assets: 0 media bytes sent.
- Limited-access picks of older photos are backed up on the next run; every skipped asset is counted with a reason.
- Backup archive contains 0 token occurrences; restored app is signed out.
- Plain-HTTP address is refused; 0 cleartext requests carry tokens or codes.

## 15. Risks
0. Default chosen at Step 5 gap pass: `BackupCore` gains `set_server(url) -> ServerCheck` (https scheme, reachability and `server-info`, AC-54) and `BackupStatus` gains `location_redacted: bool`.
1. Single-library UniFFI build, 16 KB alignment and forced-kill behaviour: proven on x86_64 emulators (16 KB and 4 KB images) by the device spike AZ-3985, record in section 5; the physical-phone leg and the arm ABIs at run time are `NOT-RUN(HW-DEVICE)` and remain a release-gate check.
2. Play Store permission declarations (checked by spike AZ-3986 on 2026-11-11, record in section 16). Photo/video access (`READ_MEDIA_IMAGES`/`READ_MEDIA_VIDEO`) needs a Play Console declaration and Google's approval of it is unverified: the policy pages name gallery-style apps and never name backup apps, so refusal is possible until the pre-review runs. `ACCESS_MEDIA_LOCATION`: no Play restriction found; the Data safety form must disclose photos, videos and location. Direct battery-exemption request: not established for a backup app, treated as refused; the app opens the system battery-optimisation settings instead. User-initiated data-transfer job (Android 14+): allowed, no Play declaration found. `dataSync` foreground service (Android 11 to 13): allowed with a Play Console foreground-service declaration whose video shows the user starting the transfer. Always-on foreground service for automatic backup: refused by the declaration rules.
3. Boundary: `mobile_backup` and its checkpoint DB belong to this component; 13 must not duplicate them.
4. A kill between the server's refresh rotation and the vault write, followed by a restart later than the 30 s reuse grace, forces a new sign-in; the persist-before-use order keeps the window to a lost response.

## 16. Play declaration record (spike AZ-3986, read 2026-11-11)

Every source below was fetched and read on 2026-11-11. None of the Play Help pages shows a "last updated" date (only a 2026 copyright footer); the policy text is date-stamped only by its own timelines. The release checklist re-reads this section (task risk 1). "Unverified" means no source read states it.

### Verdicts

| Item | Verdict | Source (read 2026-11-11) |
|------|---------|--------------------------|
| `READ_MEDIA_IMAGES`, `READ_MEDIA_VIDEO` (target Android 13+) | Allowed with a Play Console declaration; approval unverified (see Risk below) | Play "Details on Google Play's Photo and Video Permissions policy" https://support.google.com/googleplay/android-developer/answer/14115180 ; "Permissions and APIs that Access Sensitive Information" https://support.google.com/googleplay/android-developer/answer/9888170 ; Android MediaStore guide https://developer.android.com/training/data-storage/shared/media (caution: "restricted to specific use cases outlined in the Google Play policy") |
| `READ_MEDIA_VISUAL_USER_SELECTED` (Android 14 selected photos) | No Play restriction found in the pages above; they name only `READ_MEDIA_IMAGES`/`READ_MEDIA_VIDEO`. Declared next to them in the manifest and requested in one operation; formal Play treatment unverified | Android https://developer.android.com/about/versions/14/changes/partial-photo-video-access |
| `ACCESS_MEDIA_LOCATION` | Allowed; no Play declaration or restriction found on the three Play policy pages read. Needs runtime consent (Android), so redacted location remains possible (already handled by `location_redacted`). Data safety form must disclose collected photos, videos and location (our reading: the form defines collection as transmission off the device) | Android https://developer.android.com/training/data-storage/shared/media ; Play Data safety https://support.google.com/googleplay/android-developer/answer/10787469 (latest change-log entry 2023-12-05) ; https://support.google.com/googleplay/android-developer/answer/16935362 (does not mention it) |
| Direct battery-exemption request (`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` + `ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`) | Not established for a backup app; treated as refused. Allowed route: `ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS` (system list, no permission) | Android Doze guide https://developer.android.com/training/monitoring-device-state/doze-standby ("Google Play policies prohibit apps from requesting direct exemption ... unless the core function of the app is adversely affected"; its acceptable-use table lists task automation incl. photo management, not backup); Play Device and Network Abuse https://support.google.com/googleplay/android-developer/answer/9888379 ("Don't bypass System power management unless eligible") |
| User-initiated data-transfer job (Android 14+, `RUN_USER_INITIATED_JOBS`) | Allowed; no Play Console declaration found in the sources read (Play points to it instead of `dataSync`) | Android https://developer.android.com/develop/background-work/background-tasks/uidt ; Play https://support.google.com/googleplay/android-developer/answer/13392821 |
| `dataSync` foreground service (Android 11 to 13, user tap) | Allowed with the Play Console foreground-service declaration (App content page; required because the app targets Android 14+, even though the service only runs on 11 to 13) | https://support.google.com/googleplay/android-developer/answer/13392821 ; https://developer.android.com/develop/background-work/services/fgs/service-types |
| `dataSync` 6 h per 24 h cap (Android 15) | Applies only to apps targeting 35+ on Android 15+ devices; no effect on Android 11 to 13 and not reached on 14+ because the large first sync uses the job. A user opening the app resets the timer | https://developer.android.com/about/versions/15/behavior-changes-15 |
| Always-on foreground service for automatic backup | Refused: the declaration video "cannot show fully automatic or background backup or recovery" | https://support.google.com/googleplay/android-developer/answer/13392821 |
| WorkManager trigger plus periodic catch-up (no foreground service) | Allowed; no declaration. Deferrable by Doze and OEM killers (R32) | https://developer.android.com/develop/background-work/background-tasks/data-transfer-options |

### Declaration text to submit

1. Photo and video permissions (Play Console, App content): "The app's core function is automatic backup of the user's own camera photos and videos to the user's own self-hosted server. Backup runs unattended in the background when new media appears. The Android Photo Picker cannot serve this: it needs the user to pick media each time and gives no background access, so new photos would not be backed up unless the user opened the app. The app uses READ_MEDIA_IMAGES and READ_MEDIA_VIDEO to find and read new media, READ_MEDIA_VISUAL_USER_SELECTED to continue with the photos the user selected when the user grants only partial access, and ACCESS_MEDIA_LOCATION so the uploaded original keeps its location data. Media is sent only to the server address the user entered, never to the developer or a third party, and is not used for advertising." Core function must also be stated in the store listing (policy search result, secondary source; unverified on the Play page).
2. `dataSync` foreground service: use case "Backup and restore"; functionality: "Uploads a large first backup of the user's photos and videos to the user's server, shows a progress notification"; user impact if deferred: "The first backup is interrupted and resumes from the last saved block; photos remain unbacked up longer"; video: the user opens the app, taps "Start first backup", the notification appears; no automatic or background start in the video.
3. User-initiated job: no Play declaration found. Manifest: `RUN_USER_INITIATED_JOBS`, a `JobService` with `BIND_JOB_SERVICE`, `setUserInitiated(true)`, a notification set with `setNotification`, scheduled only while the app is visible (a missed condition returns `RESULT_FAILURE`). The user can stop it in Task Manager, which kills the process; the checkpoint DB already resumes.
4. Data safety form: photos, videos, location (from media metadata) collected, sent off device to the user's own server, not shared.

### Risk and alternatives

- Photo and video permission is the one item that can be refused after build. Policy names gallery apps ("managing and maintaining all of users' photos/videos"); backup apps are not named, and the only backup examples on the page are for contacts. Approval cannot be known before the declaration is reviewed.
- If refused: (a) sideload and F-Droid distribution (R18 contingency), no Play review; changes no E-27 task except release/CI; (b) Play build with the Photo Picker only (user picks what to back up, no unattended backup): changes E-27/c09 `AssetSource` (AZ-3993), c10 entry points (AZ-3994, no MediaStore trigger or catch-up), c11 first sync (AZ-3995) and c15 permission UI (AZ-3999), and breaks AC-9 and AC-53 as written, so it needs an owner decision. Option (a) is the default.
- Direct battery exemption: the app sends the user to the system battery-optimisation settings screen and shows the vendor help. Follows E-27/c17 (AZ-4001): it must not declare `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` or call the direct request intent. Section 5 ("the app requests the battery exemption") and AC-9/NFT figures "with exemption" mean the user performs it through settings.

### Owner items

| Item | Status | Evidence |
|------|--------|----------|
| Google Play developer account | Open (owner, R18); no evidence of an account in the repo | `risk_mitigations.md` R18 "Open (owner)" |
| Closed testing track | Not started; no build has been submitted | none |
| Media-permission declaration and foreground-service declaration (texts above) | Not submitted | none |
| Pre-launch review (Play pre-review, R32) | NOT RUN. Not accepted, not refused | none |
| Re-read of the policy pages before release | Pending; this record was read 2026-11-11 | task risk 1 |
