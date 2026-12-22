# Code Review Report
**Batch**: AZ-4743, AZ-4744, AZ-4745 | **Date**: 2026-12-22 | **Verdict**: PASS

Read in full: `21/src/lender/*`, `21/src/copy/{intake,send,repair,source_repo}.rs`, the storage machine and data server
registries and `realtime/{lent_frames,session}` of 11, `server/src/commands/storage_machine.rs`, the setup package, the
lending pages. Against the three specs, ADR-014, ADR-015, ADR-019 and decisions D66 to D70.

| Rule | Where it holds |
|---|---|
| A repair is installed only after the server's own check | `Decider::complete` hands the staged file to 04's `offer` |
| A lent computer never stages more than the file has | `admitted` compares the stated length with the record on every piece |
| Only a proven copy of a computer in service may repair | `REPAIRABLE_BY_LENT`, read on every piece and again at the decision |
| A bad offer costs its sender the proof, nobody else | `not_proven` binds the machine and the file; receiving holds no shared lock |
| A refusal or an error erases nothing on the lent disk | the program erases only on an order |
| A member sees own computers only, an administrator all | the live list calls the same `own` and `all` as the routes; `all` applies the administrator rule |

## Findings

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | Medium / Bug | `storage-machine.sh pack` ended with an error after a good pack: the clean-up read a local variable of a function already left | fixed, found by the real run |
| 2 | Medium / Maintainability | the package named its image in a way `check-pinning.sh` refuses | fixed: a fixed name and a tag, as `deploy/data-server`; the named exception is in the check |
| 3 | Low / Maintainability | `command_config.rs` grew past 500 lines | fixed, its tests are in a file of their own |
| 4 | Medium / Bug | on the local stacks the server could not write the folder where a repair arrives (production mounts it) | fixed in `scripts/dev`, found by the real run |

`AdminPage.test.ts` was over 500 lines before this batch and grew by one line.

For the loop's security audit: staged parts of an offer that stops half way stay until the offer goes on, bounded by the
length of the file.
