# FirstSyncMerger and resume after kills

**Task**: AZ-3906_first_sync_merger
**Name**: First-sync merger
**Description**: Merge a local tree and a server tree by `name_key` when a pair is first connected, after an index rebuild and after `ResyncRequired`: local-only uploads, server-only downloads, equal content links with 0 bytes sent, different content uploads the local file so the server names a conflict copy and then downloads the server version; nothing is deleted and an interrupted merge resumes from the index
**Complexity**: 5 points
**Dependencies**: AZ-3891_local_index_store, AZ-3892_platform_fs_linux, AZ-3901_decide_from_disk_pair_worker, AZ-3905_change_applier, AZ-3960_sync_tree_operations, AZ-3767_sc_names; notes: E-31/c18 (test epic E-31, decomposed at greenfield Step 9)
**Component**: 14 desktop_daemon
**Tracker**: AZ-3906
**Epic**: AZ-3625 (E-24)
**Ref**: E-24/c13

## Dependencies

### Document Dependencies
- `_docs/02_document/contracts/13_sync_core/sync_api.md` — `list_children` (files carry `content_hash`) (E-23/c08 contribution).
- `_docs/02_document/contracts/shared_names/sc_names.md` — `name_key` (E-05/c01).

## Problem

Connecting a folder that already has files to a server folder that also has files is the riskiest moment of sync: a naive client either overwrites one side or uploads everything again. AC-31 requires, for 1,000 local files of which 200 collide (100 identical, 100 different): 0 files lost, 0 identical bytes uploaded, exactly 100 conflict copies. The same rule must run after a lost index and after a server restore (AC-41), and survive the daemon being killed in the middle (NFT-RES-18).

## Outcome

- Both trees enumerated by `name_key` (server listings through `list_children` carry `content_hash` for files).
- Local only: upload. Server only: download (verified path of E-24/c12b). Equal hash: the entry is linked in the index with 0 bytes sent, compared against the listing's `content_hash` with no extra call.
- Different content: the local file is uploaded as a new file at that name; the server answers with a conflict copy it names itself; the local path is replaced by the server version only after the upload is acknowledged (dirty-path rule); the copy comes back through the feed.
- Case-colliding local names on a case-sensitive file system lose neither file.
- Nothing is deleted on either side.
- Progress is kept in the index so a killed merge resumes to the same end state.
- Called on `add_pair` for a non-empty root or server folder, after `rebuild`, and by the feed loop on `ResyncRequired` (E-24/c12a).

## Scope

### Included
- The merge rule, its resume, and its use of the index, `list_children`, the pair worker's upload and the applier's download.

### Excluded
- Who triggers it (E-24/c19 on `add_pair`, E-24/c12a on resync, E-24/c06 on rebuild); hashing and transfer mechanics (E-23).

## Acceptance Criteria

**AC-1: Collisions merged safely (AC-31)**
Given DS-13: 1,000 local files; the server folder has 100 identical and 100 different paths
When the pair is added
Then 0 files are lost, 0 bytes are uploaded for the 100 identical files (proxy log), exactly 100 server-named conflict copies exist, and all 1,000 local files are present at the end

**AC-2: Replace only after the upload ack**
Given one different-content path
When the merger processes it
Then the order is: local upload acknowledged, then the server version downloaded and renamed into place; the local content is never lost if the process stops between the two

**AC-3: Resume after kills (NFT-RES-18)**
Given the same merge killed at 25%, 50% and 75%
When the daemon restarts each time
Then the merge resumes from the index and reaches the same end state as AC-1, with no duplicate upload of an already-acknowledged file

**AC-4: Nothing is deleted**
Given server-only and local-only files on both sides, at a first connection, after an index rebuild or after a restore
When the merge runs
Then 0 `delete_node` calls and 0 local deletions or trash moves occur

**AC-5: Case collisions on a case-sensitive root**
Given local `A.txt` and `a.txt` on ext4 and a server folder with `a.txt`
When the merge runs
Then neither local file is lost and the server holds both contents (one as a conflict copy)

**AC-6: Merge after resync (AC-41)**
Given the feed loop's `ResyncRequired` handling after a database restore
When the merger runs
Then local-only files upload, server-only files download, and nothing is deleted

**AC-7: Away for more than 90 days (D25)**
Given `ResyncRequired` with the reason `below_purge_horizon`
When the merger runs on a complete listing
Then a synced, unchanged file that is missing on the server goes to the trash through the DeleteGuard (200 or more wait for an answer), an edited or new one uploads, and a page that fails deletes nothing
And a pair that still owes its merge after a restore does that one first, which deletes nothing

## Non-Functional Requirements

**Reliability**
- Unit coverage target 90% on this module (E-24 Testing Strategy).

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | Fake listing with `content_hash`; local-only, server-only, equal, different | Upload, download, link with 0 bytes, upload then download |
| AC-2 | Order of upload ack and replace | Replace only after ack |
| AC-3 | Kill points with a fake `SyncApi`, reopen the index | Same end state; no repeat upload |
| AC-4 | Any mix | 0 deletes |
| AC-7 | Reason `below_purge_horizon` against `epoch_changed`; a failed page; an owed restore merge | Trash only for the first, complete and not owed |
| AC-5 | Case-colliding local names on a case-sensitive pair | Both kept |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-3 | DS-13; server pre-seeded; `e2e-ctl` kill at 25%, 50%, 75% | IT-14-11, AT-14-2 | 0 lost; 0 identical bytes; 100 copies; same end state after kills | AC-31, FT-P-54, NFT-RES-18 |
| AC-6 | DB restored from an older backup | IT-14-13 merge half | Local-only up, server-only down, no deletes | AC-41, FT-P-13 |
| AC-7 | Device offline 91 days (test clock) | IT-14-13 merge half | Files deleted elsewhere are in the trash, offline edits are uploaded | AC-41, FT-P-14, NFT-RES-08 |

## Constraints

- IT tier: the module runs in-process with the real platform layer, the real LocalIndex and the real `HttpSyncClient` against the server container (profile `desktop`); runs of the whole daemon binary belong to E-24/p01..p03.
- The daemon never chooses a conflict-copy name (ADR-005); a new-file collision gets its name from the server.
- `lookup_revisions` and `server_has_hashes` are not used.

## Risks & Mitigation

**Risk 1: Listings without `content_hash`**
- *Risk*: an older server listing omits the hash and every collision becomes a conflict copy.
- *Mitigation*: the E-24 assumptions require `content_hash` on every file in a listing (E-21, 13 `list_children`); the behaviour for a file listed without it is flagged below.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| NFC versus NFD names (G-1) decide whether two such names collide | Owner | open | Low |
| What the merger does with a server file listed without `content_hash` is not stated | E-24 / E-21 | closed: it is never linked; the local file is uploaded as a new one and the applier leaves the unusable row out, with an error in the log | Low |
| FT-P-14 expects files deleted on another device to disappear from a device that was offline 91 days; AC-4 here and `system-flows.md` upload them again | Owner, D25: to the trash, AC-7 (card `_docs/02_task_plans/az-3906-first-sync-merger/decisions.md`) | closed 2026-12-11 | High |
| A file edited offline whose node the server has purged: the upload answers `NotFound`, which the pair worker stores as `refused`, so the edit would never be sent (NFT-RES-08 file Q, AC-8). The resync has to take the node id from entries the server does not have any more, so they upload as new | Design of this task | closed: the merge takes the node from such an entry (`first_sync/known.rs`) | High |
| With an index, matching by name only is not enough: a folder renamed elsewhere would be uploaded under its old name, and a clean file at an old revision would become a conflict copy (NFT-RES-08, "rename applied"). The resync has to match by node id first | Design of this task | closed: matched by node first (`first_sync/known.rs`), then by name | High |
| A pair that was paused or without its root during a restore still owes its merge when the cursor of the account moves on; a later resync for another reason must not hide that | Design of this task and AZ-3904 | closed: `pair.merge_owed`, kept per pair; *keep all* wins | High |
| A folder deleted and revived between two reads of the feed shows only as "live" (`change-feed.md`), so a client that was behind does not learn that it has to list it again | Design of AZ-3904 and AZ-3906 | open | Medium |

## Handover to the feed loop (AZ-3904) and the daemon root (AZ-3668)

- `FirstSyncMerger::merge` returns true when it merged: the pair then needs a rescan (it finds what has to be uploaded), and the feed has to be read to its end before `ChangeApplier::apply`.
- `LocalIndexStore::owe_merge(kind, head)` stores the new cursor and the owed merge of every pair in one transaction. The head of the feed is read before it, the merges come after it.
- `FirstSyncMerger` and `ChangeApplier` take the same `Arc<ApplierSetup>`; the pair worker has the same `PairLink`.
