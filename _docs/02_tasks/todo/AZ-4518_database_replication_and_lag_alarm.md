# The database follows on zxstation within seconds

**Task**: AZ-4518_database_replication_and_lag_alarm
**Name**: Continuous database copy and its lag alarm
**Description**: The main server's database is replicated continuously to the data server over a link the data server opens, kept readable there, and an alarm fires when it falls behind
**Complexity**: 5 points
**Dependencies**: AZ-4509_takeover_design_decisions, AZ-4510_data_server_contracts, AZ-4517_data_server_account_and_install
**Component**: deploy (replication) and 21 data_server (lag)
**Tracker**: AZ-4518
**Epic**: AZ-4508 (E-33)

**Owns**: check S1-9; requirements D7 (a loss of only seconds) and E3 (proposed: the copy travels encrypted and is readable on zxstation by the data server only).

## Problem

Losing rig today loses the index of every file and the keys that open them. The owner accepts a loss of seconds, not of hours.

## Outcome

- A readable copy of the database on zxstation follows rig within seconds.
- Falling behind is noticed, and an absent zxstation cannot harm rig.

## Scope

### Included
- The replication setup on both hosts as answered for OP-1, including its login; the bound on what rig keeps for an absent copy; automatic rebuild after the bound is exceeded; measuring how far behind the copy is; the alarm state.

### Excluded
- Dated database copies (11), status surface and alarm delivery (12), promoting the copy (14), replication back to rig (16).

## Acceptance Criteria

**AC-1: Seconds behind (S1-9)**
Given both machines up and linked, idle and during a burst of writes
When the delay is measured
Then the copy is at most 5 seconds behind at p95

**AC-2: Alarm (S1-9)**
Given the copy more than a minute behind, because it is slow, the link is down or the main server cannot be reached
When the delay is evaluated
Then an alarm state is set with the time of the last confirmed change, and it clears when caught up; an idle main server with a healthy link never raises it

**AC-3: Travel and readers (E3)**
Given the link and the copy
When inspected
Then the link is encrypted and authenticated both ways as OP-1 says, was opened by zxstation, and the copy is readable only by the data server's account

**AC-4: zxstation away**
Given zxstation off for a day or longer
When rig keeps working
Then rig behaves as before, the disk space it keeps for the copy stays under a configured cap, and a copy that fell past the cap rebuilds itself on return and says so

**AC-5: Interruptions**
Given a redeploy of rig that restarts the database, a restart of the data server, or a dropped network
When it is over
Then replication resumes by itself

**AC-6: Read only**
Given the copy on zxstation before any takeover
When a write is attempted
Then it is refused

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-2 | lag evaluation with the injectable clock: idle source, slow copy, no contact, recovery | alarm only when more than the threshold behind |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1 | both real hosts, manual measurement, recorded | p95 delay idle and under writes | at most 5 s | S1-9 |
| AC-3 | manual | link and file permissions | as stated | |
| AC-4 | manual, with a small cap | rig disk use and rebuild | bounded, rebuilt | |
| AC-5 | manual: redeploy, restart | resume | resumes | |
| AC-6 | manual write attempt | refused | | |

## Human and root steps

- Whatever OP-1 needs on rig beyond sunnycloud's own folders and project (key, port, firewall, certificate): owner's root steps.
- A rig deploy that changes the database's settings restarts it: announce it.

## Constraints

- PostgreSQL's own replication; the same major version on both sides.
- An install without a data server enables none of this (checked in task AZ-4521).
- Thresholds and caps are configuration.
- No new infrastructure test suite (owner's testing direction).

## Insertion points (existing code)

`deploy/compose.yml` (db service), `deploy/rig/compose.rig.yml`, `deploy/rig/rig-deploy.sh`, `deploy/postgres/initdb.d/10-roles.sh`, `src/shared/db/` (role checks at connect).

## Risks & Mitigation

**Risk 1: An absent copy fills the shared host's disk**
- *Risk*: rig keeps change history without end.
- *Mitigation*: AC-4 cap and rebuild.

**Risk 2: A migration on rig meets an older release on zxstation**
- *Risk*: the copy has a schema the standing release cannot serve.
- *Mitigation*: task AZ-4517 AC-5 and task AZ-4520 report the mismatch.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: replication login and link into the database of a public service (ADR-019 amends ADR-014) | Security audit | open | High |
| E3 is proposed, not confirmed | Owner | open | Low |
| A replica repeats a wrong deletion within seconds (ADR-019 C3) | task AZ-4519 | open | High |
