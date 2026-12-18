# Batch Report

**Batch**: 266
**Tasks**: AZ-4517_data_server_account_and_install (part 1: the completeness check)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 262-264

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Check | `21/src/role/ready.rs`, `receiver/*` | `DataServerRole::missing()`: key, key check, the replication password, login and slot, a received bundle, the newest master key, the release, the token; all listed together; reads only |
| Route | `11/src/registry/data_server/*`, `services.rs` | `GET /api/v1/data-server/readiness` (data server auth, reads only): the main server's release and whether the caller confirmed the newest master key (`newest_gate`) |
| Link | `21/src/main_link/*` | `MainLink::readiness()` |
| Command | `server/src/commands/data_server.rs`, `data_server_commands.rs`, `dispatch.rs` | `sunnycloud data-server check`: exit 0 nothing missing, 2 any missing |
| Client | `src/web/openapi/openapi.json`, `generated/schema.d.ts` | Regenerated from 11's document (drift check passes) |
| Test | `pipeline_data_servers.rs` | The caught-up data server lacks nothing; the test revokes it at the end (its slot is dropped) |

## AC status of AZ-4517

| AC | Status |
|----|--------|
| AC-5 (completeness check) | Code: unit tests of the assessment, component test of a ready data server; manual run with one item removed waits for the real host |
| AC-1 to AC-4, AC-6 | Next batch (install script, compose, image, docs); manual on zxstation after D10 |

## Checks

`rust-lint.sh` OK, `check-db-gates.sh` 6/6, `cargo test -p sunnycloud-http-api -p sunnycloud-data-server -p sunnycloud-server -p sc_config` (89 suites), `openapi-drift` OK.
