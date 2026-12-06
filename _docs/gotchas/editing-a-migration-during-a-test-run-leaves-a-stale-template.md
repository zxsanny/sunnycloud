---
title: Editing a migration while tests run leaves a test template that holds the old migration under the new name
applies_when: many database tests fail at once with "migration <version> was applied with different file content", or "previously applied but has been modified" on the dev database
source: 2026-12-05, batch 161 (AZ-4510) CI parity runs
---

`sc_testdb` names its template database after a hash of the migration files read at run time
(`src/shared/testdb/src/cluster.rs` `migrations_hash`), but builds it with the migrator that `sqlx::migrate!` embedded at
compile time (`src/shared/db/src/migrate/set.rs`). Edit a migration after the test binary was built and before the template
is made, and the template gets the old text under the new name. Every later run reuses it, and every test that checks the
schema version fails.

The `DATABASE_URL` database itself (`postgres` on the local test server) is migrated by `rust-lint.sh`, so an edited
migration there stops lint with "previously applied but has been modified".

Fix, on the local test server only: drop the template, `DROP DATABASE sc_testdb_tpl_<hash> WITH (FORCE)` (list them with
`SELECT datname FROM pg_database WHERE datname LIKE 'sc_testdb_tpl_%'`). For the dev database, run the migration's
`.down.sql` and delete its row from `_sqlx_migrations`. Then run again. Avoid it: do not edit migrations while a test run
is in progress.
