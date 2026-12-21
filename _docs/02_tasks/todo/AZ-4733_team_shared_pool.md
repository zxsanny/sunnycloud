---
loop: 13
branch: dev
---
# One shared pool of space for the people of a server

**Task**: AZ-4733_team_shared_pool
**Name**: Team shared pool
**Description**: People without a limit of their own share the free space of the server's file disk.
**Complexity**: 5 points
**Dependencies**: None
**Component**: 07a quota (with 04, 03, 07, 11, 12 and the web app)
**Tracker**: AZ-4733
**Epic**: AZ-4473

## Problem
See `_docs/02_task_plans/team-shared-pool/problem.md`. Decisions: `decisions.md` beside it.

## Acceptance Criteria
**AC-1**: Given no `default_quota` and 1.4 TB free above the floor, when a person without an own limit reads their quota, then
`shared_free` is 1.4 TB and `effective_limit` is used + reserved + 1.4 TB; when the disk fills, both fall.
**AC-2**: Given the same server, when that person reserves 400 GB, then it is granted; the file is refused only when it would take
the disk below the floor, also when several people upload at once.
**AC-3**: Given an own limit, when a reservation goes over it, then it is refused and `shared_free` is null; people who signed
themselves up keep theirs.
**AC-4**: Given `default_quota` set, then everything is as before.
**AC-5**: The web app shows "used by you" and "free for everyone" instead of a limit, warns below 10 GB, and the admin's Quotas tab
shows the shared free space.

## Tests
| AC | Test |
|---|---|
| AC-1, AC-3 | `07a_quota/tests/shared_space.rs`; `04_blobstore/src/shared_space.rs` (room above the floor) |
| AC-2 | `07a_quota/tests/shared_space.rs`; `03_transfer/tests/transfer/stage_refusals.rs` (full shared space); existing `03_transfer/tests/volume_floor` (uploads at once never pass the floor) |
| AC-4 | the existing 07a, 07 and 11 tests |
| AC-5 | `AppShell.test.ts`, `account/view.test.ts`, `AdminPage.test.ts` |

## Flagged concerns
| concern | policy/owner | status | severity |
|---|---|---|---|
| One person can fill the disk for everybody | D1; an own limit stays available | accepted-risk | medium |
| `blob_preallocate = false`: a running upload does not hold its space | D3 | accepted-risk | low |
