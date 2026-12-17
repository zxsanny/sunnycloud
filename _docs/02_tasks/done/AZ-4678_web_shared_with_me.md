---
order: 853
origin: operator
depends_on: [AZ-4674, AZ-4675]
---
# Sharing with users: "Shared with me" in the web app

**Task**: AZ-4678_web_shared_with_me
**Name**: "Shared with me" in the web app
**Complexity**: 5 points
**Dependencies**: AZ-4674_realtime_shared_folder, AZ-4675_server_user_sharing_wiring
**Component**: 16 web app
**Tracker**: AZ-4678
**Epic**: AZ-4664 (E-34)

## Document Dependencies
- `_docs/02_task_plans/user-sharing/design.md`, `_docs/02_document/adr/020_sharing-with-users-in-place.md`
- `_docs/02_document/contracts/06_sharing/user_shares.md` (consumers read that file, not this task)

## Problem

A member has no page for what others share.

## Outcome

- A page lists what is shared, by whom and how. A shared folder opens like one's own, with previews, downloads and live updates.

Excluded: Editing.

## Acceptance Criteria

**AC-1: Browse**
Given a shared folder
When it is opened
Then folders, previews, players and downloads work; the path starts at the shared folder

**AC-2: Viewer**
Given a viewer
When the row menu is opened
Then only open, download and leave are offered

**AC-3: Ended**
Given an open page
When the share ends
Then the page says so and leads back

Each criterion has a component-level test of the product's own logic (owner, 2026-12-02).

## Flagged concerns

| Concern | Policy / owner | Status | Severity |
|---------|----------------|--------|----------|
| none | — | resolved | Low |
