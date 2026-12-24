# Code Review Report
**Batch**: AZ-4785, AZ-4786 | **Date**: 2026-12-23 | **Verdict**: PASS

## Findings
None open.

## Found and fixed during the review
| # | Severity | Category | Where | What |
|---|----------|----------|-------|------|
| 1 | Medium | Performance | `change_applier/downloads.rs` | 32 downloads of 20 MiB files took 6 to 24 % longer than 4 and twice the memory. `sync-core` now fetches 4 files of more than one block at once |
| 2 | Low | Style | `change_applier/downloads.rs` | a helper that always answered `Ok` was folded into `fetch` |

## Checked
- Spec: AC-2 to AC-5 have a test each, AC-1 and AC-6 are measured (batch report). No timer and no performance test is in the product.
- `when_the_server_is_gone_the_rest_waits_for_it` uses 100 files now, not 10: with 32 at once ten files no longer show that the rest waits. The assertion is the same.
- A panic in `seal` ends the pass as a panic in `settle` did (`JoinError` to `Stop::Panicked`).
- Layers: the daemon and sync-core keep their public API; no new dependency.
