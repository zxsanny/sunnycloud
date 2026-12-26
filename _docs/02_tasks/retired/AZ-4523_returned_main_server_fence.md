---
order: 901
status: retired
origin: operator
depends_on: [AZ-4522]
---
# A returned rig refuses changes

> Dropped 2026-12-26 by the owner ("there will be NO zxstation takeover, remove that"). Not to be built.

**Task**: AZ-4523_returned_main_server_fence
**Name**: Fence of the returned main server
**Description**: After a takeover the old main server accepts no change and removes nothing until it has been brought up to date
**Complexity**: 3 points
**Dependencies**: AZ-4522_pipeline_takeover_switch
**Component**: 21 data_server (serving authority)
**Tracker**: AZ-4523
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-8.

## Before it starts

ADR-019 deferred OP-7 (how a returned main server is fenced), which blocks this task; it is asked before AZ-4522 starts.

## Problem

A rig that comes back after a takeover still holds the old database and would accept uploads and run its cleanups, giving two histories that cannot be merged.

## Outcome

- Only one site ever accepts changes.
- The old site says plainly why it refuses.

## Scope

### Included
- The fence rule and its persistence, how rig learns of it as answered for OP-7, what a fenced server refuses and says.

### Excluded
- Catch-up and lifting the fence (16), network or DNS fencing done by hand.

## Acceptance Criteria

**AC-1: Refuses changes (S1-8)**
Given a takeover has happened
When the returned rig is asked to change anything, by a user, a device, a worker or the operator
Then it refuses and says that another site has taken over

**AC-2: Removes nothing**
Given a fenced rig
When its scheduled jobs would run
Then none removes or rewrites a file or a record

**AC-3: Stays fenced**
Given a reboot, a redeploy or a rollback of a fenced rig
When it starts
Then it is still fenced

**AC-4: Running at the switch**
Given rig still running but cut off from zxstation when the admin switches
When the way chosen for OP-7 applies
Then rig accepts no change after the switch is complete, or the switch refused to complete

**AC-5: No false fence**
Given no takeover
When zxstation is off or unreachable for any time, or no data server exists
Then rig serves and accepts changes as before

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | fence rule over every kind of changing operation | refused |
| AC-2 | scheduler in the fenced state | no removing job runs |
| AC-3 | restart with the state present and with an older database | still fenced |
| AC-4 | the chosen rule with a cut link | as stated |
| AC-5 | long absence, and no data server | not fenced |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-3 | real rig, manual, in the drill (17) | upload and redeploy after takeover | refused | S1-8 |

## Constraints

- The rule lives in one place; delivery and jobs ask it.
- It fails closed only on a positive sign of a takeover as OP-7 defines it.

## Insertion points (existing code)

`src/server/src/serve/start.rs` and `epoch_check.rs` (the existing refusal at start), `src/server/src/janitor/`, `src/components/11_http_api/src/gate.rs` and middleware.

## Risks & Mitigation

**Risk 1: A fence that depends on a message rig never gets**
- *Risk*: rig returns and serves before anyone tells it.
- *Mitigation*: AC-4 and the OP-7 answer; the runbook keeps rig's serving stack stopped until checked.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| S1-2 and S1-8 pull against each other (ADR-019 C1) | Owner (OP-7) | open | High |
