---
kind: queue-item
order: 590
source: found in passing (loop 48, full Rust test run)
origin: agent
severity: medium
depends_on: []
status: claimed
loop: 52
branch: dev
blocked_on: 
created: 2026-12-28
scanned:
---
# Deleting old file versions does not read the whole file table

## Problem
Each deleted row of `revisions` makes PostgreSQL look for files that point to it, through the foreign key
`nodes.current_revision_id` (`src/migrations/20261106130000_create_tree_tables.up.sql`). That column has no index, so every lookup
reads the whole `nodes` table. `upload_sessions.committed_revision_id`
(`20261113100000_add_upload_session_commit.up.sql`) has none either.

Measured on the test server with 20,000 files: deleting 500 revisions takes 944 ms, and 60 ms with an index on
`current_revision_id`. The time grows with the number of files of all accounts, and the deletes of an account or of old versions
run in short transactions that should stay short.

## Outcome
The time to delete a batch of revisions does not depend on how many files the server holds.

## Code sections
`src/migrations/` (a new migration), the erase and retention code of `src/components/02_tree`.

## Acceptance checks
1. Deleting 500 revisions at 20,000 and at 200,000 files is timed before and after; after, both take about the same.
2. The cost on the write side is recorded: a batch of 500 new files before and after, and the size of the index.
3. For `upload_sessions` the same is measured; it gets an index only if the numbers ask for one.
4. The migration does not block writes for long on a live server with many files: how it was made is written down.

## Result (2026-12-28, PostgreSQL of the test server on rig)
Two partial indexes, one migration each: `nodes_current_revision_idx` and `upload_sessions_committed_revision_idx`.

Time to delete 500 revisions, three runs each:

| Files on the server | Before | After |
|---|---|---|
| 20,000 | 817 to 874 ms | 10 to 20 ms |
| 200,000 | 8,068 to 10,132 ms | 12 to 31 ms |

- **Write side.** 500 new files take 58 to 103 ms before and 62 to 83 ms after (200,000 files, five runs): no difference that can be
  measured. The index on `nodes` takes 6.2 MB for 200,000 files, beside a table of 33 MB and 58 MB for all its indexes together.
- **`upload_sessions`.** With the index on `nodes` in place, the same delete takes 76 to 97 ms with 1,000 committed sessions, 1,115 to
  1,172 ms with 20,000, and 14 to 24 ms with an index (632 kB). A committed session stays for `upload_session_ttl` (24 h), so a large
  import reaches such numbers: it gets an index too.
- **Locks.** A plain `CREATE INDEX` in the migration's transaction, which blocks writes to the table while it builds: 0.1 s for 200,000
  files. `CONCURRENTLY` cannot run in a transaction, and a failed one leaves an invalid index behind; not worth it at this size.
