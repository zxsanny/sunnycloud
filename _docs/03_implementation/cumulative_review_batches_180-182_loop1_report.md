# Cumulative review, batches 180-182 (loop 1)

**Date**: 2026-12-10
**Range**: after `544a4b5` (batch 179) through the commit of batch 182
**Batches**: 180 (AZ-3905 change applier), 181 (AZ-3907 placeholders, locks, hashing budget), 182 (AZ-3918 hostile names)
**Verdict**: PASS (three findings, all fixed in the commit of batch 182)

## Findings

| # | Severity | Category | Where | What | Fix |
|---|----------|----------|-------|------|-----|
| 1 | High | Bug | `pair_worker/deletes.rs`, `still_gone` | A synced file that the user renames to a name the server does not accept was deleted on the server, with everything in it for a folder. The hint of the new name is dropped, so only "the old path is gone" was left | The worker finds the file by its id under such a name and sends no delete (D29); test `a_name_the_server_does_not_accept_deletes_nothing_there` |
| 2 | Medium | Bug | `change_applier/holds.rs`, `restore` | A held delete that the user takes back used the name on disk (`a%3Ab`) as the name on the server (`a:b`) | `Entry::server_name()`, the one place that knows; test `a_delete_taken_back_brings_the_name_of_the_server_back` |
| 3 | Low | Maintainability | `platform_fs` callers | "List this folder, or the root" was written out in seven places | `PlatformFs::walk_folder` |

## Cross-batch checks

- **One canonical path.** Every server name of a local file comes from `Entry::server_name()`. Every change of the server reaches the disk through `change_applier`, every local one the server through `pair_worker`; both look at the disk under the same `PairLink` lock.
- **What is "gone".** Three reasons keep a missing path from being a delete: the content is only in a cloud (181), the folder cannot be listed (180, 181), the file has a forbidden name (182). All three are decided before the delete guard counts.
- **Contracts.** `ipc_schema`, the server and the sync core are unchanged in this range. The missing list of files that cannot be synced is D30.
- **Index.** The unused state `name_escaped` is gone. No version of the daemon was ever released, so no index needs a migration.
- **Privacy.** No log line above DEBUG carries a user's path or file name.
- **Dependencies.** No new crate; three more features of `windows-sys`.
- **File length.** No touched file passes the cap of 500 lines.

## Carried items

- The daemon binary does not start these parts yet; the pipeline tasks AZ-3669 and AZ-3670 do, with the legs against the real server (IT-14-9, IT-14-10, IT-14-14, PT-14-2, FT-N-51).
- A name that is not valid UTF-8 is only counted. A synced file renamed to one still counts as deleted and goes to the server's trash.
