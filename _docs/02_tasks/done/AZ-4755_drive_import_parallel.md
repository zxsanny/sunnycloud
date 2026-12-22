---
loop: 19
branch: loop/18-drive-import-parallel
---
# The Google Drive import copies four files at once

**Task**: AZ-4755_drive_import_parallel
**Name**: Four files of an import are copied at once
**Description**: The job copies up to four files of a run at the same time.
**Complexity**: 3 points
**Dependencies**: AZ-4753
**Component**: 03 transfer
**Tracker**: AZ-4755

## Problem

One file at a time was about one small file per second on the live server (2026-12-22), with its processor almost idle.

## Acceptance criteria

- **AC-1**: up to four files are copied at once, each once; the run is done after the last.
- **AC-2**: a pause or a cancel takes no new file; the files under way finish and are counted.
- **AC-3**: a file that takes longer than the job's cycle does not hold up the others.

## Decisions

- Four, a constant: half of a person's open uploads (`max_open_sessions`, 8), so their own uploads go on.
- The copies run inside the one job, polled together. A loop that waited for the run's row while a copy held that row
  would wait for itself.
- The copies share one Google token; asking for a token is a call to Google.
