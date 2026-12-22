---
loop: 16
branch: loop/16-drive-import-stuck
---
# The Google Drive import copies files again

**Task**: AZ-4753_drive_import_stuck
**Name**: The import job no longer crashes at the end of a download
**Description**: A source stream is never read past its end.
**Complexity**: 2 points
**Dependencies**: AZ-4723
**Component**: 03 transfer
**Tracker**: AZ-4753

## Problem

On the live server (2026-12-22) an import planned 10,050 files and stayed at 0. `Blocks::next`
(`src/components/03_transfer/src/import/write.rs`) met the end of the download while it filled the last block, and the
next call read the stream once more. Google's download stream (`stream::unfold`) panics on that, so every file whose
size is not a multiple of the block size ended the job's cycle. The run stayed claimed for the 10-minute lease, then
the same file crashed again. The tests missed it: their fake download was a `stream::iter`, which allows such a read.

## Acceptance criteria

- **AC-1**: a file whose size is not a multiple of the block size is copied from a stream that panics when it is read
  past its end.
- **AC-2**: the import tests' fake download is such a stream.
