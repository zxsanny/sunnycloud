---
title: On the Mac, under 10 GiB free makes every server test that starts `sunnycloud` fail; cargo's incremental cache fills the disk within a day
applies_when: the server suite (pipeline_*, serve_*, doctor_*, migrate_*) fails in many unrelated tests at once on the Mac
source: 2026-12-20, loop 10, batch 282 (AZ-4725): 52 server tests failed with exit 2 and no code cause
---

The doctor's blob volume check fails below `10737418240` bytes free (`free space … is under the floor`), and `serve`
and `doctor --pre-flight` stop on that failure. The test helpers put the blob volume in a temp folder on the Mac's
only data volume, so when that volume has under 10 GiB free, every test that starts the binary fails (exit 2, or a
panic in `pipeline_support/download.rs` or `serve_support/http.rs` waiting for a server that never came up), while
the unit and `it` suites still pass. It looks like a broken change; it is the disk.

Check first: `df -h /System/Volumes/Data`. The usual cause is `src/target/debug/incremental` (34 GB after one day of
full-suite runs on 2026-12-20; `debug/deps` another 14 GB). It is a cache: removing `src/target/debug/incremental`
(after checking no cargo or rustc is running) costs one slower build, nothing else. Do not lower the floor in tests.
