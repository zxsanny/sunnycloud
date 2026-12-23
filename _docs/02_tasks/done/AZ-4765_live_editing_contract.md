---
loop: 23
branch: loop/23-office-editors
---
# Live editing: decision record, acceptance criteria and wire contract

**Task**: AZ-4765_live_editing_contract
**Name**: Live editing: decision record, acceptance criteria and wire contract
**Complexity**: 3 points
**Dependencies**: None
**Component**: 11 http_api
**Tracker**: AZ-4765
**Epic**: AZ-4763

## Problem
`acceptance_criteria.md` and ADR-005 say real-time editing is out of scope, and there is no contract for it.

## Acceptance Criteria
**AC-1**: An ADR says: whole-file uploads keep last-write-wins with conflict copies; an open live file is one writer with one base revision; office files are parsed only in a separate process without network.
**AC-2**: The acceptance criteria hold numbered criteria for live editing, the out-of-scope line is gone, and AC-83 covers HTML, SVG, XML and JS as source text.
**AC-3**: A contract file defines the route, every message, its size limit, the error codes and what happens on reconnect. No message asks a client to poll.

## Constraints
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Code.
