---
title: A long-lived test PostgreSQL runs out of replication slots when tests leave data servers enrolled
applies_when: 21's replication tests fail with "SQLSTATE 53400: all replication slots are in use", or a test enrols data servers on a shared cluster
source: 2026-12-18, batch 266, local test cluster sc-s250-pg
---

Replication slots belong to the PostgreSQL cluster, not to a test database, so every enrolment a test leaves behind keeps its slot across test databases and runs (`max_replication_slots` is 10 by default). A test that enrols data servers revokes them at its end (the revoke drops the login and slot), as `server/tests/pipeline_data_servers.rs` does. On a scratch cluster you started yourself, clear leftovers with `SELECT pg_drop_replication_slot(slot_name) FROM pg_replication_slots WHERE NOT active`; never on a shared or real database.
