---
kind: queue-item
order: 100
source: found in the design of AZ-3901 (2026-12-10)
origin: agent
severity: high
depends_on: []
status: done
blocked_on:
created: 2026-12-10
scanned:
---
# A resumed small-file batch is sent unchanged, so a lost answer makes no duplicates

**Tracker**: AZ-4611. Done in batch 185. `resume_batches` only sends the saved commit again and reads no file; it does not
stage anything itself. The members that answer `upload_session_gone` go to the host with the results, and the host's
normal upload path puts them into a new batch. The desktop worker uses the same call now.

## Problem
`HttpSyncClient::resume_batches` stages the members of a saved batch first. A member whose file changed or is gone is
dropped, the record is shortened and committed under the same `commit_id` (`src/sync-core/src/small/run.rs`, `resume`
and `run_batch`). When the first commit had gone through and only its answer was lost, the server sees another request
under a known id and answers `commit_id_reused`. The results of the whole batch (up to 500 files) are lost, and new
files sent again land beside the first ones as conflict copies. `contracts/03_transfer/client_protocol.md` says "Never
change entries under a `commit_id`".

Read in the code, not reproduced. Android camera backup resumes this way at every start
(`src/mobile_backup/src/backup/mod.rs`, `resume_batches`); one photo deleted meanwhile is enough.

## Outcome
A resume first sends the saved commit unchanged. Only members that answer `upload_session_gone` are staged again, in a
new batch with a new id. A changed or missing file never alters a saved batch.

## Code sections
`src/sync-core/src/small/run.rs`; `src/sync-core/tests/small_upload_batch.rs`
(`a_member_whose_source_changed_is_not_staged_and_leaves_the_batch` asserts today's behaviour);
`src/mobile_backup/src/backup/mod.rs`; `contracts/13_sync_core/sync_api.md`.

## Acceptance checks
A 10-file batch whose commit answer was lost, with one file then deleted and one edited: the resume stores the results
of all 10, sends no second copy of any file, and the edited file is uploaded afterwards as a new revision of its node.

## Needs
none

## Constraints
The desktop pair worker (AZ-3901) does its own replay through `batch_commit`; if this lands first it uses this one.
