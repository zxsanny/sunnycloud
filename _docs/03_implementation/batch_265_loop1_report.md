# Batch Report

**Batch**: 265
**Tasks**: AZ-4521_pipeline_second_data_server (part 6: the component test)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 262-264

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Component test | `server/tests/pipeline_data_servers.rs` | The real `sunnycloud` binary as the main server and two data servers from `DataServerMachine` with their own settings and folders: join with codes from the admin routes (a reused code refused), copy on both, damage on the main side, scrub, repair; revoke one (its loop ends `Revoked`, its credential refused, it copies nothing more); the main server crashed and restarted, the data server restarted: each file held once, nothing missing |
| Seams | `21/src/standby/*`, `role/mod.rs`, `root/data_server_role.rs` | `StandbyPorts::shutdown`; `DataServerMachine::from_settings` and `role_with(id, LocalDatabase)`: the standby, dated copies and replica address are the only parts the test gives |
| Fix | `21/src/config.rs` | Replica URL parse (cumulative review 262-264, High) |
| Settings | `table.rs` | `data_server_tick` floor 100ms (tests use short durations) |
| Loader | `command_config.rs` | `load_scoped` public: the test binds settings as `data-server run` does |

## AC status of AZ-4521

| AC | Status |
|----|--------|
| AC-1 (15 minutes on zxstation) | NOT-RUN: real host after D10's root work |
| AC-2 (one machine unchanged) | `data_servers_root`, `composition_scheduling` (no new janitor without `check_in_url`) |
| AC-3 (driven in production) | `data-server run` and `serve` build every part; the component test uses that composition |
| AC-4 (enrolment and keys) | Component test; real-host part NOT-RUN |
| AC-5 (keys follow rotation) | 21 `key_delivery` tests; real-host rotation NOT-RUN |
| AC-6, AC-7, AC-8 | Component test |

## Checks

`rust-lint.sh`, `check-db-gates.sh`, `cargo test -p sunnycloud-data-server -p sunnycloud-server -p sc_config`.
