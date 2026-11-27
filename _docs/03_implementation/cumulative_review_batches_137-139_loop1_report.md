# Cumulative Review, batches 137-139, loop 1

**Batches**: 137 (AZ-3879: ST-09-1, ST-09-2, ST-09-3, AT-09-1), 138 (AZ-4391: second supervisor pair, AT-09-2,
PT-09-2), 139 (AZ-4392: block upload, DS-25, supervisor usage, PT-09-1, PT-09-3) | **Date**: 2026-11-27 |
**Verdict**: PASS_WITH_WARNINGS (no Critical, High or Architecture finding left)

Scope: the union of the files of commits `4f25d14`, `80da6d2` and batch 139's change, all seven phases, with the
weight on cross-task consistency. Read-only agent pass, checked here against the code; batch 139's own findings are in
`reviews/batch_139_loop1_review.md`.

## Cross-task findings

| # | Severity | Category | Where | Title | Outcome |
|---|----------|----------|-------|-------|---------|
| 1 | High | Spec-Gap | PT-09-2 (138), PT-09-1 and PT-09-3 (139) | Measured values were printed only; a passing run kept none. | Fixed in batch 139 for all three (`record_measured`, `metrics.json` `measurements`). |
| 2 | Medium | Bug | PT-09-2 `run_phase` (138) | The start wait was not asserted. | Fixed in batch 139. |
| 3 | Low | Maintainability | worker suite (137-139) | Copies of the marked-photo helper, the gate script and `READY_SECONDS`. | Partly fixed in 139 (PT-09-1, PT-09-2 use `h2cases`); the rest accepted (unchanged behaviour). |
| 4 | Low | Maintainability | ST-09-3 (137) | The outcome split is printed, not recorded. | Accepted: a diagnostic, not a value its spec asks to record; the case asserts that both outcomes occur. |

## Checked and found fine

- Interfaces: `restart_worker(service)`, `worker_ops`/`wait_worker_readyz(service)`, the `lanes` and `two_pairs`
  fixtures and the e2e-ctl allow-lists are used the same way by the cases of all three batches.
- Cross-module state: each module's golden restore clears the jobs and blobs of the one before; FD records are
  removed when a lane is taken; the second pair is down before the next module.
- The `core` harness: after batch 138's review fix the secret scan reads the second pair's logs only where the stack
  defines it; nothing else names an h2-only service outside the h2 cases.
- No layer, import cycle or Public API issue: the changes are in the test harness (`tests/`) only.
- File lengths: none over 500 (largest `test_ctl_actions.py` 473).
