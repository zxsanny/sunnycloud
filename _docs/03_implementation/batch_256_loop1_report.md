# Batch Report

**Batch**: 256
**Tasks**: AZ-4519_dated_database_copies
**Date**: 2026-12-18
**Tracker**: stays In Progress until the run loop calls the keeper (AZ-4521) and the drill (17) tries AC-3
**Last cumulative review**: batches 253-255

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Decisions | `dated/mod.rs` (`DatedCopyKeeper`, `DatedCopySettings`, `DatedCopyPorts`) | A copy when the newest is one interval (a day) old, or is stamped ahead of the clock; copies older than the retention (removal delay + 7 days) expire; nothing expires during a mass-delete stop or after a failed attempt; a failure raises `DatedCopyFailed` and is retried after an hour; a retention under the delay plus one interval is refused at start |
| Adapter | `dated/pg.rs` (`PgDatedCopies`) | `pg_dump -Fc` of the replica over the standby's private socket, read back whole (`pg_restore -f /dev/null`), 0600, renamed to `copy-<unix µs>.dump` in a 0700 folder |
| Standby | `standby/pg.rs` | `hot_standby_feedback=on`, so a long dump is not cancelled by cleanup on the main server |
| Docs | `contracts/21_data_server/ports.md`, `deployment_procedures.md` (Backup and restore) | The ports, and how to open a delayed file by hand |

## Proof

On the throwaway PostgreSQL 18 pair of batch 255: a 1000-row table on the main server, streamed to the standby; the first step took one copy, the second took none (not due); `pg_restore --list` of the copy shows its table data; the folder is 0700. `PgStandby::shutdown` stopped the standby cleanly.

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4519 | Code complete | 6 unit tests: 1/36/37/38 days with defaults; four months of hourly steps with continuous deletions, every waiting file has an older copy; short retention refused; stop freezes expiry; failure alarms, holds expiry and retries after an hour; a copy stamped ahead of the clock does not stop new ones | Wiring in the run loop (AZ-4521): `held` from `RemovalKeeper::stop()`, the alarm into the outside check-in (D14). AC-3 by hand in the drill (17). Open flagged concerns unchanged (expiry frozen in a stop can outlive 37 days; clock hold) |

## Checks

`rust-lint.sh` OK; `cargo test -p sunnycloud-data-server` all pass; `check-db-gates.sh` 6/6.
