# Admin adds a data server, which enrols itself

**Task**: AZ-4511_data_server_enrolment
**Name**: Data server enrolment, credential and sealed keys
**Description**: The admin adds a data server on the admin page; the new server enrols itself with a one-time join code, gets its own token and receives the master keys sealed to its own key pair; tokens can be listed, rotated and revoked, and revoking also cuts its database replication
**Complexity**: 5 points (was 3 before D9 and D11)
**Dependencies**: AZ-4510_data_server_contracts, AZ-4538_keyring_transfer (the sealed ring, split from AZ-4512)
**Component**: 21 data_server
**Tracker**: AZ-4511
**Epic**: AZ-4508 (E-33)

**Owns**: requirement P1 (the admin marks machines as data servers). That each marked machine then holds a full copy is checked by tasks AZ-4513 and AZ-4521. Decisions D9 (automatic enrolment) and D11 (keys sealed to the data server) of task AZ-4509.

## Problem

The main server has no notion of another machine that may read every stored file. Using a user's or the media worker's credential would give the wrong rights and could not be revoked on its own. The owner wants no manual script and no hand-carried token or key file for operators (D9: "no manual script running for the end users"). The master key must reach each data server and follow rotations, but the public path goes through a service that ends TLS (trial T4), so the token and HTTPS alone must not be enough to read the key (D11).

## Outcome

- The admin adds, lists, rotates and revokes data servers; an installation may have zero, one or more.
- A new data server enrols itself: it exchanges a one-time join code for its own token over the link (D8).
- At enrolment the data server makes its own key pair for HPKE with X-Wing (ML-KEM-768 + X25519; D17, owner 2026-12-06: "Hybrid post-quantum"): a 32-byte private seed that never leaves it, a 1,216-byte public key.
- The main server seals a versioned bundle to that key pair (key ring with key ids, current key id, the key check file, the secrets needed to take over); the data server fetches it on every connect and accepts only what its own key check file anchors.
- A new master key becomes current only after every enrolled data server (waiting and revoked ones do not count) confirms it holds it, unless the admin overrides with a warning.
- Revoking stops the token and the database replication (login, slot, tunnel) within 5 seconds.

## Scope

### Included
- Main server role: create a data server record with a join code; exchange code and public key for a token; authenticate; list; rotate; revoke; last contact; audit events with ids only.
- The rule that enrolment gives a data server its own replication login and slot, and that revoking removes them and closes its tunnel (D8, D9): this task calls the replication port of task AZ-4510 at those moments; task AZ-4518 implements the port (login, slot, history cap set before the first slot, tunnel close).
- Invalidation of every enrolment after a restore of an older database (D9, D11), so a revoked token cannot come back with old rows; the data servers then re-enrol and rebuild.
- Key delivery (D11), both roles: key pair generation and bundle opening on the data server role; sealing, versioning, confirmations and the "may become current" gate on the main server role; the data server's own key check file as the anchor (a new key id is accepted only when a key it already holds verifies it, as `update_key_check` does).
- The rotation gate in the existing set-current step of a master-key rotation, with the admin override and its warning.
- Sealing: HPKE (RFC 9180) base mode with X-Wing, HKDF-SHA256 and ChaCha20Poly1305 through the `hpke` crate pinned exactly (D17), the same dependency AZ-4538 adds; the bundle version and the data server id are bound inside the seal (`info`), so an older bundle cannot be replayed (AC-9).

### Excluded
- Routes and the admin page (task AZ-4516, see Flagged concerns for the page), the data server's install and where its files live (task AZ-4517), replication setup on both hosts, the tunnel route and the creation and removal of replication logins and slots (task AZ-4518), wiring, first-start enrolment and key fetch on every connect in the run loop (task AZ-4521), choosing which folders a machine keeps (P2).
- The check-in address of D14: it stays per machine and is never part of the bundle.

## Acceptance Criteria

**AC-1: Add and enrol**
Given an administrator who adds a data server
When the join code is shown and the new server's setup exchanges it with its public key
Then the code is long and random, works once, expires after a short configured time, and only its hash is stored; the server receives its own token, of which only a hash is stored; it is listed with its enrolment date; each step is audited with ids only

**AC-2: Join code misuse**
Given a join code that was used, expired, belongs to a revoked server, or is wrong
When an exchange is tried with it
Then it is refused, every refusal looks the same, nothing is created, and refusals are counted

**AC-3: Only that token**
Given an enrolled data server
When authentication is tried with its token, a join code, a user session, a device token, the media worker token, an unknown value and an empty value
Then only its own token is accepted and every refusal looks the same

**AC-4: Rotate**
Given an enrolled data server
When the admin rotates its token
Then the data server receives a new token over the link without anyone copying it, and the old one is refused from then on

**AC-5: Revoke cuts everything**
Given an enrolled data server that is connected and replicating
When the admin revokes it
Then within 5 seconds nothing more is accepted from its token, and removal of its replication login and slot and closing of its tunnel are requested through the replication port (as AC-21 for devices; carried out by task AZ-4518)

**AC-6: Restore of an older database**
Given a data server enrolled, then revoked, then the main database restored from a backup made before the revocation
When that server, or any server enrolled before the restore, connects
Then it is refused and listed as needing a new enrolment

**AC-7: Never by a user**
Given any signed-in user without administrator rights, or a device token
When adding, listing, rotating or revoking is attempted
Then it is refused and nothing changes

**AC-8: Sealed bundle**
Given an enrolled data server
When it fetches its bundle
Then the bundle opens only with that server's private key, carries a version, the key ring with key ids, the current key id, the key check file and the takeover secrets, and the token alone, or anyone reading the HTTPS traffic, learns no key from it

**AC-9: Anchored by the data server's own key check**
Given a data server holding its key check file
When a bundle arrives whose key ids its known keys do not verify, or whose version is older than the one it holds
Then it keeps what it has, accepts nothing from that bundle and raises an alarm state

**AC-10: Rotation waits for every data server**
Given a new master key added on the main server and one non-revoked data server that has not confirmed it
When the set-current step runs
Then it refuses and names that server; with the admin override it proceeds, warns, and audits the override; files under the new key on that server count as "waiting for key", never as damaged

**AC-11: No data server**
Given an installation with no data server
When a master key is rotated
Then the gate passes at once and nothing else changes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1, AC-2 | add and exchange on a real database with the injectable clock: fresh, used, expired, revoked, wrong | one exchange succeeds; hashes only; refusals alike; audit rows |
| AC-3 | authentication matrix of seven credential kinds | one accepted, six refused alike |
| AC-4 | rotation | new token accepted, old refused |
| AC-5 | revoke with the injectable clock and a fake replication port | token refused, login and slot removal and tunnel close requested within 5 s; other data servers untouched |
| AC-6 | enrolment bound to the database it was made in; simulated restore | earlier enrolments refused |
| AC-7 | non-admin callers | refused, no row |
| AC-8 | seal and open with two key pairs | opens only with the right one; version and contents as stated |
| AC-9 | unverifiable key id, older version | refused, held set unchanged, alarm state |
| AC-10, AC-11 | gate with zero, one confirmed, one unconfirmed, one revoked unconfirmed; override | as stated; revoked servers do not hold the gate |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests; owner's testing direction. Enrolment over the real link is recorded once in task AZ-4521 | - | - | |

## Constraints

- Tokens, join codes and keys are never logged or printed; a join code is shown once on the admin page; secrets on disk by file only.
- The private half of a data server's key pair never leaves it; `MasterSecret` stays non-`Clone`.
- Business rules live here; 11 and 12 only call them.
- Every operation is keyed by data server id; nothing assumes one data server.
- The documents that say no key leaves the API container change with this task (`21_data_server/description.md` § 7, `deployment/environment_strategy.md` master-key rule), as D11 records.

## Insertion points (existing code)

New component; precedent `src/components/08_media_jobs/src/worker_auth.rs` (digest and constant-time compare), `src/shared/ids_hashing/src/token.rs` (token kinds and hashing), `sc_audit`; `src/components/04_blobstore/src/keyring/mod.rs` (`update_key_check` as the anchor rule; `create_key_check` refuses when files exist), `keyring/ring.rs` (current key), `keyring/secret.rs`; `src/server/src/key_commands.rs` (set-current step of a rotation, where the gate is asked); `src/Cargo.toml` and `src/deny.toml` (new crate).

## Risks & Mitigation

**Risk 1: A stolen token reads every stored file**
- *Risk*: the bytes are encrypted, but sizes and volume leak, and repair offers could be sent.
- *Mitigation*: revocation within 5 s, last contact visible, repairs verified (04, task AZ-4515); the token alone yields no key (AC-8).

**Risk 2: A public route that takes join codes without sign-in**
- *Risk*: guessing.
- *Mitigation*: long random single-use codes with a short expiry, refusals alike and counted (AC-2).

**Risk 3: A data server offline during a rotation**
- *Risk*: the new key waits, or the admin overrides and that server cannot open newer files.
- *Mitigation*: AC-10; those files count as "waiting for key", never damaged, until it reconnects and fetches the bundle.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: data server enrolment, tokens, a public join route and keys sealed to a machine (D9, D11) | Security audit | open | High |
| Which database role may create and drop replication logins and slots; the API role cannot today (ADR-014; D9 "Not verified") | Security audit | settled 2026-12-05 by D16: a new narrow role `sunnycloud_replication_admin` owns SECURITY DEFINER functions, built in AZ-4518 | High |
| How the replication login's password reaches the data server: settled in AZ-4509 (2026-12-05) and the cumulative review of batches 158-160: a fresh password is made through `ReplicationAccess::create` each time the bundle is sealed again, so it is never stored on the main server; it travels in the sealed bundle with the database certificate's fingerprint. The key ring part of the bundle comes from 04's `KeyringTransfer` (AZ-4512) | Parent, AZ-4509 | settled | Medium |
| D9 says "rotate" on the admin page without saying how the new token reaches the server; read here as "over the link at its next contact" (AC-4) | Owner | open | Low |
| A stolen data server: revoke, then rotate the sign-in and share secrets; rewrapping does not change data keys already copied (D11) | Owner | accepted-risk | Medium |
| "Waiting for key" counting (AC-10) lives in the copy engine and status (tasks AZ-4513, AZ-4520) | Parent | open | Low |
| Estimate grew from 3 to 5 points; the dependencies table and the tracker still say 3. Key delivery could be split into its own task | Parent | open | Low |
| An SQL injection in the API could set system scope (`set_config`) and insert an "enrolled" `data_servers` row with its own token hash and public key; the running API would then seal the key ring and a replication password to it. ADR-014's "limited to DML under the current scope's policy" does not stop this for a row of this value. Candidate fix: enrolment rows written only through a SECURITY DEFINER function that checks the join code, and no INSERT or UPDATE grant on `data_servers` for the API role. Found by the second opinion on D16 (`multi-machine-storage/decisions.md`) | Security audit, `revisit-security` | open | High |
