# Key delivery to data servers and the rotation gate

**Task**: AZ-4540_key_delivery_and_rotation_gate
**Name**: Sealed key bundle, its anchoring on the data server, and the rotation gate
**Description**: The main server seals a versioned bundle (the key ring, a fresh replication password, the database certificate's fingerprint) to one data server's public key through 04's `KeyringTransfer`; the data server opens it, refuses an older or unanchored one, installs and loads new keys and confirms what it holds; the new replication password takes effect only on that confirmation; a new master key may become current only when every data server that holds keys has it, unless the admin overrides
**Complexity**: 5 points (3 before D19 to D21)
**Dependencies**: AZ-4510_data_server_contracts, AZ-4538_keyring_transfer
**Component**: 21 data_server
**Tracker**: AZ-4540
**Epic**: AZ-4508 (E-33)

Split from AZ-4511 in batch 163 (its flagged row "key delivery could be split into its own task"): AC-8 to AC-11 of
AZ-4511 moved here. AZ-4511 keeps enrolment and tokens (AC-1 to AC-7). Owns decision
D11 (keys sealed to the data server) and D17 (the sealing suite) for the bundle. Reworked in batch 164 by owner
decisions D19 ("One seal in 04"), D20 ("Reload in place") and D21 ("Apply on confirm"), cumulative review of batches
161-163 (`_docs/02_task_plans/multi-machine-storage/decisions.md`).

## Problem

The master key must reach each data server and follow rotations, but the public path goes through a service that ends
TLS (trial T4), so the token and HTTPS alone must not be enough to read the key (D11). A data server that missed a
rotation must not find newer files unreadable without anyone knowing.

## Outcome

- `KeyDelivery` (main server role, `contracts::data_server::keys`): `sealed_bundle`, `confirm`, `gate`, `override_gate`.
- A data server-role receiver that opens a bundle through 04's `KeyringTransfer::install_sealed_ring` (which checks,
  installs and loads the keys, D20), keeps the replication password as pending and the certificate fingerprint, and
  switches to the password when the main server's confirmation says it is live; the run loop's `refresh_keys`
  (AZ-4521) calls it and sends the confirmation over the link.
- The rotation gate as a function of 21 that names the data servers lacking the configured current key; the main
  server's start calls it (wiring: AZ-4521).

## Scope

### Included
- **Bundle (main server)**: for an enrolled data server, `sealed_bundle` raises the row's `bundle_version` by one in the
  same short transaction that reads the public key; then, outside any transaction, it makes a fresh replication
  password, stores only its SCRAM-SHA-256 verifier as pending with that version (one short statement), and seals
  through 04's `KeyringTransfer::seal_ring` with `SealContext { data_server_id, version }` and 21's extra bytes (the
  password, the database certificate fingerprint, an empty list of named takeover secrets). 04 owns the one seal (D19):
  HPKE base mode with X-Wing, its `info` binds the data server id and the version, so a bundle opens only for its own
  server and version and an older ring cannot be replayed on its own. 21 has no `hpke` dependency (`layering.py`).
  The version also travels in clear (`SealedBundle::version`) so the receiver can build the context. The password is
  never stored on the main server; the login keeps its current password until the confirmation (D21). Unknown,
  waiting or revoked server: `NotFound`.
- **Confirm (main server)**: records the key ids a data server has loaded (D20) and the version it opened; a version
  newer than the row's `bundle_version` is refused (`NotFound`); last contact is updated. When the version is the
  pending one, the pending verifier is applied to the login through `ReplicationAccess::set_verifier` (re-password
  only: an absent login refuses), recorded as the live version and cleared, and `confirm` answers
  `Confirmed { password_live: true }`; confirming the live version again answers `true` without applying anything (a
  lost reply); any other version answers `false` and the data server keeps its password (D21).
- **Gate (main server)**: `gate(key_id)` lists the enrolled data servers that have confirmed at least once and whose
  confirmed key ids lack `key_id`. A server that never confirmed does not hold the gate: its first bundle brings the
  whole ring. Waiting and revoked servers never count. `override_gate` stores the override per key id in
  `data_server_key_overrides`, is audited with ids only, and repeating it is not an error. Non-admin actors:
  `Forbidden`, nothing changes.
- **Start check (main server)**: a function of 21 that 12's start calls with the loaded current key id: it refuses,
  naming the missing data servers and the override command, unless `gate` allows it. Wiring into the start sequence
  and the operator command for the override: AZ-4521.
- **Receiver (data server)**: hands the bundle to `install_sealed_ring` with its `RecipientSecret` and
  `SealContext { own id, clear version }`; 04 refuses a bundle that does not open or a ring its key check does not
  anchor, installs new keys, reloads its running ring and returns the loaded ids and the extra bytes (D19, D20). The
  receiver first refuses a version lower than the one it holds, then parses the extra bytes before writing anything,
  then keeps, in a state folder given to the constructor (files owner-only, the version written last): the
  fingerprint, the version, and the password as pending with its version. It returns the loaded ids for the
  confirmation. On `password_live` for that version it makes the pending password the live one; otherwise the live
  one stays. A pending password left from an earlier run is confirmed again before anything else (AZ-4521 calls it at
  start). Any refusal keeps what it has and is `BundleRejected`. A new `AlarmCode::KeyBundleRejected` for status
  (AZ-4520) to raise.
- **Migration** (additive, reversible): `data_servers` gains the pending verifier and its version (both set or both
  null), the live password version and the last confirmed bundle version (which `DataServerView::bundle_version`
  reads; the existing `bundle_version` stays "last sealed").
- The `data_servers` repository statements this task needs, in system scope, each reviewed for
  `scripts/ci/run-system-allowlist.txt`.

### Excluded
- Enrolment, tokens, list, rotate, revoke, restore invalidation (AZ-4511); routes (AZ-4516); the replication login
  itself and the certificate (AZ-4518); wiring, the run loop's fetch and confirm over the link, the start sequence and
  operator commands (AZ-4521); counting files "waiting for key" (AZ-4513, AZ-4520).

## Acceptance Criteria

**AC-1: Sealed bundle** (AZ-4511 AC-8)
Given an enrolled data server
When it fetches its bundle
Then the bundle opens only with that server's private key and id, carries a version, the key ring with key ids, the
current key id, the key check file and the replication password, and the token alone, or anyone reading the HTTPS
traffic, learns no key from it; the login's password has not changed yet

**AC-2: Anchored by the data server's own key check** (AZ-4511 AC-9)
Given a data server holding its key check file
When a bundle arrives whose key ids its known keys do not verify, or whose version is older than the one it holds
Then it keeps what it has, accepts nothing from that bundle, and reports `BundleRejected`; its replication password
still works

**AC-5: The new replication password takes effect on confirmation** (D21)
Given a data server that opened bundle version N
When it confirms version N
Then the login's password becomes the one in bundle N, the answer is "live" and the data server switches to it; a
confirmation of an older or overtaken version answers "not live" and changes no password; confirming N again answers
"live" without changing anything; a revoked server's confirmation creates no login

**AC-6: Installed keys are usable at once** (D20)
Given a data server that installs a bundle bringing a new key id
When the install returns
Then its running keyring holds that key, and the confirmed ids are the loaded ones

**AC-3: Rotation waits for every data server** (AZ-4511 AC-10)
Given a new master key added on the main server and one enrolled data server that confirmed keys before but not this one
When the start check runs with that key as current
Then it refuses and names that server; after the admin's override it passes, and the override is audited; a waiting or
revoked server, or one that never confirmed, does not hold the gate

**AC-4: No data server** (AZ-4511 AC-11)
Given an installation with no data server
When a master key is rotated
Then the gate passes at once and nothing else changes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | seal for one server on a real database with a real keyring; open with the right and a wrong key pair, the wrong data server id, a changed clear version | opens only with the right pair, id and version; contents as stated; version rises by one per seal |
| AC-2 | older version, unanchored key id, damaged bytes | `BundleRejected`; key folder, version and secrets unchanged |
| AC-5 | seal twice, confirm the older then the newer, confirm the newer again, confirm after revoke, with a recording `ReplicationAccess` double | verifier applied only for the pending version; answers as stated; nothing applied after revoke |
| AC-5 | receiver: pending password kept, switched only on "live", kept on "not live"; restart with a pending password | as stated |
| AC-6 | install a bundle with a new id, then read under it in the same process | readable; confirmed ids include it |
| AC-3, AC-4 | gate with zero servers, one confirmed, one unconfirmed, one never confirmed, one revoked; override by admin and non-admin | as stated; audit row on override |
| - | bundle, password and errors in `Debug` and logs | no key, password or sealed bytes |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests; owner's testing direction. Key delivery over the real link is recorded once in AZ-4521 | - | - | |

## Constraints

- Keys, passwords and sealed bytes are never logged or printed; errors carry ids only.
- Key bytes pass through 21 only sealed (04's `SealedRing`, the bundle itself, D19); 21 never depends on `hpke`.
- The replication password is never stored on the main server; only its SCRAM verifier, and only while it waits for the confirmation (D21).
- Every operation is keyed by data server id; nothing assumes one data server.
- No SQL outside the repository module; one short transaction per operation, none held across sealing or I/O.
- Enrolled rows for the tests are made by a test data factory; enrolment itself is AZ-4511.

## Insertion points (existing code)

`src/components/21_data_server/` (empty crate), `src/contracts/src/data_server/{keys,server_role}.rs`,
`src/components/04_blobstore/src/keyring/{transfer,sealed}.rs` (seal and install, the sealing suite to match),
`src/migrations/20261205100000_create_dataserver_table.up.sql` (columns `bundle_version`, `confirmed_key_ids`,
`data_server_key_overrides`), `sc_audit`, `scripts/ci/run-system-allowlist.txt`.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: keys sealed to a machine (D11) | Security audit | open | High |
| An active attacker at the TLS-ending proxy can swap the public key at join and seal a forged bundle; candidate fix in AZ-4538's flagged rows (the main server signs each bundle) | Security audit, `revisit-security` | open | Medium |
| The set-current step of a rotation is a configuration edit and a restart; the gate is read as a check at the main server's start (this task: the function; AZ-4521: the call and the override command) | Parent | settled 2026-12-06 (batch 163 planning) | Low |

## Precise behaviour (implementation, batch 164)

- `sealed_bundle` raises `bundle_version` with one `UPDATE … RETURNING bundle_version, public_key` (from 1 on the first bundle); the password, its verifier statement and `seal_ring` run after that transaction. A failed seal leaves a gap in the versions. A newer seal overwrites the pending verifier; the verifier statement matches only an enrolled row whose pending and live versions are both older than this one, and no match (revoked since the raise, or overtaken by a concurrent newer seal) is `NotFound`, nothing sealed. The password is 32 random bytes as 64 lowercase hex characters (ASCII, unchanged by SASLprep).
- `ReplicationAccess::create` (no password) belongs to enrolment (AZ-4511); key delivery calls only `set_verifier`. `HistoryCapNotSet` and `LoginAbsent` from it are `Unexpected` for `confirm` (nothing recorded as live).
- `confirm` order: read the row (short), apply the verifier (outside any transaction), then one statement records ids, confirmed version, last contact, the live version, and clears the pending verifier only if it is still the confirmed version's. A newer pending verifier is left in place. A version below 1 is `NotFound`. When `set_verifier` fails nothing is recorded (ids, version, contact included); the data server confirms again. The stored ids and `confirmed_bundle_version` are those of the last confirmation (no union).
- The SCRAM-SHA-256 verifier is made in 21 in Rust (RFC 5802/7677: PBKDF2-HMAC-SHA-256, 4,096 iterations, a 16-byte random salt, `SCRAM-SHA-256$4096:<salt>$<StoredKey>:<ServerKey>` in standard base64), the same text PostgreSQL stores; a test checks it against a known vector.
- Extra bytes inside the 04 bundle: `SCKB`, format `1`, password (u16 length), fingerprint (flag byte, then u16 length), takeover secrets (u16 count, entries u8 name length || name || u16 value length || value; empty). Trailing bytes refuse the bundle. The fingerprint is opaque bytes until AZ-4518 fixes its form.
- `gate` with a key id of 0 or less is `NotFound`; any other id is answered (the main server cannot tell an unknown positive id from a new one).
- Non-admin = 07's rule: only an `Actor::Admin` with a session principal of role admin, or `Actor::Operator`, may override. Each override call writes one `admin_action` row (detail `action = data_server_key_gate_override`, `master_key_id`); the first override row is kept.
- The start check's text names the command `sunnycloud admin key-gate-override --key-id <id>` (`OVERRIDE_COMMAND`), which AZ-4521 must add under that name or change in one place.
- The receiver accepts a version equal to the one held; it refuses only a lower one. State folder files: `bundle_version`, `replication_password` (live), `replication_password.pending` and `pending_version`, `db_cert_fingerprint` (removed when a bundle has none), 0600, the folder 0700; the version is written last. Receive order: remove `pending_version`, write the pending password and the fingerprint, then `pending_version`, then `bundle_version`. Promotion: rename the pending password over the live one, then remove `pending_version` (a pending version without its file is only cleared). API: `receive(&SealedBundle) -> ReceivedBundle { version, key_ids }`, `confirmed(version, Confirmed) -> bool` (whether the pending password of that version became live), `pending_version() -> Option<i64>`. The extra bytes come back from 04 only after its install, so malformed extra bytes are `BundleRejected` with the state folder unchanged, while the genuine, anchored keys 04 installed stay.
- `sunnycloud-data-server` is in `SQLX_USERS` and `SC_DB_USERS` of `scripts/ci/layering.py`; `hpke` is allowed in `sunnycloud-blobstore` only.
