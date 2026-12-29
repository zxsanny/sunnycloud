---
kind: queue-item
order: 520
source: _docs/OPERATOR_TODO.md, D90
origin: operator
severity:
depends_on: []
status: claimed
loop: 55
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# rusqlite 0.43 in the desktop client and the phone backup

## Problem
The desktop index and the phone backup's checkpoint store use `rusqlite` 0.41.1. 0.42 and 0.43 fix several use-after-free bugs. The SQLite source inside stays the same, 3.54.1. PR 9.

## Outcome
`rusqlite` 0.43.0 (2026-11-15) is on `dev`.

## Code sections
`src/Cargo.toml` (also `rust-version`: 0.43 needs Rust 1.89, the workspace says 1.88), `src/Cargo.lock`, `src/desktop/daemon/src/local_index/`, `src/mobile_backup/src/checkpoint/`.

## Acceptance checks
1. An index file written with 0.41.1 opens with 0.43.
2. Full Rust run, lint, audit, licence and pinning checks pass; CI green, `mobile` included.

## Needs
none

## Constraints
No change to the file format of the index or the checkpoint store. Before taking it, look at the publishing date of every package the lock file changes.
