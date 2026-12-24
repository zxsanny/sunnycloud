# Autodev loop record — loop 39

loop: 39
branch: dev
plan_artifact: none (short loop: one change in the shared download code)
tasks_shipped: [large-file-download-speed]
origin: agent
leftovers: []
smoke: PASS (agent-verified: the real daemon killed at 308 and 706 MiB of a 1 GiB download, the file right in the end; two computers in sync; an own file kept)
smoke_artifact: GitHub runs 51582715437, 51585949463, 51587396906 (branch bench/loop-39-large-file, never merged)
loop_end_merge: none
checks: 4,967 workspace tests, 296 vault server tests, fmt, both clippy runs

## Measurement

One file of 1 GiB, real daemon and server on a GitHub runner, 1 Gbit/s, 20 ms round trip, three runs each.

| Blocks under way | Until the file is in place | Peak memory |
|---|---|---|
| 1 (before) | 26.2 to 26.6 s | 20 MiB |
| 2 | 15.5 to 16.1 s | 23 MiB |
| 4 (chosen) | 14.5 to 14.6 s | 28 MiB |
| 8 | 14.2 to 14.5 s | 38 MiB |

A second run timed the steps: the transfer of the 1 GiB takes 9.3 to 9.4 s with 4 blocks (about 115 MB/s, 92 % of the link; AC-2 asks
for 90 %) and 21.4 to 21.6 s with 1. The other 3 s are the sync of the finished file to the runner's disk (`dd` with a
sync writes 226 to 321 MB/s there); AC-2 assumes an SSD or NVMe. 40 files of 20 MiB: 7.7 to 7.9 s, before 8.3 to 8.8 s;
the peak memory of that set goes from 45 to 82 MiB up to 87 to 90 MiB.
