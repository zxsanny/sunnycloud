---
order: 8485
origin: review
depends_on: [AZ-4673]
---
# Sharing with users: ending a share gets its turn; a late save to a shared file is kept

**Task**: AZ-4680_share_end_and_late_save
**Name**: The end of a share gets its turn; a late save to a shared file is kept
**Complexity**: 2 points
**Dependencies**: AZ-4673_http_shared_uploads
**Component**: 06 sharing, 02 tree
**Tracker**: AZ-4680
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/03_implementation/reviews/batch_236_loop1_review.md`, findings 2 and 3
- `_docs/02_task_plans/user-sharing/decisions.md`, D4
- `_docs/02_document/contracts/06_sharing/user_shares.md`

## Problem

An editor who writes without a pause can hold off the end of the share. After a conflict on a file shared on its own, the
member's next save is refused.

## Outcome

- The owner's end or change of a share waits in the same queue as the writes of the member.
- A save to a file shared on its own always goes to that file and keeps the other content.

## Acceptance Criteria

**AC-1: The owner's turn**
Given a member whose writes follow each other without a pause
When the owner ends the share or makes it view only
Then the call goes through before any write that came later, and that write is refused

**AC-2: Late save**
Given a file shared on its own, whose member's version was replaced by the owner
When the member saves again
Then the save becomes the current version, the owner's is kept as a copy, and the answer names nothing outside the share

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: the order of the locks decides when a member loses access (ADR-020) | Security audit | open | High |
