# Pipeline: from a commit on rig to a verified copy on zxstation

**Task**: AZ-4521_pipeline_second_data_server
**Name**: Second data server pipeline and wiring
**Description**: Wire copy, removal delay, repair and status into the two roles of the server so they run against the real components, and keep a single-machine installation exactly as it is
**Complexity**: 5 points
**Dependencies**: AZ-4511_data_server_enrolment, AZ-4512_stored_file_check_and_install, AZ-4513_copy_engine, AZ-4514_removal_delay_and_mass_delete_stop, AZ-4515_damaged_file_repair, AZ-4516_data_server_routes, AZ-4517_data_server_account_and_install, AZ-4518_database_replication_and_lag_alarm, AZ-4519_dated_database_copies, AZ-4520_copy_status_and_alarms
**Component**: 12 operator_cli (composition root)
**Tracker**: AZ-4521
**Epic**: AZ-4508 (E-33)

**Owns**: checks S1-1 and S1-7.

## Problem

Each part works alone. Nothing yet runs the data server role, connects it to rig, or offers the admin its commands, and the new parts must not reach installations that have one machine.

## Outcome

- The data server runs from the same release in its own role and keeps copying without being asked.
- The admin can enrol, revoke, read status, release a stop and keep files from the command line.
- Installations without a data server are unchanged.

## Scope

### Included
- Composition of both roles, the run loop of the data server, the operator commands, the janitors (self-check, removals, dated database copies), typed configuration, install and operations documentation for the step.

### Excluded
- Business rules (03 to 07, 11, 12), replication setup (10), takeover and return (14, 16).

## Acceptance Criteria

**AC-1: New file arrives (S1-1)**
Given both machines up and the link idle
When a file is added on rig
Then it appears on zxstation, verified and counted, within 15 minutes

**AC-2: One machine is unchanged (S1-7, AC-22)**
Given an installation with no data server
When it is installed from the guide or upgraded
Then it needs no new step, setting, service, port or database login, runs no data server work, raises no new alarm, and keeps all data

**AC-3: Driven in production**
Given the two roles as released
When each is started
Then copy, removal delay, repair, self-check, dated database copies and status are each driven by a production entry point against the real components, with no stand-in

**AC-4: End to end**
Given a main server and a data server with their own file folders on a real database
When a file is committed, then damaged on the main side
Then it is copied and verified, status shows nothing missing, and it is repaired

**AC-5: Restarts**
Given either side restarted in the middle of a copy
When both are up again
Then the file ends up held exactly once and the figures are right

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-2 | start with no data server settings: services, janitors, health items | same lists as before |
| AC-3 | composition lists per role | every part registered |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-4, AC-5 | one component test in the server crate, real database, two folders | commit, copy, damage, repair, restart | as stated | S1-1, S1-3 |
| AC-1 | real hosts, manual, recorded once | time from commit to verified copy | at most 15 min | S1-1 |
| AC-2 | review of the release files and a start without a data server | no difference in required steps | unchanged | AC-22 |

## Constraints

- No SQL, file work or business rule in 12; one business call per command.
- No new container or network test suite (owner's testing direction); the end-to-end check is one component test.
- Defaults for the interval must leave room inside the 15 minutes.

## Insertion points (existing code)

`src/server/src/root/` (builders and late lists), `src/server/src/commands/`, `dispatch.rs`, `serve/start.rs`, `janitor/`, `src/server/tests/pipeline_*.rs` (pattern), `_docs/02_document/deployment/deployment_procedures.md`, `_docs/04_deploy/rig_runbook.md`.

## Risks & Mitigation

**Risk 1: A part built and never called**
- *Risk*: tests pass while nothing runs.
- *Mitigation*: AC-3 and AC-4.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| The pipeline step of decompose asks for an integration test; the owner wants no integration-layer suites. One component test is specified | Owner | open | Low |
| The feature adds a component, a stored record and a long-running role (complexity budget) | Owner accepts with ADR-019 | open | Medium |
