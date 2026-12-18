# Batch Report

**Batch**: 251
**Tasks**: AZ-4518_database_replication_and_lag_alarm (part B of the rebuild: the replication tunnel and the database's admission rule)
**Date**: 2026-12-18
**Tracker**: stays In Progress (parts C and D remain)
**Last cumulative review**: batches 240-242 (next after batch 252)

Decision D25 (`_docs/02_task_plans/multi-machine-storage/decisions.md`) settles the open point of D16 (how `pg_hba` admits
replication on an existing volume) and how a revoke closes a tunnel; an independent second opinion proposed the same design.

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Admission rule | `deploy/postgres/pg_hba.conf`; `-c hba_file=...` and the mount in `deploy/compose.yml`; the mount in `deploy/rig/compose.rig.yml` | Replication only for `ds_repl_` logins, only over TLS, only from the API's fixed backend address; a replication login can never open an ordinary session; read on every start, so existing volumes get it |
| Tunnel route | `src/components/11_http_api/src/registry/data_server/tunnel.rs`, route in `mod.rs`, `DataServerServices::database_address` | `GET /api/v1/data-server/replication-tunnel` (WebSocket, data server token only): binary frames to the API's own database and back; ends both sides when either ends; 1 MiB frame limit from the data server; a send that waits 5 s ends the tunnel; one log line per tunnel end (`err_code` names how) |
| Connection cap | `20-replication-admin.sql` | `CONNECTION LIMIT 4` per replication login: a data server cannot use up `max_connections` through its tunnel |
| Client and docs | `src/web/openapi/openapi.json`, `src/web/src/lib/api/generated/schema.d.ts`, `contracts/21_data_server/ports.md`, `components/11_http_api/description.md`, `rig_runbook.md` | Snapshot regenerated from the route registry; route documented; rig check of file modes |

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4518 | Part B done. C: TLS on the database and the certificate in the bundle (D25 open point: libpq cannot pin a fingerprint, so the bundle carries the certificate); D: the data server side (tunnel client, standby, rebuild, lag alarm) | The route's auth is covered by the generated security matrices (567 http_api tests); the connection cap by the real-role test | `database_address` is set by the composition root in AZ-4521 |

## AC Coverage (this batch)

| AC | State |
|----|-------|
| AC-3 (travel and readers) | No other way to the database: proven on a throwaway PG 18 with this rule file (app role connects; a `ds_repl_` login refused for an ordinary session; replication without TLS refused, the superuser's too; local replication refused) |
| AC-7 | Main side complete: no data server, no login, no replication accepted |
| AC-9 | Mechanism in place (D25): token refused from the revoke's commit, `remove_login` ends the connection, the tunnel ends with it (send bounded at 5 s); end to end on the real hosts later |
| AC-5 | The tunnel keeps no state; resume is the standby's (part D) |

## Checks run

- `scripts/ci/rust-lint.sh`: OK (9 of 9). `scripts/ci/check-db-gates.sh`: 6 of 6.
- `cargo nextest run -p sunnycloud-http-api`: 567 passed. `cargo test -p sunnycloud-data-server --test replication`: 3 passed.
- `bun scripts/openapi-drift.mjs`: the snapshot equals the server document; `bun run gen:api` regenerated the client.

## Code Review Verdict: PASS_WITH_WARNINGS

`reviews/batch_251_loop1_review.md`: 2 findings, both fixed.
