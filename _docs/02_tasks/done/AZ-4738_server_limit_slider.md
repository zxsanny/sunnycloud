---
loop: 15
branch: loop/15-quota-limit-slider
---
# Set the server limit with a slider

**Task**: AZ-4738_server_limit_slider
**Name**: Server limit slider
**Description**: On Admin, Quotas the limit of the main server is a slider over the size of its disk instead of a number and a unit.
**Complexity**: 2 points
**Dependencies**: AZ-4735
**Component**: 04 blobstore, 07 admin, 11 http api, web
**Tracker**: AZ-4738
**Epic**: AZ-4473

## Problem
Owner, 2026-12-22, on the Quotas page: "make the quota limit as a slider component raher than text and units".

## Outcome
`GET /admin/space-limits` also answers `main_disk_bytes`. The slider has round steps (at most 200 over the disk); its right end is
"No limit", which replaces the Remove button. Nothing changes until "Save limit".

## Acceptance Criteria
**AC-1**: Dragging or the arrow keys show the chosen size at once; Save stores it, and it is there after a reload.
**AC-2**: The right end removes the limit.
**AC-3**: The disk size is answered to an admin session only.

## Not included
A data server does not report the size of its disk, so its row keeps the number and unit. The per-person quota form is unchanged.
