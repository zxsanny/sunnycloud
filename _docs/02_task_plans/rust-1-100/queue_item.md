---
kind: queue-item
order: 560
source: _docs/OPERATOR_TODO.md, D90
origin: operator
severity:
depends_on: []
status: claimed
loop: 59
branch: dev
blocked_on:
created: 2026-12-29
scanned: 2026-12-29
---
# Rust 1.100.1 everywhere

## Problem
The toolchain is Rust 1.97.1. PR 19 changes the three images only and fails in one test job.

## Outcome
Rust 1.100.1 (2026-11-27) builds everything: the pinned toolchain, the images and the dev scripts.

## Code sections
`src/rust-toolchain.toml`, `deploy/docker/{api,worker,decoder}.Dockerfile` (image and `RUSTUP_TOOLCHAIN`), `scripts/dev/acceptance-up.sh`, `scripts/dev/mvp-up.sh`, and code the new lints name.

## Acceptance checks
1. No 1.97.1 is left in code, CI or scripts.
2. Full Rust run, feature legs, lint and wasm build pass; CI green, all image builds included.

## Needs
none

## Constraints
No lint is switched off to get there. Before taking it, look at the publishing date of every package the lock file changes.
