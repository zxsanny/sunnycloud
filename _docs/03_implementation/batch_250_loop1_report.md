# Batch Report

**Batch**: 250
**Tasks**: AZ-4518_database_replication_and_lag_alarm (part A of the rebuild: the main server's database side)
**Date**: 2026-12-18
**Tracker**: stays In Progress (the task is not complete; parts B to D follow)
**Last cumulative review**: batches 240-242 (the reverted batches 245-249 do not count; next cumulative review after batch 252)

First batch of the rebuild the owner chose after the audit of batches 245-249 (`audit_batches_245-249_loop1.md`).
Decision D24 (`_docs/02_task_plans/multi-machine-storage/decisions.md`) settles the design; it follows ADR-019 and D16.

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Replication admin role and functions | `deploy/postgres/initdb.d/20-replication-admin.sql` | NOLOGIN `sunnycloud_replication_admin` (CREATEROLE REPLICATION), schema `sc_replication`, SECURITY DEFINER `create_login`, `set_verifier`, `remove_login`, `sweep`; names built from the id with a database tag; refuses while the history cap is unbounded (SCR01); absent login SCR02; one advisory lock so removals and sweeps never interleave |
| Applied on every database | `deploy/compose.yml` (`db-roles` one-shot before `migrate`), `deploy/rig/compose.rig.yml`, `deploy/rig/rig-deploy.sh` (waits for it), `deploy/compose/compose.dev.yml` (same one-shot), `scripts/dev/mvp-up.sh` (applies it before `migrate`), `scripts/ci/ensure-db-roles.sh` (CI), `src/shared/testdb/src/cluster.rs` (each template; part of the template hash) | An existing volume gets the role and new function bodies on each deploy; a new volume through initdb |
| History cap | `max_slot_wal_keep_size` on the db command of `deploy/compose.yml` (default 2GB, `DB_SLOT_HISTORY_CAP`), the MVP, dev and e2e stacks, `acceptance-up.sh`, the test cluster (1GB) | AC-4, AC-7: bounded before any slot exists |
| Start check | `src/shared/db/src/roles.rs` | The API role is refused with CREATEROLE, REPLICATION or a membership in the replication admin role |
| `MainReplication` | `src/components/21_data_server/src/replication/{mod,repo}.rs` | The main server's `ReplicationAccess` over the functions; `sweep()` keeps enrolled and waiting data servers; `remove` sweeps after (best effort, logged) |
| Docs | `_docs/04_deploy/rig_runbook.md`, `deploy/rig/rig.env.example` | The first rig deploy with this recreates the `db` container: owner's OK and an announcement |

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4518 | Part A done; B (tunnel route, revoke watch, keepalive), C (TLS, format-2 extra, fingerprint), D (data-server side: tunnel client, standby, rebuild, lag alarm) remain | 3 real-role tests (`21_data_server/tests/replication`), 3 new start-check cases (`sc_db` `privilege_check_names_each_failed_attribute`) | No production caller of `MainReplication` yet: the composition root wires component 21 in AZ-4521 |

## AC Coverage (this batch)

| AC | State |
|----|-------|
| AC-7 (cap before slots, none without a data server) | Main side built: cap on every stack, functions refuse without it, no login or slot until a join, sweep keeps only enrolled/waiting. The replication-connection rule (pg_hba) comes with the tunnel route (part B) |
| AC-4 (data server away) | Main side: the cap bounds the history. Rebuild on return: part D |
| AC-9 (revocation ends replication) | Login removal ends live streams: proven by hand on PG 18 (a live `pg_receivewal` ended in 185 ms, role and slot gone); the tunnel close is part B; end to end on the real hosts after AZ-4517 |
| AC-1, 2, 3, 5, 6, 8, 10 | Parts B to D and the real-host checks |

## Checks run

- `scripts/ci/rust-lint.sh` (all 9 steps, step 8 applies the new SQL through `ensure-db-roles.sh`): OK.
- `scripts/ci/check-db-gates.sh`: 6 of 6 (the new `run_system` site is listed in `run-system-allowlist.txt`).
- `cargo nextest run --workspace` on a private PG 18: 4488 tests, 4483 passed; the 5 `pipeline_db_restore` failures were the missing `pg_dump` on this host and pass with `SC_PG_TOOLS` (7 of 7).
- After the review fixes: `cargo test -p sunnycloud-data-server` all green, clippy `-D warnings` clean, `cargo fmt --check` clean.
- `docker compose config` of the release, rig, dev, MVP and e2e files resolves the cap and the `db-roles` service.

## Code Review Verdict: PASS_WITH_WARNINGS

`reviews/batch_250_loop1_review.md`: 5 findings, 4 fixed, 1 low one recorded (a join racing a revoke can leave a login until the next sweep; bounded by the cap).
