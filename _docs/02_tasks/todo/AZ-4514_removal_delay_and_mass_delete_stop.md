# Deletions reach the data server late, and a mass deletion stops them

**Task**: AZ-4514_removal_delay_and_mass_delete_stop
**Name**: Removal delay and mass-delete stop
**Description**: The data server removes a copy only after a delay measured by its own clock, and stops all removals when unusually many files disappear at once
**Complexity**: 3 points
**Dependencies**: AZ-4513_copy_engine
**Component**: 21 data_server
**Tracker**: AZ-4514
**Epic**: AZ-4508 (E-33)

**Owns**: requirement T4 for step 1 (proposed): a data server keeps removed items at least as long as the main server does. The 30-day trash itself is step 2.

## Problem

If the copy follows the main server's deletions at once, a bug, a wrong clock or a wrong setting on rig destroys both.

## Outcome

- A copy outlives its original by a configured delay.
- A sudden mass deletion freezes removals until the admin looks.

## Scope

### Included
- Noticing that the main server no longer keeps a file, the delay, the stop and its release, the account-deletion rule of OP-5.

### Excluded
- The 30-day trash and any restore by a user; dated database copies (11); alarm delivery (12).

## Acceptance Criteria

**AC-1: Delayed by its own clock**
Given a file the main server has removed after its retention
When the data server first sees it gone
Then the copy is removed no earlier than the configured delay after that moment on the data server's clock, whatever the main server's clock or retention says

**AC-2: Back again**
Given a file waiting for removal that the main server lists again
When the data server sees it
Then it stays, without being transferred again

**AC-3: Mass deletion**
Given more removals than the configured threshold inside the configured window
When the data server sees them
Then no copy is removed, not even one already due, an alarm state is set, copying of new files continues, and this survives a restart until the admin releases it or keeps the files

**AC-4: Release**
Given a stop
When the admin releases it
Then removals resume, each still honouring its own delay

**AC-5: No view is not a deletion**
Given the main server's list is empty, partial, unreadable, or the replica is being rebuilt
When the data server evaluates removals
Then nothing is treated as removed

**AC-6: Account deletion (proposed, per OP-5)**
Given a deleted account while both machines are linked
When the answer of OP-5 is "no delay for account deletion"
Then its copies are gone from the data server within 15 minutes (AC-27) and do not count toward the mass-deletion threshold; otherwise the recorded answer is applied and tested instead

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | delay with the injectable clock and a skewed main-server time | removed only when its own delay passed |
| AC-2 | file reappears | kept, not transferred |
| AC-3 | threshold exceeded, then restart | nothing removed, state kept |
| AC-4 | release | due files removed, others wait |
| AC-5 | empty, partial and failed views | nothing marked |
| AC-6 | account deletion per the recorded answer | as recorded |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests; owner's testing direction | - | - | |

## Constraints

- Delay, threshold and window are configuration; their defaults come from OP-5, none is hard-coded.
- The copies waiting for removal still count against the space limit and are not evicted early.

## Insertion points (existing code)

New component; the main server's own removal is `src/components/04_blobstore/src/gc_sweeper/` after `SUNNYCLOUD_RETENTION`; account erasure is `07_admin` with `Due::Now`.

## Risks & Mitigation

**Risk 1: A large honest cleanup trips the stop**
- *Risk*: removals stay frozen and fill the disk.
- *Mitigation*: the alarm names the count; release is one admin step.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: delayed deletion against AC-27 (D1, D3) | Owner (OP-5) | open | High |
| T3 and T4 are proposed, not confirmed | Owner | open | Medium |
| Delayed bytes are useless without the deleted record and its wrapped key (ADR-019 C3) | task AZ-4519 | open | High |
