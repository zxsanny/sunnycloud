---
title: The disk `/azaion` on rig writes about 490 MB/s for the first 28 GB or so and then about 50 MB/s, until it has rested for long
applies_when: a build, image build or test run on rig is slow while the CPUs are idle, or before writing tens of GB to `/azaion`
source: 2026-12-27, measured for the owner's question why builds take 15 minutes
---

- `/azaion` (`sdb`) and `/azaion-media` (`sda`) are two Seagate BarraCuda SATA SSDs of 1.92 TB (ZA1920CV10002), a budget desktop
  model: 510 MB/s is Seagate's figure for a new, empty drive; endurance 600 TB. Both are healthy (no bad sectors, 6 Gbit/s link).
- Measured on the idle `sda` (direct writes of random data): 490 MB/s up to 28 GB, then 46-53 MB/s; after 20 s and after 60 s of
  rest still 51-56 MB/s. `sdb`, which was at 25-30 MB/s and 100 % busy during builds, wrote 300 MB/s again an hour or two later.
  This is how a drive with a small fast write area behaves; Seagate's datasheet does not name one.
- `/azaion` carries everything: Docker, CI, the live site, all checkouts. It took 1,755 GB of writes in the 46 hours after a restart.
- TRIM runs weekly (`fstrim.timer`, Mondays about 01:00). `discard` counters in `/proc/diskstats` were 0 since that restart.
- Look: `cat /proc/pressure/io` and `iostat -dxm sdb 5 2` (`%util` near 100 with `wMB/s` below 60 is this).
- A full build of all test programs can go to memory instead: `CARGO_TARGET_DIR` below `/tmp`, `CARGO_INCREMENTAL=0`, one build at
  a time (about 17 GB; the per-user quota of `/tmp` on rig is about 48 GB and other programs use it too), deleted afterwards.
