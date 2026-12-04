# Data server ports, component skeleton and migration

**Task**: AZ-4510_data_server_contracts
**Name**: Data server contracts and skeleton
**Description**: Declare the ports through which the new data server component and the stored-file operations of 04 are used, create the empty component and its table, and write the contract documents
**Complexity**: 3 points
**Dependencies**: AZ-4509_takeover_design_decisions
**Component**: 21 data_server (shared contracts)
**Tracker**: AZ-4510
**Epic**: AZ-4508 (E-33)

## Problem

Components call each other only through `contracts` (ADR-015). Nothing there describes a second machine, and 04 has no way to hand out or accept a file in its stored form. Every other task of the step needs these shapes first.

## Outcome

- Ports exist for the interfaces of `components/21_data_server/description.md` section 3 and for the stored-file operations of 04.
- The new component compiles as an empty member of the workspace; its table is created by a reversible migration.
- Contract documents tell consumers the behaviour and failures of each port.

## Scope

### Included
- Port signatures and shared types, no behaviour.
- Crate skeleton, workspace membership, crate-graph and layering rules.
- The table(s) for enrolled data servers and serving authority, with grants and row-level security, shaped by the answers of task AZ-4509.
- Contract documents.

### Excluded
- Any behaviour, route, command or deployment change.

## Acceptance Criteria

**AC-1: Ports declared**
Given the accepted ADR-019
When the workspace is built
Then it compiles with the new ports and the new component, which imports `contracts` and helpers only, and no component imports it

**AC-2: Migration is additive**
Given an existing installation's database
When the migration runs and is reverted
Then both succeed, no existing table or column changes, and the API role gets only the rights the new tables need

**AC-3: Layering enforced**
Given the crate-graph and layering checks
When they run
Then the new component is listed and any component-to-component edge fails them

**AC-4: Contract documents**
Given each new port
When a consumer reads the contract
Then behaviour, typed failures and the role (main server or data server) of every operation are stated

## Unit Tests

| AC Ref | What to Test | Required Outcome |
|--------|-------------|-----------------|
| AC-1, AC-3 | existing crate-graph test with the new member | passes; a forbidden edge fails |
| AC-2 | migration up, down, up on a real database (existing migration gate) | succeeds; roles unchanged otherwise |

## Blackbox Tests

| AC Ref | Initial Data/Conditions | What to Test | Expected Behavior | NFR References |
|--------|------------------------|-------------|-------------------|----------------|
| AC-4 | contract documents | review | every port covered | |

## Constraints

- Ports only; business results, no framework request or response types.
- A server without an enrolled data server must behave exactly as before this task.
- This changes two providers' parts of `contracts` (04 and 21). Module layout rule 6: run alone in its batch.

## Contract

This task produces the contracts under `_docs/02_document/contracts/21_data_server/` (new) and adds the stored-file contract under `_docs/02_document/contracts/04_blobstore/`. Consumers read those files, not this spec.

## Insertion points (existing code)

`src/contracts/src/blobstore/`, `src/contracts/src/lib.rs`, `src/Cargo.toml` members, `src/server/tests/crate_graph.rs` (planned package list, see gotcha `new-workspace-crate-must-join-the-planned-package-list`), `scripts/ci/layering.py`, `src/migrations/`.

## Risks & Mitigation

**Risk 1: Ports guessed before the logic exists**
- *Risk*: a wrong boundary costs a later contract change.
- *Mitigation*: keep to the interfaces of the component description; later changes follow rule 6.

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Module layout rule 6 asks a contracts task to edit one provider's part; this one touches two | Parent may split it | open | Low |
