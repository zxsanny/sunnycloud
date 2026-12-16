---
order: 840
origin: operator
depends_on: []
---
# Sharing with users: decision, criteria and contract of sharing with users

**Task**: AZ-4665_user_sharing_contract
**Name**: Decision, criteria and contract of sharing with users
**Complexity**: 3 points
**Dependencies**: None
**Component**: 06 sharing (documents)
**Tracker**: AZ-4665
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

The owner chose to share files and folders with users in place instead of team spaces.

## Outcome

- ADR-020 records the decision and supersedes ADR-018.
- AC-84 to AC-89 state the behaviour; AC-27 and AC-59 name the exception.
- The contract `user_shares.md` is frozen for the server ports.

Excluded: Any code.

## Acceptance Criteria

**AC-1: Criteria**
Given the rules of the design, sections 3 and 4
When they are compared with AC-84 to AC-89
Then each rule has a criterion

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
