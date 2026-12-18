# Code Review Report
**Batch**: 250 (AZ-4518 part A) | **Date**: 2026-12-18 | **Verdict**: PASS_WITH_WARNINGS

## Findings

| # | Severity | Category | Location | Finding | Outcome |
|---|----------|----------|----------|---------|---------|
| 1 | High | Bug | `deploy/compose/compose.mvp.yml`, `compose.dev.yml`, `tests/compose.test.yml`, `scripts/dev/acceptance-up.sh` | Only the release compose had the `db-roles` step and the history cap: the MVP volume on zxstation would lack the functions, and a fresh dev or MVP stack would refuse every join (SCR01) | fixed: cap on every db command, `db-roles` in dev, `mvp-up.sh` applies the file before `migrate` |
| 2 | High | Bug | `20-replication-admin.sql` `remove_login`, `sweep` | Two revokes at once (or a revoke beside a sweep) check then DROP without a lock: the second DROP fails and a committed revoke answers 500 | fixed: one transaction-level advisory lock in `create_login`, `remove_login`, `sweep` |
| 3 | Low | Bug | `replication/mod.rs` `remove` | A failed follow-up sweep reported a removal that worked as failed | fixed: the sweep is best effort, logged with `log_warn!` |
| 4 | Low | Bug | `enrolment/mod.rs` join | A join racing a revoke of the same waiting data server can recreate its login and slot after the removal | recorded: the next sweep (API start, AZ-4521) removes it; the cap bounds the history meanwhile |
| 5 | Low | Maintainability | `20-replication-admin.sql` header | Pointed at a file that moved | fixed |

## Checked
- **Privilege**: the API role only executes four functions; helpers are not executable by it; the start check refuses CREATEROLE, REPLICATION and membership in the admin role. Names are built inside the functions, never taken from the caller.
- **Isolation of databases**: names carry a tag of the database name, so a sweep in one database never touches another's logins (the test cluster holds many).
- **No data server, no effect**: a NOLOGIN role and functions; no login, no slot, nothing for the operator.
- **Simplicity**: no new table, column or setting the application reads; one optional compose variable for the cap.
