# Batch 163, loop 1: AZ-4538 key ring transfer

**Batch**: 163
**Tasks**: AZ-4538_keyring_transfer (one worker, alone in its batch: it changes shared contracts)
**Date**: 2026-12-06
**Tracker**: AZ-4538 → In Testing after the commit

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4538 | Done | 7 transfer tests and 1 log test on real files, a real database and real HPKE; all 04 tests | review: 2 fixed, 1 moved |

## What was built

- `KeyringTransfer` in 04 (`MasterKeyring`), sealing per owner decision D17: HPKE base mode with X-Wing
  (`XWingRejectNonContrib`, ML-KEM-768 + X25519), HKDF-SHA256, ChaCha20Poly1305; `hpke =0.15.2`, no default features.
  Sealed bytes: suite id (also the AAD), the 1,120-byte encapsulated key, the ciphertext (AC-1).
- Install on a data server: the received ring is checked against the data server's own `.keycheck`; only new ids are
  written; known ids are never rewritten and none is removed (AC-2). Key files first, the key check as the commit point,
  then `current` (AC-3). Key bytes only in `Zeroizing` buffers; errors and logs carry no key material (AC-4).
- `MasterKeyring::with_key_folder` loads a data server's ring from its key folder: the key files the key check holds.
  `generate_recipient_key_pair` makes a data server's key pair (32-byte seed, 1,216-byte public key).
- Contract change: `DataServerPublicKey` and the `seal_ring` recipient are 1,216 bytes
  (`contracts::RECIPIENT_PUBLIC_KEY_LEN`); new reversible migration `20261206100000_resize_dataserver_public_key`.
  Details: `batch_163_AZ-4538_worker_notes.md`.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | Where the key folder setting comes from | AZ-4538 | a constructor now; AZ-4521 adds the typed setting (written into AZ-4521) | clear |
| 2 | "Never a mix" when an install is cut between `.keycheck` and `current` | AC-3 | read as the key set: the new set loads with the previous current id, which both sets hold | clear |
| 3 | AC-4 "only key ids are logged": the shared log schema has no key id field | AC-4 | the lines carry no ids at all (stricter) | clear |
| 4 | Who makes a data server's key pair | AZ-4511, AZ-4521 | `generate_recipient_key_pair` from the composition root, or 21 with `hpke`; AZ-4511 decides | clear |
| 5 | A 1,216-byte public key the KEM refuses is `Unexpected` at seal time | AZ-4511 | 21's `join` validates the key at enrolment (noted in `ports.md`) | clear |
| 6 | `KeyDoctorCheck` reads only the configured key files | AZ-4521 | written into AZ-4521 | clear |
| 7 | An older sealed ring replayed sets the current id back | AZ-4540 | the ring travels only inside the versioned bundle, whose `info` binds the version and server id (AZ-4540 Scope) | clear |

## Decisions and planning in this batch

- D18 (owner, 2026-12-06, "CI gate on dynamic SQL"): an SQL injection in the API can already forge an administrator
  (`invites` has no row policy), so a guard on `data_servers` alone does not close the key-ring risk. Built here:
  gate 5 of `scripts/ci/check-db-gates.sh` fails on SQL text built at run time (`AssertSqlSafe`, sqlx `QueryBuilder`)
  outside `sc_db`, `sc_testdb`, tests and `scripts/ci/dynamic-sql-allowlist.txt` (one reviewed file); ADR-014's
  "limited to the current scope" corrected; `sc_db_access.md` 1.0.1. Checked by hand: an unlisted use, a stale entry
  and a renamed marker each fail the gate.
- AZ-4511 split (its own flagged row): key delivery and the rotation gate (old AC-8 to AC-11) are the new task AZ-4540;
  AZ-4511 keeps enrolment and tokens (3 points). The rotation's set-current step is a configuration edit and a restart,
  so the gate is a check at the main server's start (AZ-4540 the function, AZ-4521 the call). Specs, dependency table
  and tracker updated.

## CI parity

CI-parity: PASS, 2026-12-06 (host load average 50 to 80 from other projects):
- `rust-lint.sh`, `layering.py src`, `audit.sh` (12 new crates), `run-script-tests.sh`: OK
- quick checks: all five OK (`check-db-gates` re-run after gate 5: 5 of 5)
- `check-migrations.sh` on a throwaway database: 20 migrations applied, reverted and re-applied
- `check-coverage.sh`: 3,767 tests, 3,765 passed; `hold_exhaustion` and decoder `video_kills`
  (`an_unknown_params_version_…`) failed at load 80 and passed alone at load 17 (backlog
  `load-sensitive-containment-and-hold-tests`, the decoder one is a heartbeat race in the test helper); gate on this
  run's data: overall 91.18 %, critical paths OK
- vault and test-clock legs of `sunnycloud-server` (no fail-fast), `test_hold`: OK

## Code Review Verdict

See `reviews/batch_163_loop1_review.md`.

## Next Batch

AZ-4540 (key delivery and the rotation gate; uses D17 and `KeyringTransfer`), then AZ-4511 (enrolment and tokens; D16, D18).
