# Code Review: batch 256 (loop 1)

**Scope**: AZ-4519 dated copies | **Level**: medium | **Verdict**: PASS after fixes

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | High (Bug) | `dated/mod.rs` | A failing copy was retried as a full dump at every step | Fixed: `retry` setting, an hour by default; alarm kept meanwhile |
| 2 | Low (Bug) | `dated/pg.rs` | `pg_restore --list` reads only the table of contents | Fixed: the whole archive is read back to `/dev/null` |
| 3 | Low (Bug) | `dated/mod.rs` | A clock step back paused copies silently | Fixed: a copy stamped ahead of the clock makes a new one due |
