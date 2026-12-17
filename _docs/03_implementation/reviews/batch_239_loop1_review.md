# Code Review Report
**Batch**: AZ-4674, AZ-4675 | **Date**: 2026-12-17 | **Verdict**: PASS

`revisit-security`: this batch pushes data of one account to another. The cumulative review of batches 237-239 reads it again.

## Findings

An independent reader (security and correctness, batches 237 to 239) found these in the live updates; all are fixed in this batch.

| # | Severity | Category | Finding | Fix |
|---|----------|----------|---------|-----|
| 1 | Medium | Bug | A folder that the owner makes a vault while a page shows it stayed on that page for good: creating a vault has no change number | `changed_since` names the vaults of the open folder each time |
| 2 | Medium | Bug | One look read all changes of the owner at once, and each frame had its own 10 s: much memory, and a slow client put off the next check of its session and share | 500 changes per look, one 10 s for all its frames, the next part at once |
| 3 | Low | Bug | An item added and deleted between two looks could stay on the page when its listing had caught it | Deleted in the open folder is told also when the server did not hold the item |

The slow client of finding 2 has no test of its own: the size of the socket buffers decides when a send waits.

Findings about other parts of sharing go to the cumulative review of batches 237-239.

## Checked
- **What leaves the database**: the reach is checked in the same statement that reads the changes. Of a node that is not in the open
  folder only its id and the number of the change are read, and the id is passed on only when the page held that node before.
- **No picture of the rest**: deleted and moved out look the same. An unknown share, a foreign one and an ended one look the same.
- **The end of a share**: the session and the share are read again before every look. A look runs at each wake and at least every 2 s,
  and its frames are sent within 10 s or the socket is closed.
- **Previews**: the event must be of the owner's account and of a content that lies in the open folder.
- **No gap at the start**: the wake is registered before the folder is read, and the client lists the folder after `SharedOpened`.
- **Load**: one folder per socket, at most 50,000 items (about 5 MB), looks run one after the other, a wake that comes during a look
  is one more look. Without changes an open page costs three short reads every 2 s.
- **The own feed**: `Subscribe`, its resume point and its frames are unchanged; `change_frames` moved to its own file as it was.
- **Simplicity**: no new table, no new route, no new job. The picture of the folder lives in the socket and dies with it.

## Open for later tasks
- A client can send `OpenShared` as often as it likes; the server answers one at a time. The channel has no limit on inbound frames
  in general (`realtime.md`).
