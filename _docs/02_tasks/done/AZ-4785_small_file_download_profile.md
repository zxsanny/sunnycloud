---
loop: 33
branch: loop/33-small-file-downloads
---
# Find where the time goes when many small files are downloaded

**Task**: AZ-4785_small_file_download_profile
**Name**: Profile small-file downloads of the desktop client
**Complexity**: 2 points
**Dependencies**: AZ-3905, AZ-3906, AZ-3964
**Component**: 14 desktop_daemon, 13 sync_core
**Tracker**: AZ-4785
**Epic**: AZ-3625

## Problem
A new device downloads many small files slowly. In a trial on 2026-12-23 (release daemon and server, 1 Gbps, 20 ms round trip)
200 files of 1 KiB to 1 MiB, 30 MB in all, took 7.8 s and 8.3 s: about 40 ms per file. Waiting for the network explains 1-2 s.

## What the code shows (suspects, none measured)
- `change_applier/downloads.rs`: 4 downloads at the same time (`AT_ONCE`), but `settle` finishes files one after another on
  the task that also starts the next downloads. Finishing is `seal` (`sync_all`), `begin_write`, the rename and `finish`.
- `download_all` calls `place` for each file before it starts, also one after another.
- `sync_core/src/download.rs`: two requests per file, `get_revision` and then the content.
- `finish` writes the index once per file. The index runs with `synchronous = NORMAL`.
- Fixed start-up time: the first listing of the folder and the feed.

## Acceptance Criteria
**AC-1**: Given a new device and 2,000 files of 1 KiB to 1 MiB on the server, at 1 Gbps and 20 ms round trip, when the folder is
downloaded with release builds, then the total time is recorded for 3 runs, with every file's hash checked.
**AC-2**: The same run gives the time per step (start-up, `place`, `get_revision`, content, `sync_all`, index writes, rename), and
the steps on the longest chain explain at least 90% of the total.
**AC-3**: Runs with 200 and 2,000 files separate the fixed start-up time from the time per file.
**AC-4**: The result names the causes in order of cost, with the expected gain of removing each, and is written into
AZ-4786 before that task starts. A suspect above that turns out to be cheap is named as such.

## Constraints
- Measuring only: no change of behaviour is merged. Temporary timers are removed again.
- No performance test is added to the suites (owner, 2026-12-02: only our own core logic is tested).
- Not on the machine that serves the live Drive: it went down on 2026-12-23 seconds after a load test began (cause unknown).
- Say which disk was used: the cost of `sync_all` depends on it.

## Out of scope
The fix (AZ-4786), uploads, large files, the web and phone apps.
