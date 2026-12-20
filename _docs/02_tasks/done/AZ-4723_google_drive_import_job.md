---
kind: queue-item
order: 552
source: operator, chat 2026-12-19 (Google Drive import), decomposed from google-drive-import.md
origin: operator
severity: medium
depends_on: [AZ-4718, AZ-4722]
status: ready
tracker: AZ-4723
epic: AZ-4721
created: 2026-12-19
loop: 10
branch: dev
---
# AZ-4723 Google Drive import: plan, space check and the background copy job

**Component**: 03 transfer (the import core of AZ-4718, `components/03_transfer/src/import`), 11 http_api
**Complexity**: 5 points

## Problem
With a connection (AZ-4722) the server still copies nothing. The folder import of AZ-4718 plans and writes files from a
server folder; Drive is a second source for the same plan and write.

## Outcome
- Choices: the whole Drive or chosen folders; files shared with the person (off by default); the target folder (default
  a new folder "Google Drive"; never a vault).
- The plan from a Drive listing (Drive API v3 `files.list`): each file new, changed, already there, or skipped with its
  reason (a Form or Site cannot be exported; the owner blocks downloads; a shortcut). Docs → .docx, Sheets → .xlsx,
  Slides → .pptx, Drawings → .png through `files.export`; other files through `files.get` with `alt=media`.
- A space check before the start ("This needs 398 GB. You have 1.2 TB free."); not enough space refuses the start.
- One background job per connected person, a new background job named here as `coderule.md` asks: it runs with the
  browser closed, goes on after a server restart from its last committed file, pauses, resumes and cancels; files appear
  as they land (03 upload and commit, 07a quota, 08 media jobs).
- Routes: `POST /api/v1/imports/google-drive/runs` (start with the choices), `PATCH /api/v1/imports/google-drive/runs/current`
  (pause, resume, cancel), `GET /api/v1/imports/google-drive/runs/current` (first load only; live state is AZ-4725).

## Acceptance checks
Unit tests of core logic only:
1. The plan from a listing: new, changed (Drive's `md5Checksum`, or modified time and size for Google types), already
   there, skipped with its reason, and the export format of each Google type.
2. The space check refuses a plan larger than the free space and accepts one that fits.
3. Pause, resume and cancel move the job between its states; a resumed job does not copy a committed file twice.

## Constraints
One-way: nothing is ever written to Google Drive. Extend AZ-4718's plan and write; no second copy path.
