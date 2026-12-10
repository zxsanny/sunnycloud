# Cumulative review, batches 177-179 (loop 1)

**Date**: 2026-12-10
**Range**: `3ef2c68` (after batch 176) through `544a4b5`
**Batches**: 177 (AZ-3901 pair worker, AZ-3883 Windows autostart), 178 (AZ-3902 folder moves and case rules), 179 (AZ-4610 conflict revision and file time)
**Verdict**: PASS_WITH_WARNINGS (one finding, Medium, Bug; fixed in AZ-3905, whose rows depend on it)

## Finding

| # | Severity | Category | Where | What | Fix |
|---|----------|----------|-------|------|-----|
| 1 | Medium | Bug | `pair_worker/deletes.rs`, `send_deletes` | A folder deleted here is kept on the server when another device put something into it. It kept its entry but stayed missing on this disk, so what the other device put there could never be written here | The folder is made again at that moment; test `an_edit_on_another_device_beats_the_delete_and_keeps_its_folder` |

## Cross-batch checks

- **One canonical path.** Every upload, move and delete of the desktop goes through `pair_worker`; content is compared by hash in one place. The wire text of a time has one implementation (`sc_clock`), used by the server and both clients.
- **Contracts.** `CommitOutcome::ConflictCopy`, `BatchEntry`, `RevisionView` and `UploadRequest` changed together in Rust, the Kotlin bindings and the contract documents. No server route and no server schema changed.
- **Index.** Columns were added to `0001_init.sql`: no version of the desktop daemon was ever released, so no index exists that would need a migration.
- **Privacy.** No log line above DEBUG in the new code carries a user's path or file name.
- **Dependencies.** None new.
- **File length.** No touched file passes the cap of 500 lines, the generated bindings left out.

## Carried items

- The daemon binary does not start `LocalChanges` and `PairWorker` yet; the pipeline tasks AZ-3669 and AZ-3670 do.
- Against the real server and NOT-RUN here: IT-14-7 and the extended `real_stack/tree.rs`.
