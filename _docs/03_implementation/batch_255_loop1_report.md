# Batch Report

**Batch**: 255
**Tasks**: AZ-4518_database_replication_and_lag_alarm (part D2b: the standby adapter, and the replication names in the bundle)
**Date**: 2026-12-18
**Tracker**: stays In Progress. The code of AZ-4518 is complete; its real-host checks (AC-1, AC-9, AC-10) need the data server installed and wired (AZ-4517, AZ-4521)
**Last cumulative review**: batches 250-252 (the review of 253-255 follows this batch)

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Names in the bundle | `extra.rs` (format 2 gains the login and slot names; not released before, so no format 3), `delivery/key_repo.rs` (`next_bundle` returns them), `delivery/mod.rs`, `receiver/state.rs` (`replication_login`, `replication_slot`, 0600) | The standby knows which login and slot are its own; the main server derives them from its own database name (D24), so the data server cannot |
| Standby adapter | `standby/pg.rs` (`PgStandby`, `StandbySettings`), `standby/repo.rs` | D26: `postgres` as a child (no TCP listener, private socket, local-only `hba_file`, hot standby); `pg_basebackup -X stream -C -S --checkpoint=fast` into `<data>.new`, `standby.signal`, renamed in place; `READ_REPLICATION_SLOT` and `DROP_REPLICATION_SLOT ... WAIT` through `psql replication=true`; the local sample over the socket; the passfile refreshed from the live password at every step; a finished copy cut mid-swap is put in place; `shutdown()` stops fast |

## Proof on throwaway PostgreSQL 18 (the release's image, `db-tls`, `pg_hba.conf` and admin functions; a 64 MB cap)

The real `StandbyKeeper`, `PgStandby` and `LagWatch` ran as uid 999 at the API's address; a plain TCP forward stood in for the WebSocket tunnel (it only passes bytes; its own end-to-end check comes with the AZ-4521 wiring).

| AC | Seen |
|----|------|
| AC-8 fast checkpoint | main log: `BASE_BACKUP ( ... CHECKPOINT 'fast' ...)` and `checkpoint starting: immediate force wait`; first copy and streaming within 3 s |
| AC-2 | caught up while streaming; never alarmed (the limit is 60 s) |
| AC-4 | data server off, main past the cap: slot `lost` / `wal_removed`, `READ_REPLICATION_SLOT` without `restart_lsn` (D26's open check: confirmed); main refused the slot; after the 10 s quiet limit `Rebuilt(SlotLost)`, streaming again, slot `reserved` |
| AC-3 | `pg_stat_ssl`: the walsender's connection is TLSv1.3 from 172.29.0.2; the same login from another address is refused by `pg_hba.conf`; state and run folders 0700, files 0600 |
| AC-5 and D21 | password changed on both sides, the main server ended the stream: the standby reconnected with the new password within one step |
| AC-6 | `INSERT` on the copy: `cannot execute INSERT in a read-only transaction` |

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4518 | Code complete | Seal test checks the names reach the data server; extra round trips carry them; format 1 reads without them | Left for wiring: the data server image on the pinned postgres:18 (D26), the run loop calling `StandbyKeeper::step`, `PgStandby::shutdown` and `ReplicationTunnelClient::serve` (AZ-4521, AZ-4517); real-host AC-1, AC-9, AC-10 |

## Checks

- `scripts/ci/rust-lint.sh`: OK. `cargo test -p sunnycloud-data-server`: all pass. `check-db-gates.sh`: 6/6.

## Review

`reviews/batch_255_loop1_review.md`: three findings, all fixed.
