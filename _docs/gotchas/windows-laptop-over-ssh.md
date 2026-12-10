---
title: The Windows host is `ssh win`; its ssh shell is PowerShell 5.1, and a firewall drop looks like a dead host
applies_when: running anything on the Windows laptop (WIN-LAP), or ssh to it times out
source: 2026-12-10, loop 1, operator need N5
---

- The default ssh shell is Windows PowerShell 5.1. cmd built-ins need `cmd /c` (`ssh win 'cmd /c ver'`). Send a longer
  script as `powershell -NoProfile -EncodedCommand <base64 of UTF-16LE>`, so no quoting layer touches it.
- ssh prints a three-line post-quantum warning on stderr; `-o LogLevel=ERROR` hides it.
- A timeout on every port while `ip neigh show <address>` says REACHABLE means the machine is on and its firewall drops
  the packets (network profile Public), not that it is off. The rules `sunnycloud-ssh` and `sunnycloud-ping` on the
  laptop open port 22 and ping to the home network on every profile.
- The ssh account is an administrator. A check that a spec asks for as a standard user needs a separate account.
- It is a personal machine without snapshots: undo every change a test makes.
- It is always plugged in (owner, 2026-12-10) and never sleeps when idle: long runs need no reminder about power.
