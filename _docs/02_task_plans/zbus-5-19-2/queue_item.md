---
kind: queue-item
order: 580
source: _docs/OPERATOR_TODO.md, D90; RUSTSEC-2026-0740 and RUSTSEC-2026-0741 of 2026-12-29
origin: operator
severity: high
depends_on: []
status: claimed
loop: 63
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-30
---
# zbus 5.19.2 in the Linux desktop client (security fix)

## Problem
`zbus` 5.19.0 and `zvariant` 5.15.1 have two published flaws (medium, 5.5): a program of the same computer can make the desktop client
use up memory, panic, or lose its D-Bus connection. `scripts/ci/audit.sh` fails on both since 2026-12-29, so CI on `dev` is red with the next push.

## Outcome
`zbus` 5.19.2 and `zvariant` 5.15.2 are on `dev`. The exception for RUSTSEC-2026-0724 leaves `src/deny.toml`: 5.19.1 fixed it.

## Code sections
`src/Cargo.lock`, `src/deny.toml`.

## Acceptance checks
1. Only packages of the zbus project change in the lock file, and each published package equals the project's source at the commit it names.
2. `scripts/ci/audit.sh` passes with no new exception, and without the one for RUSTSEC-2026-0724.
3. Full Rust run, lint, licence and pinning checks pass; CI green.

## Needs
none

## Constraints
No product code changes. No release.

## Why not wait a week
This item first said: take 5.19.1 from 2027-01-04, when it is a week old. An earlier session wrote that, not the owner. The wait protects from a
tampered release that nobody has noticed yet. Here the flaws are public and the fix is one day old, so check 1 replaces the wait.
