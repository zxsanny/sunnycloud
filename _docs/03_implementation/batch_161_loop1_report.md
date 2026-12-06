# Batch 161, loop 1: AZ-4510

**Batch**: 161
**Tasks**: AZ-4510_data_server_contracts (alone in its batch: it changes two providers' parts of `contracts`, module layout rule 6)
**Date**: 2026-12-05
**Tracker**: AZ-4510 → In Testing after the commit
**Last cumulative review**: batches 158-160 (`cumulative_review_batches_158-160_loop1_report.md`)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4510_data_server_contracts | Done | 8 new Rust files, 1 new crate, 1 migration pair, 3 contract documents, layout and workspace lists | CI parity (below) | review FAIL then fixed; cumulative review finding 1 fixed here |

## What was built

- `contracts::data_server` (ports of 21, ADR-019): `DataServerEnrolment` (add, join, list, rotate, revoke), `DataServerAuthenticator`,
  `KeyDelivery` (sealed bundle, confirm, rotation gate and its override), `ReplicationAccess` (one login and slot per data server,
  refused while the history cap is unbounded), `CopySource` (wanted list by page, stored bytes by range), `RepairIntake`, and the
  data server role's `DataServerRun` (join, key refresh, copy, self-check, repair and removal steps, check-in, status). Every per-server operation takes the data server's
  id; every list returns zero or more (AC-5). Tokens and join codes are `RawToken`; the replication password and the sealed bytes print
  placeholders.
- `contracts::StoredBlobs` (04): stored length, stored bytes by range, check of a held file, offer of a candidate, with the
  distinct outcome "key not held" (D11, AC-80).
- `contracts::KeyringTransfer` (04): seal the ring and key check file to a data server's public key, install a sealed ring on a
  data server with its own key check file as the anchor. Key bytes leave 04 only sealed; added for the cumulative review's
  finding 1, implemented by AZ-4512.
- Crate `sunnycloud-data-server` (`src/components/21_data_server`): empty, imports `contracts` only; added to the workspace and to
  `layering.py` (component list, contracts users), so any edge from or to another component fails the layering check (AC-1, AC-3).
- Migration `20261205100000_create_dataserver_table`: `data_servers` with a state check that each state carries exactly its
  credentials, 32-byte hashes and public key, unique hashes, login and slot names, and `data_server_key_overrides` (the gate
  override per master key id); row-level security that admits system scope only; the API role gets `SELECT, INSERT, UPDATE`, no
  `DELETE` (a revoked row is kept) (AC-2, AC-6). Checked by hand on a throwaway database: a waiting row without a join code and an
  enrolled row that keeps its join code are refused; a request without system scope sees no row.
- Contract documents `contracts/21_data_server/ports.md`, `contracts/04_blobstore/stored-form.md` and
  `contracts/04_blobstore/keyring-transfer.md` (AC-4); module layout entry
  and component description § 5 updated.

## Code Review Verdict

See `reviews/batch_161_loop1_review.md`.

## Test Suite

No business logic in this task (signatures, a skeleton and tables), so no unit test: the checks of its ACs are the migration gate
(`scripts/ci/check-migrations.sh`), the layering check (`scripts/ci/layering.py`) and the workspace lint. The crate-list test named in
the spec's insertion points (`server/tests/crate_graph.rs`) no longer exists (removed with the infrastructure tests, owner direction
2026-12-02); `layering.py` carries the same component list.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The component description named two tables (data servers, join codes); the spec names one row per data server holding the join code hash | AZ-4510 Scope | one table, description § 5 updated | clear (the spec's Scope lists the join code in the row) |
| 2 | How a rotated token reaches the data server without a manual step | D9, AZ-4511 AC-4 | `rotate` records the request (`rotation_requested_at`); the next `authenticate` mints the token, keeps its hash as `pending_token_hash` and hands it over in `DataServerIdentity::rotated_token`; the old token stops when the new one is first used | clear (D9 outcome: "no manual script"; the mechanism is AZ-4511's to implement) |
| 3 | A cut transfer of one large file across a data server restart | AZ-4513 "resumes from the last range" | `StoredBlobs::offer` takes one stream; the engine resumes byte ranges within a run and restarts the file after a restart | clear for this contract; AZ-4513 may ask for staged offers if large files make restarts costly |

| 4 | The replication password must be re-sealed into every new bundle but is never stored | cumulative review 158-160, finding 3 | a fresh password at each re-seal (`ReplicationAccess::create` replaces it) | clear |
| 5 | Which database role creates replication logins and slots | ADR-014, AZ-4511, AZ-4518 | owner D16 2026-12-05: "New narrow role" | settled |

## CI parity

CI-parity: PASS, run on 2026-12-06 with the dev test database:

- `scripts/ci/rust-lint.sh`: OK
- `scripts/ci/check-coverage.sh`: 3,744 tests, 3,742 passed; 2 load-sensitive tests failed while the host's load average
  was 50-60 from other work and passed alone afterwards at the same load (backlog `load-sensitive-containment-and-hold-tests`);
  all 3,744 passed in the run before. Gate on this run's data: overall 91.13 %, every critical path at or above 90 %
  (`job_repo.rs` 92.10 %): OK
- `cargo test --locked -p sunnycloud-server --features vault --tests` and `--features test-clock --tests`: OK;
  `cargo test --locked -p sunnycloud-http-api --features test-clock --lib test_hold`: OK
- `check-pinning`, `check-licence`, `check-no-sql-now`, `check-db-gates`, `check-audit-sql`: OK
- `scripts/ci/check-migrations.sh` on a throwaway database: 19 migrations applied, reverted and re-applied: OK
- `scripts/ci/tests/run-script-tests.sh`: OK; `scripts/ci/audit.sh`: OK; `layering.py`: 19 rules hold
- The rig runbook's new by-hand `docker compose config -q` step: OK

Fixed to get there (both from the review range of batches 158-160): `migrate_interrupted` now holds a SHARE lock on sqlx's
bookkeeping table, so any newest migration waits inside its own transaction (a create-only one never waited on the table
locks); the dead `explain_claim` (its plan tests were removed in AZ-4466) is deleted, which brought `job_repo.rs` back above
90 %. A stale test template, built while the migration was being edited, cost two runs (gotcha
`editing-a-migration-during-a-test-run-leaves-a-stale-template`).

## Commit

`[AZ-4510] Data server ports, stored-form and key-ring transfer ports, empty 21 crate, tables`

## Next Batch

AZ-4512 (stored-form operations and `KeyringTransfer`) with the D15 test-harness guard (owner: "Refuse non-test servers").
AZ-4511 (enrolment, 5 points) follows; the role question is settled (D16, "New narrow role", built in AZ-4518). AZ-4517 (install on zxstation) is ready by dependency but needs the owner's
zxstation changes (N8) first.
