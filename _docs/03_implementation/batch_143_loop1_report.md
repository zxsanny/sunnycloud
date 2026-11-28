# Batch 143, loop 1: AZ-4400, AZ-4401, AZ-3866, AZ-4008

**Batch**: 143
**Tasks**: AZ-4400_remediate_edited_since_current_revision, AZ-4401_remediate_supervisor_wall_margin, AZ-3866_decoder_perf_security_acceptance, AZ-4008_passphrase_policy
**Date**: 2026-11-28
**Tracker**: AZ-4400, AZ-4401 → In Testing after the commit (read back); AZ-3866 and AZ-4008 back to To Do with a comment (AZ-3866 waits for AZ-4402, AZ-4008 for D13); remediation ticket AZ-4402 created in To Do
**Last cumulative review**: batches 140-142 (the next is due after batch 145)

Four parallel workers with disjoint owned paths and their own cargo target folders; only AZ-4400 used the e2e stack
(core profile); the parent ran the H2 stack legs of AZ-4401 after it, applied the shared-doc changes, and ran D13
through a second opinion. One review fix round for the decoder and vault workers; the parent fixed the API/worker Low
items.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4400 | Done | `sc_error` 34, `sunnycloud-http-api` 516, `sync-core` 256; real stack IT-13-6 both cases PASS; web typecheck, lint, 678 tests | none |
| AZ-4401 | Done | `sunnycloud-worker` + fake decoder 269; H2 stack IT-09-11 4 of 4 (one new case) | none |
| AZ-3866 | Partial, stays in todo | container suite 63 of 63 (gate); PT cases ran (bounds NOT-RUN(HW-REF)); `decoder-runner` 256 (+ `test-freeze` 263) | AC-7 `job_id` in logs → AZ-4402 (`known_failure_st_10_4_*`); PT-10-2 and the owner data sets NOT-RUN |
| AZ-4008 | Partial, stays in todo | `vault-core` 27 with `passphrase-policy`; WASM 19 tests on node | AC-3, AC-4 end to end and AC-5 wait for the word list (D13) |

## What was built

- **AZ-4400**: an optional `current_revision` member in the 409 `edited_since` problem body (`BusinessParams`), read by
  `ApiError::parse` (a malformed value reads as absent) and mapped to `SyncError::EditedSince{current}`; OpenAPI
  snapshot and web types regenerated (one added property); `sync_api.md` open point 2 closed with the hint-only rule.
  `ApiProblem` holds `Box<DomainError>` (the larger error crossed clippy's `result_large_err`); tier-2 errors still
  allocate nothing.
- **AZ-4401**: the supervisor's wall watchdog trips at the sent wall plus `decoder_cancel_grace`, so the decoder's own
  `LimitExceeded{wall}` arrives first and is permanent; a decoder that never answers is still cut (D14, applied).
- **AZ-3866**: PT-10-1..3 (informational off REF-CPU4), ST-10-1 isolation from inside the container (only `lo`, no
  route, no blob or secret mount, capabilities 0, seccomp 2, cgroup limits), ST-10-2 golden argv for hostile names and a
  direct no-shell proof (logging stubs for `sh`/`dash`/`bash` in the test-stubs stage), ST-10-3 sniff matrix with every
  call of a job on one path, ST-10-4 log bounds; AT-10-1/2 mapped to the gated AZ-3865 cases.
- **AZ-4008**: `check_passphrase` (12 Unicode scalar values, zxcvbn score 4) on native and WASM, an unbiased word-index
  draw (Lemire with rejection, threshold pinned by boundary tests and mutation-checked), WASM sizes recorded.

## Code Review Verdict

PASS_WITH_WARNINGS after one auto-fix round: `reviews/batch_143_loop1_review.md`. No Critical or High; two Medium
(ST-10-4 forbade the job id AZ-4402 adds; ST-10-3 classified a job by its first tool) and the Low items fixed; one Low
moved to backlog (`worker-timer-config-ranges`), one Low not fixed with reason (the H2 slot readiness item is gated out
during a `run_file` case; the unit test asserts it).

## Decisions

| id | question | outcome |
|----|----------|---------|
| D13 | Which 7,776-word list the passphrase generator ships | open (OPERATOR_TODO); the second opinion agreed (EFF large, byte for byte, one space, redraw) |
| D14 | The supervisor's wall margin | applied as safe to accept unread: the existing `decoder_cancel_grace` (`_docs/02_task_plans/az-4401-wall-margin/decisions.md`) |

Settled by the spec, no question: G-10-10, the decoder's log lines carry the job id (10 `description.md:99`): remediation AZ-4402.

## Test Suite

- CI-parity: PASS. `rust-lint.sh` all 9 steps, run twice (start of the run and on the final tree). Whole workspace
  under llvm-cov nextest: 4,471 tests, 4,468 passed, 3 failed: two vault-core contract-drift cases because the vault
  review round edited the contract text during the run (the compiled test met the new text), and
  `writer_floor::concurrent_preallocated_creates_...`, which measures the host's real free space while the decoder
  worker built images; all three pass on the final tree (vault-core, `sc_error`, sync-core 308 of 308; the floor case
  alone 1 of 1). Coverage gate on that run's data: 89.45% overall, all 16 critical paths at or above their floors.
  Vault, test-clock and http-api test-clock legs green.
- Real stack (core): AZ-4400's IT-13-6 cases 2 PASS (the 409 body carried `current_revision`). H2: IT-09-11 4 PASS.
- Decoder container suite on the rebuilt images: 63 of 63; PT-10-1 here (informational): JPEG pair p95 0.61 s, HEIC
  pair p95 1.65 s, probe p95 34 ms; PT-10-3 idle CPU 0.18 % of one CPU, Alive gaps 4.996-5.003 s.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | AZ-4400 AC-1 says "or move with a base", but no move takes a base; only delete checks it. | AZ-4400 AC-1, AC-70 | Covered by the delete leg; `problem_details.md` says so. | clear |
| 2 | `probe` sends no `limits`, so its decoder wall is the decoder's ceiling while the supervisor watches the job kind's wall + grace. | 09 §3 | Low risk; noted in 09. | clear |
| 3 | After a real decoder answers `LimitExceeded`, it exits (hostile-class) and the slot reconnects; `/readyz` is briefly not ready. | 10 §3, 09 §3 | Documented path; 09 §3 step 4 says it. | clear |
| 4 | The runner's log lines carry no `job_id`. | 10 §8, ST-10-4 | Remediation AZ-4402. | clear |
| 5 | IT-10-18(b) times from before two `docker exec` calls and is load-sensitive. | IT-10-18 | Recorded; time from the freeze log line instead (later). | clear |
| 6 | PT-10-2's size ratio on high-entropy input sits at the 8 Mbit/s cap (0.43 on noise); only DS-05 can settle it. | PT-10-2 | Leftover `2026-11-28_az-3866-not-run-legs.md`. | clear |
| 7 | Six equal words score 3 (about 3.5e-20); the generator must redraw when the check refuses. | AZ-4008 AC-3 | Part of D13's option (redraw, capped). | clear |
| 8 | zxcvbn reads the clock (WASM imports `Date` and `performance`) and copies the passphrase without zeroizing. | 19 §4 | Contract open points 9 and 10. | unclear |
| 9 | Length counts Unicode scalar values, not grapheme clusters. | `vault_core_api.md` | Defined in the contract; normalisation is open point 3. | clear |
| 10 | CC BY's no-technological-measures clause and an App Store build. | D13 | Part of D13; joins ADR-011's legal review. | unclear |

## Commit

`[AZ-4400] [AZ-4401] [AZ-3866] [AZ-4008] Error hint, wall margin, decoder ST/PT`. Body: one line + `Loop: 1`.

## Next

Batch 144: AZ-4402 (job id in decoder logs), then the next ready tasks.
