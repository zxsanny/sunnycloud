# Admin adds a data server, which enrols itself

**Task**: AZ-4511_data_server_enrolment
**Name**: Data server enrolment, credential and sealed keys
**Description**: The admin adds a data server on the admin page; the new server enrols itself with a one-time join code and its public key and gets its own token; tokens can be listed, rotated and revoked, and revoking also cuts its database replication. Key delivery and the rotation gate moved to AZ-4540 (batch 163)
**Complexity**: 3 points (5 before key delivery moved to AZ-4540)
**Dependencies**: AZ-4510_data_server_contracts, AZ-4538_keyring_transfer (the sealed ring, split from AZ-4512)
**Component**: 21 data_server
**Tracker**: AZ-4511
**Epic**: AZ-4508 (E-33)

**Owns**: requirement P1 (the admin marks machines as data servers). That each marked machine then holds a full copy is checked by tasks AZ-4513 and AZ-4521. Decision D9 (automatic enrolment) of task AZ-4509; D11 (keys sealed to the data server) is AZ-4540's. The write path of the `data_servers` rows keeps today's grants (owner decision D18, `multi-machine-storage/decisions.md`).

## Problem

The main server has no notion of another machine that may read every stored file. Using a user's or the media worker's credential would give the wrong rights and could not be revoked on its own. The owner wants no manual script and no hand-carried token or key file for operators (D9: "no manual script running for the end users"). The master key must reach each data server and follow rotations, but the public path goes through a service that ends TLS (trial T4), so the token and HTTPS alone must not be enough to read the key (D11).

## Outcome

- The admin adds, lists, rotates and revokes data servers; an installation may have zero, one or more.
- A new data server enrols itself: it exchanges a one-time join code for its own token over the link (D8).
- At enrolment the data server sends the public half of its own key pair for HPKE with X-Wing (ML-KEM-768 + X25519; D17, owner 2026-12-06: "Hybrid post-quantum"): a 1,216-byte public key, checked at `join` to be one the KEM accepts (`KeyringTransfer::check_recipient`, D19); the 32-byte private seed never leaves it.
- Key delivery to that key pair and the rotation gate: AZ-4540.
- Revoking stops the token and the database replication (login, slot, tunnel) within 5 seconds.

## Scope

### Included
- Main server role: create a data server record with a join code; exchange code and public key for a token; authenticate; list; rotate; revoke; last contact; audit events with ids only.
- The rule that enrolment gives a data server its own replication login and slot, and that revoking removes them and closes its tunnel (D8, D9): this task calls the replication port of task AZ-4510 at those moments (`create` makes the login without a usable password; its password comes with the first confirmed key bundle, AZ-4540, D21); task AZ-4518 implements the port (login, slot, history cap set before the first slot, tunnel close).
- Invalidation of every enrolment after a restore of an older database (D9, D11), so a revoked token cannot come back with old rows; the data servers then re-enrol and rebuild.
- Key pair generation on the data server role for `join` through the port (`KeyringTransfer::new_recipient`, D19; 21 does not depend on 04 or `hpke`).
- Revoke also clears the row's pending replication verifier (D21), so a confirmation racing the revoke applies nothing.
- `DataServerView::bundle_version` reads `confirmed_bundle_version` (the last version the data server confirmed; `bundle_version` is the last one sealed, migration `20261206110000`).
- Key delivery, the bundle, its anchoring and the rotation gate (former AC-8 to AC-11): AZ-4540.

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

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1, AC-2 | add and exchange on a real database with the injectable clock: fresh, used, expired, revoked, wrong | one exchange succeeds; hashes only; refusals alike; audit rows |
| AC-3 | authentication matrix of seven credential kinds | one accepted, six refused alike |
| AC-4 | rotation | new token accepted, old refused |
| AC-5 | revoke with the injectable clock and a fake replication port | token refused, login and slot removal and tunnel close requested within 5 s; other data servers untouched |
| AC-6 | enrolment bound to the database it was made in; simulated restore | earlier enrolments refused |
| AC-7 | non-admin callers | refused, no row |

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
- *Mitigation*: revocation within 5 s, last contact visible, repairs verified (04, task AZ-4515); the token alone yields no key (AZ-4540 AC-1).

**Risk 2: A public route that takes join codes without sign-in**
- *Risk*: guessing.
- *Mitigation*: long random single-use codes with a short expiry, refusals alike and counted (AC-2).

**Risk 3: A data server offline during a rotation**
- *Risk*: the new key waits, or the admin overrides and that server cannot open newer files.
- *Mitigation*: AZ-4540 AC-3; those files count as "waiting for key", never damaged, until it reconnects and fetches the bundle.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: data server enrolment, tokens, a public join route and keys sealed to a machine (D9, D11) | Security audit | open | High |
| Which database role may create and drop replication logins and slots; the API role cannot today (ADR-014; D9 "Not verified") | Security audit | settled 2026-12-05 by D16: a new narrow role `sunnycloud_replication_admin` owns SECURITY DEFINER functions, built in AZ-4518 | High |
| How the replication login's password reaches the data server: settled in AZ-4509 (2026-12-05), changed by D21 (owner 2026-12-06, "Apply on confirm"): `create` at enrolment makes the login without a usable password; each sealed bundle carries a fresh password (AZ-4540) whose verifier is applied when the data server confirms that bundle; the password is never stored on the main server | Owner (D21) | settled | Medium |
| D9 says "rotate" on the admin page without saying how the new token reaches the server; read here as "over the link at its next contact" (AC-4) | Owner | open | Low |
| A stolen data server: revoke, then rotate the sign-in and share secrets; rewrapping does not change data keys already copied (D11) | Owner | accepted-risk | Medium |
| "Waiting for key" counting (AZ-4540 AC-3) lives in the copy engine and status (tasks AZ-4513, AZ-4520) | Parent | open | Low |
| Estimate grew from 3 to 5 points. Key delivery could be split into its own task | Parent | settled 2026-12-06: key delivery and the rotation gate moved to AZ-4540; this task is 3 points | Low |
| An SQL injection in the API could set system scope (`set_config`) and insert an "enrolled" `data_servers` row with its own token hash and public key; the running API would then seal the key ring and a replication password to it. ADR-014's "limited to DML under the current scope's policy" does not stop this for a row of this value. Candidate fix: enrolment rows written only through a SECURITY DEFINER function that checks the join code, and no INSERT or UPDATE grant on `data_servers` for the API role. Found by the second opinion on D16 (`multi-machine-storage/decisions.md`). Card D18: the same injection can already forge an administrator through `invites` (no row policy) and enrol through the real admin page, so a guard on `data_servers` alone does not close it; settled 2026-12-06 by the owner (D18, "CI gate on dynamic SQL"): `check-db-gates.sh` fails on SQL text built at run time outside a reviewed allowlist, ADR-014 corrected; this task keeps today's grants | Owner (D18), `revisit-security` | settled | High |

## Precise behaviour (implementation, batch 165)

- **Credentials**: join code `sc_dsj_…`, token `sc_dsv_…`, each 256 random bits (43 base64url characters) after the prefix; only SHA-256 of the full text is stored. A value without the right prefix is refused before any lookup. `sc_ids::TokenKind::{DataServerJoinCode, DataServerToken}` (added by the parent).
- **Join code expiry**: 15 minutes by default (`DEFAULT_JOIN_CODE_TTL`), passed to `MainEnrolment` as a setting; AZ-4521 types it in the configuration.
- **Join order**: public key checked (`check_recipient`), code read, database epoch read, `ReplicationAccess::create`, then one statement enrols the row if the code is still unused and unexpired, with its audit row. A failure before the last statement leaves the code usable; a refused key is `JoinRefused` like a bad code (the contract's only client answer) and is counted.
- **Refusals counted**: `data_server_join_refusals_total` (`EnrolmentMetrics`), log line `data server join refused`; authentication refusals log `data server authentication refused` and are not counted.
- **Rotation**: `rotate` sets `rotation_requested_at`; the next contact with the current token mints a token, stores its hash as pending, clears the request and returns the token once; a contact with the current token while a pending one is unused mints again; the pending token's first use makes it the token. A rotation asked after a mint is kept and served at the following contact.
- **Revoke**: the row first (state `revoked`, hashes, rotation request and pending replication verifier cleared, audited), then `ReplicationAccess::remove`; a failed removal is `Unexpected` after the revoke. A waiting row can be revoked too; a revoked or unknown one is `NotFound`.
- **Restore (AC-6)**: `epoch_at_enrol` is 05's database epoch at the join (`EpochAdmin::marker_status().db_epoch`); `authenticate` refuses an enrolment whose epoch is absent or below the current one. The restore procedure's `admin epoch-bump` therefore refuses every earlier enrolment. Side effect: the first account of an empty installation sets the epoch from the clock, so a data server enrolled before any account exists must enrol again.
- **AC-6 "listed as needing a new enrolment"**: `DataServerView::needs_new_enrolment` (contract field added by the parent): an enrolled row whose `epoch_at_enrol` is absent or below the database epoch, the same rule `authenticate` refuses by.
- **Last contact**: written by an accepted authentication only when it is 30 seconds old or more (the parent's review: a data server makes a request per file while copying).
- **Name**: trimmed, 1 to 100 characters, else `EnrolmentError::InvalidName` (variant added by the parent); 11 maps it to a client error.
- **Audit**: `admin_action`, subject `data_server` + id, `action` = `data_server_added`, `data_server_joined` (no actor), `data_server_token_rotation_requested`, `data_server_revoked`.
- **Data server role**: `DataServerCredentials` keeps `recipient_seed` (written before the join), `data_server_id` and `token`; folder 0700, files 0600, temporary name, sync, rename. A new key pair removes an earlier id and token.
- **Open points closed by the parent**: the token kinds, the view flag and the name variant above; the metric is listed in `deployment/observability.md`. Token rotation under concurrent requests: AZ-4521 keeps the previous token until the new one is accepted once (written into AZ-4521).
