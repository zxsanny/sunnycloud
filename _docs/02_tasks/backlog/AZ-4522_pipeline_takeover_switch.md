---
order: 900
origin: operator
depends_on: [AZ-4519, AZ-4521]
---
# Pipeline: the admin switches the site to zxstation

**Task**: AZ-4522_pipeline_takeover_switch
**Name**: Takeover switch
**Description**: One deliberate admin action turns the data server into the serving site under the same address, with every held file intact and devices resynchronised
**Complexity**: 5 points
**Dependencies**: AZ-4519_dated_database_copies, AZ-4521_pipeline_second_data_server
**Component**: 12 operator_cli (composition root, with 21 data_server)
**Tracker**: AZ-4522
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-5; decision D6 (zxstation is able to take over).

## Before it starts

ADR-019 deferred three open points that block this task; they are asked before it starts:
- OP-7: how a returned main server is fenced.
- OP-8: how the public name is pointed at the promoted server. Trial T4 found a CDN proxy that ends TLS in front of the public name, then rig's own proxy, so the candidate is a record change at that CDN.
- OP-10: what happens to files listed but not yet copied when the main server is lost.

## Problem

When rig is lost, the owner has a copy but no safe way to serve from it. Doing the steps by hand risks an old database, swept files, stale devices or two sites accepting changes.

## Outcome

- The site is served from zxstation under the same address after one admin action and the documented human steps.
- The admin knows before confirming what will be missing.

## Scope

### Included
- Readiness to take over: whether a given data server could take over now, yes or no with every reason (including the files listed but not yet held and those waiting for key); this task owns it, AZ-4520 does not build it.
- Preconditions and confirmation, making the replica writable, the epoch bump, the safety settings after a switch, starting the serving stack, pointing the public name as answered for OP-8, the runbook.

### Excluded
- Switching by itself, fencing rig (15), bringing rig back (16).

## Acceptance Criteria

**AC-1: Serves the same site (S1-5)**
Given zxstation ready and the admin's confirmed switch
When it serves under the same address
Then every file it holds downloads with a hash equal to rig's, up to the last replicated database change, and existing users sign in

**AC-2: Missing files are said (OP-10)**
Given files listed in the database but not yet held
When the admin is asked to confirm
Then their number and size and the time of the last replicated change are shown; after the switch they appear as unavailable and listings never fail (AC-73)

**AC-3: Never by itself**
Given rig unreachable for any length of time
When nobody confirms a switch
Then zxstation serves nothing and changes nothing

**AC-4: Refused when unsafe**
Given a missing database copy, a master key that does not match, a release that differs from the database, or an unmounted file disk
When a switch is attempted
Then it is refused with the reason and nothing has changed

**AC-5: Devices resync**
Given devices that saw changes which did not reach zxstation
When they reconnect
Then they receive a resync and converge without deletions other than through the mass-delete guard (AC-41)

**AC-6: Nothing held is lost afterwards**
Given the switched site
When its cleanup jobs run
Then copies that were waiting for removal are not swept as orphans before the admin says so, the copy and removal work has stopped, and the old replication cannot overwrite the new site

**AC-7: Interrupted switch**
Given a switch cut off at any step
When it is run again
Then it finishes, and at no point does a half-switched site accept changes

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-2, AC-4 | precondition and confirmation rules, each reason | shown or refused |
| AC-3 | long unreachability with the injectable clock | no switch |
| AC-5, AC-6 | state after switch on a real database | epoch raised, safety settings set, copy work off |
| AC-7 | cut after each step | resumable, not accepting early |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-2, AC-5 | real hosts, manual, in the drill (17) | switch and hash comparison | equal for held files | S1-5 |

## Human and root steps

- Owner confirms the switch; it is a production change.
- The public-name change of OP-8 and any certificate or port step on zxstation.
- Fencing rig as far as OP-7 needs a human.

## Constraints

- The switch uses the product's own start checks (key, epoch marker, schema); none is skipped.
- Everything it needs is already on zxstation; nothing is fetched from rig.

## Insertion points (existing code)

`src/server/src/serve/start.rs`, `epoch_check.rs`, `missing_blobs_check.rs`; `EpochAdmin::bump_epoch` (05); orphan sweep mode of 04 (`orphan_mode`); `_docs/02_document/deployment/deployment_procedures.md` "Restore procedure".

## Risks & Mitigation

**Risk 1: Sweep after the switch deletes data**
- *Risk*: files without a record look like orphans.
- *Mitigation*: AC-6.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| S1-5 says every file up to the last database change; files may lag by up to 15 minutes (ADR-019 C2) | Owner (OP-10) | open | High |
| zxstation's public reachability is unverified | Owner (OP-8, deferred) | open | High |
