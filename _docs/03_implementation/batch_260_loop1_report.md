# Batch Report

**Batch**: 260
**Tasks**: AZ-4521_pipeline_second_data_server (part 1: the main server side)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 256-258

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Builder | `server/src/root/data_servers.rs` | `DataServers`: enrolment, authenticator, key delivery, copy source, repair intake, status board, health item, replication; built on every main server (AC-22: the Data servers tab and the join work before the first data server) |
| Start | `server/src/serve/start.rs` | Rotation gate after the key check (`key_not_confirmed`), a best-effort replication sweep, `with_data_servers` on 11 |
| Health | `root/lists.rs` | `data_servers` is the last Health tab item; readiness unchanged |
| Settings | `shared/config/src/table.rs` | `join_code_ttl`, `data_server_contact_limit`, `data_server_repair_root`, `db_certificate_folder`; all have defaults or are optional |
| Compose | `deploy/compose.yml`, `deploy/mvp/mvp.env.example` | api: `db_certs` read-only, a `data_server_repairs` volume (10001, 0700); MVP: both keys commented, needed only with a data server |

## Task Results

| AC | Test |
|----|------|
| AC-2 | `server/tests/data_servers_root.rs`: with no data server and no new setting, the main side builds, its health item is Ok, the gate passes; `serve_start` start steps with the gate; every existing server test passes |
| AC-3 (main side) | the same test: the routes get the board the Health tab uses |

## Left for the next batches

The data server role (settings, run loop, join on first start, key fetch, copy, removals, repair, self-check, dated copies, standby, status report, check-in on both roles), the operator commands (status, release, keep files, key-gate override), the component test of AC-4 to AC-8.

## Checks

`rust-lint.sh` OK; `cargo test -p sunnycloud-server -p sc_config` all pass (73 suites); `check-db-gates.sh` 6/6; `docker compose config -q` OK.
