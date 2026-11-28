# Batch 144, loop 1: AZ-4402

**Batch**: 144
**Tasks**: AZ-4402_remediate_decoder_log_job_id (closes AZ-3866 with it)
**Date**: 2026-11-28
**Tracker**: AZ-4402 and AZ-3866 → In Testing after the commit (read back)
**Last cumulative review**: batches 140-142 (the next is due after batch 145)

One worker (decoder and the shared logging crate); parent review, CI-parity and commit.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4402 | Done | `sc_observability` 41; `decoder-runner` 256 (+ `test-freeze` 262/263, a different load case each run, each passes alone); container suite 63/64 | the one container failure is the host-speed case of the Discovered table, not this change |
| AZ-3866 | Done (with AZ-4402) | ST-10-4 job-id case now gates and passes | PT-10-2 NOT-RUN(HW-REF), owner data sets NOT-RUN(DATA) (leftover) |

## What was built

`sc_observability` gains an optional `job_id` field (UUID only, like its other ids) and `job_span`; the decoder runner
takes the id from the job directory's last part (09 names it `<scratch root>/<job id>` from the job's UUID) and keeps
the span entered on the job thread and on the connection thread from the request until the reply (or the join when no
reply goes out). ST-10-4's job-id case dropped its `known_failure_` prefix and gates; it fails on the batch 143 images.

## Code Review Verdict

PASS_WITH_WARNINGS: `reviews/batch_144_loop1_review.md` (one Low accepted).

## Test Suite

- CI-parity: PASS. `rust-lint.sh` all 9 steps. Whole workspace under llvm-cov nextest: 4,474 tests, 4,472 passed, 2
  failed: `sc_db schema_state::a_changed_applied_file_...` ("tuple concurrently updated" on a cluster-wide role; the
  local tests share one PostgreSQL server, as in batch 141) and `decoder-runner poster_proofs::vips_reads_only_the_png_...`
  (`OutputInvalid` once, as `image_render` once in batch 141); both passed alone 3 of 3. Coverage gate on that run's
  data: 89.05% overall, all 16 critical paths at or above their floors. Vault, test-clock and http-api test-clock legs green.
- Decoder container suite on the batch 144 images: 63 of 64 (the host-speed S5 case, Discovered row 1).

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The gated S5 progress case needs a transcode over 30 s; on an idle host it takes 29.6-29.8 s and fails (also on the batch 143 images). | AZ-3849 S5 | Backlog `decoder-suite-host-speed-cases` (medium: a fast CI runner fails it). | clear |
| 2 | Two `test-freeze` host tests fail under parallel load and pass alone. | 10 tests | Same backlog item (run-alone group). | clear |
| 3 | The hostile-outcome line is written after the reply, so it carries no `job_id`; `job finished` before it does. | AZ-4402 AC-1 | As the AC words it. | clear |

## Commit

`[AZ-4402] [AZ-3866] Decoder log lines carry the job id`. Body: one line + `Loop: 1`.

## Next

No task in `todo/` is ready on this host without the owner: AZ-3971 waits for D11, AZ-4006 for D9, AZ-4008 for D13,
AZ-3799 for N1; the rest need Windows, macOS, an iPhone, Android devices or reference hosts. AZ-4003 (the Android
emulator harness) can run here (KVM works for this user) once the emulator images and Appium are installed; it is the
next item to start.
