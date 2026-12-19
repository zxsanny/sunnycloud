# Review: batch 271 (loop 1), AZ-4706

`/code-review medium` on the working tree, 2026-12-19. Verdict: PASS after fixes.

| # | Severity | Finding | Outcome |
|---|----------|---------|---------|
| 1 | nit | The new key could be shown over a vault locked during the save | fixed: session check |
| 2 | nit | The key screen did not say that the old key stopped working | fixed: `recoveryReplaced` line |
| 3 | nit | No test vector for `new_recovery_key` | skipped: with the iOS vault (task notes) |
