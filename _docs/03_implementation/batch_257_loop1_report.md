# Batch Report

**Batch**: 257
**Tasks**: AZ-4520_copy_status_and_alarms (part 1 of 3: the data server's own status)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 253-255 (the review of 256-258 follows batch 258)

## Plan of AZ-4520

1. (this batch) The data server counts what it misses, evaluates its alarms, and builds the check-in message.
2. The main server receives and keeps each data server's report (the status report route of `ports.md` 11), lists whole-site status for admins, adds `NoContact` and `ReleaseDiffers` from its side, and shows the data servers on the Health tab without touching readiness.
3. The check-in call to the outside service (D14), and the data server's own status command.

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Contracts | `contracts/src/data_server/server_role.rs` | `AlarmCode` gains `NoContact`, `ReleaseDiffers`, names and advice; `ActiveAlarm {code, since, count}`; `CopyStatusItem` gains space, `as_of`, release |
| Tally | `copy/tally.rs`, `copy/walk.rs` (`plan` shared), `copy/engine.rs`, `copy/record_repo.rs` (`created_at`) | A pass over the wanted list in `scan_budget` steps with its own position, apart from the copy walk (which stops at its limit or a full volume); figures published at the end of a pass, dated by its start |
| Damage | `copy/engine.rs` | Damaged copies not repaired, counted per self-check pass |
| Status | `status/mod.rs`, `status/check_in.rs` | `StatusBook::evaluate`: figures and alarms with their start times, cleared when the condition ends; `CheckInMessage` |

## Task Results

| AC | Test |
|----|------|
| AC-1 | `tests/copy/tally.rs`: two data servers with different held sets on a real PostgreSQL 18 and real volumes; exact files and bytes per server, over a pass of several steps |
| AC-2 | `status/tests.rs`: the figures carry the time of the pass that counted them |
| AC-3 | each of nine conditions raised, its start kept, cleared |
| AC-4 | waiting for key counted, never alarmed, cleared when the key arrives (unit and database test) |
| AC-8, AC-9 | the message: all well, two alarms as codes and counts, `status_unknown` when not evaluated |

## Checks

`rust-lint.sh` OK; `cargo test -p sunnycloud-data-server -p contracts` all pass; `check-db-gates.sh` 6/6.
