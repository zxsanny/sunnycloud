# Code Review Report
**Batch**: AZ-4739_storage_machine_enrolment | **Date**: 2026-12-22 | **Verdict**: PASS

Reviewed: every changed file of the batch, against the task's six criteria, ADR-014, ADR-015 and decisions D67 to D70.

| Criterion | Where it is met | Test |
|---|---|---|
| AC-1 one-time code, 15 minutes, hashes only, one join per code | `JOIN` is one conditional update | `join.rs`, `token.rs` |
| AC-2 who may lend | account hook `initialize` / `initialize_signed_up`, `MAY_LEND_LOCKED` | `people.rs` |
| AC-3 own computers only, administrator sees all | owner id inside `REMOVE`, `DELETE_WAITING` and `LIST` | `people.rs` |
| AC-4 removed or owner not active | `standing`, read from the row on every call | `token.rs` |
| AC-5 the other kind's credentials | the prefix is part of the hashed text and checked first | `token.rs` |
| AC-6 restore of an older database | `epoch_at_join` against the epoch in force | `token.rs` |

## Findings

None open. Found and fixed before this report: the permission row was writable in system scope only, while an account is
also set up in its own scope; `pipeline_small_batch` and `pipeline_large_upload_cleanup` caught it.

Security notes for the loop's audit: a removed computer keeps its token hash, and that token gives nothing but the order
to erase; every refusal is one answer and never means "erase"; a device token cannot add or remove a computer.
