# Security report — loop 35: files up to 500 GiB (AZ-4791)

**Date**: 2026-12-24 | **Scope**: the diff of AZ-4791 | **Verdict**: PASS_WITH_WARNINGS

| # | Severity | What | State |
|---|----------|------|-------|
| 1 | Low | A signed-in person who sends four large finishing requests very slowly holds the four places for up to the request time (60 s); other large finishing requests (files over about 120 GiB) wait or are reset and tried again. Smaller files and every other route are not affected | accepted; people here are invited |
| 2 | Low | Progress of a 500 GiB upload takes 8 MB of server memory while blocks arrive; with 8 open uploads per person that is 64 MB per person | accepted; an idle entry is dropped |

## Checked
- The new table has row-level security like its session, carries the account in its key to the session, and goes with the session.
- The larger body limit is on the two finishing routes only. A caller without a valid sign-in is refused before a byte of the body is read.
- The size setting cannot be raised above what a finishing request can carry; the server does not start.
- The quota and the free-space floor are checked at the start of an upload, whatever its size.
- A set bit always has its hash, so a block that was never written cannot count as received.
