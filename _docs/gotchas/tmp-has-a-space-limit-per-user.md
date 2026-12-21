---
title: /tmp on zxstation has a space limit per user; big tests fail with "Disk quota exceeded" while it still has room
applies_when: running the decoder video tests or the whole workspace on zxstation
source: loop 13 (shared pool), 2026-12-21, AZ-4733
---

`/tmp` is tmpfs (31 GB) with a quota per user, shared by every agent session of that user. At about 25 GB used, tests that write
video clips fail with os error 122. Check `du -sh /tmp/claude-1000/*/*`, and give the run a folder on the big disk:
`export TMPDIR=/develop/zxsanny/targets/<loop>/tmp`. With it all 25 tests passed.
