# A space limit per server for the whole installation

**Task**: AZ-4734_space_limit_per_server
**Name**: Space limit per server
**Description**: The owner can cap what all files of sunnycloud take together on a server.
**Complexity**: 2 points
**Dependencies**: AZ-4733
**Component**: 04 blobstore (with 07a, 07, 11, 12 and the web app)
**Tracker**: AZ-4734
**Epic**: AZ-4473

## Problem
Owner, 2026-12-21: "it should be possible to put a cap per server for the whole sunnycloud. And we could have multiple servers on
1 deployed instance". A data server has `SUNNYCLOUD_DATA_SERVER_SPACE_LIMIT`; the main server had only its disk.

## Outcome
`SUNNYCLOUD_BLOB_SPACE_LIMIT` in the settings of the main server. A setting per server, as on the data servers, not a value in the
database: each machine's owner decides, and it holds from the start of the process.

## Acceptance Criteria
**AC-1**: Given a limit, when a file would take the files of the server over it, then it is refused as a full server.
**AC-2**: The free space people share is the smaller of the disk's and what is left of the limit; it falls the moment an upload starts.
**AC-3**: Admin, Quotas names the limit.
**AC-4**: Without the setting nothing changes.

## Tests
`04_blobstore/src/shared_space.rs` (sum, admitted files, new sum), `04_blobstore/tests/writer/create.rs`, `11 identity/admin.rs`,
`AdminPage.test.ts`.

## Flagged concerns
| concern | status | severity |
|---|---|---|
| The database and the container images are not counted, only the files | accepted-risk | low |
| Files removed count until the next sum (30 s or more) | accepted-risk | low |
