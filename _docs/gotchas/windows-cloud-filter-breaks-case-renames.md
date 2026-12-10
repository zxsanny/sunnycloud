---
title: On a Windows disk with the cloud filter, a rename that changes only the case of a name fails with "already exists" under POSIX semantics
applies_when: renaming files on Windows with FileRenameInfoEx, or a case-only rename test passes on one day and fails on the next
source: 2026-12-10, loop 1, AZ-3907, measured on WIN-LAP
---

- `FILE_RENAME_POSIX_SEMANTICS` without `FILE_RENAME_REPLACE_IF_EXISTS` answers 183 for `A` to `a` while the filter
  `CldFlt` is attached to the volume (`fltmc instances -f CldFlt`). Without the POSIX flag, or with the replace flag, the
  same rename works. The flag is only about replacing a file that is open, so do not set it on a rename that keeps.
- The same test passed on the same boot before the first `CfRegisterSyncRoot` on that disk and failed 300 of 300 times
  after it. OneDrive registers the same way, so expect the filter on users' computers.
- A test that registers a cloud folder therefore changes what the later tests on that computer meet.
