# Key delivery to data servers and the rotation gate

**Task**: AZ-4540_key_delivery_and_rotation_gate
**Name**: Sealed key bundle, its anchoring on the data server, and the rotation gate
**Description**: The main server seals a versioned bundle (the key ring through `KeyringTransfer`, a fresh replication password, the database certificate's fingerprint) to one data server's public key; the data server opens it, refuses an older or unanchored one, installs new keys and reports what it holds; a new master key may become current only when every data server that holds keys has it, unless the admin overrides
**Complexity**: 3 points
**Dependencies**: AZ-4510_data_server_contracts, AZ-4538_keyring_transfer
**Component**: 21 data_server
**Tracker**: AZ-4540
**Epic**: AZ-4508 (E-33)

Split from AZ-4511 in batch 163 (its flagged row "key delivery could be split into its own task"): AC-8 to AC-11 of
AZ-4511 moved here. AZ-4511 keeps enrolment and tokens (AC-1 to AC-7). Owns decision
D11 (keys sealed to the data server) and D17 (the sealing suite) for the bundle.

## Problem

The master key must reach each data server and follow rotations, but the public path goes through a service that ends
TLS (trial T4), so the token and HTTPS alone must not be enough to read the key (D11). A data server that missed a
rotation must not find newer files unreadable without anyone knowing.

## Outcome

- `KeyDelivery` (main server role, `contracts::data_server::keys`): `sealed_bundle`, `confirm`, `gate`, `override_gate`.
- A data server-role receiver that opens a bundle, checks it, installs the new keys through 04's
  `KeyringTransfer::install_sealed_ring` and keeps the replication password and the certificate fingerprint; the run
  loop's `refresh_keys` (AZ-4521) calls it and sends the confirmation over the link.
- The rotation gate as a function of 21 that names the data servers lacking the configured current key; the main
  server's start calls it (wiring: AZ-4521).

## Scope

### Included
- **Bundle (main server)**: for an enrolled data server, `sealed_bundle` raises the row's `bundle_version` by one in the
  same short transaction that reads the public key, then seals: HPKE base mode with X-Wing (`XWingRejectNonContrib`),
  HKDF-SHA256 and ChaCha20Poly1305 through the workspace `hpke` dependency (D17, the same pin as 04). The HPKE `info`
  is a fixed label plus the data server id and the version, so a bundle opens only for its own server and version.
  The version also travels in clear (`SealedBundle::version`) so the receiver can build `info`; a changed clear
  version fails the open. Plaintext: a format version, 04's `SealedRing` bytes from `KeyringTransfer::seal_ring`, the
  replication password from `ReplicationAccess::create` (fresh at each seal, never stored on the main server), the
  database certificate fingerprint (given to the constructor; `None` until AZ-4518 provides it), and an empty list of
  named takeover secrets that takeover tasks fill later. The sealed ring travels only inside this bundle: its own HPKE `info` is a fixed label, and `install_sealed_ring` writes the ring's current id as received, so a ring delivered on its own could be replayed to set the current id back. Unknown, waiting or revoked server: `NotFound`.
- **Confirm (main server)**: records the key ids a data server holds; a version newer than the row's `bundle_version`
  is refused (`NotFound`); last contact is updated.
- **Gate (main server)**: `gate(key_id)` lists the enrolled data servers that have confirmed at least once and whose
  confirmed key ids lack `key_id`. A server that never confirmed does not hold the gate: its first bundle brings the
  whole ring. Waiting and revoked servers never count. `override_gate` stores the override per key id in
  `data_server_key_overrides`, is audited with ids only, and repeating it is not an error. Non-admin actors:
  `Forbidden`, nothing changes.
- **Start check (main server)**: a function of 21 that 12's start calls with the loaded current key id: it refuses,
  naming the missing data servers and the override command, unless `gate` allows it. Wiring into the start sequence
  and the operator command for the override: AZ-4521.
- **Receiver (data server)**: opens a bundle with its `RecipientSecret` and its own data server id; refuses a version
  lower than the one it holds or a bundle that does not open; hands the ring to `install_sealed_ring` (which refuses
  a ring its key check does not anchor); then keeps the version, the replication password and the fingerprint in a
  state folder given to the constructor (files owner-only, the version written last); returns `KeyRefresh`. Any
  refusal keeps what it has and is `BundleRejected`. A new `AlarmCode::KeyBundleRejected` for status (AZ-4520) to raise.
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
traffic, learns no key from it

**AC-2: Anchored by the data server's own key check** (AZ-4511 AC-9)
Given a data server holding its key check file
When a bundle arrives whose key ids its known keys do not verify, or whose version is older than the one it holds
Then it keeps what it has, accepts nothing from that bundle, and reports `BundleRejected`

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
| AC-3, AC-4 | gate with zero servers, one confirmed, one unconfirmed, one never confirmed, one revoked; override by admin and non-admin | as stated; audit row on override |
| - | bundle, password and errors in `Debug` and logs | no key, password or sealed bytes |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests; owner's testing direction. Key delivery over the real link is recorded once in AZ-4521 | - | - | |

## Constraints

- Keys, passwords and sealed bytes are never logged or printed; errors carry ids only.
- Key bytes pass through 21 only sealed (04's `SealedRing` inside the bundle).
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
