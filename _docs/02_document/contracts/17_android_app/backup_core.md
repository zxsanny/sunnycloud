# Contract: backup_core — `BackupCore`, `AssetSource` and the backup outcome types (crate `mobile_backup`)

**Component**: 17_android_app (crate `mobile_backup`, UniFFI to Kotlin and Swift, Rust crate API for 18)
**Producer task**: E-27/c07 — `_docs/02_tasks/todo/B13-07_backup_core_surface.md` (UniFFI surface, `set_server`, `status`, `cancel`, wire-error mapping); contributors: E-27/c05 (`B13-05`, crate and library form, checkpoint states), E-27/c06 (`B13-06`, `run_backup`, `AssetSource`, `RunContext`, `BackupOutcome`), E-27/c08 (`B13-08`, `exchange_code`, `refresh`, `sign_out`, `CredentialProvider` over `TokenVault`), E-27/c12 (`B13-12`, `ServerCheck.trust`), E-27/c13 (`B13-13`, upload names and folder recovery), E-27/c14 (`B13-14`, `rebuild_checkpoint`, `RebuildReport`), E-27/c06b (`B13-35`, the [v1.1] iOS additions below); keys assigned at Step 4
**Consumer tasks**: E-27/c09 (Kotlin `AssetSource`), c10 (entry points), c11 (first sync), c12, c15, c16 (channel bridge), c18 (binding drift check); E-28/c03 (Swift package, AZ-3975), E-28/c04 (PhotoKit `AssetSource`, AZ-3976), E-28/c05 (Keychain credentials, AZ-3977), E-28/c06..c10 (AZ-3978..AZ-3982); pipelines AZ-3672, AZ-3673, AZ-3674
**Version**: 1.8.1
**Status**: draft
**Last Updated**: 2026-12-16

## Purpose

`BackupCore` is the one backup implementation for Android and iOS (ADR-013, AC-52). Kotlin (17) and Swift (18) hold its UniFFI handle; Flutter never calls it. Hosts implement `AssetSource` so the core can list and read photos without touching platform APIs. Hosts and the channel bridge read this file, not the producer tasks.

Sources: `components/17_android_app/description.md` §2, §2a, §4, §5, §10, §15 risk 0; `epics/E-27_android_app.md` § Interface Specification; `contracts/13_sync_core/sync_api.md`, `host_traits.md`, `uniffi_surface.md`; `tests/spec-gaps.md` §1 (`set_server`, `location_redacted`).

## Shape

### `BackupCore` methods

| Method | Input | Output | Errors (`BackupError`) | Blocking? |
|---|---|---|---|---|
| construction | host-supplied app-private directory, client version, the host's `SessionStore` | handle | none; the checkpoint DB opens lazily on first use | sync |
| `set_server` | `url` | `ServerCheck{trust}` (open point 2 for other fields) | `HttpsRequired`, `ServerUnreachable`, `UpgradeRequired{message}` | async |
| `exchange_code` | `server_url`, `code`, `code_verifier`, device label | `()`; tokens stored through the host credential store with the address that issued them | `InvalidCode`, `ServerUnreachable`, `UpgradeRequired{message}`, `HttpsRequired`, `InvalidServerUrl`, `SessionStoreUnavailable` | async |
| `refresh` | none | `()` (single flight in 13) | `NotSignedIn`, `TokenRejected`, `ServerUnreachable`, `SessionStoreUnavailable` | async |
| `sign_out` | none | `()`; the run in progress ends, the server revoke is attempted, then the host store is cleared even if the server is unreachable | `SessionStoreUnavailable`: the store could not be cleared, the phone is still signed in | async |
| `run_backup` | `RunContext{trigger, deadline, network_policy}`, `AssetSource` | `BackupOutcome` | `NotSignedIn`, `ServerUnreachable`, `UpgradeRequired{message}`, `TokenRejected`, `CheckpointUnavailable`, `SessionStoreUnavailable`, `RunFailed` | async |
| `status` | none | `BackupStatus` | `CheckpointUnavailable` | sync (reads the checkpoint) |
| `cancel` | none | `()`; sets a flag the run checks between blocks; in-flight 13 operations end `Cancelled` within 1 s | none | sync |

### Types

| Type | Shape |
|---|---|
| `RunContext` | `{trigger, deadline, network_policy}`; `trigger` names the entry point (MediaStore change, catch-up, app open, first sync); `network_policy` carries the Wi-Fi-only setting and the current network state (exact form: open point 4) |
| `BackupOutcome` | `Completed` \| `Partial{remaining}` (deadline or cancel reached) \| `Paused(PauseReason)` \| `Skipped(AlreadyRunning)` |
| `PauseReason` | `QuotaExceeded`, `NoNetwork`, `MeteredNetwork`, `PermissionDenied`, `LimitedAccess`, `ServerRejectedName`, `UpgradeRequired`, `AccountNotActive`, `SignedOut` |
| `BackupStatus` | `{visible, uploaded, pending, paused: Option<PauseReason>, skipped{gone, name, size, failed}, last_error: Option<{message, correlation_id}>, access_level, location_redacted: bool, needs_download, needs_space}` (`needs_download` and `needs_space`: how many of `pending` were not on the phone, or found no room for their copy, at their last try; 0 on Android) |
| `AccessLevel` | `Full` \| `Limited` \| `Denied` |
| `ServerCheck` | `{trust: System \| UserAdded, ...}` |
| `BackupError` | `NotSignedIn`, `ServerUnreachable`, `UpgradeRequired{message}`, `TokenRejected`, `InvalidCode`, `HttpsRequired`, `InvalidServerUrl`, `CheckpointUnavailable`, `SessionStoreUnavailable`, `RunFailed` |
| `ChangeToken` | opaque bytes; the core stores and returns them, never interprets them |
| `AssetDescriptor` | `{asset_id, change_token, display_name, mime, size, date_taken, relative_path, group_id?, content_identifier?}` (the last two are iOS only, default none) |

### `AssetSource` (host callback trait; Kotlin over MediaStore, Swift over PhotoKit)

| Method | Signature (indicative) | Errors | Rule |
|---|---|---|---|
| `assets_after` | `(token: ChangeToken, limit) -> [AssetDescriptor]` | none | visible assets only; pending and trashed rows filtered |
| `current_token` | `() -> ChangeToken` | none | |
| `list_visible_ids` | `(page) -> [asset_id]` | none | every asset visible now, same filters |
| `open_read` | `(asset_id) -> ReadableFd` | `AssetGone`, `NeedsDownload`, `NoSpace` | opens the original (Android: `setRequireOriginal`); reports whether the copy is location-redacted; an asset the filters no longer list (trashed, album deselected, no longer shared) is `AssetGone`; an original still in iCloud, or one whose download lost the network, is `NeedsDownload`; a phone with no room for the copy the host has to make is `NoSpace` (iOS) |
| `access_level` | `() -> AccessLevel` | none | read at the start of every run |

### Wire errors to checkpoint states and pauses (applied inside `run_backup`)

| From 13 (`sync_api.md`) or the host | Result | Loop continues? |
|---|---|---|
| `QuotaExceeded`, `FreeSpaceFloor` (507) | `Paused(QuotaExceeded)`; asset stays pending, retried next run | no |
| `AccountNotActive` | `Paused(AccountNotActive)` | no |
| `UpgradeRequired{message}` (426) | `Paused(UpgradeRequired)`; server text in `last_error` | no |
| host `OpenError::NeedsDownload` | asset stays pending, marked as waiting for a download; tried once per run; no `last_error` | yes |
| host `OpenError::NoSpace` | asset stays pending, marked as waiting for free space; tried once per run; no `last_error` | yes |
| `SizeTooLarge`; batch entry `size_too_large` | asset `skipped_size` | yes |
| `InvalidName`; batch entry `invalid_name` | asset `skipped_name` | yes |
| host `OpenError::Gone` (host `NotFound`/`PermissionDenied`), or `Io{NotFound\|PermissionDenied}` | asset `skipped_gone`; `new` again when a visible-id diff finds it visible (shared again, its album chosen again) | yes |
| `SourceChanged` (the file was written to while it was read; AZ-3994) | hashed once more at once; still changing, or changed during its upload: asset stays pending without its hash, `last_error` with a correlation id, the next run hashes it anew. Never `failed`: the change token need not move again | yes |
| other `Io`, host `OpenError::Failed`, `BlocklistMismatch`, `Unexpected{code, request_id}`, batch entry with any other code | asset `failed`, `last_error` with a correlation id; `new` again when the change token moves, and tried again by an `AppOpen` run, at most 3 times (below) | yes |
| batch entry `upload_session_gone` | asset stays pending (next run) | yes |
| `ParentNotFound`, `ParentGone` (block upload, or `parent_not_found` / `parent_deleted` batch entry) | the camera folder is found or created again from the root, its id replaced in `cursor` key `camera_folder`, and that asset (or the refused entries of the batch) sent once more, later assets going into the new folder; a second refusal in the same run ends it with `Err(RunError::Sync(ParentNotFound or ParentGone))`, `last_error` stored with a correlation id, the asset stays pending for the next run | yes after a successful retry, no after a second refusal |
| `Unauthorized` (`TokenRejected`) | `Err(RunError::Sync(Unauthorized))`; the host store is cleared and sign-in shown | no |
| `Transport`, `RateLimited`, `CredentialUnavailable`, `SessionCapReached`, `StagedCapReached`, any other error not listed | `Err(RunError::Sync(..))`, assets stay pending | no |
| host call without an answer (`assets_after`, `current_token`, `list_visible_ids`, `visible_count`, `describe`, `access_level`) | `Err(RunError::Source)`; nothing in the checkpoint changes; the next run retries | no |
| network policy not met | `Paused(NoNetwork)` or `Paused(MeteredNetwork)`, checked first, no call made | no |
| `access_level() = Denied` | `Paused(PermissionDenied)` | no |

Checkpoint asset states: `new, hashing, uploading, uploaded, skipped_gone, skipped_name, skipped_size, failed`.

A `failed` asset is not lost (D43): a run with trigger `AppOpen`, once it is past the network and access checks, makes every `failed` asset with retries left `new` again and tries it in that run. `asset.failures` counts how often it ended `failed`, so it gets 3 retries after the first failure; a moved change token starts the count anew. Other triggers never retry it, and a run that never reaches the asset (paused, cancelled) takes no retry from it.

An asset listed again under another token is `new` and is hashed again. When its content is what the server already got, it is `uploaded` again and nothing is sent: the token also moves without an edit (a favourite, a rebuilt photo database), and the user may have moved or deleted the file on the server. An uploaded asset keeps its upload name until it is edited.

### Run loop as built (E-27/c06, AZ-3990)

Plain Rust API, no UniFFI export yet (E-27/c07): `Backup::new(api, db, AndroidConfig, device_id, device_label)`, `run_backup(RunContext{trigger, deadline}, Arc<dyn AssetSource>) -> Result<BackupOutcome, RunError>`, `cancel()`. One `Backup` per process holds the run mutex; a concurrent call answers `Skipped(AlreadyRunning)`. `device_id` is a constructor input so two processes with separate checkpoints derive the same `client_key` (who stores it is c07/c08). Additions to `AssetSource` that the loop needs: `visible_count()` and `describe(ids)` (name, size and token of an id); `list_visible_ids(page)` pages from 0 until an empty page; `open_read` answers `AssetGone` for a vanished file. The change token is opaque bytes stored as a BLOB under the `cursor` key `change_token` (also `access_level`, `visible_count`, `camera_folder`); hosts must return strictly increasing tokens and never split equal tokens across a page. `client_meta` is `{"device", "asset_id"}` on both upload paths, plus `"original"` for an edit (below). Asset states used: `new`, `uploading` (hashed, key stored, not acknowledged), `uploaded`, `skipped_gone`; a changed token resets an asset to `new`. `network_policy` of `RunContext` and the mapping of permanent per-asset errors to `skipped_*` and pauses come with c07.

`upload_name` is chosen when the asset row is stored (new row, or change token moved) and kept in the row: the display name, or `<stem> (<asset_id>)<ext>` when another asset's name matches with ASCII case folded (stem cut on a character boundary to stay within 255 bytes). The index `asset_upload_name_lower` (schema version 2) serves that check. Names equal only after non-ASCII folding or NFC are not caught and fall to the server's conflict-copy rule (E-27/c13, AZ-3997).

### `BackupCore` as built (E-27/c07, AZ-3991)

Exported through UniFFI (feature `uniffi`; async methods use `async_runtime = "tokio"`): `BackupCore::new(directory, client_version)`, `async set_server(url) -> ServerCheck`, `status() -> BackupStatus`, `cancel()`. Rust-only: `BackupCore::with_probe(db, client_version, probe)`, `checkpoint() -> Arc<CheckpointDb>`, `attach(Arc<Backup>)`. `run_backup` is not exported until the c08 credential provider exists (open item: "export `run_backup` with a connected-client factory"). Kotlin bindings were generated from the built library with uniffi 0.32.2 (`BackupCore`, `ForeignAssetSource`, `RunContext`, `BackupOutcome`, `BackupStatus`, `ServerCheck` and the enums); the drift check is c18.

- `ServerCheck { trust: ServerTrust }`, `ServerTrust = System | UserAdded` (filled since AZ-3996, see below).
- `set_server`: sync-core's `ServerUrl::parse` refuses `http://` before any socket (unless the debug-only feature `allow-plain-http`), then `connect` checks `GET /api/v1/server-info`. `ConnectError` maps: `InsecureScheme` to `HttpsRequired`; `Unreachable` to `ServerUnreachable`; `UpgradeRequired{message}` to `UpgradeRequired{message}` (the Kotlin field is `userMessage`, renamed in `src/mobile_backup/uniffi.toml` because `message` clashes with `Throwable.message`); `InvalidConfig{server_url}` to `InvalidServerUrl`; `ProtocolMismatch`, `Unauthorized`, other `InvalidConfig`, `TrustStoreUninitialized` to `ServerUnreachable` (cause logged).
- `BackupError = NotSignedIn | ServerUnreachable | UpgradeRequired{message} | TokenRejected | InvalidCode | HttpsRequired | InvalidServerUrl | CheckpointUnavailable` (the last two are new, non-breaking).
- `BackupStatus { visible, uploaded, pending, paused: Option<PauseReason>, skipped: SkippedCounts{gone, name, size, failed}, last_error: Option<LastError{message, correlation_id}>, access_level, location_redacted, last_backup_ms: Option<i64>, account_name: Option<String>, storage: Option<StorageUse{used, total}>, visible_now: Option<u64> }`, read from the checkpoint (counts from `asset`; the others are `cursor` keys). `last_backup_ms` is the end of the last `Completed` run. `account_name` is read from `GET /api/v1/accounts/me` when the client connects, the call that also gives the root folder. `storage` is read there after a run that ended with the server's `QuotaExceeded` (not `FreeSpaceFloor`) and goes with the next run; when that read fails, the pause is shown without it. `visible_now` is the cursor `visible_count`, the host's `visible_count()` at the start of the last run (None before the first run): `visible` keeps every asset ever listed, so after the access or the albums are narrowed only `visible_now` says what the host shows now, the number of the limited-access banner (AC-53). `visible` is `count(*)` of `asset`, queried apart from the per-state counts so the sum rule is a real check; `pending` = `new`, `hashing`, `uploading`; `failed` counts under `skipped.failed`. `paused` and `last_error` are cleared when a run starts; `last_error` survives a restart. `correlation_id` is the server request id when the error has one, else a fresh UUIDv7 that is also in the log line.
- `RunContext{trigger, deadline: Option<Duration>, network_policy}`: `deadline` is a budget from the start of the run; `network_policy = {wifi_only, network: Offline|Metered|Unmetered}`.
- `AssetSource` (Rust): every method except `open_read` returns `Result<_, SourceError>`; `open_read` returns `Result<OpenedAsset{file, location_redacted}, OpenError{Gone|Failed}>`. UniFFI foreign twin `ForeignAssetSource` (`with_foreign`): every method answers `Result<_, AssetSourceError>` (`NotFound | PermissionDenied | Failed`, defined in `mobile_backup` because uniffi 0.32.2 emits Kotlin that does not compile for a foreign trait failing with another crate's error type; a Kotlin host throws `AssetSourceException`), `open_read` returns `ForeignOpened{file: ForeignFileSource, location_redacted}`, `describe` takes `Vec<i64>`, `ChangeToken` crosses as bytes; `sync_core::Foreign<dyn ForeignAssetSource>` adapts it, and a host exception arrives as `AssetSourceError::Failed`, never a panic.
- `Backup::cancel()` (and `BackupCore::cancel()` through `attach`) sets the stop flag and calls `BackupApi::cancel()` only while a run is in progress; a real sync client stays cancelled for good, so each run after a cancel needs a new connected client and a new `Backup`.

Open points: 5 is answered by the `failed` rule above; 7 (`FreeSpaceFloor`) maps to `QuotaExceeded` with its own `last_error` text ("free space floor reached").

### Sign-in and runs as built (E-27/c08, AZ-3992)

Changes to the AZ-3991 section above: the constructor is `BackupCore::new(directory, client_version, sessions: Arc<dyn SessionStore>)`; `with_probe` became `with_connector(db, client_version, sessions, connector)`, where `Connector` gives the core its connected client (`HttpConnector` is the one production implementation); `exchange_code`, `refresh`, `sign_out` and `run_backup` are exported, and so is `is_valid_device_label(label)`, the check before the browser opens.

- `SessionStore` is the host's credential store (Android `TokenVault`, iOS Keychain), a foreign trait: `load() -> Option<StoredSession>`, `save(StoredSession)`, `clear()`, each failing with `SessionStoreError::Failed`. `save` returns only after the record is durably stored. `StoredSession{server_url, device_label, credential}` is one value, so a token never goes to another server than the one that issued it. It has no `expires_at`: the rotation does not report it and nothing uses it.
- The core implements sync-core's `CredentialProvider` over the store and ties it to one sign-in: a rotation or a refusal that arrives after a sign-out, or after a new sign-in, changes nothing.
- One connected client per process, made on the first `run_backup` or `refresh`, because single flight of the refresh belongs to the client. A cancelled client is dropped after its run.
- `exchange_code` and `sign_out` first end the run in progress and wait for it; no run outlives its sign-in.
- `TokenRejected` clears the store. `ServerUnreachable` never does.
- `run_backup` checks in this order: another run (`Skipped(AlreadyRunning)`), the session (`NotSignedIn`), the network policy (`Paused`, stored, nothing connects), the connection. A `cancel` while it connects ends it `Partial`.
- The checkpoint belongs to one account, known by the id of its root folder (cursor key `account_root`). Signing in to another account empties the checkpoint: its rows say what the other server account has. The same account keeps it, so nothing uploads twice. Another device label only gives up `camera_folder`. `device_id` is a UUIDv7 made at the first connection and kept in `cursor`.
- `RunFailed` covers a run that ended early for a reason the host cannot act on (a source call without an answer); the cause is logged.

### Server trust as built (E-27/c12, AZ-3996)

The constructor is `BackupCore::new(directory, client_version, sessions, trust: Arc<dyn TrustStore>)` and `with_connector` takes the same last argument.

- `TrustStore` is the host's trust store, a foreign trait: `trust_of(host, chain: Vec<bytes>) -> ServerTrust`, failing with `TrustError::NotTrusted` (an unexpected host exception arrives as that too). `chain` is DER, the server's own certificate first, as sync-core's platform verifier accepted it in the last full handshake (`HttpSyncClient::server_certificates`). Android answers with `X509TrustManagerExtensions`: `UserAdded` when the verified path ends at a certificate the user added.
- It is asked after every connection, before any request with a token, and at the start of every run over the process's connected client. `NotTrusted` drops that client and the run connects anew, so a certificate the user removed ends an open or resumed connection too; when the new connection is refused, the answer is `ServerUnreachable`.
- `set_server` answers that trust in `ServerCheck`. `exchange_code` (once the session is stored) and every connection of the session store it in `cursor` key `server_trust`; `BackupStatus.server_trust: Option<ServerTrust>` reads it, so it survives a restart. It goes with the account (`bind_account`).
- A run that gets no connection (`ServerUnreachable`) clears what the run before left (`paused`, `storage`) and stores `last_error` "server unreachable" with a fresh correlation id that is also in the log line; the next run that connects clears it.
- After the session is stored, `exchange_code` connects once (`server-info`, `account`), so the checkpoint belongs to the new account at once and the status shows nothing of the one before. A failure there only logs a warning: the sign-in stands, and the first run connects again.

### Reinstall and edits as built (E-27/c14, AZ-3998)

Decisions D33 and D34 (`_docs/02_task_plans/az-3998-reinstall/decisions.md`).

- The first run of an install lists `Camera Uploads/<device label>/`, when it exists, into the table `server_file(node_id, revision_id, name, content_hash)` before it stores any asset, then sets the cursor key `server_listed`. A listing that was cut off starts anew with the next run, and so does one of another device label. Files of assets the checkpoint already knows are left out.
- A photo without a known upload is hashed. When `server_file` has that hash, the asset becomes `uploaded` under the name, node and revision of that file, the row of `server_file` goes, and 0 bytes are sent. Of several files with one content the one named as the photo is taken first, then the shortest name.
- In a run that did not make the listing, `lookup_revisions` first tells whether the file still exists; a file that is gone is uploaded again. Only files of this device's folder are ever linked.
- Names in `server_file` count as taken when an upload name is chosen.
- An edit (an uploaded asset with a new hash) is a new file `<stem> (edited)<ext>`, then `(edited 2)` and so on; the name is stored with the hash before the upload and kept on retries. Its `client_meta` has `"original"`: the revision id of the first version, kept in `asset.original_id` (schema version 3, which drops the unused `linked_from`).

### Log (17 §9, AZ-4001)

- `init_logging(dir: String) -> Result<(), LogError>`: once per process, the core's events as plain lines in `dir/backup.log`; past 48 KB that file becomes `backup.log.1` and a new one begins, so the log never holds more than 96 KB and keeps the newest lines. INFO and above, DEBUG too in a debug build. `LogError`: `Unavailable` (the file cannot be opened), `AlreadySet`.
- `diagnostics(dir: String) -> String`: the library version, the number of lines that could not be written (a failed write never stops a run), then both files, the older first. The host hands it out only after the user confirmed.
- No file name and no token is logged; an asset id only at DEBUG. Every run ends with one INFO line: the trigger and the outcome with the pending count, or the error.

### Library form and checkpoint store (E-27/c05, AZ-3989)

`mobile_backup` builds as `lib`, `cdylib` (one `.so` per Android ABI) and `staticlib` (iOS), with the UniFFI scaffolding behind feature `uniffi` (a `library_version()` probe until E-27/c07). The checkpoint database opens on first use (`CheckpointDb::write` and `read`), at the newest schema version (`SCHEMA_VERSION`); `SqliteCheckpointStore` is the `CheckpointStore` of sync-core over its `session` and `batch` tables (`session` keyed by the host's `local_key`; `batch.entries` is the JSON of the member `BatchEntry` list; `load_batches` answers in `commit_id` order, as `MemoryCheckpointStore` does). `AndroidConfig` reads the `android_*` rows of the shared key table (`android_catchup_interval` 15m, `android_unmetered_only` true, `android_charging_only` false, `android_hash_ahead` 8).

## Invariants

- One run per process: a second `run_backup` while one runs returns `Skipped(AlreadyRunning)` and makes no `SyncApi` call (AC-78 layer 2).
- Every upload is idempotent: `client_key = derive_client_key(device_id, asset_id, file_hash)`; a batch `commit_id` is a random UUIDv7 stored before the first staging and never equal to a `client_key` (AC-78 layer 3).
- An asset reaches `uploaded` only after the commit acknowledgement; its content hash is stored before its upload starts (AC-52).
- At every `status` call: `visible = uploaded + pending + skipped.gone + skipped.name + skipped.size + skipped.failed`.
- No access or refresh token crosses this surface in any return value, status field, error text or log line; the core reaches tokens only through the host credential store (`CredentialProvider`), whose `on_rotated` returns only after the pair is stored.
- `set_server` and every later request refuse `http://` unless the build has the debug-only plain-HTTP feature (AC-54); release builds never have it.
- `sign_out` always clears the host store, also when the server is unreachable.
- Camera backup never targets a vault folder (AC-14 camera half).
- Uploads go to `Camera Uploads/<device label>/`; a name taken in that folder becomes `<stem> (<asset_id>)<ext>`.

## Non-Goals

- Not covered: the Flutter channel schema (`status_channel.md`), the upload protocol and token refresh rules (13 contracts), how hosts store tokens or read photos.
- Not covered: the vault calls of v1.2 (`phone_vault.md`). For them the Rust interface has `BackupCore::signed_in`, the connected client of the session; it is not exported to Kotlin or Swift.

## Versioning Rules

- **Breaking**: a method or type removed or renamed, a signature changed, a `PauseReason` or `BackupError` variant removed, a wire-table row changed.
- **Non-breaking**: a new optional `BackupStatus` field, a new `AssetDescriptor` field with a default, a new error variant hosts already treat as generic.

## Test Cases

| Case | Input | Expected | Notes |
|---|---|---|---|
| one-run | two `run_backup` calls within 1 ms | one runs; the other `Skipped(AlreadyRunning)` with 0 `SyncApi` calls | IT-17-1 |
| two-processes | two processes, own checkpoints, same 100 assets, real server | 100 server files; identical `client_key` per asset | IT-17-3 |
| plain-http | `set_server("http://...")` in a release-profile build | `HttpsRequired`, 0 sockets | IT-17-6, AC-54 |
| wire-errors | 507, `SizeTooLarge`, `InvalidName`, `AssetGone`, `AccountNotActive`, 426 | the table rows above; counts add up at every `status` | IT-17-15 |
| no-token | every return value and status after a signed-in run with sentinel tokens | 0 sentinel occurrences | ST-17-1 |
| sign-out-offline | `sign_out` with the server unreachable | store cleared; `run_backup` then fails `NotSignedIn` | IT-17-17 |

## Open points

1. The construction inputs (directory, client version, device label, server address persistence) are not stated in 17 §2; E-27/c07 records them here.
2. `ServerCheck` fields other than `trust` (for example the server version) are not stated.
3. Closed by AZ-3998: there is no `rebuild_checkpoint` and no `RebuildReport`; `run_backup` recognises the files of an earlier install by itself.
4. The exact form of `RunContext.trigger` and `network_policy` is not stated.
5. When an asset moves to `failed`, and whether a `failed` asset is retried, is not stated.
6. `PauseReason` values with no stated trigger: `LimitedAccess`, `ServerRejectedName`, `SignedOut` (versus the `NotSignedIn` error).
7. 13's `FreeSpaceFloor` (507) has no `PauseReason`.
8. Answered: `sign_out` of a session is `DELETE /api/v1/sessions/current` (`sync-core/src/token_ops.rs`).
9. The meaning and filling rule of the v1.1 fields `group_id` and `content_identifier` is decided by E-28/c02 (AZ-3974); E-27/c06b records it here before the 1.1.0 rows below are frozen.
10. The shared config keys are named `android.*`; 18 §10 expects `mobile.*` when iOS is built.
11. The approved Android mockup and 18 §1 both show a time-left estimate; `BackupStatus` has no field for it (see `status_channel.md` open point 1).

## iOS additions (1.6.0, AZ-4019; D40)

All optional for hosts: an Android host that never sets them behaves as before.

| Item | Rule |
|---|---|
| `AssetDescriptor.group_id` | `PHAsset.localIdentifier`: the same on every resource of one photo; the resources are separate assets and server files |
| `AssetDescriptor.content_identifier` | `<group_id>/<resource role>`; roles `photo`, `video`, `live_video`, `alternate_photo` (the RAW of a RAW+JPEG pair), `edited_photo`, `edited_video` |
| `list_visible_ids`, `visible_count` on iOS | one id per photo or video (its `photo` or `video` resource) and the number of photos and videos, every frame of a burst and every hidden photo among them (D44); iOS withholds hidden ones while the Hidden album is locked, its default, and they are then not listed at all; `describe` of such an id answers every resource of that asset. The diff describes an id that is unknown or `skipped_gone`, and one whose group has a `skipped_gone` resource, so a photo that becomes visible again comes back whole |
| `change_token` on iOS | per resource: an original's never moves, an edited render's moves when the asset is modified |
| `asset_id` on iOS | 63 bits of a hash of `content_identifier`, made by the host |
| `client_meta` | gains `group` (= `group_id`) and `role` (the part of `content_identifier` after `group_id/`); stored revisions keep them, so their meaning never changes |
| `OpenError::NeedsDownload` | the asset stays pending, counted in `BackupStatus.needs_download`; it still counts in `pending`, so the sum rule holds |
| checkpoint (schema 4) | `content_identifier`, `group_id`, `needs_download` on `asset`; an older checkpoint migrates with them empty |
| `OpenError::NoSpace` (1.7.0, D43) | the asset stays pending, counted in `BackupStatus.needs_space`; as `needs_download` otherwise |
| checkpoint (schema 5) | `needs_space`, `failures` on `asset`; an older checkpoint migrates with 0 in both, so what had ended `failed` gets its retries |

## Change Log

| Version | Date | Change | Author |
|---|---|---|---|
| 1.0.0 | 2026-11-04 | Initial contract | decompose Step 2 (B13) |
| 1.0.0 | 2026-12-10 | `SessionStore` in the constructor, `server_url` in `exchange_code`, two new errors, `run_backup` exported | AZ-3992 |
| 1.1.0 | 2026-12-11 | `BackupStatus` gains `last_backup_ms`, `account_name`, `storage` | AZ-3999 |
| 1.2.0 | 2026-12-11 | `TrustStore` in the constructor; `ServerCheck.trust` filled; `BackupStatus.server_trust`; a run without a connection sets `last_error` | AZ-3996 |
| 1.3.0 | 2026-12-11 | `exchange_code` connects once after the session is stored (the checkpoint moves to the new account at once); a run without a connection also clears the pause and storage of the run before | review of batches 192-194 |
| 1.4.0 | 2026-12-12 | `BackupStatus.visible_now`: what the host showed at the start of the last run | AZ-3999 (D35) |
| 1.5.0 | 2026-12-12 | `init_logging`, `diagnostics`, `LogError`: the app's bounded log file | AZ-4001 |
| 1.0.0 | 2026-12-10 | A gone asset that is visible again waits for its upload again; `open_read` applies the listing filters; an asset listed again with the same content sends nothing | AZ-3993 |
| 1.6.0 | 2026-12-12 | iOS: `group_id`, `content_identifier`, `NeedsDownload`, `BackupStatus.needs_download`, `client_meta` `group` and `role` | AZ-4019 |
| 1.7.0 | 2026-12-13 | `OpenError::NoSpace`, `BackupStatus.needs_space`; a lost network during a download is `NeedsDownload`; a `failed` asset is tried again at app open, at most 3 times | D43 |
| 1.8.0 | 2026-12-13 | iOS lists every burst frame, and hidden photos while the Hidden album is not locked | D44 |
| 1.8.1 | 2026-12-16 | Rust only: `signed_in`, `SignedIn`, for the vault of v1.2 (`phone_vault.md`) | AZ-4025 |
