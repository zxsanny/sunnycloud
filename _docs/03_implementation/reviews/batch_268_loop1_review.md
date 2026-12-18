# Review: batch 268 (loop 1), AZ-4698

`/code-review medium` on the working tree. 4 findings.

| # | Severity | Finding | Outcome |
|---|----------|---------|---------|
| 1 | important | Listing offered files until deletion + 30 d while their content was due earlier (deleted before the release) | fixed: listed only while in `blob_gc`, `restorable_until` = earlier of the two; test added |
| 2 | nit | Folders cascaded before the release restore empty; contents listed apart | skipped: transitional, in ADR-008 consequences |
| 3 | nit | One collected file refuses the whole folder restore | skipped: v1 limit, in ADR-008 |
| 4 | nit | A large folder restore is one transaction, one reinstate per file | skipped: named risk, in ADR-008 |

Verdict: PASS after fix 1.
