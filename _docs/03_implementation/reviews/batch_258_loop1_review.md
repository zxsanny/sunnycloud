# Code Review: batch 258 (loop 1)

**Scope**: AZ-4520 part 2 | **Level**: medium | **Verdict**: PASS after fixes

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | High (Bug) | `status/board.rs` | `release_differs` started again at every report | Fixed: `status_release_differs_since` kept in the row, cleared when the releases match; tested |
| 2 | Low (Bug) | migration | Negative figures were not refused and read back as 0 | Fixed: check constraint on every figure and count |
