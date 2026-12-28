---
kind: queue-item
order: 900
source: found in passing (open Dependabot pull requests, 2026-12-28)
origin: agent
severity: medium
depends_on: []
status: claimed
loop: 53
branch: dev
blocked_on:
created: 2026-12-28
scanned:
---
# Hygiene, loop 53: four small dependency updates

## Problem
Eleven Dependabot pull requests are open, the oldest since 2026-11-09. Nothing in the queue named them.

## Outcome
The four that change only a patch version or a base image digest are on `dev`: `zbus` 5.19.1 (PR 16), `clap` 4.6.10
(PR 17), `debian:trixie-slim` of the decoder image (PR 13), `distroless/cc-debian13` of the api and worker images (PR 3).
The other seven are entry 3 of `_docs/02_tasks/backlog/hygiene.md`.

## Code sections
`src/Cargo.lock`, `deploy/docker/api.Dockerfile`, `deploy/docker/worker.Dockerfile`, `deploy/docker/decoder.Dockerfile`.

## Acceptance checks
1. No old version or digest of the four is left in the repository's code.
2. Lint, the full Rust run with coverage, audit, licence and pinning checks pass.
3. CI on `dev` is green, the image builds included (rig builds no release images).

## Constraints
No product code changes. No release.
