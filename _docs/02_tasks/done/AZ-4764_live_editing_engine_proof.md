---
loop: 23
branch: loop/23-office-editors
---
# Proof: shared Excel and Word edits stay the same for everyone

**Task**: AZ-4764_live_editing_engine_proof
**Name**: Proof: shared Excel and Word edits stay the same for everyone
**Complexity**: 5 points
**Dependencies**: None
**Component**: 16 web_app
**Tracker**: AZ-4764
**Epic**: AZ-4763

## Problem
The design rests on engine behaviour that was only partly tested (`decisions.md` D13).

## Acceptance Criteria
**AC-1**: Several unconfirmed edits in a row on two copies, ordered by a server copy, end byte for byte the same in every sample workbook where the engine accepts the edits.
**AC-2**: The same holds for formulas typed while another person inserts or deletes rows or columns, and for sheets added, renamed and removed.
**AC-3**: Undo by one person reverts their own last edit only; when another person has changed the same cells since, it is refused and nothing changes.
**AC-4**: A Word document can be saved after a paragraph split, also in a paragraph with a bookmark, or the exact cases that cannot be saved are listed with a way to prevent them.
**AC-5**: The result is written to `decisions.md`; a failure reopens the engine choice before any Excel or Word interface is built.

## Constraints
`_docs/02_task_plans/office-editors/decisions.md` and `feature-description.md` (Fit decisions).

## Out of scope
Interface, network, the product's own code.
