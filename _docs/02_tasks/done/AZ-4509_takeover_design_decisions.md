# Decide the link, the machine credential, the fence and the takeover switch (spike)

**Task**: AZ-4509_takeover_design_decisions
**Name**: Second data server design decisions
**Description**: Get the owner's answers to the open points of ADR-019, backed by short trials on throwaway data, before any product code of step 1 is written
**Complexity**: 5 points
**Dependencies**: None
**Component**: 21 data_server (design)
**Tracker**: AZ-4509
**Epic**: AZ-4508 (E-33)

## Problem

The owner decided what the second data server must do (D1 to D7), not how the replication link is carried and authenticated, how a machine is enrolled, how a returned main server is fenced, or how the switch points the public name at zxstation. ADR-019 lists ten open points (OP-1 to OP-10). Building before they are answered means building a guess.

## Outcome

- Every open point of ADR-019 has a recorded decision with the owner's answer and date, or is explicitly deferred with what it blocks.
- The chosen link, switch method and run mode on zxstation have each been tried once on throwaway data, with the result written down.
- ADR-019 is updated and accepted, or rejected with the reason.

## Scope

### Included
- Decision cards in `_docs/02_task_plans/multi-machine-storage/decisions.md` (from D8) for OP-1 to OP-10, following the design-decisions protocol (criteria, evidence, independent second opinion where a card needs attention).
- Trials: the candidate link between rig and zxstation (replication delay when idle and during a write burst, file transfer speed on the same path, behaviour when rig's database container is recreated); the candidate public-name switch on a test name; the candidate way of running the data server on zxstation against S1-6.
- On acceptance: updating `architecture.md`, `system-flows.md` and `interaction-risks.md` for the second data server.
- Updating ADR-019 and the specs of tasks AZ-4510 to AZ-4525 where an answer differs from what they propose.

### Excluded
- Product code, changes to the live site, its public name or its data.
- The 30-day trash, gallery, client apps, a pool that adds space, takeover without an admin.

## Acceptance Criteria

**AC-1: Every open point answered**
Given the open points OP-1 to OP-10
When their decision cards are written and asked
Then each card records the owner's answer and date, or "deferred" with the tasks it blocks, and ADR-019 shows the same

**AC-2: Link tried**
Given the chosen way to carry and authenticate the link
When it is tried between the two hosts with a throwaway database and throwaway files
Then the record shows replication delay idle and under a write burst, transfer speed, every change made on rig, which of them needed root, and what happens when the database restarts

**AC-3: Switch method tried**
Given the chosen way to point the public name at zxstation
When it is tried with a test name, leaving live traffic alone
Then the record shows whether zxstation is reachable from outside, the steps, the time until clients see it and every root or manual step

**AC-4: S1-6 achievable**
Given the chosen way of running the data server on zxstation
When a non-administrator account that can use zxstation's shared container engine tries to read a sample key file of the data server
Then it is refused; if no tried way refuses it, the card says so and records what the owner accepted instead

**AC-5: ADR settled**
Given the answers
When the owner is asked to accept ADR-019
Then its status, open points and amended-ADR table match the answers before any task from 02 on starts

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| - | none (decision and trial task) | - |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-1, AC-5 | ADR-019, decision cards | document review | no open point without answer or deferral | |
| AC-2 | throwaway database and files, both hosts | one recorded trial | numbers and rig changes recorded | S1-1, S1-9 |
| AC-3 | a test public name | one recorded trial | reachability and steps recorded | S1-5 |
| AC-4 | sample key file on zxstation | one recorded attempt per candidate | refused, or the gap accepted in writing | S1-6 |

## Human and root steps

- Owner: answers the cards.
- Root or owner on rig (shared host, no passwordless sudo): any new key, port, firewall or certificate change the link needs.
- Owner: changes at the DNS or proxy service for the test name.
- Root on zxstation: creating the trial account or engine.

## Constraints

- The repository is public: no addresses, keys or secrets in cards, records or trial scripts.
- Rig is shared: nothing outside sunnycloud's own folders and project is changed (rig runbook).
- Trial data is thrown away; the live database and blobs are not replicated during trials.

## Insertion points (existing code and docs)

`_docs/04_deploy/rig_runbook.md`, `deploy/compose.yml` (db, networks), `deploy/rig/compose.rig.yml`, `deploy/postgres/initdb.d/10-roles.sh`, `src/server/src/serve/start.rs` (start checks), `src/components/08_media_jobs/src/worker_auth.rs` (existing machine credential).

## Risks & Mitigation

**Risk 1: No tried path satisfies S1-6 or S1-5**
- *Risk*: zxstation cannot be reached from outside, or cannot isolate the key.
- *Mitigation*: say so to the owner with the cost of each way out; do not weaken a check silently.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: master key and readable database on a development machine (D6) | Owner | accepted-risk | High |
| revisit-security: data server credential and replication login are new ways into rig | Owner, security audit | open | High |
| S1-2 and S1-8 pull against each other (ADR-019 C1) | Owner (OP-7) | open | High |
