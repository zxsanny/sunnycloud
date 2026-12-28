---
loop: 49
branch: dev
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

## Flagged concerns
| Concern | Owner | Status | Severity |
|---|---|---|---|
| rig runs builds only under the power guard, whose core limit changes, so every pair of builds is compared by processor time first and wall time second | agent | accepted-risk | Low |
| `sccache` runs a background server that starts by itself; it must not be left running after a trial that is refused | agent | open | Low |

## Expected results
The acceptance checks above are the expected results; no product input or output.
