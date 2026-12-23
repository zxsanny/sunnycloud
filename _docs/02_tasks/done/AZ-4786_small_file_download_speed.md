---
loop: 33
branch: loop/33-small-file-downloads
---
# Many small files download at least 3 times faster

**Task**: AZ-4786_small_file_download_speed
**Name**: Faster small-file downloads of the desktop client
**Complexity**: 3 points
**Dependencies**: AZ-4785
**Component**: 14 desktop_daemon, 13 sync_core
**Tracker**: AZ-4786
**Epic**: AZ-3625

## Problem
A new device needs about 40 ms per small file, so 10,000 files would take several minutes. AZ-4785 says why.

## Measured causes
Measured 2026-12-23 (AZ-4785) on a GitHub-hosted runner: 4 processors, ext4 on a virtual disk (sync of a new 100 kB file: median
0.34 ms), 1 Gbps, 20 ms round trip, release builds. 2,000 files (309 MB) in 100 folders: 32.26, 31.66 and 31.64 s, **median
31.66 s**, so AC-1 asks for **10.55 s or less**. 200 files: 3.66, 3.50 and 3.44 s. One more file costs 15.6 ms; the fixed part is
about 0.4 s. The steps below, on the longest chain, explain over 99 % of the time. The gains are estimates.

| # | Cause | Time of 31.7 s | Expected gain |
|---|-------|----------------|---------------|
| 1 | Only 4 downloads at once, and each waits for two answers in turn: the revision (23 ms), then the content (29 ms) | 24.7 s | about 20 s with 32 at once |
| 2 | The new folders are listed a second time, one after the other, when their rows are placed | 2.4 s | about 2 s |
| 3 | The first sync lists the folders one after the other | 2.3 s | about 2 s |
| 4 | The disk sync of every file runs on the one task that also starts the downloads | 1.0 s | about 1 s; more on a disk with a slower sync |

Cheap, not worth a change: index writes 0.37 s, placing 0.27 s, renames 0.15 s, temp files 0.10 s, checks 0.09 s, start-up about
0.2 s. Hashing and writing take 0.4 s, spread over the parallel downloads.

## Acceptance Criteria
**AC-1**: On the setup of AZ-4785, the median of 3 downloads of 2,000 small files takes at most a third of the time measured there.
**AC-2**: A file counts as downloaded only after its hash was verified and its content was synced to the disk.
**AC-3**: Given the daemon is killed at any step of a download, when it starts again, then no file is broken or half written under
its real name, and the missing files are downloaded.
**AC-4**: Given the user creates or changes a file at a path while its download is under way, then that file is not replaced.
**AC-5**: Given one file of many cannot be downloaded, then the others are still put in place.
**AC-6**: The download of one large file is not slower than before, and memory stays bounded by the number of downloads at the
same time, not by the number of files.

## Tests
AC-2 to AC-5 are own logic: unit tests of the change applier; name the existing ones that cover a row already. AC-1 and AC-6 are
measured once by hand and recorded in the batch report, with no new performance test.

## Constraints
- Fix the largest measured causes only, the simplest change first. Stop when AC-1 is met.
- The disk sync is not removed to gain speed. It may run in parallel or for a group of files.
- The index entry is still written before the rename (`put_in_place`), so that `start::recover` can undo a write.
- A new or changed server route needs a decision first; prefer the routes that exist.

## Out of scope
Sending only the changed blocks of an edited file, uploads, a change of the block format.
