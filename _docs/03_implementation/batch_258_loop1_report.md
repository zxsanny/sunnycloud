# Batch Report

**Batch**: 258
**Tasks**: AZ-4520_copy_status_and_alarms (part 2 of 3: whole-site status on the main server)
**Date**: 2026-12-18
**Tracker**: In Progress
**Last cumulative review**: batches 253-255 (the review of 256-258 follows this batch)

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Port | `contracts/src/data_server/main_role.rs` | `DataServerStatusBoard {report, site}`, `StatusBoardError` |
| Storage | migration `20261218120000_add_dataserver_status_report` | The last report in each `data_servers` row: figures, `as_of`, release, the start of a release difference, alarms as three arrays of one length; counts never negative |
| Board | `status/board.rs`, `status/board_repo.rs` | Reports kept; whole-site status with the main server's own `NoContact` and `ReleaseDiffers`; the Health tab item `data_servers` |
| HTTP | `11_http_api/src/registry/data_server/status.rs`, `mod.rs`, `services.rs`, `port_error/data_server.rs` | `PUT /api/v1/data-server/status-report` (id from the token), `GET /api/v1/admin/data-server-statuses` |
| Web client | `src/web/openapi/openapi.json`, `src/lib/api/generated/schema.d.ts` | Regenerated from the server document (node ran `gen-api.mjs`; bun is not on this machine, the drift check and its test pass) |

## Task Results

| AC | Test |
|----|------|
| AC-1 | `tests/enrolment/status_board.rs`: two data servers, exact figures per id, none with no data server, a revoked one refused |
| AC-3 | no contact and another release raised with their start and cleared |
| AC-5 | the health item is degraded with ids and codes; readiness is untouched (the item is a health contributor, not a readiness check) |
| AC-7 | a user is refused by the board and by the route; every class in the gate matrices |
| HTTP | `tests/it/dataserver/status.rs`: the id from the token, unknown codes passed over, malformed bodies 400 with no port call, the admin answer |

## Left for wiring (AZ-4521)

`DataServerServices::status_board`, `DataServerHealth` in the `HealthContributors` list, and the data server's own report call (batch 259 adds it to the link).

## Checks

`rust-lint.sh` OK; tests of 21, 11 and contracts all pass (11: 570); `check-migrations.sh` OK (27); `check-db-gates.sh` 6/6; web drift test and drift script pass.
