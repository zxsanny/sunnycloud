# Deletions reach a data server late, a mass deletion stops them, and a deleted account is erased everywhere

**Task**: AZ-4514_removal_delay_and_mass_delete_stop
**Name**: Removal delay and mass-delete stop
**Description**: Each data server removes a copy only after a delay measured by its own clock, stops all removals when unusually many user files disappear at once, and still erases a deleted account within 15 minutes
**Complexity**: 3 points
**Dependencies**: AZ-4513_copy_engine
**Component**: 21 data_server
**Tracker**: AZ-4514
**Epic**: AZ-4508 (E-33)

**Owns**: requirement T4 for step 1: a data server keeps removed items at least as long as the main server does, settled by D12 (30 days, release floor 7). Requirement T3 for data servers: account deletion is not delayed, settled by D13 (AC-27 holds on every data server). The 30-day trash for users is step 2.

## Problem

If a copy follows the main server's deletions at once, a bug, a wrong clock or a wrong setting on the main server destroys both. But a deleted account must still be gone from every machine within 15 minutes (AC-27).

## Outcome

- A copy outlives its original by a configured delay (default 30 days) on each data server.
- A sudden mass deletion freezes removals on that data server until the admin looks. The admin sees the freeze through the status (AZ-4520) on the admin page's Health tab; releasing it or keeping the files is an operator command only in the copy slice (wired by AZ-4521), with no route or admin-page action.
- A deleted account is erased on every data server within 15 minutes, also during a freeze.

## Scope

### Included
- Per data server: noticing that the main server no longer keeps a file, the delay, the clock and lag holds, the stop and its release, the account erasure of D13.

### Excluded
- The 30-day trash and any restore by a user; dated database copies (11); alarm delivery (12).

## Acceptance Criteria

**AC-1: Delayed by its own clock**
Given a file the main server has removed after its retention
When a data server first sees it gone
Then that data server records the moment on its own clock and removes its copy no earlier than the configured delay (default 30 days) after it, whatever the main server's clock or retention says

**AC-2: Back again**
Given a file waiting for removal that the main server lists again
When the data server sees it
Then it stays, without being transferred again

**AC-3: Mass deletion**
Given 200 or more distinct user files (the configured threshold) seen gone within a rolling 24 hours (the configured window); previews and transcodes are not counted, nor are files erased under AC-6
When the data server sees them
Then no copy is removed, not even one already due, except the account erasure of AC-6; an alarm state is set, copying of new files continues, and this survives a restart until the admin releases it or keeps the files

**AC-4: Release**
Given a stop on one data server
When the admin releases it for that data server
Then removals there resume, each still honouring its own delay; other data servers are not affected

**AC-5: No view is not a deletion**
Given the main server's list is empty, partial, unreadable, or the replica is being rebuilt
When the data server evaluates removals
Then nothing is treated as removed

**AC-6: Account deletion erases within 15 minutes (D13, AC-27)**
Given an account carrying the explicit account-deleted mark in the replicated database (the account marked as being deleted, or its audit event)
When a data server sees the mark, including while a mass-deletion stop is in force
Then that account's copies are gone from it within 15 minutes, without the delay and without counting toward the threshold; a data server that is offline erases them when it reconnects, the 15 minutes counted from reconnection

**AC-7: No mark, no erasure**
Given an account's rows or files that are merely missing, without the account-deleted mark
When the data server evaluates removals
Then they are treated as ordinary removals: delayed by AC-1, counted by AC-3, held by AC-5

**AC-8: Clock and lag holds (D12)**
Given the data server's clock differs from the main server's by more than an hour, or its database copy is behind (as AZ-4518 measures it)
When removals are due
Then they wait until both hold again; account erasure under AC-6 is not held

**AC-9: Delay floor**
Given the admin sets a delay below 7 days
When the setting is applied
Then it is refused with the reason (a data server keeps removed items at least as long as the main server, AC-30)

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | delay with the injectable clock and a skewed main-server time | removed only when its own delay passed |
| AC-2 | file reappears | kept, not transferred |
| AC-3 | 199 and 200 distinct user files in a rolling window, previews and transcodes on top, then restart | stop at 200 only, previews not counted, state kept |
| AC-3, AC-6 | account erasure during a stop | erased, stop stays, not counted |
| AC-4 | release on one of two data servers | due files removed there, others wait, other server unchanged |
| AC-5 | empty, partial and failed views | nothing marked |
| AC-6 | mark seen online, and mark seen after reconnect | erased within 15 minutes of seeing it |
| AC-7 | account rows missing without the mark | delayed and counted, not erased |
| AC-8 | clocks an hour and a minute apart; copy behind | removals held; erasure not held |
| AC-9 | delay of 6 days | refused |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests; owner's testing direction | - | - | |

## Constraints

- Everything here is per data server, keyed by its id: its own clock, waiting list, counts, stop and release. Nothing assumes exactly one data server; with none enrolled, nothing runs.
- The bookkeeping (what waits for removal, since when, the stop) is kept on the data server, never only in the replicated database (ADR-019).
- Delay, threshold and window are configuration with the defaults of D12 (30 days, 200 user files, 24 hours); none is hard-coded.
- The copies waiting for removal still count against the space limit and are not evicted early.

## Insertion points (existing code)

New component; the main server's own removal is `src/components/04_blobstore/src/gc_sweeper/` after `SUNNYCLOUD_RETENTION`, with removal reasons in `gc_queue/mod.rs` (`account_deleted`; `derived_removed` covers previews and transcodes); account erasure on the main server is `07_admin` with `Due::Now`; the desktop guard's number is `desktop_mass_delete_threshold` in `src/shared/config/src/table.rs`.

## Risks & Mitigation

**Risk 1: A large honest cleanup trips the stop**
- *Risk*: removals stay frozen and fill the disk.
- *Mitigation*: the alarm names the count; release is one operator command (command line only in the copy slice).

**Risk 2: A wrong or forged account deletion erases every copy**
- *Risk*: no undo once the data servers have erased (D13).
- *Mitigation*: erasure acts only on the explicit account-deleted mark (AC-6, AC-7); accepted by the owner with D13.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: account erasure on every data server is irreversible; a wrong or forged deletion erases both copies (D13) | Owner | accepted (D13) | High |
| Delayed bytes are useless without the deleted record and its wrapped key (ADR-019 C3) | task AZ-4519 | resolved by D12 (dated copies kept 37 days) | High |
| Dated database copies keep a deleted account's names and wrapped keys until they expire (D12, D13) | task AZ-4519 | accepted | Medium |

## Notes from the cumulative review of batches 164-166 (2026-12-06)

- **Copies waiting for removal must count as held space** (review finding 10). The copy engine's space rules read 04's `volume_usage`. A copy this task keeps back for the removal delay must stay counted in `held_bytes`: either it keeps its installed name while it waits, or 04's volume walk also counts the parked `.gc` files. Otherwise a data server near its space limit fills its disk with new copies while old ones wait.
- **Clear what an old enrolment left behind.** After a revoke or a restore the data server enrols under a new id. The receiver state folder and the copy staging folder of the old id are left on disk (`<state>/<old id>/`, `<staging>/<old id>/`). This task removes them when it removes the old id's copies.

## Design (D23, settled 2026-12-06)

- **Account and kind are recorded at install.** `copy/record_repo.rs` also returns the file's `account_id` and whether it is a preview or transcode (a `derived` row names it, or its `blob_gc` reason is `derived_removed`). After 04's `offer` answers `Installed` (or `KeptHeld` for a copy not yet recorded), the data server appends one line (blob id, kind) to `<state root>/<data server id>/owners/<account id>`, owner-only, appended and synced. A held copy with no line is filled in from the replica while its row exists; one whose row is already gone counts as a user file of unknown account.
- **Gone is decided from batched replica lookups by blob id**, walking the held ids in pages with a per-step budget, never from the wanted list (a revoked or unknown data server gets an empty last page). Hold everything (AC-5) when the replica is unreadable, behind (the lag port AZ-4518 implements), or shows no `blobs` rows while the volume holds copies.
- **The waiting list** keeps, per waiting copy, its first-seen time on the data server's own clock and its kind, as owner-only files. The rolling 24-hour count of AC-3 is the waiting user files first seen in the last 24 hours. The stop is one file (start time, count) and survives a restart; release and keep are methods the operator command calls (AZ-4521). Keep drops the waiting entries seen until the stop and records them as kept, so they are not counted again.
- **Account erasure** (AC-6, AC-7): each step reads which recorded accounts are marked (`deleting`, or the row gone and an `account_deleted` audit row names it; an audit row naming a live account that is not `deleting` is ignored), removes their copies and their owners file, also during a stop and without the clock and lag holds.
- **Clock and lag holds** (AC-8) are ports of 21: the main server's time as the link last saw it (AZ-4516, AZ-4521) and the replica lag (AZ-4518); tests use doubles.
- **04 gains two stored-form operations**: list the held blob ids in pages, and remove one held copy. A waiting copy keeps its installed name, so it stays counted in `held_bytes` (review finding 10).
