# 21 Data server

**Status**: proposed with ADR-019 (not accepted; open points OP-1 to OP-10 there). Optional: an installation without a data server never uses it.

## 1. High-Level Overview

**Purpose**: Owns the rules that exist only when a second machine keeps a full copy: which machines are data servers, what each still has to copy, when a copy may be removed, how much space may be used, how a damaged file is restored from the other side, how far behind the copy is, and which site may accept changes.

**Architectural Pattern**: Server component behind `contracts` ports (ADR-015), used in two roles of the same `sunnycloud` release: the **main server** role (answers an enrolled data server, accepts repairs, reports status, honours a fence) and the **data server** role (pulls, verifies, delays deletions, reports, can be switched to serve).

**Single responsibility**: "Keep a second, verified, complete copy and control which of the two sites may change data."

**Upstream dependencies**: helpers config, error, clock, audit, ids_hashing, db; `contracts` ports of 04 (stored-file operations), 05 (epoch bump, used by the switch). It imports no component crate.

**Downstream consumers**: 11 (data-server routes), 12 (composition, commands, run loop, switch), 07 (health aggregation).

## 2. Scope

**In**: enrolment, authentication and revocation of data servers; the list of files still to copy; copy bookkeeping on the data server; delete delay and mass-delete stop; space limit; repair in both directions; self-check of copies on the data server; copy and database lag, alarms, readiness to take over; takeover, fence and switch-back state.

**Out**: file format, encryption and verification of one blob (04); database replication itself (PostgreSQL, deployment); HTTP routing (11); command parsing and wiring (12); user identity (01); trash (step 2); placement of files on a subset of machines or a pool that adds space; client apps.

## 3. Internal Interfaces (behaviour; signatures belong to the contract written by task AZ-4510)

| Interface | Role | Does |
|---|---|---|
| Enrolment | main | admin adds, lists and revokes data servers; a credential is shown once |
| Authenticator | main | accepts only an enrolled, unrevoked data server credential |
| Copy source | main | tells an authenticated data server what exists and hands out stored bytes through 04 |
| Copy engine | data | pulls what is missing, counts a file only after verification, stops when full |
| Removal keeper | data | delays removals by its own clock; stops all removals on a mass deletion |
| Repair | both | offers and accepts a verified replacement for a damaged or missing file |
| Status | both | files and bytes missing, database lag, alarms, ready to take over |
| Serving authority | both | takeover by the admin, fence of the other site, switch back |

## 4. Rules

- A file counts as held only after 04 has verified it against its record and it is durable.
- A verified copy is never overwritten; it is replaced only after it fails its own check.
- An empty, failed or partial view of the main server's files is no information, never a removal.
- The delete delay and the mass-delete stop use the data server's own clock and its own bookkeeping.
- At most one site accepts changes. Nothing switches by itself.
- No transaction is held across a transfer or file work.

## 5. Data Owned

A table for enrolled data servers and their reported state on the main server, and the serving-authority state (exact shape decided in task AZ-4510 after OP-2 and OP-7). The data server's bookkeeping lives on the data server, because its replica database is read-only until a takeover. Migration domain word: `dataserver`.

## 6. Configuration

Delete delay, mass-delete threshold and window, space limit, free-space floor, self-check interval, copy and database lag alarm thresholds, transfer concurrency. All typed through helper 01; defaults wait for OP-5. Secrets by file only.

## 7. Security Notes

The data server credential is separate from every user and worker credential and opens only the data-server routes. Stored bytes travel encrypted as stored; no plaintext and no key travels through this component's routes. The data server holds the master key (ADR-019, accepted risk, `revisit-security`). Logs carry ids only.

## 8. Tests

Tests of this component's own rules (owner's testing direction, 2026-12-02): authentication and revocation, copy planning and resume, space limit, delete delay and mass-delete stop, repair decisions, lag and alarm computation, takeover and fence rules. Replication, installation and the switch on real machines are checked once by hand and recorded; no infrastructure or integration-layer suite.

## 9. ACs and checks

S1-1 to S1-9 of `step1-second-data-server.md`, owned one each by the tasks of the step (`_docs/02_task_plans/multi-machine-storage/scenarios.md`). Project criteria touched: AC-21, AC-22, AC-27, AC-41, AC-59, AC-73, AC-80.

## 10. Risks

| Risk | Mitigation |
|---|---|
| Two sites accept changes | serving authority is one rule in one place; fence (OP-7); no automatic switch |
| A bug or clock on the main server removes good copies | own clock, delay, mass-delete stop, empty view is no information |
| A replica being rebuilt looks like "everything deleted" | same rule; covered by a test |
| zxstation compromise exposes everything | accepted (D6); safeguards of ADR-019; re-checked by the next security audit |
| The component grows into a general cluster manager | one data server role, no election, no placement in step 1 |
