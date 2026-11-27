# Batch 139, loop 1: AZ-4392, bulk and large-input load on H2; PT-09-1 and PT-09-3

**Batch**: 139
**Tasks**: AZ-4392_worker_bulk_large_input_load
**Date**: 2026-11-27
**Tracker**: AZ-4392 → In Testing (set after the commit; read back)
**Last cumulative review**: batches 134-136 (due with this batch: 137-139)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4392_worker_bulk_large_input_load | Done | 26 files | H2 worker suite 132 passed, 0 failed; PT-09-1/PT-09-3 bounds NOT-RUN(HW-REF) | None open |

## What was built

- `tests/consumer/blockkit.py`: a file of any size through an upload session (`POST /api/v1/uploads`, each needed
  block `PUT` with its BLAKE3, `POST /api/v1/commits` with the block list), streamed one 2 MiB block at a time; the
  server's file hash (BLAKE3 `derive_key` "sunnycloud file v1" over the block hashes; checked against the shared
  known-answer vectors of `sc_ids`); DS-25 (`ds25()`: 1 GiB, dense, a seeded BLAKE3 output stream after an MP4 head,
  manifest with the file hash, made once per `e2e-results/data/`). `jobkit.Media.commit_blocks`.
- e2e-ctl `inspect {"usage": "worker"|"worker-b"}` (`ctl_worker.supervisor_usage`): the supervisor process found on the
  host's `/proc` (the one child of the container's `docker-init`), its `VmHWM` (peak RSS since start), `VmRSS` and
  CPU seconds (utime + stime). Worker variant `silence-default` (decoder silence timeout at its product default, 20 s).
- `h2cases.marked_photo` (moved from IT-09-7) and `host_line`; `worker_variant` fixture moved to the suite conftest.
- `test_pt_09_1_overhead.py` (PT-09-1) and `test_pt_09_3_streaming_memory.py` (PT-09-3), each a functional case and a
  `NOT-RUN(HW-REF)` bound case; rows added to the REF-SRV leftover.

## Code Review Verdict

PASS_WITH_WARNINGS after one auto-fix round: `reviews/batch_139_loop1_review.md`. Fixed: `blockkit.py` missing from
the consumer image's `COPY` (Critical: every suite importing `jobkit` would fail at collection); measured values only
printed (High: now `metrics.json` `measurements` with the host line, PT-09-2 too); an unchecked start wait; PT-09-3's
first-attempt check; a 0-child `docker-init` answered 500. Cumulative review of batches 137-139:
`cumulative_review_batches_137-139_loop1_report.md` (PASS_WITH_WARNINGS).

## Test Suite

- H2, fresh stack, the whole worker suite and the self-tests (`E2E_PYTEST_ARGS="selftests suites/worker"`):
  132 passed, 0 failed, 7 NOT-RUN with a code (the sentinel; IT-09-6 c, IT-09-7 c, IT-09-12 b as before; the
  PT-09-1, PT-09-2 and PT-09-3 bounds, HW-REF). It covers batch 138's review fixes (ST-09-1, PT-09-2) and the `fdkit`
  swap order (every FD case).
- Measured on this workstation (AMD Ryzen 9 3900XT, 24 logical CPUs; not a pass off REF-SRV/REF-CPU4), from
  `metrics.json` `measurements`: PT-09-1 5.57 jobs/s, 79.5 ms per job above FD, peak RSS 33.2 MiB, CPU 5.6% of a
  core; PT-09-2 3.54 then 7.57 jobs/s, ratio 2.14; PT-09-3 peak RSS 13.6 MiB for the 1 GiB input.
- An earlier run of the same cases failed PT-09-2 once: a job `succeeded` at attempt 2 (discovered row 7), fixed in
  `fdkit`. The first runs of this batch could not build: Docker's store after the reboot (gotcha
  `containerd-can-start-before-develop-is-mounted`).
- Consumer unit selftests: 55 passed (8 new: `test_blockkit.py`, the reporter's `measurements`, the swap order);
  e2e-ctl host unit tests: 94 passed (6 new, `test_ctl_usage.py`).
- CI-parity: PASS (`scripts/ci/check-pinning.sh`: 0 unpinned in 4 compose files; `test-no-quiet-flags.sh` OK; e2e-ctl
  `python3 -B -m unittest`: 94 OK; consumer unit selftests 55 passed).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | DS-25 "committed as a video input": the API types a file from its first bytes only (03 `sniff.rs`, AC-47), so a dense random file is no video. | AC-2 | DS-25 starts with an MP4 `ftyp` head; the rest is the seeded stream. FD probes it, no real decoder reads it. | clear |
| 2 | FD hashes a job's whole input before its first answer; H2's decoder silence is 1 s and 1 GiB took about 0.5 s to hash here. | AC-2 | PT-09-3 runs the worker variant `silence-default` (20 s, the product default), so the harness's own cost cannot fail the job. | clear |
| 3 | "One supervisor" has two slots; the interactive slot is image-only. Per-job supervisor time above FD time is only separable from wall time with one slot busy. | AC-1 | The interactive lane is gated out: one slot, FD time per job = two renders of 50 ms. The budget note (10,000 photos in 15 min with 2 slots) is about 6 jobs/s per slot, the PT-09-1 target. | clear |
| 4 | "DS-03 size" is 2.5-5 MB per photo. | AC-1 | 3 MiB: the fixture photo padded, with its own marker (2,000 job keys); two blocks per upload. | clear |
| 5 | "Peak RSS far below the input size (functional: no buffering)" has no number off REF-SRV. | AC-2 | Functional bound: under a quarter of the input (256 MiB); the 128 MiB bound is the NOT-RUN(HW-REF) case. | clear |
| 6 | Peak RSS by sampling `/metrics` can miss a short peak. | AC-1, AC-2 | The kernel's high-water mark (`VmHWM`) of the supervisor process, which has started fresh just before the run. | clear |
| 7 | A lane swap killed the supervisor after the decoder swap: an old supervisor that reconnected to the new FD in between could claim a queued job and die holding it (PT-09-2 phase two, 2026-11-27 15:20:29-31: one job `succeeded` at attempt 2). The supervisor behaved as specified; the harness raced. | AT/PT cases with queued jobs | `fdkit` kills the supervisor before the swap and starts it after (`FakeDecoderLane._swap`); PT-09-2 uses it. | clear |

## Next

The next ready implementation tasks in `todo/`; the next cumulative review is due after batch 142.
