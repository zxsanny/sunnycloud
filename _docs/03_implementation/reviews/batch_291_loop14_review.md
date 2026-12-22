# Code Review Report
**Batch**: AZ-4740, AZ-4741, AZ-4742 | **Date**: 2026-12-22 | **Verdict**: PASS

Read in full: `21/src/lent/{janitor,mod,plan,repo,step_repo}.rs`, `04/src/stored/answer.rs`,
`11/src/registry/storage_machine/{mod,machine,people}.rs`, the migration. Against the three specs, ADR-014, ADR-015 and
decisions D66 to D69.

| Rule | Where it holds |
|---|---|
| A copy is on record before its first byte leaves | `HAND_OUT` before `open_stored` |
| Only assigned files leave, 64 MiB at a time | `HAND_OUT`, `MAX_LENT_RANGE` |
| Proof cannot be borrowed from the server | nothing is handed out while a question is open; a hand-out ends the proof |
| A damaged own file fails nobody | `OwnFileDamaged` gives no verdict |
| Silence erases nothing | only `erase_ordered_at` and a removal order erasing |
| A computer acts for itself only | every statement binds the id its token named |
| Administrator calls are refused to others | route class and the port's own check |

## Findings

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | Medium / Spec-Gap | a proven copy stayed proven when later questions ran out unanswered; AC-3 wants "unknown" | fixed, `UNPROVE_EXPIRED`, tested |
| 2 | Medium / Maintainability | the job's interval was a constant, unlike every other job | fixed, `lent_copies_interval` |

For the loop's security audit: `held` lets a hostile computer add many unknown-file rows, bounded by the route limits
only; a removed computer keeps its rows until it reports erasing; `SHRINK` orders erasing when a computer reports a lower
limit, which touches that computer's copies only.
