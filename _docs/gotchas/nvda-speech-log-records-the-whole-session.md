---
title: NVDA's speech log records everything it reads, the user's notifications and other windows included
applies_when: running NVDA (or another screen reader) with logging on a machine a person is using
source: 2026-12-12, loop 1, AZ-3886
---

- NVDA at log level 12 logs every spoken line: chat notifications and the page of whichever window has the focus after
  the test window closes end up in the log, even after the machine was idle for 30 s.
- Filter on the machine itself to the lines between the test's first and last key, never print the whole log into a
  session, and delete the log afterwards.
- NVDA loads `IAccessible2proxy.dll` and `ISimpleDOM.dll` into running programs (a browser): its folder cannot be
  removed until they exit. `MoveFileEx(path, NULL, 4)` queues them for the next restart (from PowerShell pass
  `[NullString]::Value`; `$null` arrives as an empty string and fails).
