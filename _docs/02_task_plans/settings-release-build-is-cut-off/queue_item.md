---
kind: queue-item
order: 530
source: CI runs 50010604629 (2026-12-17) and 49348657884 (2026-12-14)
origin: ci
severity: low
depends_on: []
status: done
tracker: AZ-4730
loop: 12
branch: dev
created: 2026-12-17
---
# The nightly release build of the settings window is sometimes cut off

## Problem
The nightly CI job `settings-release` builds the settings window in the profile that ships. Its last step prints nothing while the
whole program is optimised (`slint` and the window itself, fat LTO). On a slow runner this takes longer than 120 s, and
`scripts/ci/watchdog.sh` ends the job as hung. It failed on 2026-12-14 and 2026-12-17 and passed on the days between, with up to
74 s of silence in the log of a run that passed (2026-12-16).

## Outcome
A build that works is not cut off, and one that hangs still is.

## Code sections
`.github/workflows/ci.yml` (job `settings-release`), `scripts/ci/desktop-build-settings.sh`, `scripts/ci/watchdog.sh` (its
`WATCHDOG_STALL` is meant for its own test only, so changing it here needs a word in that comment).

## Acceptance checks
The job passes five nights in a row; a command that does nothing is still ended.

## Needs
none

## Constraints
The profile that ships stays as it is. Prefer a sign of work from the build (processor time of `rustc`) over a longer silent limit.
