---
title: /tmp on zxstation is a 31 GB tmpfs shared by every session; build Rust into a gitignored folder under src/target/, not the scratchpad
applies_when: a worker or session sets CARGO_TARGET_DIR, or a command fails with EDQUOT, "No space left on device", lost output or a linker bus error; or a free-space test of volume_floor fails
source: 2026-11-29, implement batch 145 (AZ-3971 and AZ-4008 workers)
---

`/tmp` is a tmpfs of 31 GB, and every Claude Code session's scratchpad lives under `/tmp/claude-1000/`. A cargo target
directory of this workspace takes 1-7 GB, so two or three workers building in their scratchpads, plus an older
session's folder (17 GB in `/tmp/claude-1000/-develop-zxsanny-sunnycloud/c5f97ad6-…` on 2026-11-29), fill the
quota. The effect is not a clear error: commands lose their output, files come out empty and the linker dies with a
bus error (EDQUOT).

Give each worker its own target directory under the repository's gitignored `src/target/`, for example
`CARGO_TARGET_DIR=src/target/w145-sync` (absolute path), as batch 142 did with `src/target/w142-sync`; it lives on the
`/develop` disk. Check the space first with `df -h /tmp` and `du -sh /tmp/claude-1000/*/* | sort -h | tail`. Another
session's folder is not yours to delete: name it to the operator.

The tests of `src/components/03_transfer/tests/volume_floor` measure the free space of `/tmp` and allow about 124 MB of change during a
test. They run alone within our own test run, but another session that compiles into `/tmp` moves it by more (about 290 MB
in one second on 2026-12-16, batch 235). Such a failure is not the change under test: look at `df` and the other sessions,
then run the leg again when they are quiet. Do not loosen the test.
