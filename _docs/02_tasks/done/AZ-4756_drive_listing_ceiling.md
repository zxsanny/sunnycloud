---
loop: 21
branch: loop/21-drive-listing-ceiling
source: security audit loop 10 (`_docs/05_security/security_report_loop10_google_drive_import.md`, F1 Medium, F2 Low), 2026-12-20
---
# Google Drive import: a listing stops at 500,000 items

**Task**: AZ-4756_drive_listing_ceiling
**Name**: A ceiling on a listing, and no file names in error logs
**Description**: A listing or a change read stops past a ceiling; fault texts name ids, never paths.
**Complexity**: 3 points
**Dependencies**: AZ-4723, AZ-4724
**Component**: 03 transfer
**Tracker**: AZ-4756

## Problem

Planning read every page of the person's Drive listing into memory before it planned, and Keep in sync read the change
list the same way. Only one page was capped (8 MiB), so a huge Drive could stop the server for everyone, and a page
token Google repeats would loop forever. Fault texts, which are logged, carried file paths or a value of Google's answer.

## Acceptance criteria

- **AC-1**: a listing past 500,000 items ends the run `failed: drive_too_large` and never holds more than that; the
  page says "Your Google Drive is larger than this server imports at once".
- **AC-2**: a next page that is the page just read ends the run `failed: listing_refused`; 5,000 pages without an end
  count as too large.
- **AC-3**: a change list past the ceiling plans the run again.
- **AC-4**: a fault text holds a folder's id and the size, or a number in the plan; an unreadable answer is told by
  line and column.

## Decisions

- 500,000 items, a constant (owner, D65, 2026-12-22): about 150 to 200 MB at most.
- A change list that is too long plans the run again instead of ending it: the plan takes a new token and copies only
  what is new, and a Drive that is really too large then ends with the failure above.

## Checked, nothing to change

- Keep in sync cannot move a file into a vault: `update_node` refuses a move across a vault boundary (`check_vault`),
  and the job leaves the file where it is.
- For the same reason a planned target folder cannot be moved into a vault later.

## Known limit

The listing is always the whole Drive with the files shared with the person, whatever folders are chosen. A Drive above
the ceiling cannot be imported at all, not even folder by folder. Listing only the chosen folders would lift that.
