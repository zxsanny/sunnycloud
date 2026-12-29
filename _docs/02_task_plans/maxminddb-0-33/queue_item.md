---
kind: queue-item
order: 530
source: _docs/OPERATOR_TODO.md, D90
origin: operator
severity:
depends_on: []
status: claimed
loop: 56
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# maxminddb 0.33 for the country of a sign-in

## Problem
`maxminddb` 0.32.0 can return a wrong value for some records (four-byte pointers). PR 5.

## Outcome
`maxminddb` 0.33.0 (2026-11-12) is on `dev`.

## Code sections
`src/Cargo.toml`, `src/Cargo.lock`, `src/components/01_identity/src/geo.rs`.

## Acceptance checks
1. No hand-written visitor of ours is hit by the breaking change.
2. Full Rust run, lint, audit, licence and pinning checks pass; CI green.

## Needs
none

## Constraints
No product code change unless the new version asks for it. Before taking it, look at the publishing date of every package the lock file changes.
