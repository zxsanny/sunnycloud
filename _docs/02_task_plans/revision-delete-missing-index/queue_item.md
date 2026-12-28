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
