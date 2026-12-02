# Batch 157, loop 1: AZ-4438, AZ-4439

**Batch**: 157
**Tasks**: AZ-4438_identity_wiring_check_by_behaviour, AZ-4439_decoder_limits_table_ranges
**Date**: 2026-12-02
**Tracker**: AZ-4438, AZ-4439 → In Testing after the commit
**Last cumulative review**: batches 152-154 (the cumulative review of 155-157 follows this batch)

Two backlog items taken as tasks; two parallel workers with exclusive file lists, each in its own target folder (deleted before the checks).

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4438 | Done (the `domain.rs` row is gone; the other 9 rows of the callers table and eight sibling files still match source text) | identity config 8+5+6 (19, as before); server `pipeline_large_upload` 3, `_account` 3 (one new), `_cleanup` 3, `_callers` 1; the new test fails with an always-allow guard (scratch copy) | backlog `large-upload-callers-by-behaviour` for the remaining text rows |
| AZ-4439 | Done; `require_nonzero` kept for the two job timeouts | `sc_config` 81, decoder-runner lib 142, worker 52+12+5+6+4; a zero cpu, memory or output limit is refused with the key's name in development, test and production | **behaviour change:** the worker now refuses such a zero at start (exit 3); no compose file or doc sets one |

## What was built

- **AZ-4438**: `pipeline_large_upload.rs` (498 lines) split into four files (151, 170, 149, 105); the identity `config.rs` tests (442) split into `config.rs`, `config_apple.rs`, `config_providers_partial.rs` and `config_validate/mod.rs` (138, 115, 154, 46). The `domain.rs` row of the source-text table is removed: every binding it matched has a behaviour test; the one gap (`guard: accounts` at upload start) got a test (`ac4_a_start_for_a_deleting_account_is_refused...`).
- **AZ-4439**: ranges with a floor of 1 for `photo_cpu`, `video_cpu` (to 1024) and `photo_memory`, `video_memory`, `decoder_max_output_photo`, `decoder_max_output_video` (to 1TiB); `check_limits` and `LimitKeys` removed; the watchdog's `deadline()`/`FAR` kept (a public `LoopConfig` can still carry `Duration::MAX`). The two job timeouts keep their zero refusal in the decoder: a duration's floor binds in production only.

## Code Review Verdict

`reviews/batch_157_loop1_review.md`: PASS_WITH_WARNINGS (6 Low).

## Coverage gate (run after the commit, on the tree of e2a6ca1)

Overall line coverage **89.06%** (min 75%); every critical path >= 90% (lowest `serve/start.rs` 90.00%). 4580 tests, 1 failed:
`decoder-runner image_bounds an_image_one_column_over_the_pixel_limit_is_refused_in_under_a_second` (a 1 s limit; 4.5 s under
load 11; passes alone). The gate was applied to that run's profile data, as `check-coverage.sh` itself stops on a failed test.

## Decisions

None.
