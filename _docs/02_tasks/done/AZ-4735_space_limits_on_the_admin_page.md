# Set the space limit of each server in the web app

**Task**: AZ-4735_space_limits_on_the_admin_page
**Name**: Space limits on the admin page
**Description**: Admin, Quotas has "Server limits": one row per server, set and removed there. Replaces the setting of AZ-4734.
**Complexity**: 3 points
**Dependencies**: AZ-4734
**Component**: 04 blobstore, 07 admin, 11 http api, 21 data server, web
**Tracker**: AZ-4735
**Epic**: AZ-4473

## Problem
Owner, 2026-12-21, on the Quotas page: "where can I put cap on the rig", "no configuration in UI?", "Add on UI possibility to set
quota per server". AZ-4734 made it a settings-file value that needs a restart.

## Outcome
Table `server_space_limits` (one row per server with a limit; NULL id is the main server). The main server hands a new limit to its
writer at once; a data server reads its row from its replica at every copy step, and the smaller of it and its own
`SUNNYCLOUD_DATA_SERVER_SPACE_LIMIT` holds. `SUNNYCLOUD_BLOB_SPACE_LIMIT` is gone: one place to set it.

## Acceptance Criteria
**AC-1**: A limit saved for the main server refuses files over it at once and after a restart; removing it lets them in.
**AC-2**: A data server follows its limit from its next step; a limit below what it holds removes no copy.
**AC-3**: Only an admin session reads or changes limits; each change is audited.
**AC-4**: The page shows every server that is not revoked; per-person quotas are folded below unless someone has one.
