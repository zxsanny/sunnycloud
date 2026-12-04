# The admin sees how far behind zxstation is

**Task**: AZ-4520_copy_status_and_alarms
**Name**: Copy status and alarms
**Description**: One status for the whole site shows what the data server still misses, how far the database copy is behind, what needs attention and whether it could take over now
**Complexity**: 3 points
**Dependencies**: AZ-4513_copy_engine, AZ-4514_removal_delay_and_mass_delete_stop, AZ-4515_damaged_file_repair, AZ-4518_database_replication_and_lag_alarm
**Component**: 21 data_server
**Tracker**: AZ-4520
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-4. Requirement P3 (per folder "1 of 2") is proposed and not covered: with one data server that keeps everything, step 1 shows the whole site.

## Problem

A copy nobody can see is trusted without reason. The owner reads alerts by hand and needs one answer: is the second machine complete, and if not, why.

## Outcome

- Missing files and bytes and database delay are visible on both machines.
- Every condition that needs the admin has a named alarm.

## Scope

### Included
- Computing status, alarm conditions with their start time and advised action, readiness to take over, offering both to the admin health report and operator commands, delivery as answered for OP-6.

### Excluded
- Command parsing and wiring (13), new web pages, per-folder indicators, a monitoring stack.

## Acceptance Criteria

**AC-1: Whole-site status (S1-4)**
Given a data server that lacks some files and whose database copy is behind
When the admin asks for status on the main server
Then it shows the files and bytes still missing, how far the database copy is behind, the last contact and the space used against the limit, matching what is actually held

**AC-2: Status without rig**
Given the main server cannot be reached
When the admin asks on zxstation
Then the same figures are shown with the time they were last true

**AC-3: Alarms**
Given a file waiting longer than the configured time, a database copy over its threshold, a full data server, a mass-delete stop, an unrepairable file, no contact, a failed dated copy, or a release that differs between the machines
When status is evaluated
Then each is listed with its start time and what to do, and clears when the condition ends

**AC-4: The main server stays healthy**
Given any alarm of the data server
When the main server's readiness is asked
Then it does not become unready or restart because of it

**AC-5: Ready to take over**
Given the current state
When the admin asks whether zxstation could take over
Then the answer is yes or no with every reason, including the number of listed files it does not yet hold

**AC-6: Admins only**
Given a non-administrator or the data server credential
When status of the site is requested through user surfaces
Then it is refused

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | totals from a real database and a partial held set | exact figures |
| AC-2 | stale figures | shown with age |
| AC-3 | each condition on and off with the injectable clock | listed, cleared |
| AC-4 | health items versus readiness | readiness unchanged |
| AC-5 | each blocking reason | no, with reason |
| AC-6 | non-admin | refused |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests and the drill (17) | - | - | |

## Constraints

- With no data server enrolled, no status item and no alarm appears.
- Figures carry ids and counts only, no file names.

## Insertion points (existing code)

`src/components/07_admin/src/health.rs` and the `HealthContributors` list in `src/server/src/root/lists.rs`; readiness stays `database` and `scheduler_alive`.

## Risks & Mitigation

**Risk 1: Alarms nobody sees**
- *Risk*: the product has no notification channel.
- *Mitigation*: OP-6; until answered the alarm is only visible to someone who looks, and the status says since when.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| How an alarm reaches the owner is undecided (OP-6) | Owner | open | Medium |
