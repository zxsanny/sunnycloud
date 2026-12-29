---
kind: queue-item
order: 510
source: _docs/OPERATOR_TODO.md, D90
origin: operator
severity:
depends_on: []
status: claimed
loop: 54
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# PostgreSQL 18.7 in place of 18.6

## Problem
The live database, the data server and every test run PostgreSQL 18.6 (`postgres:18-trixie`, digest `bd5dfa49…`). 18.7 (2026-11-12) fixes many security bugs. Dependabot PR 21 names one of the 15 pinned places, and now proposes version 19.

## Outcome
Every pinned place names the 18.7 image of 2026-12-26 (`6ffe8a1f…`). The release runbook says what the next deploy does to the database.

## Code sections
`deploy/compose.yml`, `deploy/compose/compose.dev.yml`, `deploy/compose/compose.mvp.yml`, `deploy/docker/api.Dockerfile` (stage `data-server`), `tests/compose.test.yml`, `.github/workflows/ci.yml`, `_docs/04_deploy/rig_runbook.md`.

## Acceptance checks
1. No old digest is left in code or CI.
2. A database folder written by 18.6 opens under 18.7 with its data, without a dump.
3. The full Rust run passes against 18.7; CI on `dev` is green, the image builds included.
4. The runbook names the restart and whether an index must be rebuilt.

## Needs
none

## Constraints
Not PostgreSQL 19 (a data migration and a decision of its own). No release. Before taking it, look at the publishing date of every package the lock file changes.
