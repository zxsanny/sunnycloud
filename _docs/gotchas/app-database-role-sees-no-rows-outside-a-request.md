---
title: The application's database role sees no rows in psql; read as postgres
applies_when: checking server data by hand or from a test script with psql against a stack of tests/compose.test.yml
source: 2026-12-11, desktop run with the real server
---

Tables such as `nodes` and `revisions` have row-level security, and the `sunnycloud` role is not exempt: outside a request the server's account setting is missing, so `select count(*) from revisions` as `sunnycloud` answers 0 while the data is there. Use `psql -U postgres` (a superuser, which bypasses row security) for checks, `pg_dump` and `pg_restore`.
