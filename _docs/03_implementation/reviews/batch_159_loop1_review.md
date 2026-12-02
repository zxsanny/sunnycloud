# Code Review Report

**Batch**: 159 (AZ-4449, AZ-4450, AZ-4451) | **Date**: 2026-12-02 | **Verdict**: PASS_WITH_WARNINGS (1 Medium, 6 Low, 1 Info)

Full mode, one read-only pass by an independent agent (nothing run); findings checked by the parent.

| # | Sev | File | Title | Outcome |
|---|-----|------|-------|---------|
| F1 | Medium | `02_tree/tests/tree/race_move_edit.rs` | The parent had turned the AZ-3713 NFR "suite finishes within 60 s" into a 600 s hang guard (the test took 404 s only while other sessions saturated the database) | **Reverted**: the 60 s assertion stays (the test already runs alone through nextest `threads-required`). Owner decision 2026-12-02: keep the 60 s assertion; the coverage gate runs on a quiet host (GitHub's runner is dedicated). |
| F2 | Low | same | The 600 s guard equalled nextest's default cap | moot after F1 |
| F3 | Low | `shared/observability/tests/db_collector.rs` | The advisory lock `0x5cdb_0001` is per database; the lock connection followed `DATABASE_URL` | Fixed: the lock connection uses the `postgres` database, where `sc_testdb` locks |
| F4 | Low | `server/src/command_config.rs:193` | The doc said `healthcheck` uses no section | Fixed |
| F5 | Low | `server/tests/healthcheck_ops_addr.rs` | A 10 s kill limit is tight for a slow host | Fixed: 60 s |
| F6 | Low | `decoder/src/proc_table.rs` | The unit test covers only `is_dead` | Accepted (the code skips only `X`/`x`; any other unparsable stat still errors) |
| F7 | Low | AZ-4450 | `schema_state` and `probe_facts` are named but no diff names them | `schema_state`: fixed through `db_collector` (the `ALTER ROLE` race, same lock key now); `probe_facts`: the `is_dead` skip in `proc_table::snapshot` (a dying process made the whole scan fail), found by reproduction in `image_bounds` |
| F8 | Info | `server/tests/wiring_flows.rs` | Still pins source text | Backlog `wiring-flows-by-behaviour` |

Checked and fine: the container HEALTHCHECK (no `SUNNYCLOUD_OPS_ADDR` in any compose file or Dockerfile, the default stays 127.0.0.1:9090;
`healthcheck` binds only `ops_addr`, no secrets, no DB); every changed AZ-4450 test keeps its assertions (lock release signal and `pg_locks`
poll, `wait_event = 'PgSleep'`, `Tree::with_db_config` test-only, hold_wake polled session count, the dropped `date` header is per-response);
the `threads-required` entries cost a few serial seconds; AZ-4451 lost no test (11 files compared before and after), spot-checked claims hold.
