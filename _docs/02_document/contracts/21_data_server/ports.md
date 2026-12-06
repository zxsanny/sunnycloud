# Contract: data server ports

**Component**: 21_data_server (ADR-019, accepted 2026-12-05)
**Producer tasks**: AZ-4511 (enrolment, authentication), AZ-4540 (key delivery, the rotation gate, the data server's bundle receiver), AZ-4513 (copy engine, copy source), AZ-4514 (removal keeper), AZ-4515 (repair), AZ-4518 (replication access), AZ-4520 (status and check-in); ports declared by AZ-4510
**Consumer tasks**: AZ-4516 (11: data server routes, the replication tunnel route), AZ-4521 (12: composition, commands, run loop), AZ-4520 (07: health), AZ-4530 (16 web: admin page, through 11)
**Version**: 1.1.0 (D19 to D21, 2026-12-06: `ReplicationAccess` split into `create` without password and `set_verifier`; `confirm` answers `Confirmed`; `KeyRefresh::password_live`)
**Status**: draft (each port frozen when its producer task is accepted)
**Last Updated**: 2026-12-06 (copy, AZ-4513)

## Purpose

The ports through which 11, 12 and 07 use component 21. An installation has one main server and zero or more data servers (D8); every operation that concerns one data server takes its id, and every list returns zero or more. Signatures: `contracts::data_server` (re-exported at the crate root). Decisions: `_docs/02_task_plans/multi-machine-storage/decisions.md` D8 to D21.

## Main server role

| Port | Operation | Input -> Output | Errors |
|------|-----------|-----------------|--------|
| `DataServerEnrolment` | `add` | `&Actor, name` -> `AddedDataServer` (id, join code once, expiry) | `Forbidden`, `InvalidName` |
| | `join` | `join_code, DataServerPublicKey` -> `Enrolled` (id, token once) | `JoinRefused` (unknown, expired, used or revoked code, or a public key the KEM refuses: one answer) |
| | `list` | `&Actor` -> `Vec<DataServerView>` (zero or more, revoked included; `needs_new_enrolment` after a restore) | `Forbidden` |
| | `rotate` | `&Actor, data_server_id` -> `()`; only records the request: the next `authenticate` mints the token, keeps its hash as pending and returns it once | `NotFound`, `Forbidden` |
| | `revoke` | `&Actor, data_server_id` -> `()`; token refused within 5 s (AC-21), replication login and slot removed | `NotFound`, `Forbidden` |
| `DataServerAuthenticator` | `authenticate` | bearer -> `DataServerIdentity` (id, `rotated_token` when a rotation was requested; minted again if the last one was never used) | `Forbidden` (one answer for every cause) |
| `KeyDelivery` | `sealed_bundle` | `data_server_id` -> `SealedBundle` (version, sealed bytes) | `NotFound` |
| | `confirm` | `data_server_id, version, loaded key_ids` -> `Confirmed { password_live }`; applies the bundle's pending replication password when `version` is the pending one (D21) | `NotFound` |
| | `gate` | `key_id` -> `KeyGate` (missing servers, overridden) | `NotFound` |
| | `override_gate` | `&Actor, key_id` -> `KeyGate`; stored per key id, audited, repeatable | `NotFound`, `Forbidden` |
| `ReplicationAccess` | `create` | `data_server_id` -> `ReplicationLogin` (login, slot); the login has no usable password yet; idempotent | `HistoryCapNotSet` |
| | `set_verifier` | `data_server_id, &ScramVerifier` -> `()`; re-password only (D21) | `LoginAbsent` |
| | `remove` | `data_server_id` -> `()`; removing an absent one is not an error | |
| `CopySource` | `wanted` | `data_server_id, after, limit` -> `WantedPage` (blob id order, `next`; an unknown, waiting or revoked data server gets an empty last page) | |
| | `open_stored` | `data_server_id, blob_id, range` -> `ByteStream` of stored bytes | `NotAvailable` (also for an unknown, waiting or revoked data server), `RangeNotSatisfiable` |
| `RepairIntake` | `offer` | `data_server_id, blob_id, stored_len, body` -> `RepairOutcome` (`Repaired`, `KeptHeld`, `Rejected`) | `NotEligible` |

Every port error also has `Unexpected(Fault)` (tier 3).

## Data server role

| Port | Operation | Input -> Output | Errors |
|------|-----------|-----------------|--------|
| `DataServerRun` | `join` | `join_code` -> data server id; makes the key pair, keeps token and private key readable by its own account only | `JoinRefused`, `MainUnreachable` |
| | `refresh_keys` | -> `KeyRefresh` (bundle version, loaded key ids, `password_live`); at start before keys are needed, and on every connect; a pending password is confirmed again first | `BundleRejected`, `MainUnreachable`, `Revoked` |
| | `copy_step` | `limit` -> `CopyStepSummary` (verified, rejected, waiting for key, stopped full, waiting for space) | `MainUnreachable`, `Revoked` |
| | `self_check_step` | `limit` -> `SelfCheckSummary` (checked, damaged, waiting for key) | |
| | `repair_step` | `limit` -> `RepairStepSummary` (offered, repaired) | `MainUnreachable`, `Revoked` |
| | `removal_step` | -> `RemovalStepSummary` (removed, accounts erased, held) | `MainUnreachable` |
| | `check_in` | -> `CheckInOutcome` (`NotConfigured`, `Sent`, `Failed`) | |
| | `status` | -> `Vec<CopyStatusItem>` (per data server: missing files and bytes, waiting for key, database lag, last contact, `AlarmCode`s) | |

## Key delivery (AZ-4540)

Implemented in 21 as `MainKeyDelivery` (main server), `check_current_key` (the start check) and `KeyBundleReceiver` (data server); none is a new port. The seal is 04's (`KeyringTransfer` v2, D19, `contracts/04_blobstore/keyring-transfer.md`); 21 has no `hpke` dependency.

| Item | Behaviour |
|---|---|
| `sealed_bundle` | One statement in system scope raises the enrolled row's `bundle_version` by one (from 1 on the first bundle) and returns its public key; then, outside any transaction: a fresh replication password, its SCRAM-SHA-256 verifier stored as pending with that version (a newer seal overwrites it), and `KeyringTransfer::seal_ring(recipient, SealContext { data_server_id, version }, extra)`. Unknown, waiting or revoked: `NotFound`; also when the verifier statement matches no row (revoked since the raise, or a newer version already pending or live), and nothing is sealed. A seal that fails after the raise leaves a gap in the versions. |
| Extra bytes | Sealed inside 04's bundle: `SCKB`, format `1`, the replication password (u16 length, UTF-8), the database certificate fingerprint (flag byte, then u16 length when present; `None` until AZ-4518), the named takeover secrets (u16 count; per entry u8 name length, name, u16 value length, value; empty today). Trailing bytes refuse the bundle. |
| `confirm` | A version newer than the row's `bundle_version`, below 1, or for a row never sealed for, or an unknown, waiting or revoked server, is `NotFound` and changes nothing. Otherwise stores the loaded key ids (sorted, without duplicates), the confirmed version and the last contact time. The pending version: `set_verifier` applies its verifier (outside any transaction), then one statement records it as the live version and clears the pending verifier if it is still that version's: `password_live = true`. The live version again: `true`, nothing applied. Any other: `false`. `LoginAbsent` or `HistoryCapNotSet` from `set_verifier` is `Unexpected` and nothing is recorded (ids, version and contact included). |
| `gate` | `missing` = enrolled rows with at least one confirmed id that lack `key_id`, in id order; waiting, revoked and never-confirmed rows never count. `overridden` = a `data_server_key_overrides` row exists for `key_id`. A key id of 0 or less is `NotFound` (04 refuses such ids in a ring). |
| `override_gate` | An admin session principal (`PrincipalKind::Session`, `Role::Admin`) or the operator; anything else is `Forbidden` before anything is read or written. One transaction stores the override (the first one is kept: `overridden_by` is the admin's account, `NULL` for the operator), reads `missing` and writes the `admin_action` audit row (detail `action = data_server_key_gate_override`, `master_key_id`; actor account and session ids; nothing else). Every call is audited; repeating it is not an error. |
| Start check | `check_current_key(&dyn KeyDelivery, current_key_id)`: `Ok` when `gate` allows; otherwise `RotationGateError::Missing` whose text names every missing data server id and the override command `sunnycloud admin key-gate-override --key-id <id>` (`OVERRIDE_COMMAND`; the command itself is AZ-4521's). |
| Receiver | `KeyBundleReceiver`; `receive(&SealedBundle) -> ReceivedBundle { version, key_ids }` then, after the main server's answer, `confirmed(version, Confirmed) -> bool`; `pending_version()` reports a password left waiting by an earlier run, which the start confirms again (AZ-4521). One bundle at a time. A version lower than the one held is refused (an equal one is accepted); `install_sealed_ring(sealed, secret, SealContext { own id, clear version })` opens, anchors, installs and reloads the running ring (D20) and returns the loaded ids and the extra bytes; the extra bytes are parsed before anything is written. `Rejected`, `KeyCheckMismatch`: `BundleRejected`, nothing changes. Malformed extra bytes: `BundleRejected` and the state folder does not change; the genuine, anchored keys 04 already installed stay. Then the state folder (0700) gets `pending_version` removed, `replication_password.pending` and `db_cert_fingerprint` (removed when the bundle has none), then `pending_version`, and `bundle_version` last, each 0600, written to a temporary name, synced and renamed. On `password_live` for the pending version the pending password is renamed to `replication_password`, then `pending_version` is removed; otherwise the live one stays. Log lines: `key bundle installed`, `key bundle rejected: <reason>`, no ids or secrets. |
| `AlarmCode::KeyBundleRejected` | Added for status (AZ-4520) to raise after a `BundleRejected`. |

## Enrolment (AZ-4511)

Implemented in 21 as `MainEnrolment` (`DataServerEnrolment`), `MainAuthenticator` (`DataServerAuthenticator`) and, on the data server, `DataServerCredentials` (its credentials folder). Statements: `enrolment/repo.rs`, one short system-scope transaction each.

| Item | Behaviour |
|---|---|
| Credentials | Join code `sc_dsj_` and token `sc_dsv_`, each followed by 256 random bits as URL-safe base64 (43 characters); only SHA-256 of the full text is stored. A value without its own prefix (empty, any other credential) is refused without a lookup. |
| `add` | Admin session or operator, else `Forbidden` before anything is read. Name trimmed, 1 to 100 characters, else `InvalidName`. Row `waiting_for_join` with the code hash and its expiry (constructor setting, default `DEFAULT_JOIN_CODE_TTL` = 15 minutes) and its audit row in one transaction. |
| `join` | In this order, so a failure leaves no half-enrolled row and no transaction spans a port: `check_recipient` on the public key; one read of the waiting row whose code is unexpired; the database epoch (`EpochAdmin::marker_status().db_epoch`, 05); `ReplicationAccess::create` (idempotent); then one statement enrols the row only if the code is still unused and unexpired (token hash, public key, `enrolled_at`, `epoch_at_enrol`, login and slot names; code hash and expiry cleared) with its audit row. A refused key, an unknown, used, expired or revoked code, and a code that lost a race are `JoinRefused`, counted in `data_server_join_refusals_total` and logged `data server join refused`. A failed `create` (or epoch read) is `Unexpected` and the code stays usable; a login made for a code that then expired or lost a race has no enrolled row (AZ-4518's sweep). |
| `list` | Admin only. Every row, ordered by added time; `bundle_version` is the last confirmed version (`confirmed_bundle_version`); `needs_new_enrolment` marks an enrolled row whose enrolment predates the database epoch (AC-6). |
| `rotate` | Admin only. Sets `rotation_requested_at` on an enrolled row, audited; a waiting, revoked or unknown row is `NotFound`. |
| `revoke` | Admin only. One statement on a waiting or enrolled row: state `revoked`, `revoked_at`, every credential hash, the rotation request and the pending replication verifier cleared, audited; then `ReplicationAccess::remove`. A revoked or unknown row is `NotFound`. A failed `remove` is `Unexpected` after the revoke (the token is already refused). |
| `authenticate` | Reads the database epoch, then one transaction locks the enrolled row whose token or pending token hash matches, compares both in constant time, and refuses when `epoch_at_enrol` is absent or below the database epoch (AC-6). Current token: with a rotation asked or a pending token unused, a new token's hash replaces the pending one, the request is cleared and the token is returned once; otherwise only the contact. Pending token: becomes the token, the old one stops. `last_contact_at` is written by an accepted call when it is 30 seconds old or more. Every refusal is `Forbidden`, logged `data server authentication refused`. |
| Audit | `admin_action`, subject `data_server` and its id, detail `action` = `data_server_added`, `data_server_joined` (no actor), `data_server_token_rotation_requested`, `data_server_revoked`; the actor's account and session ids, none for the operator. |
| Data server role | `DataServerCredentials::make_key_pair` (04's `new_recipient`; the seed is kept as `recipient_seed` before the join, and an earlier `data_server_id` and `token` are removed), `keep_enrolment` (`data_server_id`, `token`), `secret`, `enrolment`. Folder 0700, files 0600, written to a temporary name, synced and renamed. |

## Copy (AZ-4513)

Implemented in 21 as `MainCopySource` (main server, `CopySource`) and `CopyEngine` (data server, the `copy_step` that AZ-4521 wires into `DataServerRun` and its run loop). The engine reaches other machines through 21's own `CopyLink` trait and reads its volume's usage through 21's own `SpaceGauge` trait. The link is implemented by the composition (AZ-4516, AZ-4521); the production gauge is 21's `StoredSpace`, over 04's `StoredBlobs::volume_usage`, and AZ-4521 wires it in. Decision D22: the volume is the record of what a data server holds; nothing is written to its replica database.

| Item | Behaviour |
|---|---|
| Wanted list | One system-scope statement per page (`copy/source_repo.rs`): rows `committed`, or `gc_pending` with reason `replaced` or `deleted` (kept for the retention time), with a size, after `after` in id order, at most `limit` (1 to `MAX_WANTED_PAGE` = 1,000); only when the data server is enrolled, else an empty page with `next = None`. Excluded: an upload in progress, a blob collected at once (`account_deleted`, `derived_removed`). Previews and transcodes are ordinary committed blobs. `stored_len` is 04's `stored_len` of the main server's file; `holders` is `[Main]`, or empty while the main server's file is marked unavailable or absent (length 0 when absent). `next` is the last id of a full page, `None` after a short one. |
| `open_stored` | One system-scope statement checks the data server is enrolled and the file is wanted and not marked unavailable, else `NotAvailable`; then 04's `open_stored` (bytes exactly as stored): `BlobMissing` is `NotAvailable`, `RangeNotSatisfiable` passes through, anything else `Unexpected`. |
| `CopyLink` | `wanted(after, limit) -> WantedPage` and `open_range(holder, blob_id, ByteRange) -> ByteStream`; errors `Unreachable`, `Refused` (the credential), `NotAvailable`, `RangeNotSatisfiable`, `UnknownHolder`, `Unexpected`. The data server id and token travel inside the link. |
| `SpaceGauge` | `usage() -> VolumeUsage { held_bytes, free_bytes }` (the contract type of 04's stored-form port) of the data server's volume, copies waiting for removal included. `StoredSpace(Arc<dyn StoredBlobs>)` reads it from 04's `volume_usage` (held bytes: the installed blob files; free bytes: what 04's writer floor check sees); a 04 error is `Unexpected`. Tests use their own gauge with a settable free figure. |
| `copy_step(limit)` | Returns `CopyStepSummary { verified, rejected, waiting_for_key, stopped_full, waiting_for_space }`. One step at a time per engine. Pages the wanted list (`page_size`) from the position the last step reached (in memory; a restart begins at the start; the end of the list starts the next step at the beginning). Per file: no holder: skipped; held (04 `stored_len` finds it): skipped, never fetched again; no record in the replica yet: skipped; record's key id not in the ring (04's `check_held` answers `KeyNotHeld` before reading any file): `waiting_for_key`, not fetched; else fetched. The step ends after `limit` files to fetch (fetched or left waiting for space) or at the end of the list. |
| Space rules | Read once per page: a file is fetched only if the held bytes plus the files planned in this page stay within `space_limit`, and the free bytes stay at least `free_floor` plus twice those files (staged bytes and 04's installed copy). The first file that does not fit sets `stopped_full`; it and every later file to fetch in the step count in `waiting_for_space`; the position stays before it, so the next step with room starts there. 04 refusing an offer with `NoSpace` or `FreeSpaceFloor` also counts as waiting for space and sets `stopped_full` (staged bytes kept). Nothing held is ever removed. |
| Transfers | At most `lanes` files at a time. Each pulls ranges of `range_size` (at most `MAX_RANGE_SIZE` = 64 MiB, inside the proxy's 100 MB body limit) from the listed holders in their order, starting at the staged length; a range is written and synced before the next. A cut, a failed piece or an overlong range keeps the bytes received before it and hands over to the next listed holder at that byte; a holder never listed is never asked. The complete file is offered to 04: `Installed` or `KeptHeld` counts `verified` and drops the staged file; `Rejected` counts `rejected`, drops the staged file, and the next pass fetches it from the start; `KeyNotHeld` counts `waiting_for_key`, staged bytes kept. |
| Staging | `<staging root>/<data server id>/<blob id>.part`, folder 0700, files 0600; a staged file longer than the stored length is dropped. Never read as a held copy. |
| Outages | The wanted list `Unreachable`, or every listed holder of a file `Unreachable` or `Refused`, ends the step with `MainUnreachable`, or `Revoked` when the credential was refused (`Refused` wins when both occur); running transfers finish, no new one starts. Later steps return the same error without any call until a pause has passed: `backoff_base`, doubled at each failure up to `backoff_max`, on the injected clock's monotonic time; the first step that reaches the main server clears it. |
| Settings | `CopySettings` (constructor values until AZ-4521 types them): `lanes` 2, `range_size` 16 MiB, `page_size` 500, `space_limit` none, `free_floor` 10 GiB, `backoff_base` 30 s, `backoff_max` 30 min; `bounded()` keeps each inside its range. |
| Several data servers | Each engine has its own data server id, volume, staging folder, position and pause; nothing is shared (AC-8). |

## Invariants

- Join codes and tokens are returned once and stored only as SHA-256 hashes; a `DataServerView` never carries a hash, a token or a key. Tokens and join codes are `RawToken`, whose `Debug` prints a placeholder; `ScramVerifier` and `SealedBundle` print placeholders for the verifier and the sealed bytes.
- The key ring, the key check file, the takeover secrets, the replication password and the database certificate's fingerprint reach a data server only inside a `SealedBundle` sealed to its own public key (D11, ADR-019). The bundle is 04's `SealedRing` with 21's extra bytes inside, bound to the data server id and version (D19, `contracts/04_blobstore/keyring-transfer.md`); key bytes never pass through 21 unsealed, and only 04 depends on `hpke`. `DataServerPublicKey` holds `RECIPIENT_PUBLIC_KEY_LEN` (1,216) bytes: an X-Wing (ML-KEM-768 + X25519) encapsulation key (D17); the private half is the 32-byte seed in `RecipientSecret`. A fixed-size array can still be a key the KEM refuses: `join` checks it with `KeyringTransfer::check_recipient` (AZ-4511), and the data server makes its pair with `new_recipient`.
- The replication password is made fresh each time a bundle is sealed again and is never stored on the main server; only its SCRAM verifier waits as pending, and it becomes the login's password when the data server confirms that version (D21). A refused bundle or a lost reply never changes the password the data server uses.
- The key ids a data server confirms are the ones its running keyring has loaded (D20).
- `KeyGate::may_become_current` is true only when every enrolled data server that has confirmed keys before confirmed the key (servers waiting for their join code, revoked ones and ones that never confirmed do not count), or the admin overrode the gate for that key.
- No raw token is ever stored: `rotate` records a request, and `authenticate` mints the new token and stores only its hash.
- An enrolment is accepted only under the database epoch it was made in (`epoch_at_enrol` not below 05's database epoch): the epoch bump that follows a restore of an older database refuses every earlier enrolment, a revoked one revived by the restore included, and those data servers enrol again (AC-6). The epoch also rises when the first account of an empty installation is created (05 then sets it from the clock), so an enrolment made before any account exists is refused after that.
- A bundle that does not open, or names a known key id with other material than the data server's own key check file, is rejected and replaces nothing.
- `ReplicationAccess::create` refuses while the history cap (`max_slot_wal_keep_size`) is unbounded; `set_verifier` never creates a login, so a revoked data server is not revived. Revoke clears the pending verifier.
- A `WantedPage` is never a removal: a file absent from a page, an empty page or a failed call is no information about any file.
- "Waiting for key" is a count, never an `AlarmCode` and never damage (AC-80). `StatusUnknown` is raised when the status cannot be evaluated; a check-in never says "all well" then.
- With no data server, every list is empty and nothing else changes (AC-22).
- Errors and logs carry ids only.

## Storage

`data_servers` (migration `20261205100000_create_dataserver_table`): one row per data server on the main server, states `waiting_for_join`, `enrolled`, `revoked`, with a check that each state has exactly its credentials; join code, token and pending token hashes (32 bytes), `rotation_requested_at`, the public key (1,216 bytes, an X-Wing encapsulation key, D17; migration `20261206100000_resize_dataserver_public_key`), the bundle version (last sealed), the confirmed bundle version and key ids, the pending replication verifier and its version, the live password version (migration of batch 164, D21), the replication login and slot names (unique, `^[a-z0-9_]{1,63}$`), `epoch_at_enrol` (binds the enrolment to the database it was made in), last contact. `data_server_key_overrides`: the admin's gate override per master key id. Row-level security admits system scope only; the API role has SELECT, INSERT and UPDATE (rows are kept after revocation). The data server's own bookkeeping lives on the data server (AZ-4513, AZ-4514).

## Non-Goals

- Takeover, the serving authority and fencing (ADR-019 OP-7 to OP-10, AZ-4522 to AZ-4525).
- HTTP shapes of the routes (11, AZ-4516) and the web page (16, AZ-4530).
