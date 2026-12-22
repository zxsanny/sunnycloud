---
kind: queue-item
order: 830
source: operator, 2026-12-03 (chat): company features, to be designed in a later autodev session, after team spaces
origin: operator
depends_on: [AZ-4736]
status: ready
blocked_on:
created: 2026-12-03
scanned:
---
# File version history and user trash

**2026-12-22**: the user trash is built (ADR-008, AZ-4698 to AZ-4700). Only the version history is left; the text below predates that.

## Problem
Teams need to get back an earlier version of a file, or a deleted file, without asking the server operator. Today users
have neither: only the operator restores, within a retention window (default 7 days).

This reverses recorded decisions: `00_problem/problem.md` (no version history), `restrictions.md` (no version history
or user trash), the out-of-scope list of `acceptance_criteria.md`, and ADR-005. The design needs the owner's explicit
approval and a new ADR.

Open points for the design, none decided: what is kept and for how long; limits per file; whose storage it counts
against; who may see, restore and permanently remove, in personal files and in a space; which clients get it.

Rough size, not designed: 50 to 90 points.

## Outcome
A user recovers an earlier version of a file and a deleted file by themselves, and synced devices receive the result.

## Code sections
Components 02 tree, 04 blobstore, 05 sync_feed, 07a quota, 11 http_api, 12 operator_cli, 16 web_app (and 13, 14, 17 if
the design says so); `data_model.md` § 5 and § 6; ADR-005.

## Acceptance checks
A user restores an earlier version of a file and a deleted file without the operator. The rest is written by the design.

## Needs
none

## Constraints
- Account deletion stays immediate and complete (AC-27), with the space rule of ADR-018.
- No committed revision may reference a missing blob; the stored file is never a mix of two edits (AC-8, AC-68).
- A decision that needs attention gets its independent second opinion at design time.
