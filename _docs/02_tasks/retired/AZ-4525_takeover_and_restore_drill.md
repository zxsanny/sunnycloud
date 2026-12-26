---
order: 903
status: retired
origin: operator
depends_on: [AZ-4519, AZ-4524]
---
# Try the takeover and a full restore once, on the real machines

> Dropped 2026-12-26 by the owner ("there will be NO zxstation takeover, remove that"). Not to be built.

**Task**: AZ-4525_takeover_and_restore_drill
**Name**: Takeover and restore drill
**Description**: Run the takeover, the return of rig and a restore of the whole site from zxstation's copies once, and write down what happened
**Complexity**: 3 points
**Dependencies**: AZ-4519_dated_database_copies, AZ-4524_pipeline_catch_up_and_switch_back
**Component**: operations
**Tracker**: AZ-4525
**Epic**: AZ-4508 (E-33)

**Owns**: the step's outcome "a restore of the whole site from zxstation has been tried once" (requirement P4e, proposed; switching on automatic removal from phones is not part of it).

## Before it starts

ADR-019 deferred OP-8 (how the public name is pointed at the promoted server), which blocks this task; it is asked before AZ-4522 starts. Trial T4 found a CDN proxy that ends TLS in front of the public name, then rig's own proxy, so the candidate is a record change at that CDN.

## Problem

A copy and a switch that were never tried are a hope. The first real use would be during a loss.

## Outcome

- A recorded, repeatable runbook with the time each step took and every human or root step.
- A proven restore of the whole site from what zxstation holds.

## Scope

### Included
- One planned takeover and switch back on the live site in an agreed window, one restore into a separate clean place from zxstation's files, database copy and key, the records of the manual checks the earlier tasks name.

### Excluded
- Automatic repetition, phone original removal, performance suites.

## Acceptance Criteria

**AC-1: Restore of the whole site**
Given only what zxstation holds (files, a database copy, the key, the release)
When the site is restored into a separate clean place
Then every listed file that zxstation held downloads with its recorded content hash, and any listed but not held is named

**AC-2: Takeover and back**
Given an agreed window
When the owner takes over, uses the site (sign in, upload, download), brings rig up to date and switches back
Then each step follows the runbook, nothing uploaded during the window is lost, and any deviation is recorded and fixed or filed

**AC-3: Records**
Given the drill and the manual checks of tasks AZ-4516, AZ-4517, AZ-4518, AZ-4519, AZ-4521, AZ-4522, AZ-4523 and AZ-4524
When they are done
Then date, commit, result and duration of each are in the runbook; a check that could not run says NOT-RUN with the reason

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| - | none (drill) | - |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1 | clean separate place, zxstation's copies | restore and compare hashes | equal | S1-5, AC-65 |
| AC-2 | live site, agreed window | full cycle | as runbook | S1-5, S1-8 |
| AC-3 | runbook | review | every check recorded | |

## Human and root steps

- Owner: agrees the window, confirms each production change, changes the public name, runs the root steps.

## Constraints

- A restore never writes into the live site or zxstation's copies.
- No address or secret in the records (public repository).

## Insertion points (existing docs)

`_docs/04_deploy/rig_runbook.md`, `_docs/02_document/deployment/deployment_procedures.md` "Restore drill".

## Risks & Mitigation

**Risk 1: Downtime or loss on the live site**
- *Risk*: a failed switch back.
- *Mitigation*: AC-1 first; a fresh dated database copy and the master key copy confirmed before the window.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The drill takes the public site down for a while | Owner | open | Medium |
| P4e is proposed, not confirmed | Owner | open | Low |
