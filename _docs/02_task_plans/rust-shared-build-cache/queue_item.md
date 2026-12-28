---
kind: queue-item
order: 550
source: operator in chat, 2026-12-28 (build and test time of the Rust code); `_docs/loops/loop20/plan20.md` "Real levers", 3
origin: operator
depends_on: []
status: claimed
loop: 49
branch: dev
blocked_on: 
created: 2026-12-28
scanned:
---
# New worktrees reuse compiled libraries

## Problem
Every worktree has its own `src/target`, so its first build compiles all libraries again. On 2026-12-28 the whole
workspace with its tests, from nothing on 8 cores of a partly busy host, took 294 s, 2,195 s of CPU and 27 GB. About 21
loops were merged since 2026-12-05. `sccache` (a cache of compiled crates) was named in loop 20 and not tried.

## Outcome
It is measured whether `sccache` makes the first build of a new worktree clearly cheaper without slowing everyday
rebuilds. It is adopted if so; if not, the numbers and the refusal are written down.

## Code sections
`src/.cargo/config.toml` or the scripts in `scripts/dev/`; `scripts/ci/install-tools.sh` for the pinned version;
`_docs/02_document/deployment/environment_strategy.md`.

## Acceptance checks
1. Measured with and without the cache, on the same cores: the first build in a second worktree (wall, CPU, disk), and a
   rebuild after a change in one component and in `src/contracts`.
2. The rebuild after a change is not slower beyond the spread of the runs. `sccache` does not cache incrementally built
   crates, so our own crates must stay incremental.
3. The cache has a size limit and lives on `/azaion`, not in `/tmp` (its quota per user is about 48 GB).
4. A build works on a machine without `sccache`.

## Needs
The `sccache` release binary in a user folder; no `sudo`.

## Constraints
Local builds only: CI keeps `Swatinem/rust-cache`. Release builds do not use the cache.

## Result (2026-12-28): not adopted

`sccache` 0.23.0 (release file, checksum verified) on rig, `cargo build --locked --workspace --tests` with 8 jobs, through `rig-run.sh`
with at most 8 cores, the cache on `/azaion` with a 20 GB limit. One build for each first build, three for each rebuild. The power guard changes the number of cores
during a build, so processor time is the figure to compare; wall times swing by a factor of two or more.

| Build | Wall | Processor time | Cache hits |
|---|---:|---:|---:|
| First build of a worktree, no cache | 265 s | 2,005 s | |
| The same, filling an empty cache | 570 s | 2,608 s | 0 % |
| First build of a second worktree, default settings | 414 s | 2,180 s | 85 % |
| Filling, both worktree folders treated as one path (`SCCACHE_BASEDIRS`) | 573 s | 2,600 s | |
| First build of a second worktree, with that setting | 267 s | 1,886 s | 99 % |
| Only our own crates, all outside libraries compiled before | 210 s | 1,328 s | |

| Rebuild after a change (three times each) | No cache | With cache (default settings) |
|---|---:|---:|
| In `03_transfer`, processor time | 28, 27, 27 s | 29, 28, 28 s |
| In `src/contracts`, processor time | 82, 85, 85 s | 90, 86, 84 s |
| In `03_transfer`, wall | 18, 13, 13 s | 11, 11, 10 s |
| In `src/contracts`, wall | 61, 24, 25 s | 28, 59, 94 s |

Why it is refused:
- Two thirds of the work of a first build is our own crates (1,328 of 2,005 s). They are built incrementally, which `sccache` does not cache and
  which the everyday rebuilds need. Without them at most 677 s could be saved.
- Of those 677 s only 119 s were saved with 99 % hits (6 % of the build), and no wall time. The rest is probably what the cache cannot hold: 40
  procedural macros and 82 programs (mostly build scripts) are compiled and run each time. This was not taken apart further.
- Filling the cache costs 600 s of processor time more than a build without it, which about five new worktrees would have to earn back, each time
  the compiler or many libraries change.
- It adds a background server and a pinned tool.

A worktree's `src/target` had 11 GB after the first build, and the cache does not make it smaller.
Checks 1 to 3 are met by these numbers. Check 4 has nothing to test: no build setting changed. The three trial worktrees of the first round, the two of the second and both
caches were removed. What can make our own crates cheaper is the next item, `rust-linker-and-cranelift-trial`.
