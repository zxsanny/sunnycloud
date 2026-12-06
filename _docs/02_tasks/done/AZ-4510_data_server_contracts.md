# Data server ports, component skeleton and migration

**Task**: AZ-4510_data_server_contracts
**Name**: Data server contracts and skeleton
**Description**: Declare the ports through which the new data server component and the stored-file operations of 04 are used, create the empty component and its table, and write the contract documents
**Complexity**: 3 points
**Dependencies**: AZ-4509_takeover_design_decisions
**Component**: 21 data_server (shared contracts)
**Tracker**: AZ-4510
**Epic**: AZ-4508 (E-33)

## Problem

Components call each other only through `contracts` (ADR-015). Nothing there describes another machine, and 04 has no way to hand out or accept a file in its stored form. Every other task of the step needs these shapes first.

An installation has zero, one or more data servers (ADR-019, D8: "Servers could be more, or could be only 1"). Step 1 is tried with one (zxstation), but no shape may assume exactly one.

## Outcome

- Ports exist for the copy-slice interfaces of `components/21_data_server/description.md` section 3 (enrolment, authentication, key delivery, copy source, copy engine, removal keeper, repair, status) and for the stored-file operations of 04.
- The new component compiles as an empty member of the workspace; its table is created by a reversible migration.
- Every table, status, credential, replication login and slot is keyed by a data server id.
- Contract documents tell consumers the behaviour and failures of each port.

## Scope

### Included
- Port signatures and shared types, no behaviour.
- Crate skeleton, workspace membership, crate-graph and layering rules.
- One table of data servers on the main server, with grants and row-level security, shaped by D9 and D11 (decisions of task AZ-4509). One row per data server, from "added on the admin page" to "revoked". What a row holds:
  - id, name, state (waiting for its join code, enrolled, revoked) and the dates of each change;
  - the join code's hash, its expiry and whether it was used (D9: long random, single use, short expiry);
  - the token's hash, never the token (D9);
  - the data server's public key (X25519, D11); its private half is never stored on the main server;
  - the version of the sealed key bundle it last fetched and the key ids it confirmed holding (D11 rotation gate);
  - what binds the enrolment to the database it was made in, so a restore of an older database invalidates it (D9, D11; the mechanism is chosen in task AZ-4511);
  - the names of its own replication login and slot (D8);
  - last contact.
- Ports for the per-server replication access: create and remove one replication login and one slot for a given data server id; the cap on history kept for an absent server (`max_slot_wal_keep_size`) must be set before the first slot exists (called by task AZ-4511, implemented by task AZ-4518).
- 04's `KeyringTransfer` (found missing by the cumulative review of batches 158-160): 04 seals its ring and key check file to a data server's public key on the main server and installs a sealed ring on a data server, so key bytes never leave 04 unsealed (`contracts/04_blobstore/keyring-transfer.md`).
- Ports for key delivery (D11): seal the current bundle for a data server id, record its confirmation, and answer whether a new master key may become current (every enrolled data server (waiting and revoked ones do not count) has confirmed it, or the admin overrode with a warning).
- Contract documents.

### Excluded
- Any behaviour, route, command or deployment change.
- The serving-authority table and port (which site may accept changes). It belongs to takeover, whose fence question is deferred (ADR-019 OP-7) and blocks AZ-4522 and AZ-4523; it is added there.
- Per-folder placement or "keeps only some files" (solution_draft02, later).

## Acceptance Criteria

**AC-1: Ports declared**
Given the accepted ADR-019
When the workspace is built
Then it compiles with the new ports and the new component, which imports `contracts` and helpers only, and no component imports it

**AC-2: Migration is additive**
Given an existing installation's database
When the migration runs and is reverted
Then both succeed, no existing table or column changes, and the API role gets only the rights the new table needs

**AC-3: Layering enforced**
Given the crate-graph and layering checks
When they run
Then the new component is listed and any component-to-component edge fails them

**AC-4: Contract documents**
Given each new port
When a consumer reads the contract
Then behaviour, typed failures and the role (main server or data server) of every operation are stated

**AC-5: Zero or more data servers**
Given the ports and the table
When they are read
Then every operation that concerns one data server takes its id, every list returns zero or more, nothing names a single "the data server", and a database with no row behaves as before this task

**AC-6: No secret in the schema**
Given the new table
When its columns are listed
Then join codes and tokens appear only as hashes, the only key stored is a data server's public key, and no serving-authority table exists

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1, AC-3 | existing crate-graph test with the new member | passes; a forbidden edge fails |
| AC-2, AC-6 | migration up, down, up on a real database (existing migration gate) | succeeds; roles unchanged otherwise; columns as stated |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-4, AC-5 | contract documents | review | every port covered; every per-server operation keyed by id | |

## Constraints

- Ports only; business results, no framework request or response types.
- A server without a data server must behave exactly as before this task.
- This changes two providers' parts of `contracts` (04 and 21). Module layout rule 6: run alone in its batch.
- The repository is public: no address, key or secret value in contracts, examples or migrations.

## Contract

This task produces the contracts under `_docs/02_document/contracts/21_data_server/` (new) and adds the stored-file contract under `_docs/02_document/contracts/04_blobstore/`. Consumers read those files, not this spec.

## Insertion points (existing code)

`src/contracts/src/blobstore/`, `src/contracts/src/lib.rs`, `src/Cargo.toml` members, `src/server/tests/crate_graph.rs` (planned package list, see gotcha `new-workspace-crate-must-join-the-planned-package-list`), `scripts/ci/layering.py`, `src/migrations/`.

## Risks & Mitigation

**Risk 1: Ports guessed before the logic exists**
- *Risk*: a wrong boundary costs a later contract change.
- *Mitigation*: keep to the interfaces of the component description and the decisions D8 to D14; later changes follow rule 6.

**Risk 2: A shape that assumes one data server**
- *Risk*: a second server later needs a schema change on every installation.
- *Mitigation*: AC-5; the id is part of every per-server operation from the start.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Module layout rule 6 asks a contracts task to edit one provider's part; this one touches two | Parent may split it | open | Low |
| Creating and removing replication logins and slots needs database rights the API role does not have today (ADR-014; D9 "Not verified: the rights the replication cut-off needs"). The port is declared here; which role carries it is decided in task AZ-4518 | Security audit | settled 2026-12-05 by D16: a new narrow role `sunnycloud_replication_admin` owns SECURITY DEFINER functions, built in AZ-4518 | High |
| `components/21_data_server/description.md` listed the serving authority in § 3 and § 5 | Parent, AZ-4509 | settled: the description was updated on 2026-12-05 (serving authority arrives with takeover) | Low |
