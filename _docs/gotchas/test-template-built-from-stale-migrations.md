---
title: Editing a migration while a test run is going builds the new test template with the old SQL
applies_when: changing a file in src/migrations/ while any cargo test of the workspace runs
source: 2026-12-20, loop 10 (AZ-4723)
---

- `sc_testdb` names its template `sc_testdb_tpl_<hash>` from the migration files read from disk at run time, but
  builds it from the migrations `sc_db` embedded at compile time (`sqlx::migrate!`). A test binary compiled before
  the edit and run after it creates the template under the new name with the old SQL; every later run reuses it.
- Symptom: tests of the new SQL fail with `CheckViolation`, a missing column or table, although
  `check-migrations.sh` passes on a fresh database.
- Fix: when no test runs, drop the stale template (`ALTER DATABASE <tpl> IS_TEMPLATE false; DROP DATABASE <tpl>`;
  list them with `SELECT datname FROM pg_database WHERE datname LIKE 'sc_testdb_tpl_%'`), then run again. Better:
  do not edit a migration while a suite runs.
