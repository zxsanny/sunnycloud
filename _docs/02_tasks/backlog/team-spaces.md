---
kind: queue-item
order: 800
source: _docs/02_task_plans/team-folders/design.md (ADR-018; owner, 2026-12-03: "After v1.0")
origin: operator
depends_on: []
status: blocked
blocked_on: v1.0 is not released yet (owner decision 2026-12-03: team spaces are built after v1.0)
created: 2026-12-03
scanned:
---
# Team spaces: shared folders for families and teams

## Problem
Users can share only by public link. Families and teams need folders that several users see, change and sync.

## Outcome
An admin creates a space with its own storage limit and adds members as readers or writers. Members work in it in the
web app and sync it with the desktop client. Content stays when a member leaves or is deleted.

## Code sections
`_docs/02_task_plans/team-folders/design.md` § 2 to § 6 and § 8 (components 01, 02, 03, 05, 06, 07, 07a, 08, 11, 12,
13, 14, 15, 16, 20).

## Acceptance checks
The six checks of `design.md` § 9, and the AC-59 matrix extended with non-member and reader actors.

## Needs
none

## Constraints
- Order: server, then web, then desktop (about 94 points, `design.md` § 8). Desktop builds on the v1.0 sync loop.
- The membership gate is `revisit-security` (ADR-018).
- To ask the owner when this starts: the release number and its order against v1.1 and v1.2; the new AC-27 wording
  (files committed into a space belong to the space); whether a server-side move into a space is wanted (about 8 points).
- Re-check the line references and sizes of `design.md` against the code as it is then.
