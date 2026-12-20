---
kind: queue-item
order: 556
source: operator, chat 2026-12-19 (Google Drive import, outcome 2 "the whole Drive or chosen folders"); feature assessment loop 10 gap G1, decision D17 answered A (owner, 2026-12-20, OPERATOR_TODO D58)
origin: operator
severity: medium
depends_on: [AZ-4723, AZ-4726]
status: done
tracker: AZ-4731
epic: AZ-4721
created: 2026-12-20
loop: 10
branch: dev
---
# AZ-4731 Google Drive import: pick the Drive folders to copy

**Component**: contracts, 03 transfer, 11 http_api, 16 web
**Complexity**: 5 points

## Problem
The epic offers "the whole Drive or chosen folders", but the page can only offer the whole Drive: nothing lists a
person's Drive folders, and the browser never holds the Google token (`16_web_app/description.md`: no token handling
in JS; CSP `connect-src 'self'`), so Google's own Picker is out. The start route already takes Drive folder ids. A
chosen folder that the listing does not find is dropped from the plan without a word
(`03_transfer/src/import/drive/listing.rs`, the `chosen` filter).

## Outcome
1. **A route lists one Drive folder's subfolders**: `GET /api/v1/imports/google-drive/folders?parent=<id>` (no
   `parent` = the top of "My Drive"), session only, read-only at Google, with the person's own token. Each entry: id
   and name. Sorted by name. A `parent` that is not a Drive id (`[A-Za-z0-9_-]`, at most 256
   bytes) is a 400; a folder Google does not have is a 404; no connection, reconnect needed and feature off answer as
   the other import routes do.
2. **A folder picker on the page** (Choose card): "Whole Drive" (default) or "Chosen folders"; the picker steps into
   folders and back like the Files page's move dialog, ticks folders, and lists the chosen ones by name with a remove
   button. Start sends their ids in `folders`. Folders shared with the person are not under My Drive: the "Include
   files shared with me" switch covers them, and the picker says so in one line.
3. **A chosen folder Drive no longer has is reported, not dropped**: it becomes a skipped entry of the run with the
   reason "the folder is no longer in your Google Drive", so it shows in the Skipped list and its count.

## Acceptance checks
Unit tests of core logic only (owner, 2026-12-02):
1. Given a Drive listing of one folder's children, when the subfolder list is built, then it holds only folders that
   are not in the trash, sorted by name.
2. Given chosen folder ids where one is no longer in the listing, when the run is planned, then the others are planned
   as before and the missing one is a skipped entry with its reason; a chosen folder inside another chosen folder
   still comes with its parent.
3. A `parent` that is not a Drive id is refused before any call to Google.
4. The picker (vitest): stepping in and back, ticking and unticking, "Whole Drive" sends no `folders`, "Chosen
   folders" sends the ticked ids; Start is disabled while "Chosen folders" has none ticked.

## Code sections
- contracts `transfer/google_drive.rs`: a `DriveFolderEntry` and `DriveImportService::folders(principal, parent)`.
- 03 `import/drive/google.rs` (`DriveSource`: one call listing a folder's child folders, `q` with the parent id and
  the folder mime type, `trashed = false`), `service.rs`, `listing.rs` (the missing chosen folder as a skipped entry).
- 11 `registry/imports.rs` (the route, its spec and OpenAPI entry), the OpenAPI snapshot, the generated web client.
- 16 `pages/import/ChooseCard.svelte`, a new `pages/import/FolderPicker.svelte`, `view.ts`.

## Constraints
- Read-only scope at Google; nothing is written to Google Drive. Each step in the picker is one call to Google; no
  cache, no listing of the whole Drive for the picker.
- The page reads the folder list on demand (a person's click); it is not a poll.
- No new background job, table or config option.

## Excluded
- Choosing single files, or folders inside "Shared with me" (the shared switch copies them all).
- Search inside the picker.

## Result (batch 284, loop 10)
Done. "Has subfolders" was left out of each entry: knowing it costs one more Google call per folder shown, and the
constraint is one call per step; an empty folder says "This folder has no folders inside" when opened.
