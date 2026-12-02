---
kind: queue-item
order: 500
source: found in the review of batch 157 (AZ-4438, finding F2)
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-02
scanned:
---
# The large-upload callers check and its sibling wiring checks stop matching source text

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
