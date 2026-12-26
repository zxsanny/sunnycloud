---
order: 902
status: retired
origin: operator
depends_on: [AZ-4522, AZ-4523]
---
# Pipeline: bring rig up to date and switch back

> Dropped 2026-12-26 by the owner ("there will be NO zxstation takeover, remove that"). Not to be built.

**Task**: AZ-4524_pipeline_catch_up_and_switch_back
**Name**: Catch-up of the old main server and switch back
**Description**: The fenced rig receives the database and files from zxstation, without losing what it alone has, and the admin switches the site back
**Complexity**: 5 points
**Dependencies**: AZ-4522_pipeline_takeover_switch, AZ-4523_returned_main_server_fence
**Component**: 12 operator_cli (composition root, with 21 data_server)
**Tracker**: AZ-4524
**Epic**: AZ-4508 (E-33)

## Before it starts

ADR-019 deferred OP-9 (switching back, and changes that never reached the copy), which blocks this task; it is asked before AZ-4522 starts. The public-name change back also uses the answer to OP-8, which AZ-4522 needs first.

## Problem

A fenced rig is useless until it is up to date, and the site then runs on a development machine. Overwriting rig carelessly destroys the changes it accepted that never reached zxstation.

## Outcome

- Rig is current, proven and serving again; zxstation is its data server again.

## Scope

### Included
- Catch-up of database and files, keeping rig's old data aside and listing differences (as OP-9), the switch back, resuming the copy, the runbook.

### Excluded
- Merging two diverged histories automatically, rebuilding a rig whose disks are gone beyond a fresh install followed by this catch-up.

## Acceptance Criteria

**AC-1: Nothing thrown away**
Given a fenced rig
When the admin starts the catch-up
Then rig's previous database and files are kept aside until the admin discards them

**AC-2: Complete before back**
Given changes made on zxstation while it served
When catch-up has run
Then every record and file of them is on rig and verified, and switching back is refused while anything is missing

**AC-3: Orphaned changes are listed**
Given changes rig accepted that never reached zxstation
When catch-up compares
Then they are listed to the admin before anything is replaced

**AC-4: Switch back**
Given a complete catch-up and the admin's confirmation
When the site is switched back
Then zxstation stops accepting changes first, rig is unfenced and serves under the same address, devices resync, and the data server resumes without transferring files it holds

**AC-5: Interrupted**
Given a cut at any step
When it is resumed
Then it completes, and at no time do both sites accept changes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-2 | completeness rule with one missing and one damaged file | refused |
| AC-3 | difference listing on two diverged databases | listed |
| AC-4, AC-5 | order of authority changes, cut after each | never two writers |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-2, AC-4 | real hosts, manual, in the drill (17) | catch-up and switch back | as stated | |

## Human and root steps

- Replacing rig's production database is destructive: the owner confirms it explicitly.
- Public-name change back (OP-8); any key or port step on rig for the reverse direction.

## Constraints

- zxstation opens the connections unless OP-8 or OP-9 records that rig reaches it by its public name.
- Switching back uses the same serving-authority rule as the takeover.

## Insertion points (existing code and docs)

`_docs/02_document/deployment/deployment_procedures.md` "Restore procedure" and "Rollback", `deploy/rig/rig-deploy.sh`, `EpochAdmin` (05).

## Risks & Mitigation

**Risk 1: The way back is first tried in an emergency**
- *Risk*: untested steps on the live database.
- *Mitigation*: the drill (17) runs it before it is needed.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The step text asks that rig be brought up to date but gives no check for it; the criteria here are proposed | Owner (OP-9) | open | Medium |
