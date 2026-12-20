---
loop: 12
branch: dev
source: queue_item.md (CI runs 50010604629 and 49348657884)
---
# Problem: the nightly settings-window build is ended as hung while it still works

`scripts/ci/watchdog.sh` ends any CI step that prints nothing for 120 s. The nightly `settings-release` job's fat-LTO
link prints nothing for longer than that on a slow runner (failed 2026-12-14 and 2026-12-17; up to 74 s of silence in a
passing run). Who: the owner reading CI. When: nightly.

## Code sections / UI locations for this loop
From the queue item: "`.github/workflows/ci.yml` (job `settings-release`), `scripts/ci/desktop-build-settings.sh`,
`scripts/ci/watchdog.sh`".

## Flagged concerns
| concern | policy / owner | status | severity |
|---|---|---|---|
| A step that spins without progress is now ended only by the job's `timeout-minutes` | D1 | accepted-risk | low |

## Out of scope
The shipped release profile; the five steps of ci.yml that already set `WATCHDOG_STALL: 600`.
