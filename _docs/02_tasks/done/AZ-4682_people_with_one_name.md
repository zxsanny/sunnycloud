---
order: 857
origin: review
depends_on: [AZ-4669, AZ-4671, AZ-4677]
---
# Sharing with users: people with one name are told apart

**Task**: AZ-4682_people_with_one_name
**Name**: People with one name are told apart
**Complexity**: 2 points
**Dependencies**: AZ-4669_identity_people_lookup, AZ-4671_http_share_management, AZ-4677_web_share_people
**Component**: 01 identity, 06 sharing, 11 http api, 16 web app
**Tracker**: AZ-4682
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/decisions.md` D9
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

Two accounts with one name look the same in the share dialog, so a folder can be shared with the wrong person.

## Outcome

- A person whose name another account has too is shown with the day their account was made, in the list to pick from and among those who
  have access.
- A name that exists once looks as before, and the server does not send its date.

Excluded: names that only look the same; the names on the page "Shared with me" and in the move dialog.

## Acceptance Criteria

**AC-1: Told apart**
Given two accounts with one name
When the owner opens the share dialog
Then each is shown with the day it was made, with the time when the day is the same, and the share goes to the one that was picked

**AC-2: Nothing more is told**
Given a name that one account has
When it is looked up or listed
Then no date is sent

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| Other users learn when an account was made | owner, D9, 2026-12-17 | resolved | Low |
