# Dated database copies outlive a wrong deletion

**Task**: AZ-4519_dated_database_copies
**Name**: Dated database copies on the data server
**Description**: Each data server keeps a daily copy of its replica database for the removal delay plus 7 days (37 days by default), so a file still waiting for removal can be opened, and removes older copies
**Complexity**: 2 points
**Dependencies**: AZ-4514_removal_delay_and_mass_delete_stop, AZ-4518_database_replication_and_lag_alarm
**Component**: 21 data_server
**Tracker**: AZ-4519
**Epic**: AZ-4508 (E-33)

**Decided by the owner** (ADR-019 C3, D12, 2026-12-04): a daily database copy from the data server's replica, kept 37 days (the 30-day removal delay plus 7); all values are settings.

## Problem

Continuous replication repeats a wrong deletion within seconds, and the deleted record holds the wrapped key of the file. The delayed copy of the bytes would then be unreadable.

## Outcome

- Every file still waiting for removal on a data server has a dated database copy there that can open it.
- No dated copy is kept longer than its retention, so names and wrapped keys of deleted files and accounts are gone after 37 days.

## Scope

### Included
- Taking a daily copy from each data server's own replica; expiring copies by age on the data server's own clock; freezing expiry during a mass-delete stop; an alarm state when a copy fails.

### Excluded
- Restoring them into the live site (done by hand, tried in 17), encryption of the copies beyond the data server's own protection, backups to a third place (need N6), alarm delivery through the outside check-in (12), copies on the main server.

## Acceptance Criteria

**AC-1: Kept long enough, and no longer**
Given the removal delay (default 30 days) and a retention of the delay plus 7 days (default 37 days), on the data server's own clock
When the daily expiry runs
Then every copy older than the retention is removed and no younger copy is, so every file still waiting for removal has a copy taken before its removal; a retention shorter than the delay plus one day is refused at start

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
Then an alarm state is set (one of the codes the outside check-in of D14 carries) and no copy is expired while the latest attempt has failed

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | expiry rule with the injectable clock: copies of 1, 36, 37 and 38 days with defaults, continuous removals, too-short retention | only those older than 37 days removed; a waiting file always has an older copy; short retention refused |
| AC-2 | expiry during a stop | nothing expires |
| AC-4 | failed copy | alarm, nothing expired |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-3 | manual, once, during the drill (17) | delayed file against an older copy | verifies | |

## Constraints

- Dated copies are readable by the data server's account only (as S1-6).
- Interval (daily), removal delay and retention are settings; they count against the space on the data server, not against the file limit.
- Each data server takes and expires its own copies from its own replica; nothing assumes exactly one data server, and an install without one takes none.
- The data server never writes to its replica; copies are read from it.
- Older master keys stay in the data server's key ring while a dated copy may need them (a key delivery never removes an older key, `decisions.md` D11).

## Insertion points (existing code and docs)

`_docs/02_document/deployment/deployment_procedures.md` section "Backup and restore" (dump and restore commands, ordering rule).

## Risks & Mitigation

**Risk 1: Copies keep data of a deleted account**
- *Risk*: names and wrapped keys of an erased account survive in older copies, although its files are erased within 15 minutes (D13, AC-27).
- *Mitigation*: accepted by the owner with D12 for at most the retention (37 days); AC-1 removes them after it.

**Risk 2: The data server's clock is wrong**
- *Risk*: a clock ahead expires copies early.
- *Mitigation*: copies are timed by the data server's own clock, as its removal delay is (ADR-019); the clock hold of task AZ-4514 applies to removals, see Flagged concerns.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: dated copies hold names and wrapped keys of deleted files and accounts for up to 37 days (D12) | Owner | accepted-risk | High |
| During a mass-delete stop expiry is frozen (AC-2), so a deleted account's names and wrapped keys can outlive 37 days; D13 erases files during a stop but says nothing about dated copies | Owner | open | Medium |
| D12 holds file removals while the clocks differ by more than an hour; whether expiry of dated copies takes the same hold is not stated | task AZ-4514 | open | Low |

## Notes from batch 167 (AZ-4514, 2026-12-06)

- Removals are timed on the data server's own clock from the moment it first saw a file gone (`RemovalSettings::delay`, default 30 days). Dated copies must be kept at least that delay plus 7 days, measured on the same clock.
