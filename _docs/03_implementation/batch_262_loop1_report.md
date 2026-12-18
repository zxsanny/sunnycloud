# Batch Report

**Batch**: 262
**Tasks**: AZ-4521_pipeline_second_data_server (part 3: the data server role and its loop)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 259-261

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Start | `21/src/role/enrol.rs` | The kept enrolment, else a join with the setup's code, the code file removed, old enrolments cleared |
| Role | `21/src/role/mod.rs` | `DataServerRole` implements `DataServerRun` (refresh keys with the D21 re-confirm, steps, check-in, status) |
| Loop | `21/src/role/run.rs` | Keys at start and every `key_refresh`; per tick the standby, then the replica steps one after another, the status report and the check-in; revoked ends it; the standby stops at the end |
| Replica pool | `sc_db::Db::replica` | Connects on first use, no role check: the parts are built before the standby runs |

## Task Results

| What | Test |
|------|------|
| Replica pool | `sc_db` `a_replica_pool_is_built_before_its_database_runs_and_connects_on_first_use` |
| Role and loop | Concrete parts only: the component test of AC-4 to AC-8 runs them (batch 264) |

## Checks

`rust-lint.sh` OK; `check-db-gates.sh` 6/6; `cargo test -p sunnycloud-data-server -p sc_db` all pass.
