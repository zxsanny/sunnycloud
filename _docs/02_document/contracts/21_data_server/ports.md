# Contract: data server ports

**Component**: 21_data_server (ADR-019, accepted 2026-12-05)
**Producer tasks**: AZ-4511 (enrolment, authentication, key delivery), AZ-4513 (copy engine, copy source), AZ-4514 (removal keeper), AZ-4515 (repair), AZ-4518 (replication access), AZ-4520 (status and check-in); ports declared by AZ-4510
**Consumer tasks**: AZ-4516 (11: data server routes, the replication tunnel route), AZ-4521 (12: composition, commands, run loop), AZ-4520 (07: health), AZ-4530 (16 web: admin page, through 11)
**Version**: 1.0.0
**Status**: draft (each port frozen when its producer task is accepted)
**Last Updated**: 2026-12-06

## Purpose

The ports through which 11, 12 and 07 use component 21. An installation has one main server and zero or more data servers (D8); every operation that concerns one data server takes its id, and every list returns zero or more. Signatures: `contracts::data_server` (re-exported at the crate root). Decisions: `_docs/02_task_plans/multi-machine-storage/decisions.md` D8 to D14.

## Main server role

| Port | Operation | Input -> Output | Errors |
|------|-----------|-----------------|--------|
| `DataServerEnrolment` | `add` | `&Actor, name` -> `AddedDataServer` (id, join code once, expiry) | `Forbidden` |
| | `join` | `join_code, DataServerPublicKey` -> `Enrolled` (id, token once) | `JoinRefused` (unknown, expired or used: one answer) |
| | `list` | `&Actor` -> `Vec<DataServerView>` (zero or more, revoked included) | `Forbidden` |
| | `rotate` | `&Actor, data_server_id` -> `()`; only records the request: the next `authenticate` mints the token, keeps its hash as pending and returns it once | `NotFound`, `Forbidden` |
| | `revoke` | `&Actor, data_server_id` -> `()`; token refused within 5 s (AC-21), replication login and slot removed | `NotFound`, `Forbidden` |
| `DataServerAuthenticator` | `authenticate` | bearer -> `DataServerIdentity` (id, `rotated_token` when a rotation was requested; minted again if the last one was never used) | `Forbidden` (one answer for every cause) |
| `KeyDelivery` | `sealed_bundle` | `data_server_id` -> `SealedBundle` (version, sealed bytes) | `NotFound` |
| | `confirm` | `data_server_id, version, key_ids` -> `()` | `NotFound` |
| | `gate` | `key_id` -> `KeyGate` (missing servers, overridden) | `NotFound` |
| | `override_gate` | `&Actor, key_id` -> `KeyGate`; stored per key id, audited, repeatable | `NotFound`, `Forbidden` |
| `ReplicationAccess` | `create` | `data_server_id` -> `ReplicationLogin` (login, slot, password) | `HistoryCapNotSet` |
| | `remove` | `data_server_id` -> `()`; removing an absent one is not an error | |
| `CopySource` | `wanted` | `data_server_id, after, limit` -> `WantedPage` (blob id order, `next`) | |
| | `open_stored` | `data_server_id, blob_id, range` -> `ByteStream` of stored bytes | `NotAvailable`, `RangeNotSatisfiable` |
| `RepairIntake` | `offer` | `data_server_id, blob_id, stored_len, body` -> `RepairOutcome` (`Repaired`, `KeptHeld`, `Rejected`) | `NotEligible` |

Every port error also has `Unexpected(Fault)` (tier 3).

## Data server role

| Port | Operation | Input -> Output | Errors |
|------|-----------|-----------------|--------|
| `DataServerRun` | `join` | `join_code` -> data server id; makes the key pair, keeps token and private key readable by its own account only | `JoinRefused`, `MainUnreachable` |
| | `refresh_keys` | -> `KeyRefresh` (bundle version, key ids); on every connect | `BundleRejected`, `MainUnreachable`, `Revoked` |
| | `copy_step` | `limit` -> `CopyStepSummary` (verified, rejected, waiting for key, stopped full) | `MainUnreachable`, `Revoked` |
| | `self_check_step` | `limit` -> `SelfCheckSummary` (checked, damaged, waiting for key) | |
| | `repair_step` | `limit` -> `RepairStepSummary` (offered, repaired) | `MainUnreachable`, `Revoked` |
| | `removal_step` | -> `RemovalStepSummary` (removed, accounts erased, held) | `MainUnreachable` |
| | `check_in` | -> `CheckInOutcome` (`NotConfigured`, `Sent`, `Failed`) | |
| | `status` | -> `Vec<CopyStatusItem>` (per data server: missing files and bytes, waiting for key, database lag, last contact, `AlarmCode`s) | |

## Invariants

- Join codes and tokens are returned once and stored only as SHA-256 hashes; a `DataServerView` never carries a hash, a token or a key. Tokens and join codes are `RawToken`, whose `Debug` prints a placeholder; `ReplicationLogin` and `SealedBundle` print placeholders for the password and the sealed bytes.
- The key ring, the key check file, the takeover secrets, the replication password and the database certificate's fingerprint reach a data server only inside a `SealedBundle` sealed to its own public key (D11, ADR-019). The ring part is 04's `SealedRing` (`contracts/04_blobstore/keyring-transfer.md`); key bytes never pass through 21 unsealed. `DataServerPublicKey` holds `RECIPIENT_PUBLIC_KEY_LEN` (1,216) bytes: an X-Wing (ML-KEM-768 + X25519) encapsulation key (D17); the private half is the 32-byte seed in `RecipientSecret`. A fixed-size array can still be a key the KEM refuses: `join` should check it (AZ-4511), or `seal_ring` fails with `Unexpected`.
- The replication password is made fresh (`ReplicationAccess::create`) each time a bundle is sealed again, so it is never stored on the main server.
- `KeyGate::may_become_current` is true only when every enrolled data server confirmed the key (servers waiting for their join code and revoked ones do not count), or the admin overrode the gate for that key.
- No raw token is ever stored: `rotate` records a request, and `authenticate` mints the new token and stores only its hash.
- A bundle that does not open, or names a known key id with other material than the data server's own key check file, is rejected and replaces nothing.
- `ReplicationAccess::create` refuses while the history cap (`max_slot_wal_keep_size`) is unbounded.
- A `WantedPage` is never a removal: a file absent from a page, an empty page or a failed call is no information about any file.
- "Waiting for key" is a count, never an `AlarmCode` and never damage (AC-80). `StatusUnknown` is raised when the status cannot be evaluated; a check-in never says "all well" then.
- With no data server, every list is empty and nothing else changes (AC-22).
- Errors and logs carry ids only.

## Storage

`data_servers` (migration `20261205100000_create_dataserver_table`): one row per data server on the main server, states `waiting_for_join`, `enrolled`, `revoked`, with a check that each state has exactly its credentials; join code, token and pending token hashes (32 bytes), `rotation_requested_at`, the public key (1,216 bytes, an X-Wing encapsulation key, D17; migration `20261206100000_resize_dataserver_public_key`), the bundle version and confirmed key ids, the replication login and slot names (unique, `^[a-z0-9_]{1,63}$`), `epoch_at_enrol` (binds the enrolment to the database it was made in), last contact. `data_server_key_overrides`: the admin's gate override per master key id. Row-level security admits system scope only; the API role has SELECT, INSERT and UPDATE (rows are kept after revocation). The data server's own bookkeeping lives on the data server (AZ-4513, AZ-4514).

## Non-Goals

- Takeover, the serving authority and fencing (ADR-019 OP-7 to OP-10, AZ-4522 to AZ-4525).
- HTTP shapes of the routes (11, AZ-4516) and the web page (16, AZ-4530).
