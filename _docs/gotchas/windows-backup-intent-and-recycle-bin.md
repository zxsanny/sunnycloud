---
title: On Windows, backup intent ignores file locks for an administrator, and the shell destroys files it promised to recycle
applies_when: opening files with NtCreateFile or CreateFileW on Windows, deleting through the shell, or a lock test passes only for a standard user
source: 2026-12-10, loop 1, AZ-3893, measured on WIN-LAP
---

- `FILE_OPEN_FOR_BACKUP_INTENT` (`FILE_FLAG_BACKUP_SEMANTICS`) with an enabled backup privilege (an elevated or ssh
  administrator token) reads a file that another program holds open for reading with no sharing, and skips its
  permissions. `NtCreateFile` opens folders without it; only `CreateFileW` needs it, for folders.
- `IFileOperation::DeleteItem` with `FOFX_RECYCLEONDELETE`: a file larger than the recycle bin is announced to
  `PreDeleteItem` with `TSF_DELETE_RECYCLE_IF_POSSIBLE` and then destroyed. Only `PostDeleteItem` tells, with no
  recycled item. `FOF_WANTNUKEWARNING` opens a dialog even with `FOF_SILENT`. A bin that is turned off and a volume
  without a bin are announced honestly.
- "In use" comes back from the shell as `COPYENGINE_E_SHARING_VIOLATION_SRC` (0x80270027), not as a Win32 code.
- SMB answers "The parameter is incorrect" (87) to the POSIX rename and delete requests; the older ones work.
- `windows::core::implement` needs `windows-core` as a direct dependency.
- To test a small recycle bin: a VHDX made with `diskpart`, then `MaxCapacity` (MB) and `NukeOnDelete` under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}`. Remove both afterwards.
- NTFS does not rename a folder while a file in it is open: 10,000 folder swaps under a writer take about 10 minutes.
