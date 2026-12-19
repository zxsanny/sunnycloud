# Review: batch 270 (loop 1), AZ-4700

`/code-review medium` on the working tree. 3 findings, all nits.

| # | Severity | Finding | Outcome |
|---|----------|---------|---------|
| 1 | nit | Delete forever on the vault asked the plain question | fixed: the confirmation says its files cannot be recovered; test added |
| 2 | nit | A failed "Show more" that the app does not report shows nothing | skipped |
| 3 | nit | A failed read of the vault root shows the unlock screen instead of the trash offer | skipped: notices report the fault, a reload fixes it |

Verdict: PASS.
