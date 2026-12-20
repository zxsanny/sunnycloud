---
kind: queue-item
order: 553
source: operator, chat 2026-12-19 (Google Drive import), decomposed from google-drive-import.md
origin: operator
severity: medium
depends_on: [AZ-4723]
status: ready
tracker: AZ-4724
epic: AZ-4721
created: 2026-12-19
loop: 10
branch: dev
---
# AZ-4724 Google Drive import: keep in sync with Drive's change list

**Component**: 03 transfer (the job of AZ-4723)
**Complexity**: 3 points

## Problem
After the first copy, new and changed files in Drive stay behind.

## Outcome
- While "Keep in sync" is on (default on), the job keeps Drive's change token (`changes.getStartPageToken` at the end of
  the first copy) and reads `changes.list` about once a minute. That is the server asking Google, not a client asking the
  server, so `coderule.md`'s no-polling rule does not apply.
- Each change becomes the next step: new file → copy; changed file → a new revision of the same file; renamed or moved →
  follow it within the chosen folders; deleted or trashed → kept here (one-way; no deletion until sunnycloud has a trash).
- "Keep in sync" off stops reading changes; on again resumes from the kept token. A token Google no longer accepts leads
  to a full re-plan that copies only what is new or changed.

## Acceptance checks
Unit tests of core logic only:
1. A change list turns into the right steps: new, changed, moved into and out of the chosen folders, deleted (kept).
2. An expired change token leads to a re-plan, not a full re-copy.
