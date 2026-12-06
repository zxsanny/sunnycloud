# Batch 164, loop 1: AZ-4540 key delivery and the rotation gate, with decisions D19 to D21

**Batch**: 164
**Tasks**: AZ-4540_key_delivery_and_rotation_gate (workers: 21 first build, 04 `KeyringTransfer` v2, 21 rework), and
the fixes of the cumulative review of batches 161-163
**Date**: 2026-12-06
**Tracker**: AZ-4540 → In Testing after the commit

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4540 | Done | 21: 7 unit, 20 component, 1 log test; 04: 6 new transfer tests (context, reload); real database, real files, real HPKE | review: 2 nits accepted |

## What was built

- **Cumulative review 161-163** (`cumulative_review_batches_161-163_loop1_report.md`): 8 findings fixed (lost key file
  restored by the next install; canonical key file names; folder always 0700; staged file removed on cancel;
  two tests made honest; gate 5 catches `.leak()`; stray `#[doc(hidden)]`; docs). Findings 2 to 4 went to the owner as
  D19 to D21, each after an independent second opinion; the owner chose option A for each.
- **D19, "One seal in 04"**: `KeyringTransfer` v2 seals the ring plus 21's extra bytes (replication password,
  certificate fingerprint, takeover secrets) in one HPKE seal whose `info` binds the data server id and the version;
  new port methods `new_recipient` and `check_recipient`; `hpke` banned outside 04 by `layering.py`.
- **D20, "Reload in place"**: after an install, 04 reloads the committed key folder and swaps the running ring; the
  ids returned, and confirmed, are the loaded ones. A reload failure keeps the old ring.
- **D21, "Apply on confirm"**: each seal makes a fresh password and stores only its SCRAM-SHA-256 verifier as pending;
  `confirm` of that version applies it through `ReplicationAccess::set_verifier` (re-password only) and answers
  "live"; the data server switches only then. Contract: `ReplicationLogin` has no password, `confirm` returns
  `Confirmed`, `KeyRefresh::password_live`. Migration `20261206110000_add_dataserver_password_rotation`.
- **AZ-4540** in 21: `MainKeyDelivery` (`sealed_bundle`, `confirm`, `gate`, `override_gate`), the start check
  `check_current_key`, the data server's `KeyBundleReceiver`, `AlarmCode::KeyBundleRejected`.
  Details: `batch_164_AZ-4540_worker_notes.md`, `batch_164_04_keyring_v2_worker_notes.md`.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | A staged password for a seal overtaken by a newer one | AZ-4540 | `NotFound`; the caller fetches again | unclear (harmless) |
| 2 | `confirmed` returns `bool`; the run loop builds `KeyRefresh` | AZ-4521 | written into AZ-4521 | unclear |
| 3 | The re-confirm at start needs the loaded ids | AZ-4521 | from `load_and_verify`, written into AZ-4521 | clear |
| 4 | The list shows the last confirmed version | AZ-4511 | reads `confirmed_bundle_version`, written into AZ-4511 | clear |
| 5 | HPKE label bumped to v2 with the plaintext format | D19 | nothing deployed | unclear (harmless) |

## Decisions and planning in this batch

- D19, D20, D21 (owner, 2026-12-06): cards in `_docs/02_task_plans/multi-machine-storage/decisions.md`. Specs
  updated: AZ-4540 (now 5 points, AC-5 and AC-6 added), AZ-4511, AZ-4518, AZ-4521; `ports.md` 1.1.0;
  `keyring-transfer.md` 2.0.0; ADR-019; `environment_strategy.md`.

## CI parity

CI-parity: PASS, 2026-12-06 (host load average 40 to 45 from other projects):
- `rust-lint.sh`, `layering.py src` (the `hpke` ban holds), `audit.sh`, `scripts/ci/tests/run-script-tests.sh`: OK
- quick checks: all five OK (`check-db-gates`: 5 of 5)
- `check-migrations.sh` on a throwaway database: 21 migrations applied, reverted and re-applied
- `check-coverage.sh`: 3,803 tests, 3,801 passed; decoder `probe_bounds` (wall-time comparison) and `containment`
  (1.05 s against 1 s) failed at load 45 and passed alone at load 10 (backlog
  `load-sensitive-containment-and-hold-tests`); gate on this run's data: overall 91.16 %, critical paths OK
- vault and test-clock legs of `sunnycloud-server` (no fail-fast), `test_hold`: OK

## Code Review Verdict

See `reviews/batch_164_loop1_review.md`.

## Next Batch

AZ-4511 (enrolment and tokens; D16, D18, D19, D21 hand-offs).
