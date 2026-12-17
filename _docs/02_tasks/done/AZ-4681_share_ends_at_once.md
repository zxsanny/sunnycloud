---
order: 8505
origin: review
depends_on: [AZ-4680]
---
# Sharing with users: a share ends at once; files with one name commit fast

**Task**: AZ-4681_share_ends_at_once
**Name**: A share ends at once; files with one name commit fast
**Complexity**: 3 points
**Dependencies**: AZ-4680_share_end_and_late_save
**Component**: 06 sharing, 02 tree, 03 transfer, shared names
**Tracker**: AZ-4681
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/decisions.md`, D5 and D6
- `_docs/02_document/contracts/06_sharing/user_shares.md`
- `_docs/02_document/contracts/shared_names/sc_names.md`

## Problem

The owner's end of a share waits in one queue with the member's writes and gives up after 30 s. One commit of 500 new files
with one name takes 84 s, so an editor can keep the share alive. The log line of a refused upload names only the owner, not
the person who sent it.

## Outcome

- The share ends, or becomes view only, at the click. The call then waits for the write that is running.
- The free number of a copy name is found with few lookups.
- The log names the person who sent a refused upload or a damaged block.

## Acceptance Criteria

**AC-1: The end**
Given a member's write that runs and another one that waits behind it
When the owner ends the share or makes it view only
Then the waiting write is refused, and the owner's call returns after the running one has finished

**AC-2: Files with one name**
Given a commit of many new files with one name
When it is published
Then the copies are numbered without a gap, and the number of lookups per file does not grow with the number of copies

AC-2 is measured once by hand (500 files: 84 s before, 1.6 s after); the test counts the lookups of the search.
Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| revisit-security: the order of the end and the wait decides when a member loses access (ADR-020) | Security audit | open | High |
