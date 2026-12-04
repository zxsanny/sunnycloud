# Dated database copies outlive a wrong deletion

**Task**: AZ-4519_dated_database_copies
**Name**: Dated database copies on the data server
**Description**: The data server keeps dated copies of the database at least as long as it delays file removals, so a delayed file can still be opened
**Complexity**: 2 points
**Dependencies**: AZ-4514_removal_delay_and_mass_delete_stop, AZ-4518_database_replication_and_lag_alarm
**Component**: 21 data_server
**Tracker**: AZ-4519
**Epic**: AZ-4508 (E-33)

**Proposed, not asked of the owner** (ADR-019 C3, OP-5). Drop this task only with the owner's word that a deletion repeated by replication may be final.

## Problem

Continuous replication repeats a wrong deletion within seconds, and the deleted record holds the wrapped key of the file. The delayed copy of the bytes would then be unreadable.

## Outcome

- Every file still waiting for removal has a dated database copy that can open it.

## Scope

### Included
- Taking dated copies from the data server's replica at a configured interval, expiring them, freezing expiry during a mass-delete stop.

### Excluded
- Restoring them into the live site (done by hand, tried in 17), encryption of the copies beyond the data server's own protection, backups to a third place (need N6).

## Acceptance Criteria

**AC-1: Kept long enough**
Given the configured delay for removals
When dated copies expire
Then none is removed while a file removed after it was taken still waits for removal

**AC-2: Frozen in a stop**
Given a mass-delete stop
When copies would expire
Then none does until the admin releases the stop

**AC-3: Opens a delayed file**
Given a file removed on the main server within the delay
When the dated copy from before the removal is read
Then it holds the file's record and wrapped key, and the held bytes pass verification against it

**AC-4: Failure is visible**
Given a dated copy that could not be taken or read back
When it happens
Then an alarm state is set and older copies are not expired in its place

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | expiry rule with the injectable clock | nothing needed is expired |
| AC-2 | expiry during a stop | nothing expires |
| AC-4 | failed copy | alarm, older copies kept |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-3 | manual, once, during the drill (17) | delayed file against an older copy | verifies | |

## Constraints

- Dated copies are readable by the data server's account only (as S1-6).
- Interval and retention are configuration; they count against the space on zxstation, not against the file limit.

## Insertion points (existing code and docs)

`_docs/02_document/deployment/deployment_procedures.md` section "Backup and restore" (dump and restore commands, ordering rule).

## Risks & Mitigation

**Risk 1: Copies keep data of a deleted account**
- *Risk*: names and wrapped keys of an erased account survive in older copies.
- *Mitigation*: the owner decides it with OP-5.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: older copies hold wrapped keys of deleted files and accounts, against AC-27 | Owner (OP-5) | open | High |
