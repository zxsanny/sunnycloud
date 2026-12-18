# Batch Report

**Batch**: 254
**Tasks**: AZ-4518_database_replication_and_lag_alarm (part D2a: the standby keeper's decisions)
**Date**: 2026-12-18
**Tracker**: stays In Progress (part D2b, the process adapter, the data server image and the proof, remains)
**Last cumulative review**: batches 250-252 (next after batch 255)

The owner chose where the standby runs ("One container (Recommended)", decision D26, after an independent second
opinion that proposed the same): inside the data server's own container, started by the data server process.

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Decision | `decisions.md` D26; AZ-4518 flagged concerns (a new revisit-security row: the data server drops and recreates its own slot) | Where the standby runs, who rebuilds it, how it reads the password and certificates |
| Keeper | `src/components/21_data_server/src/standby/keeper.rs` (`StandbyKeeper`, `StandbyPorts`, `SlotProbe`, `StandbyStep`) | Per run-loop step: the first base copy when there is none, start a stopped standby, feed the lag watch; after `quiet_limit` without streaming, probe the slot and rebuild only when it is lost or absent, logging the reason (AC-4 "says so"); an unreachable main server or a present slot changes nothing |

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4518 | D2a done | Six keeper unit tests against a fake port (the spec's AC-4 row: healthy never rebuilt; lost or absent rebuilds and says why; present or unreachable does nothing; short quiet does not probe; first copy and start; a failed rebuild is returned and retried) | D2b: `PgStandby` (spawning postgres, pg_basebackup, the replication commands), the data server image on postgres:18, and the end-to-end proof |

## Checks

- clippy clean; `cargo fmt --check` clean; the 12 standby unit tests pass.

## Review

`reviews/batch_254_loop1_review.md`: two findings, both fixed.
