# The key ring reaches a data server sealed to its own key pair

**Task**: AZ-4538_keyring_transfer
**Name**: Key ring sealed to a data server
**Description**: 04 seals its master key ring and key check file to a data server's public key on the main server, and installs a sealed ring on a data server, so key bytes never leave 04 unsealed
**Complexity**: 3 points
**Dependencies**: AZ-4510_data_server_contracts, AZ-4512_stored_file_check_and_install
**Component**: 04 blobstore
**Tracker**: AZ-4538
**Epic**: AZ-4508 (E-33)

Split from AZ-4512 in batch 162 (2026-12-06). Contract: `_docs/02_document/contracts/04_blobstore/keyring-transfer.md`; port `contracts::KeyringTransfer` (declared by AZ-4510).

## Problem

D11: a data server needs the master keys to verify copies and to serve after a takeover, and they must reach it sealed to its own key pair. Only 04 holds key material (the `MasterKeyring` contract: key ids only), so 04 must seal and install the ring; 21 only carries the sealed bytes inside its bundle (AZ-4540, split from AZ-4511).

## Scope

### Included
- `seal_ring` on the main server: every key with its id, the current id and the key check file, sealed to the recipient public key.
- `install_sealed_ring` on a data server: opens with its own private key, checks each known key id against its own key check file (a known id with other material is `KeyCheckMismatch`, nothing replaced), adds new ids, never removes old ones, writes atomically (key files first, the key check file last as the commit point); the new keys are loaded at the next start.
- Where a data server keeps received key files: one folder (created by the install, AZ-4517), one file per key id, readable by its account only; the ring of a data server is loaded from that folder, so a key id not named in advance in the configuration still loads (the wiring is AZ-4521).
- The sealing construction of D17 (owner 2026-12-06: "Hybrid post-quantum"): HPKE (RFC 9180) base mode with X-Wing (ML-KEM-768 + X25519, `hpke::kem::XWingRejectNonContrib`), HKDF-SHA256 and ChaCha20Poly1305, `hpke` pinned exactly (0.15.2 at the time of the decision) with no default features; a one-byte suite id first in the sealed bytes so the cipher can change in a release.
- The contract change it needs (module layout rule 6: run alone in its batch): the recipient public key becomes 1,216 bytes in `KeyringTransfer::seal_ring`, `DataServerPublicKey` and the `data_servers.public_key` check (a new migration; `20261205100000` is applied on the dev database only); `RecipientSecret` stays a 32-byte seed. Contract documents updated with it.

### Excluded
- The rest of the bundle (takeover secrets, replication password, certificate fingerprint), the rotation gate (AZ-4540); wiring (AZ-4521).

## Acceptance Criteria

**AC-1: Sealed for one recipient only**
Given a ring sealed to one data server's public key
When anyone without that server's private key, or another data server, tries to open it
Then it is `Rejected` and nothing is installed

**AC-2: Install adds, never replaces**
Given a data server holding key ids 1 and 2
When a sealed ring with ids 1, 2 and 3 is installed
Then id 3 is added, 1 and 2 are unchanged, and a ring whose id 2 differs from the held one is `KeyCheckMismatch` with nothing changed

**AC-3: All or nothing**
Given an install cut at any point
When the data server starts next
Then it loads either the old key set or the new one, never a mix

**AC-4: No key bytes in clear**
Given the sealed bytes, logs and errors
When they are inspected
Then no key material appears; only key ids are logged

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | open with a wrong private key, a damaged seal | `Rejected`, nothing written |
| AC-2 | add a new id; a changed known id | added; `KeyCheckMismatch`, unchanged |
| AC-3 | install cut before and after the key check file | old or new set loads |
| AC-4 | `Debug` of sealed and secret types, log lines | placeholders and ids only |

## Constraints

- One new dependency at most, pinned, through `scripts/ci/audit.sh`; no deprecated API under `-D warnings`.
- Key files and the key check file readable by the data server's account only.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: master key material leaves the main server (D11) | Security audit | open | High |
| Sealing construction | Owner, D17 | settled 2026-12-06: HPKE with X-Wing (Scope) | High |
| An active attacker at the TLS-ending proxy can swap the public key at join and, since HPKE base mode does not authenticate the sender, seal a forged bundle (new key ids, replication password, certificate fingerprint); candidate fix: the main server signs each bundle (ed25519-dalek, already in the tree), trusted on first use at join. D11 asked for protection against a passive proxy only | Security audit, `revisit-security` | open | Medium |

## Precise behaviour (implementation, batch 163)

- `hpke =0.15.2` needs the `x25519` feature as well as `alloc, mlkem, chacha, hkdfsha2, getrandom`: the crate exports `XWingRejectNonContrib` only with both `mlkem` and `x25519`. 12 crates added to `Cargo.lock`.
- Key sizes: public key 1,216 bytes, private key the 32-byte seed (`hpke`'s X-Wing private key is built from the 32-byte seed), encapsulated key 1,120 bytes.
- The key folder is handed to `MasterKeyring::with_key_folder` (the configuration shape is unchanged: `BlobstoreConfig` is built by literal in other components' tests, and `sc_config` is not 04's). With it, the ring is the `<id>.key` files whose id the volume's `.keycheck` holds; the configured key settings are not read.
- The current id travels in the ring and is kept in a `current` file in the key folder, written after `.keycheck`. A cut between the two loads the new key set with the previous current id; the key set itself is all or nothing (AC-3).
- A ring that shares no id with the data server's `.keycheck` is `KeyCheckMismatch` (as the start's rotation rule). The first install (no `.keycheck` yet) takes every id; the received key check file is used to verify the received keys (`Rejected` otherwise), and the data server's own `.keycheck` gets fresh entries for them.
- Logs carry no key ids: the `sc_observability` field schema has no key id field.
