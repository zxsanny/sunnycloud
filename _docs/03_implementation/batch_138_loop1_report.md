# Batch 138, loop 1: AZ-4391, a second supervisor pair on H2; AT-09-2 and PT-09-2

**Batch**: 138
**Tasks**: AZ-4391_worker_second_pair_scaling
**Date**: 2026-11-27
**Tracker**: AZ-4391 → In Testing (set after the commit; see the line at the end)
**Last cumulative review**: batches 134-136 (the next is due with batch 139: 137-139)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4391_worker_second_pair_scaling | Done | 22 files | H2: AT-09-2, PT-09-2 functional pass; PT-09-2 ratio NOT-RUN(HW-REF) | None |

## What was built

- `tests/compose.h2.yml`, profile `pair2`: `worker-b`, `decoder-interactive-b`, `decoder-general-b` built with `extends`
  from the first pair (same image, hardening, limits, seccomp, H2 timings through a shared anchor) on their own socket
  and scratch volumes (`!override`), `volumes-init-b` for their modes, FD `fd-*-b`. `run.sh` enables `pair2` for h2
  (`up` names its services, so the pair never starts with the stack; `down` removes it) and makes the `-b` FD folders.
- e2e-ctl: `process-kill` op `up` of `worker-b` (volume modes, then the decoders, then the supervisor, each waited
  for healthy) and `down` (its containers removed, volumes kept); the second pair in the allow-lists (kill, start,
  pause, fake/real, processes, cpu-limit, state, logs, ops port, scratch lanes `interactive-b`/`general-b`) and in
  the secret scan's log list. `ctl_security.py`: the secret scan and the DB role check moved out of `ctl_actions.py`
  unchanged (it was at 498 of 500 lines).
- Consumer: `StackCtl.second_pair`, `restart_worker(service)`, `worker_ops`/`wait_worker_readyz` for either
  supervisor; `fdkit` lanes `interactive-b`/`general-b` restart their own supervisor; the `lanes` teardown restarts
  each supervisor whose lane it took; `two_pairs` module fixture; `h2cases.wait_until`.
- `test_at_09_2_two_pairs.py` (AT-09-2) and `test_pt_09_2_scaling.py` (PT-09-2: functional case, and the ratio case
  `NOT-RUN(HW-REF)`, row added to the REF-SRV leftover).

## Code Review Verdict

PASS_WITH_WARNINGS after one auto-fix round: `reviews/batch_138_loop1_review.md`. Fixed: `secret-scan` named the
second pair's services on every stack and would fail on `core` (High, proving host test added); the `lanes` teardown
swapped a lane taken several times back several times (Low).

## Test Suite

- H2, fresh stack: `selftests` (unit and stack), AT-09-2, PT-09-2, ST-09-1, IT-09-1, the FD stack case: 69 passed,
  2 skipped (the NOT-RUN sentinel; PT-09-2's ratio, NOT-RUN(HW-REF)). PT-09-2 measured here: 3.74 then 8.73 jobs/s,
  ratio 2.33 (not a pass: off REF-CPU4; above 2, so the one-slot phase carries some fixed cost the two-slot one shares).
- e2e-ctl host unit tests: 88 passed (5 new, one of them the review's proving test).
- The two review fixes are covered by the host unit tests; their first H2 run is batch 139's.
- CI-parity: PASS (`scripts/ci/check-pinning.sh`: 0 unpinned in 4 compose files; `test-no-quiet-flags.sh` OK;
  `python3 -B -m unittest` in `tests/tools/e2e-ctl`: 88 OK). CI runs no job over `tests/` beyond these.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | "20 transcode jobs from the DS-08 subset": DS-08 is E-31's corpus (800 MB, beyond a 2 MiB upload). | AT-09-2 | 20 copies of the non-compliant fixture clip, each with its own marker: 20 job keys, each a real transcode. | clear |
| 2 | "The other keeps running" has nothing to observe if the other pair already finished every job before the kill. | AT-09-2 step 1 | The second half of the files is committed after the kill; the other pair must close every job (the killed one included, after its lease) before the victim restarts. | clear |
| 3 | "FD taking 200 ms each": a photo job is two renders. | PT-09-2 | 100 ms per render, 200 ms of decoder time per job. | clear |
| 4 | "1 then 2 supervisors": each supervisor has two slots, and the lane mask decides which jobs a slot takes. | PT-09-2 | The interactive lanes are gated out (failed self-check): one general slot per supervisor, so the comparison is one slot against two. | clear |

## Commit

`[AZ-4391] Worker suite on H2: a second supervisor pair; AT-09-2, PT-09-2`

## Next Batch: AZ-4392 (bulk and large-input load), then the cumulative review of batches 137-139
