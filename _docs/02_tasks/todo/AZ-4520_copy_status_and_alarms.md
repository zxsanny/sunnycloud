# The admin sees how far behind each data server is, and alarms reach the owner

**Task**: AZ-4520_copy_status_and_alarms
**Name**: Copy status and alarms
**Description**: One status for the whole site shows, for each data server, what it still misses, how far its database copy is behind and what needs attention; each machine reports to an optional outside check-in
**Complexity**: 3 points
**Dependencies**: AZ-4513_copy_engine, AZ-4514_removal_delay_and_mass_delete_stop, AZ-4515_damaged_file_repair, AZ-4518_database_replication_and_lag_alarm
**Component**: 21 data_server
**Tracker**: AZ-4520
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-4; decision D14 (alarms go out by an outside check-in). Requirement P3 (per folder "1 of 2") is proposed and not covered: with data servers that keep everything, step 1 shows the whole site.

## Problem

A copy nobody can see is trusted without reason. The owner is often away and needs one answer: is each data server complete, and if not, why. Either machine can be off, so a machine cannot always report its own failure.

## Outcome

- Missing files and bytes and database delay are visible on the main server for every data server, and on each data server for itself.
- Every condition that needs the admin has a named alarm.
- When the owner sets it up, an outside service hears from each machine every minute and alerts on an alarm or on silence.

## Scope

### Included
- Computing status per data server, alarm conditions with their start time and advised action, offering both to the admin health report (the Health tab of the admin page, where a mass-delete freeze shows as an alarm) and operator commands, the check-in of D14.

### Excluded
- Readiness to take over (whether a data server could take over now): AZ-4522 owns it with the deferred takeover (ADR-019 OP-7 to OP-10).
- Command parsing and wiring (13), new web pages, per-folder indicators, a monitoring stack, the outside service itself and creating its checks (the owner's).

## Acceptance Criteria

**AC-1: Whole-site status (S1-4)**
Given zero or more enrolled data servers, some lacking files and with database copies behind
When the admin asks for status on the main server
Then each data server is listed by its id with the files and bytes still missing, how far its database copy is behind, the last contact and the space used against its limit, matching what it actually holds

**AC-2: Status without the main server**
Given the main server cannot be reached
When the admin asks on a data server
Then the same figures for that data server are shown with the time they were last true

**AC-3: Alarms**
Given a file waiting longer than the configured time, a database copy over its threshold, a full data server, a mass-delete stop, an unrepairable file, no contact, a failed dated copy, or a release that differs between the machines
When status is evaluated
Then each is listed with the data server's id, its start time and what to do, and clears when the condition ends

**AC-4: Waiting for key is not damage (D11)**
Given files whose wrapping key the data server does not yet hold (a new key made current by admin override while it was offline)
When status is evaluated
Then they are counted as "waiting for key", shown with that status, and never counted, alarmed or repaired as damaged, unrepairable or missing; the count clears when the key arrives

**AC-5: The main server stays healthy**
Given any alarm of any data server
When the main server's readiness is asked
Then it does not become unready or restart because of it

**AC-6: (moved)**
Readiness to take over moved to AZ-4522 (deferred takeover); this task does not build it.

**AC-7: Admins only**
Given a non-administrator or a data server credential
When status of the site is requested through user surfaces
Then it is refused

**AC-8: Check-in (D14)**
Given a check-in address set for this machine
When a minute passes
Then the machine calls it with "all well" when no alarm is active, or with a failure carrying its alarm codes and counts

**AC-9: Never a false "all well"**
Given status that cannot be evaluated (the database unreadable, the evaluation failing or timing out)
When the check-in is due
Then "all well" is not sent

**AC-10: Unset means silent**
Given no check-in address set for this machine
When the machine runs
Then nothing is sent anywhere

**AC-11: Failed check-in**
Given the outside service cannot be reached
When a check-in fails
Then the next minute's check-in is made as usual, status shows the time of the last successful check-in, and readiness is unchanged

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1 | totals from a real database, two data servers with different partial held sets, and none | exact figures per id; empty list with none |
| AC-2 | stale figures | shown with age |
| AC-3 | each condition on and off with the injectable clock | listed with id, cleared |
| AC-4 | files under a key not held, then the key arriving | "waiting for key", no damage alarm, cleared |
| AC-5 | health items versus readiness | readiness unchanged |
| AC-6 | moved to AZ-4522 | - |
| AC-7 | non-admin | refused |
| AC-8 | message built from no alarm and from two alarms | "all well"; codes and counts only |
| AC-9 | evaluation error | no "all well" |
| AC-10 | no address | nothing sent |
| AC-11 | failed call | last success kept, readiness unchanged |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| - | covered by component tests and the drill (17) | - | - | |

## Constraints

- Every figure and alarm is keyed by data server id; nothing assumes exactly one.
- With no data server enrolled, no status item and no alarm appears.
- Figures carry ids and counts only, no file names. The check-in carries alarm codes and counts only: no ids, names, file data, addresses or secrets.
- The check-in address is optional and per machine: each machine's own address in that machine's own secret file. It is never part of the sealed bundle the main server sends to data servers (D11), so one machine can never report for another.

## Insertion points (existing code)

`src/components/07_admin/src/health.rs` and the `HealthContributors` list in `src/server/src/root/lists.rs`; readiness stays `database` and `scheduler_alive`.

## Risks & Mitigation

**Risk 1: Alarms nobody sees**
- *Risk*: the product has no notification channel of its own.
- *Mitigation*: the check-in of D14; silence alerts too, so a dead machine is noticed. If the outside service is down nobody is told; status then shows the last successful check-in.

**Risk 2: A faked "all well"**
- *Risk*: whoever holds a machine's check-in address can send "all well" for it.
- *Mitigation*: addresses stay per machine and outside the sealed bundle; accepted with D14.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: outbound calls from every machine to an outside service; it learns alarm codes, counts and timing (D14) | Owner | accepted (D14) | Medium |

## Notes from batch 167 (AZ-4514, 2026-12-06)

- `RemovalKeeper::stop()` gives the mass-delete stop's start time and count for the freeze alarm; `RemovalStepSummary::held` says removals are waiting (stop, clock or lag hold).
- Owners files (`<book root>/<id>/owners/<account>`) keep lines for copies removed in the ordinary way; they are compacted only when the account is erased. Compact them when a step finds stale lines, or report their size in the status (review of batch 167).
- From batch 168 (AZ-4515): the damaged-copy alarm comes from the self-check, `SelfCheckSummary::damaged - refetched`; a copy that could not be repaired is logged `damaged copy not repaired` with ids and found again on every pass. "Waiting for key" stays a count, never an alarm. The main server's needs query reads `blobs` without an index on `unavailable_at`; measure it before adding a partial index (04).

Batch 169 (AZ-4516): the status report route is left to this task. Add its port to `DataServerServices` (11, `services.rs`) and register the route in `registry/data_server/`; the data server id comes from the `DataServerCaller` of the token, never from the body. A new route needs a sample in `tests/it/matrices/samples_data_server.rs` and an owner in `STATE_CHANGING_PORT_METHODS` for a state-changing port method, then regenerate the web OpenAPI snapshot and client.
