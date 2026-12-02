# The large-upload callers check and its sibling wiring checks stop matching source text

**Task**: AZ-4451_pipeline_wiring_checks_by_behaviour
**Name**: The large-upload callers check and its sibling wiring checks stop matching source text
**Description**: The large-upload callers check and its sibling wiring checks stop matching source text
**Complexity**: 3 points
**Dependencies**: AZ-4438, AZ-4446
**Component**: server tests
**Tracker**: AZ-4451
**Epic**: AZ-3647
**Ref**: backlog `large-upload-callers-by-behaviour`

The Problem, Outcome, Code sections and Acceptance checks below are the backlog item's own; the acceptance checks are this task's ACs.

## From backlog `large-upload-callers-by-behaviour`

## Problem
`src/server/tests/pipeline_large_upload_callers.rs` still pins exact production source text in all 10 of its rows (the
`domain.rs` row went in batch 157), and eight sibling `pipeline_*.rs` files use the same `wiring::missing_callers` helper
(`pipeline_download`, `_scrub`, `_change_feed`, `_small_batch` and others). The rows for `root/lists.rs` (for example
`"MediaEnqueueEffect::new("`) and `root/api.rs`, the same kind of fragility that broke the `domain.rs` row in batch 152.

## Outcome
Each row is replaced by a behaviour check over the real binary (the scheduler runs the reaper: the AC-5 test already proves
it; the media enqueue effect: the jpeg commit test), and the text table is removed.

## Code sections
`src/server/tests/pipeline_large_upload_callers.rs`, `src/server/src/root/{lists,api}.rs` (read only).

## Acceptance checks
Renaming a binding in `root/lists.rs` or `root/api.rs` does not break any test; a missing wiring still does.

## Needs
none

## Constraints
No test is deleted without a behaviour test covering the same binding.
