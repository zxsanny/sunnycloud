# Review: batch 269 (loop 1), AZ-4699

`/code-review medium` on the working tree. 4 findings.

| # | Severity | Finding | Outcome |
|---|----------|---------|---------|
| 1 | important | Erasing a vault root cleared `vault_id` on earlier-deleted members (FK `SET NULL`), which then showed as plain trash items with encrypted names | fixed: every deleted vault member is erased too; test added |
| 2 | nit | Thumbnails of erased files stay until the tombstone purge | skipped: in ADR-008 |
| 3 | nit | Children a late cascade marks skip the erase hooks (links stay, unopenable) | skipped: in ADR-008 |
| 4 | nit | Hook errors are faults, so a serialization conflict there is not retried | skipped: rare under the account lock |

Verdict: PASS after fix 1.
