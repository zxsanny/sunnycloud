---
kind: queue-item
order: 554
source: operator, chat 2026-12-19 (Google Drive import), decomposed from google-drive-import.md
origin: operator
severity: medium
depends_on: [AZ-4723]
status: ready
tracker: AZ-4725
epic: AZ-4721
created: 2026-12-19
loop: 10
branch: dev
---
# AZ-4725 Google Drive import: progress and skipped files as realtime frames

**Component**: 11 http_api realtime (`realtime.md`), 16 web (`src/web/src/lib/realtime/frames.ts`)
**Complexity**: 3 points

## Problem
The person's pages must see the import live without asking the server on a timer (`coderule.md`).

## Outcome
- A new frame on the existing realtime channel: state (planning, copying, paused, syncing, done, failed, reconnect
  needed), files and bytes done of the total, time left, and the skipped files with their reasons (the first 100 and the
  count).
- Sent to that person's sessions only, at most about once a second while copying, and at once on each state change.
- The finish message: "Google Drive import finished: 60,950 files, 397 GB. 50 skipped (see list)."

## Acceptance checks
Unit tests of core logic only:
1. The frame built from the job's state carries the counts, time left and skipped reasons, and goes to the owner's
   sessions only.
2. Progress frames are throttled to about one a second; a state change is sent at once.
