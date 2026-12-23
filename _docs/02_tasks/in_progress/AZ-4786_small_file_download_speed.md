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
To be filled in from AZ-4785. The task does not start while this is empty.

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
